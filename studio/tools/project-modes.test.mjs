import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { tmpdir } from "node:os";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { randomUUID } from "node:crypto";
import { createRequire } from "node:module";
import { enabledFor, projectMode, previewCommand } from "./project-modes.mjs";

function project() {
    const dir = fs.mkdtempSync(path.join(tmpdir(), "studio-modes-"));
    fs.cpSync(path.join(import.meta.dirname, "../exemples/boutique-demo"), dir,
        { recursive: true, filter: file => !["dist", ".frog", "modes"].includes(path.basename(file)) });
    return dir;
}

test("percentage cohorts remain stable as a rollout increases", () => {
    let count = 0;
    for (let id = 0; id < 10000; id++) {
        const on = enabledFor(id, 25);
        assert.equal(on, enabledFor(String(id), 25));
        assert.equal(enabledFor(id, 0), false);
        assert.equal(enabledFor(id, 100), true);
        if (on) {
            assert.ok(enabledFor(id, 26));
            count++;
        }
    }
    assert.ok(count >= 2300 && count <= 2700, String(count));
});

test("environment values are isolated, validated and guarded against stale writes", () => {
    const root = project();
    for (const mode of ["local", "dev", "recette", "prod"]) {
        const before = projectMode(root, { mode, action: "read" });
        const save = { mode, revision: before.revision, ...before.values, action: "save" };
        for (const endpoint of ["invalid", "file:///test", "https://user:pass@host", "https://host?q=x", "https://host\nKEY=2"])
            assert.throws(() => projectMode(root, { ...save, endpoint }), /endpoint/);
        for (const limit of ["fifty", -1, 0, 501, 5.1, null])
            assert.throws(() => projectMode(root, { ...save, limit }), /limit/);
        for (const rollout of ["", 101, -5, 2.5])
            assert.throws(() => projectMode(root, { ...save, rollout }), /rollout/);
        assert.throws(() => projectMode(root, { ...save, indicators: "true" }), /indicators/);
        const result = projectMode(root, { ...save, limit: 50, secret: "unused" });
        assert.throws(() => projectMode(root, save), /conflict/);
        assert.equal(result.values.limit, 50);
        assert.equal(previewCommand(result).reference, undefined);
        const file = path.join(root, "design", "modes", mode, ".env");
        assert.ok(fs.readFileSync(file, "utf8").includes("ORDERS_TOKEN=" + result.reference));
        assert.ok(!fs.readFileSync(file, "utf8").includes("unused"));
        fs.writeFileSync(file, "personal");
        assert.throws(() => projectMode(root, { ...save, revision: result.revision }), /occupied/);
        assert.equal(fs.readFileSync(file, "utf8"), "personal");
    }
    assert.throws(() => projectMode(root, { mode: "../dev", action: "read" }), /mode/);
});

const { STUDIO_SITE, STUDIO_SHOTS, STUDIO_TEST_FROG } = process.env;
let chromium;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}

test("Windows vault, Modes editor and a running web app use a single preview process", {
    skip: !STUDIO_SITE || !STUDIO_TEST_FROG || !chromium || process.platform !== "win32" ?
        "Requires Windows, STUDIO_SITE, STUDIO_TEST_FROG and Chromium" : false,
}, async t => {
    const root = project();
    const vault = fs.mkdtempSync(path.join(tmpdir(), "studio-vault-"));
    const marker = randomUUID();
    const cfg = { ...process.env, LILY_VAULT_DIR: vault, LILY_RUN_ORIGINS: "http://127.0.0.2:8766" };
    const tool = path.join(import.meta.dirname, "store-orders-secret.ps1");
    const result = spawnSync(process.env.STUDIO_POWERSHELL || "pwsh.exe", ["-NoProfile", "-NonInteractive", "-Command",
        "$s = ConvertTo-SecureString ([Console]::ReadLine()) -AsPlainText -Force; & $env:TOOL -Project $env:PROJECT_DIR -Mode local -Secret $s"],
        { input: marker + "\n", windowsHide: true, encoding: "utf8", env: { ...cfg, TOOL: tool, PROJECT_DIR: root } });
    assert.equal(result.status, 0, result.stderr);
    const files = fs.readdirSync(vault);
    assert.equal(files.length, 1);
    assert.ok(!fs.readFileSync(path.join(vault, files[0]), "utf8").includes(marker));
    const seen = [result.stderr, result.stdout];
    const start = async (script, args) => {
        const proc = spawn(process.execPath, [path.join(import.meta.dirname, script), ...args],
            { windowsHide: true, env: { ...cfg, RACINE: STUDIO_SITE } });
        t.after(() => proc.kill());
        proc.stdout.on("data", chunk => seen.push(String(chunk)));
        proc.stderr.on("data", chunk => seen.push(String(chunk)));
        assert.ok(await Promise.race([once(proc.stdout, "data").then(() => true), once(proc, "exit").then(() => false)]), script);
        return proc;
    };
    await start("essais-edge/serve-studio.mjs", []);
    const runner = await start("lily-run.mjs", ["--projet", root, "--frog", STUDIO_TEST_FROG, "--port-app", "15173"]);
    const pid = runner.pid;
    const browser = await chromium.launch();
    t.after(() => browser.close());
    const errors = [];
    const watch = page => {
        page.setDefaultTimeout(9000);
        page.on("pageerror", e => errors.push(e.message));
        page.on("console", event => seen.push(event.text()));
        page.on("response", async r => {
            if (r.url().endsWith("/message") || r.url().includes("/__lily/cmd"))
                seen.push(await r.text().catch(() => ""));
        });
    };
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, reducedMotion: "reduce" });
    watch(page);
    const shot = async name => {
        if (STUDIO_SHOTS) await page.screenshot({ path: path.join(STUDIO_SHOTS, "studio-modes-" + name + ".png") });
    };
    try {
        await page.goto(cfg.LILY_RUN_ORIGINS + "/src/studio.html?lang=fr#/serveur");
        await page.locator("#onglet-modes").click();
        // The tab can open before the launcher has answered its initial status request.
        await page.locator("#runner-project").waitFor();
        const limit = page.locator("#mode-limit");
        if (await page.locator("#mode-reload").count()) await page.locator("#mode-reload").click();
        await limit.waitFor();
        assert.match(await page.locator("#mode-reference").innerText(), /\/local\/ORDERS_TOKEN/);
        assert.match(await page.locator("#mode-panel").innerText(), /Référence configurée/);
        const plugins = fs.readdirSync(path.join(import.meta.dirname, "../plugins")).filter(name => name.startsWith("connecteur."));
        assert.deepEqual((await page.locator("[data-service]").evaluateAll(nodes => nodes.map(n => n.dataset.service))).sort(), plugins.sort());
        await shot("local");
        await limit.fill("vingt");
        await page.locator("#mode-save").click();
        await page.locator('#mode-limit[aria-invalid="true"]').waitFor();
        await shot("error");
        await limit.fill("2");
        await page.locator("#mode-off").click();
        const request = await fetch("http://127.0.0.1:8770/message", { method: "POST",
            headers: { origin: cfg.LILY_RUN_ORIGINS, "content-type": "application/json" },
            body: JSON.stringify({ channel: "run", payload: JSON.stringify({ op: "lancer", cible: "web" }) }) });
        assert.equal(request.status, 200);
        const app = await browser.newPage();
        watch(app);
        for (let i = 0; i < 80; i++) {
            if (await fetch("http://127.0.0.1:15173/src/boutique.html").then(r => r.ok, () => false)) break;
            await new Promise(resolve => setTimeout(resolve, 250));
        }
        await app.goto("http://127.0.0.1:15173/src/boutique.html");
        await app.locator("#indicateurs").waitFor();
        const started = await app.evaluate(() => performance.timeOrigin);
        const shotPreview = async name => {
            if (STUDIO_SHOTS) await app.screenshot({ path: path.join(STUDIO_SHOTS, "studio-preview-" + name + ".png") });
        };
        await shotPreview("before");
        await page.locator("#mode-save").click();
        await app.waitForFunction(() => window.lilyMode?.limit === 2);
        assert.equal(await app.locator("#indicateurs").isVisible(), false);
        assert.equal(await app.locator('#tableau [id^="commande-"]:visible').count(), 2);
        assert.equal(await app.evaluate(() => window.lilyMode.quickExport("demo")), enabledFor("demo", 25));
        assert.equal(await app.evaluate(() => performance.timeOrigin), started);
        assert.equal(runner.pid, pid);
        assert.equal(runner.exitCode, null);
        await shotPreview("after");
        await page.locator('[data-service="connecteur.mysql"]').click();
        await page.locator("#tiroir-connecteur").waitFor();
        assert.match(await page.locator("#tiroir-connecteur").innerText(), /MySQL/);
        await page.locator("#tiroir-connecteur button").first().click();
        await shot("applied");
        await page.locator("#env-prod").click();
        await page.waitForFunction(() => document.getElementById("mode-reference")?.textContent.includes("/prod/"));
        assert.equal(await limit.inputValue(), "25");
        await shot("prod");
        seen.push(await app.content(), await page.content(), fs.readFileSync(path.join(root, "design/modes/local/.env"), "utf8"));
        assert.ok(seen.some(text => text.includes("vault://studio/")));
        assert.ok(!seen.some(text => text.includes(marker)));
        assert.deepEqual(errors, []);
    } catch (e) {
        console.error(errors, await page.locator("#mode-feedback").allTextContents());
        await shot("debug");
        throw e;
    }
});

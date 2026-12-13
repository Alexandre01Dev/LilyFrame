// Real Kassina web module and core, local model fixture and deterministic runner events.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createServer } from "node:http";
import fs from "node:fs/promises";
import path from "node:path";
import os from "node:os";

const { STUDIO_SITE, KASSINA_SITE, KASSINA_CORE, KASSINA_FIXTURE, STUDIO_SHOTS } = process.env;
let chromium;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}

test("Tests sends a reviewed failure to Kassina and leaves the proposal pending", {
    skip: !chromium || !STUDIO_SITE || !KASSINA_SITE || !KASSINA_CORE || !KASSINA_FIXTURE
        ? "Provide the two sites, Kassina binary, mini fixture and playwright-core" : false,
    timeout: 90000
}, async t => {
    const dir = await fs.mkdtemp(path.join(os.tmpdir(), "studio-ask-"));
    const dist = path.join(dir, "web");
    const project = path.join(dir, "mini");
    await fs.cp(KASSINA_SITE, dist, { recursive: true });
    await fs.cp(STUDIO_SITE, path.join(dist, "studio"), { recursive: true });
    await fs.cp(KASSINA_FIXTURE, project, { recursive: true });
    async function contents() {
        const files = await fs.readdir(path.join(project, "spec"));
        return Promise.all(files.sort().map(async f => [f, await fs.readFile(path.join(project, "spec", f))]));
    }
    const before = await contents();
    const frog = process.env.STUDIO_TEST_FROG;
    if (frog) {
        // A failing fixture in the isolated copy. The real runner listens on Studio's fixed port.
        await fs.writeFile(path.join(project, "project.pad"), "project { include std }\n", { flag: "wx" });
        await fs.writeFile(path.join(project, "lecture_test.flet"),
            'fun testReadEmptyFile() { panic("Expected zero rows, got one"); }\n', { flag: "wx" });
    }
    const calls = [];
    const model = createServer(async (req, res) => {
        let body = "";
        for await (const chunk of req) body += chunk;
        calls.push(body);
        const answer = { seeds: ["e-lire"], summary: "Vérifier la lecture du fichier vide.", ops: [], conflicts: [] };
        res.writeHead(200, { "content-type": "application/json" });
        res.end(JSON.stringify({ choices: [{ message: { role: "assistant", content: JSON.stringify(answer) },
            finish_reason: "stop" }] }));
    });
    model.listen(0, "127.0.0.1");
    await once(model, "listening");
    t.after(() => model.close());
    const core = spawn(KASSINA_CORE, ["view", project, "--port", "0", "--no-window"], {
        windowsHide: true, cwd: dir, env: {
            PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, TEMP: dir, TMP: dir, HOME: dir,
            KASSINA_SETTINGS: path.join(dir, "settings.toml"), FROGSPAWN_VIEW_DIST: dist,
            FROGSPAWN_PROVIDER: "openai-compatible", FROGSPAWN_MODEL: "fixture", FROGSPAWN_NO_PROBE: "1",
            FROGSPAWN_OPENAI_BASE_URL: "http://127.0.0.1:" + model.address().port + "/v1"
        }
    });
    t.after(() => core.kill());
    let address;
    let buffer = "";
    for await (const chunk of core.stdout.iterator({ destroyOnReturn: false })) {
        buffer += chunk;
        const match = buffer.match(/http:\/\/127\.0\.0\.1:\d+\/#token=[\w-]{43}/);
        if (match) { address = new URL(match[0]); break; }
    }
    assert.ok(address, "Kassina server unavailable");
    if (frog) {
        const runner = spawn(process.execPath, [path.join(import.meta.dirname, "lily-run.mjs"),
            "--projet", project, "--frog", frog], {
            cwd: dir, windowsHide: true, env: { ...process.env, LILY_RUN_ORIGINS: address.origin }
        });
        t.after(() => runner.kill());
        const available = await Promise.race([once(runner.stdout, "data").then(() => true),
            once(runner, "exit").then(() => false)]);
        assert.ok(available, "The runner could not bind its local port");
    }
    const browser = await chromium.launch();
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1520, height: 924 }, reducedMotion: "reduce" });
    page.setDefaultTimeout(12000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    const shot = async name => {
        if (STUDIO_SHOTS) await page.screenshot({ path: path.join(STUDIO_SHOTS, "studio-tests-" + name + ".png") });
    };
    const seen = [];
    page.on("request", r => {
        if (r.url().endsWith("/api/message")) seen.push(JSON.parse(r.postDataJSON().payload).op);
    });
    const base = address.origin + "/studio/src/studio.html?theme=nuit";
    if (frog) {
        await page.goto(base + address.hash);
        await page.click('#tout-tester[aria-disabled="false"]');
        await page.click('#corriger[aria-disabled="false"]', { timeout: 60000 });
        assert.equal((await page.locator("#runner-project").textContent()).trim(), "mini");
        assert.equal(await page.locator("#compte-echecs").textContent(), "1 échec");
        const preview = await page.locator("#test-proposal textarea").inputValue();
        assert.match(preview, /testReadEmptyFile/);
        assert.match(preview, /Expected zero rows/);
        await shot("runner");
        await page.click("#test-proposal button");
        await page.waitForFunction(() => / #\d+/.test(document.querySelector("#test-proposal [role=status]")?.textContent));
        await shot("runner-ready");
        assert.ok(calls.some(text => text.includes("testReadEmptyFile")));
        assert.ok(!seen.includes("validate"));
        assert.deepEqual(await contents(), before);
        assert.deepEqual(errors, []);
        return;
    }
    let launched;
    await page.route("http://127.0.0.1:8770/message", route => {
        const result = { id: "reader", famille: "unitaires", fichier: "lecture_test.flet", ligne: 17,
            nom: "Lire un fichier vide", etat: "echec", ms: 14, source: "frog test",
            message: "Attendu 0, obtenu 1", journal: ["private-log"] };
        const events = launched ? [] : [{ t: "t-debut" }, { t: "t-resultat", r: result },
            { t: "t-resultat", r: { ...result, id: "second", nom: "Fichier absent", ligne: 24 } },
            { t: "t-fin", ms: 25 }];
        launched = true;
        events.push({ t: "ok", client: "test" });
        return route.fulfill({ json: events.map(e => ["run", JSON.stringify(e)]),
            headers: { "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "content-type" } });
    });
    await page.goto(base + "#/tests");
    await page.click("#expliquer");
    await page.waitForSelector("#kassina-non-branche");
    await shot("offline");
    launched = false;
    await page.goto(base + "&session=1" + address.hash);
    await page.waitForSelector("#corriger");
    assert.ok(!page.url().includes("token="));
    await page.click("#corriger-tout");
    const preview = page.locator("#test-proposal textarea");
    assert.match(await preview.inputValue(), /Fichier absent/);
    await page.keyboard.press("Escape");
    await page.focus("#expliquer");
    await page.keyboard.press("Enter");
    const detail = await preview.inputValue();
    assert.match(detail, /lecture_test.flet:17/);
    assert.doesNotMatch(detail, /private-log|Fichier absent/);
    assert.equal(calls.length, 0);
    await preview.fill(detail.replace("obtenu 1", "obtenu 3"));
    await shot("preview");
    await page.click("#test-proposal button");
    await page.waitForSelector("#test-proposal iframe");
    await page.evaluate(() => window.postMessage({ froglet: "send", channel: "kassina",
        payload: JSON.stringify({ lily: 1, type: "proposal-ready", section: "old", value: "999" }) }, location.origin));
    const status = page.locator("#test-proposal [role=status]");
    try {
        await page.waitForFunction(() => / #\d+/.test(document.querySelector("#test-proposal [role=status]")?.textContent));
    } catch (error) {
        await shot("pending");
        t.diagnostic(JSON.stringify({ status: await status.textContent(), seen, calls: calls.length, errors }));
        throw error;
    }
    assert.doesNotMatch(await status.textContent(), /999/);
    await page.frameLocator("#test-proposal iframe").locator("[data-kroot]").waitFor();
    await page.evaluate(() => document.fonts.ready);
    await shot("ready");
    assert.ok(calls.some(text => text.includes("Explique") && text.includes("obtenu 3")));
    assert.ok(!calls.some(text => text.includes("private-log") || text.includes("Fichier absent")));
    assert.equal(seen.filter(op => op === "propose").length, 1);
    await page.click("#test-proposal button");
    await page.click("#corriger");
    assert.match(await preview.inputValue(), /obtenu 1/);
    await page.click("#test-proposal button");
    await page.waitForFunction(() => / #\d+/.test(document.querySelector("#test-proposal [role=status]")?.textContent));
    assert.ok(calls.some(text => text.includes("Corrige cet échec") && text.includes("obtenu 1")));
    assert.equal(seen.filter(op => op === "propose").length, 2);
    await page.click("#test-proposal button");
    const sent = calls.length;
    await page.route("**/api/message", async route => {
        const request = JSON.parse(route.request().postDataJSON().payload);
        if (request.op !== "propose") return route.continue();
        await route.fulfill({ json: { channel: "api", payload: JSON.stringify({
            id: request.id, error: "No model", code: "unavailable"
        }) } });
    });
    await page.click("#corriger");
    await page.click("#test-proposal button");
    const settings = page.getByRole("button", { name: "Choisir un modèle", exact: true });
    await settings.waitFor();
    assert.match(await status.textContent(), /Aucun modèle/);
    await shot("unavailable");
    await settings.click();
    await page.frameLocator("#test-proposal iframe").getByText("Modèles", { exact: true }).first().waitFor();
    assert.equal(calls.length, sent);
    assert.ok(!seen.includes("validate"));
    assert.deepEqual(await contents(), before);
    assert.deepEqual(errors, []);
});

import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { tmpdir } from "node:os";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { createRequire } from "node:module";
import { canvasLocale } from "./canvas-locales.mjs";

function project() {
    const dir = fs.mkdtempSync(path.join(tmpdir(), "studio-lang-"));
    fs.cpSync(path.join(import.meta.dirname, "../exemples/boutique-demo"), dir,
        { recursive: true, filter: file => !["dist", ".frog", "locales"].includes(path.basename(file)) });
    return dir;
}

function check(dir, lang) {
    const proc = spawnSync(process.execPath, [path.join(import.meta.dirname, "canvas-locales.mjs"), "check", dir, lang]);
    const report = JSON.parse(proc.stdout);
    assert.equal(proc.status, report.count > 0 ? 1 : 0);
    return report;
}

test("catalogues preserve layout, isolate locales and reject stale edits", () => {
    const dir = project();
    const read = lang => canvasLocale(dir, { action: "read", lang });
    const fr = read("fr");
    const de = canvasLocale(dir, { action: "add", lang: "de", projectId: fr.projectId });
    assert.deepEqual(de.missing, fr.entries.map(entry => entry.key));
    assert.deepEqual(check(dir, "de").missing, de.missing);
    const save = { action: "save", lang: "de", projectId: de.projectId, revision: de.revision,
        key: "pageOrders", text: "Bestellungen" };
    const next = canvasLocale(dir, save);
    assert.equal(next.missing.length, de.entries.length - 1);
    assert.throws(() => canvasLocale(dir, save), /conflict/);
    assert.throws(() => canvasLocale(dir, { ...save, revision: next.revision, key: "__proto__" }), /text/);
    assert.throws(() => canvasLocale(dir, { action: "add", lang: "DE", projectId: fr.projectId }), /duplicate/);
    assert.throws(() => read("../fr"), /locale/);
    assert.throws(() => canvasLocale(project(), { action: "add", lang: "de", projectId: fr.projectId }), /conflict/);
    canvasLocale(dir, { ...save, revision: next.revision, text: "" });
    assert.deepEqual(read("de").missing, de.missing);
    assert.deepEqual(read("fr").entries, fr.entries);
    const dir2 = project();
    fs.symlinkSync(dir2, path.join(dir, "design", "locales", "commandes.nl.json"), "junction");
    assert.throws(() => read("nl"), /file/);
});

const { STUDIO_SITE, STUDIO_SHOTS } = process.env;
let chromium;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}

test("the canvas changes language without switching Studio or modifying another locale", {
    skip: !STUDIO_SITE || !chromium ? "Build Studio and set STUDIO_SITE with playwright-core available" : false,
}, async t => {
    const dir = project();
    const layout = path.join(dir, "design", "commandes.design.json");
    const before = fs.readFileSync(layout);
    const browser = await chromium.launch();
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1520, height: 924 }, reducedMotion: "reduce" });
    page.setDefaultTimeout(7500);
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    const port = Number(process.env.STUDIO_TEST_RUNNER_PORT || "8770");
    assert.ok(Number.isInteger(port) && port > 0 && port < 65536);
    const host = http.createServer((req, res) => {
        const url = new URL(req.url, "http://127.0.0.1");
        const file = path.join(STUDIO_SITE, url.pathname);
        const type = { ".js": "text/javascript", ".html": "text/html", ".css": "text/css", ".woff2": "font/woff2" };
        if (!type[path.extname(file)] || !fs.existsSync(file)) return res.writeHead(404).end();
        res.writeHead(200, { "content-type": type[path.extname(file)] });
        if (url.pathname === "/src/studio.html") {
            return res.end(fs.readFileSync(file, "utf8").replace("127.0.0.1:8770/message", "127.0.0.1:" + port + "/message"));
        }
        fs.createReadStream(file).pipe(res);
    });
    host.listen(0, "127.0.0.1");
    await once(host, "listening");
    t.after(() => host.close());
    const origin = "http://127.0.0.1:" + host.address().port;
    const runner = spawn(process.execPath, [path.join(import.meta.dirname, "lily-run.mjs"), "--projet", dir, "--port", String(port)], {
        windowsHide: true, env: { ...process.env, LILY_RUN_ORIGINS: origin }
    });
    t.after(() => runner.kill());
    assert.ok(await Promise.race([once(runner.stdout, "data").then(() => true), once(runner, "exit").then(() => false)]));
    const shot = async name => {
        if (STUDIO_SHOTS) await page.screenshot({ path: path.join(STUDIO_SHOTS, "studio-language-" + name + ".png") });
    };
    try {
        await page.goto(origin + "/src/studio.html?lang=fr#/design");
        const button = page.locator("#canvas-language");
        const title = page.locator('[data-copy="pageOrders"]').first();
        await title.waitFor();
        await shot("fr");
        await button.click();
        await page.locator('[data-lang="en"]').click();
        await page.locator('[data-copy="pageOrders"][lang="en"]').first().waitFor();
        assert.equal(await title.innerText(), "Orders");
        assert.equal(await page.locator("html").getAttribute("lang"), "fr");
        await button.click();
        await page.locator("#canvas-add").click();
        await page.locator("#canvas-draft").fill("de");
        await page.locator("#canvas-apply").click();
        await page.locator('[data-missing="true"]').first().waitFor();
        await button.click();
        const report = check(dir, "de");
        assert.equal(await page.locator("[data-edit]").count(), report.count);
        assert.ok((await page.locator("#canvas-count").innerText()).includes(String(report.count)));
        await shot("missing");
        const bounds = await page.locator("#canvas-languages").boundingBox();
        const close = await page.locator("#canvas-close").boundingBox();
        assert.ok(close.x + close.width <= bounds.x + bounds.width);
        await page.keyboard.press("Escape");
        await title.dblclick();
        await page.waitForFunction(() => document.activeElement?.id === "canvas-draft");
        await page.keyboard.type("Bestellungen", { delay: 55 });
        assert.equal(await page.locator("#canvas-draft").inputValue(), "Bestellungen");
        assert.equal(await page.evaluate(() => document.activeElement?.id), "canvas-draft");
        assert.equal(check(dir, "de").count, report.count);
        await shot("draft");
        await page.keyboard.press("Enter");
        await page.locator('[data-copy="pageOrders"][lang="de"]').first().waitFor();
        assert.equal(await title.innerText(), "Bestellungen");
        assert.equal(check(dir, "de").count, report.count - 1);
        await shot("saved");
        await page.locator("#format-duo").click();
        await page.locator('#apercu-mobile [data-copy="pageOrders"][lang="de"]').first().waitFor();
        assert.equal(await page.locator('#apercu-mobile [data-copy="pageOrders"]').first().innerText(), "Bestellungen");
        await page.locator("#format-duo").click();
        await page.reload();
        await title.waitFor();
        assert.equal(await title.innerText(), "Commandes");
        await button.click();
        await page.locator('[data-lang="de"]').click();
        await page.locator('[data-copy="pageOrders"][lang="de"]').first().waitFor();
        assert.equal(await title.innerText(), "Bestellungen");
        assert.deepEqual(fs.readFileSync(layout), before);
        assert.deepEqual(fs.readdirSync(path.join(dir, "design", "locales")), ["commandes.de.json"]);
        assert.deepEqual(errors, []);
    } catch (error) {
        console.error(errors, await page.locator("#canvas-languages").allTextContents());
        await shot("debug");
        throw error;
    }
});

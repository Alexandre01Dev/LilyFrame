import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";

const { STUDIO_SITE } = process.env;
let chromium;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}

test("Design measures on entry and keeps keyboard edits on the selected layer", {
    skip: !chromium || !STUDIO_SITE ? "Provide STUDIO_SITE and playwright-core" : false,
    timeout: 30000
}, async t => {
    const root = path.resolve(STUDIO_SITE);
    const browser = await chromium.launch();
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1194, height: 614 }, reducedMotion: "reduce" });
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    const origin = "http://127.0.0.1:18988";
    await page.route("**/*", async route => {
        const url = new URL(route.request().url());
        const file = path.resolve(root, "." + url.pathname);
        if (url.origin !== origin || !file.startsWith(root + path.sep)) return route.abort();
        try { await route.fulfill({ path: file }); } catch { await route.abort(); }
    });
    await page.goto(origin + "/src/studio.html#/design");
    const width = page.locator("#geo-2");
    const layer = page.locator("#zone-bouton-exporter");
    await layer.waitFor();
    // Font loading and a Studio rerender can replace the first layer before measurement.
    await page.evaluate(() => document.fonts.ready.then(() => true));
    await page.waitForFunction(() => {
        const node = document.querySelector("#zone-bouton-exporter");
        return node?.clientWidth && node.clientHeight;
    });
    const initial = await layer.evaluate(el => [el.clientWidth, el.clientHeight]);
    assert.ok(initial.every(v => v > 0));
    const checkWidth = value => page.waitForFunction(w =>
        document.querySelector("#geo-2")?.value === String(w) &&
        document.querySelector("#zone-bouton-exporter")?.clientWidth === w, value);
    await checkWidth(initial[0]);
    assert.equal(await page.locator("#geo-3").inputValue(), String(initial[1]));
    for (const invalid of ["abc", "0"]) {
        await width.fill(invalid);
        await page.keyboard.press("Enter");
        await page.locator('#geo-2[aria-invalid="true"]').waitFor();
        assert.ok(await page.locator("#geometry-message").textContent());
        await page.keyboard.press("Escape");
        await checkWidth(initial[0]);
    }
    await page.keyboard.press("Shift+ArrowUp");
    await checkWidth(initial[0] + 10);
    await page.locator("#geo-2:focus").waitFor();
    await page.keyboard.press("ArrowUp");
    await checkWidth(initial[0] + 11);
    await page.locator("#geo-2:focus").waitFor();
    await page.keyboard.press("Tab");
    await page.locator("#geo-3:focus").waitFor();
    await width.fill("128");
    await page.keyboard.press("Enter");
    await checkWidth(128);
    await page.locator("#geo-2:focus").waitFor();
    await page.keyboard.press("Control+z");
    await checkWidth(initial[0] + 11);
    await page.keyboard.press("Control+y");
    await checkWidth(128);
    await page.locator("#onglet-acces").click();
    const size = await page.locator("#apercu-exporter").evaluate(el => el.clientWidth + " × " + el.clientHeight + " px");
    assert.equal(await page.locator("#export-target").textContent(), size);
    assert.deepEqual(errors, []);
});

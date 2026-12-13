import { test } from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import path from "node:path";

const site = process.env.STUDIO_SITE;
let chromium;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}

test("the web editor exports only the current draft and reveals the reported source line", {
    skip: !site || !chromium ? "Set STUDIO_SITE and install playwright-core" : false,
}, async t => {
    const browser = await chromium.launch();
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1520, height: 924 }, reducedMotion: "reduce" });
    page.setDefaultTimeout(5000);
    const errors = [];
    const origin = "http://studio.test";
    page.on("pageerror", error => errors.push(error.message));
    // Serve only the test build. Do not contact a launcher on the developer's machine.
    await page.route("**/*", route => {
        const request = route.request();
        const url = new URL(request.url());
        if (request.postData()?.includes("private-text") || url.href.includes("private-text")) {
            errors.push("Draft text reached a request");
        }
        if (url.origin !== origin || request.method() !== "GET") return route.abort();
        return route.fulfill({ path: path.join(site, url.pathname) });
    });
    const url = origin + "/src/studio.html?lang=en#/spec";
    const editor = page.locator("#spec-editor");
    const download = page.locator("#spec-download");
    await page.goto(url);
    for (const file of ["spec.md", "plan.md", "ressources.md"]) {
        await page.locator(`[data-document="${file}"]`).click();
        await page.waitForFunction(name => document.activeElement?.getAttribute("aria-label") === name, file);
        const body = `# ${file}\n\nprivate-text & </textarea> é\n`;
        await editor.fill(body);
        await download.focus();
        const [copy] = await Promise.all([page.waitForEvent("download"), page.keyboard.press("Enter")]);
        assert.equal(copy.suggestedFilename(), file);
        assert.equal(await readFile(await copy.path(), "utf8"), body);
    }
    assert.equal(await page.evaluate(() => [localStorage, sessionStorage].some(storage =>
        Object.values(storage).some(text => text.includes("private-text")))), false);
    await page.reload();
    assert.doesNotMatch(await editor.inputValue(), /private-text/);

    await page.locator('[data-document="plan.md"]').click();
    await page.waitForSelector('#spec-editor[aria-label="plan.md"]:focus');
    await editor.fill("## Export 𝄞 {#t-export}\n" + "Long plan\n".repeat(90) + "- réalise: e-missing");
    await page.locator("#spec-check").click();
    const issue = page.locator('[data-rule="kassina/unknown-ref"] button');
    assert.equal(await issue.textContent(), "plan.md:92");
    await page.locator('[data-document="spec.md"]').click();
    await page.waitForSelector('#spec-editor[aria-label="spec.md"]:focus');
    await issue.press("Enter");
    await page.waitForSelector('#spec-editor[aria-label="plan.md"]:focus');
    const selection = () => editor.evaluate(e => e.value.slice(e.selectionStart, e.selectionEnd));
    assert.equal(await selection(), "- réalise: e-missing");
    await page.waitForFunction(() => document.getElementById("spec-editor").scrollTop > 0);

    await page.setViewportSize({ width: 820, height: 610 });
    await page.evaluate(() => { URL.createObjectURL = () => { throw new Error("Unavailable"); }; });
    await download.click();
    assert.equal(await selection(), await editor.inputValue());
    assert.match(await page.innerText("#spec-feedback"), /Copy the selection/);
    assert.equal(await page.locator("#spec-instructions").isVisible(), false);
    await editor.press("ArrowRight");
    await editor.press("End");
    await editor.press("x");
    assert.equal(await page.innerText("#spec-feedback"), "");
    assert.equal(await page.locator("#spec-instructions").isVisible(), true);
    await page.route("**/spec-tools.js", route => route.abort());
    await page.reload();
    await editor.waitFor();
    assert.equal(await download.count(), 0);
    assert.match(await page.innerText("#spec-scope"), /Select all/);
    assert.deepEqual(errors, []);
});

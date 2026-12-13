// Load the compiled Workbench with an in-memory project. No editor server or checkout is modified.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";

const site = process.env.RIBBIT_SITE;
let chromium;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}

test("Ribbit keeps edits across modes, saves the right snapshot and guards a conflicting draft", {
    skip: !site || !chromium ? "Set RIBBIT_SITE and install playwright-core" : false
}, async t => {
    const browser = await chromium.launch();
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1194, height: 614 } });
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    await page.route("**/*", route => {
        const { origin, pathname } = new URL(route.request().url());
        if (origin !== "http://studio.test") return route.abort();
        if (pathname === "/") return route.fulfill({
            contentType: "text/html; charset=utf-8",
            body: '<!doctype html><html lang="en"><link rel="stylesheet" href="ribbit.css">' +
                '<body><main id="project-code" style="height:90vh"></main><script src="ribbit.js"></script></body></html>'
        });
        if (/^\/__ribbit\/[\w.-]+$/.test(pathname)) return route.fulfill({ path: path.join(site, path.basename(pathname)) });
        if (/^\/ribbit\.(js|css)$/.test(pathname)) return route.fulfill({ path: path.join(import.meta.dirname, "../src", pathname) });
        return route.abort();
    });
    await page.addInitScript(() => {
        if (window !== parent) return;
        const files = {
            "app.flet": { file: "app.flet", text: "// entry", revision: 1 },
            "src/view.fletx": { file: "src/view.fletx", text: "// original\n// title", revision: 1 }
        };
        window.lilyProject = {
            files,
            async request(url, options) {
                if (url.endsWith("/design")) return {
                    file: "src/view.fletx", revision: 1, fields: [{ id: "title", label: "Title", line: 2 }]
                };
                if (url.endsWith("/files")) return { name: "Studio", files: Object.keys(files) };
                if (!options) return { ...files[new URL(url, location).searchParams.get("file")] };
                const { file, text, revision } = JSON.parse(options.body);
                await new Promise(resolve => { window.completeSave = resolve; });
                return files[file] = { file, text, revision: revision + 1 };
            }
        };
    });
    await page.goto("http://studio.test/");
    await page.evaluate(() => dispatchEvent(new CustomEvent("lily:code", { detail: { file: "src/view.fletx" } })));
    const pane = page.locator("#ribbit-pane");
    const frame = page.frameLocator("#ribbit-pane iframe");
    const status = pane.getByRole("status");
    await pane.getByText("src/view.fletx", { exact: true }).waitFor();
    await frame.locator("textarea:focus").waitFor({ state: "attached" });
    const reveal = pane.getByRole("button", { name: "Show in Design" });
    await page.keyboard.press("Control+Home");
    await reveal.waitFor({state:"hidden"});
    await page.keyboard.press("ArrowDown");
    await reveal.waitFor();
    await page.evaluate(() => addEventListener("lily:reveal", e => window.selectionTarget = e.detail));
    await reveal.click();
    assert.deepEqual(await page.evaluate(() => window.selectionTarget), {file:"src/view.fletx", revision:1, id:"title"});
    await frame.locator("textarea").first().focus();
    await page.keyboard.press("Control+a");
    await page.keyboard.insertText("// draft");
    await pane.getByText("Unsaved changes").waitFor();
    await reveal.waitFor({state:"hidden"});
    await page.evaluate(() => document.querySelector("main").replaceWith(document.createElement("section")));
    await pane.waitFor({ state: "hidden" });
    await page.evaluate(() => {
        const slot = document.createElement("main");
        slot.id = "project-code";
        slot.style.height = "90vh";
        document.querySelector("section").replaceWith(slot);
    });
    await pane.waitFor({ state: "visible" });
    await frame.locator("textarea:focus").waitFor({ state: "attached" });
    await page.waitForFunction(() => document.activeElement === document.querySelector("#ribbit-pane iframe"));
    await page.keyboard.press("Control+s");
    await pane.getByText("Saving…").waitFor();
    await page.keyboard.insertText(" pending");
    await page.evaluate(() => window.completeSave());
    await pane.getByText("Unsaved changes").waitFor();
    assert.equal(await page.evaluate(() => window.lilyProject.files["src/view.fletx"].text), "// draft");
    await page.evaluate(() => dispatchEvent(new CustomEvent("lily:source", {
        detail: { file: "src/view.fletx", revision: 3 }
    })));
    assert.match(await status.innerText(), /Draft retained/);
    assert.ok(await pane.getByRole("button", { name: "Save" }).isDisabled());
    assert.match(await frame.locator("body").innerText(), /pending/);
    assert.deepEqual(errors, []);
});

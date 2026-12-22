// The whole way of a small project through the real editor, with a mouse and a keyboard: opened, changed by hand and by
// the assistant, undone, saved, opened again, previewed and published. The model is a small program of this file.
// Needs a Froglet compiler and a headless Chromium: LILY_FROG and LILY_CHROME are their paths, or this is skipped.
import assert from "node:assert/strict";
import http from "node:http";
import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { openBrowser, sleep } from "./test-browser.mjs";

const { LILY_FROG: frog, LILY_CHROME: chrome } = process.env;
const example = fileURLToPath(new URL("../exemples/alder-mill", import.meta.url));
const words = JSON.parse(readFileSync(new URL("../locales/editor.en.json", import.meta.url), "utf8"));
const w = (key, ...about) => about.reduce((text, x, i) => text.replaceAll(`{${i}}`, x), words[key]);

const sourcesOf = (folder) => Object.fromEntries(readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile() && !join(e.parentPath, e.name).slice(folder.length).startsWith("/dist"))
    .map((e) => join(e.parentPath, e.name)).sort().map((p) => [p.slice(folder.length + 1), readFileSync(p, "utf8")]));

test("a project is opened, changed by hand and by the assistant, saved, opened again, previewed and published", { skip: frog && chrome ? false : "LILY_FROG and LILY_CHROME are not set", timeout: 240000 }, async () => {
    const work = mkdtempSync(join(tmpdir(), "lily-journey-")), folder = join(work, "mill");
    cpSync(example, folder, { recursive: true, filter: (p) => !p.slice(example.length).startsWith("/dist") });
    process.env.LILY_STUDIO_SETTINGS = join(work, "settings.json");
    const { launch } = await import("./editor/server.mjs");
    const first = sourcesOf(folder);

    const asked = [];
    const model = http.createServer(async (q, a) => {
        let body = "";
        for await (const part of q) { body += part; }
        const said = JSON.parse(body).messages[1].content;
        asked.push(said);
        const node = (tag, start) => `src/home.fletx#${new RegExp(`<${tag} data-n="(\\d+)"[^>]*>\\s*${start}`).exec(said)[1]}`;
        const answer = { summary: "A shorter lead and a rounder button.", variants: false, pieces: [
            { title: "Shorter lead", why: "It reads at once.", operations: [{ kind: "text", node: node("p", "We mill"), value: "One tonne of wheat a week." }] },
            { title: "Rounder button", why: "", operations: [{ kind: "style", node: node("a", "Order"), path: [], name: "radius", value: "20px" }] },
        ] };
        a.end(JSON.stringify({ choices: [{ message: { content: JSON.stringify(answer) } }], usage: { prompt_tokens: 1, completion_tokens: 1 } }));
    });
    await new Promise((done) => model.listen(0, "127.0.0.1", done));

    const mem = new Map();
    const keychain = { lasting: true, get: async (n) => mem.get(n) ?? null, set: async (n, v) => void mem.set(n, v), remove: async (n) => void mem.delete(n), has: async (n) => mem.has(n) };
    const start = () => launch({ folder, frog, keychain, containers: "no-such-engine", flowStore: join(work, "flows") });
    let session = await start();
    session.assistant.choices.write({ provider: "local", address: `http://127.0.0.1:${model.address().port}`, localModel: "small" });
    const page = await openBrowser(chrome);
    try {
        const drawn = async (text, code) => {
            for (const end = Date.now() + 25000; Date.now() < end; await sleep(120)) { const e = await page.inFrame("desktop", text, code); if (e) { return e; } }
            throw new Error(`not drawn: ${text}`);
        };
        const saved = async () => { await sleep(500); await page.until(`document.querySelector("[role=status]").textContent.trim() === ${JSON.stringify(w("save.saved"))}`, "saved"); };
        const button = (text) => `[...document.querySelectorAll("button")].some((b) => b.textContent.trim() === ${JSON.stringify(text)})`;

        // Opened: the page is drawn by its own code, on two platforms side by side.
        await page.open(session.url);
        await drawn("Ground on Tuesday.");
        assert.ok(await page.inFrame("phone", "Ground on Tuesday."));

        // By hand: words typed in the page itself.
        await page.click((await drawn("Ground on Tuesday.")).at, { count: 2 });
        await sleep(300);
        await page.key("a", process.platform === "darwin" ? 4 : 2);
        await page.type("Bread, ground on Tuesday.");
        await page.key("Escape");
        await drawn("Bread, ground on Tuesday.");

        // A property, in the settings: the desktop's button only gets wider.
        await page.click((await drawn("Order for Wednesday")).at);
        const wide = (await drawn("Order for Wednesday")).width;
        await page.click(await page.find("aside input", w("padding.left")));
        await page.run("document.activeElement.select()");
        await page.type("46");
        await page.key("Enter");
        for (const end = Date.now() + 15000; Date.now() < end && (await drawn("Order for Wednesday")).width <= wide; await sleep(100)) { /* being drawn */ }
        assert.equal(Math.round((await drawn("Order for Wednesday")).width - wide), 20);

        // Dragged: the button goes above the lead.
        await page.key("Escape");
        await page.click((await drawn("Order for Wednesday")).at);
        const lead = await drawn("We mill one tonne"), from = (await drawn("Order for Wednesday")).at;
        await page.drag(from, [from[0], lead.at[1] - (lead.height / 2 - 2) * lead.scale]);
        for (const end = Date.now() + 15000; Date.now() < end && (await drawn("Order for Wednesday")).y > (await drawn("We mill one tonne")).y; await sleep(100)) { /* being drawn */ }
        assert.ok((await drawn("Order for Wednesday")).y < (await drawn("We mill one tonne")).y);

        await saved();
        const byHand = sourcesOf(folder);
        const oldLead = '                <p class={s.lead}>We mill one tonne of wheat a week and sell what comes out of the oven.</p>\n', action = '                <a class={s.action} href="visit.html">Order for Wednesday</a>\n';
        assert.ok(first["src/home.fletx"].includes(oldLead + action));
        assert.equal(byHand["src/home.fletx"], first["src/home.fletx"].replace("Ground on Tuesday. Baked on Wednesday.", "Bread, ground on Tuesday.").replace(oldLead + action, action + oldLead));
        assert.equal(byHand["src/site.moss"], first["src/site.moss"].replace("    padding: 16px 26px\n    font-weight: 600\n", "    padding: 16px 26px 16px 46px\n    font-weight: 600\n"));
        assert.deepEqual(Object.keys(byHand), Object.keys(first));

        // By the assistant: what is sent is shown first, nothing is written before a piece is kept, and one of two is.
        await page.key("Escape");
        await page.click(await page.find("#ask"));
        await page.type("Make the start more direct");
        await page.key("Enter");
        await page.until(button(w("assistant.send")), "what will be sent");
        assert.equal(asked.length, 0, "nothing leaves before Send");
        await page.press(w("assistant.send"));
        await page.until(button(w("assistant.keep")), "the proposal, compiled");
        assert.equal(asked.length, 1);
        await drawn("One tonne of wheat a week.");
        assert.deepEqual(sourcesOf(folder), byHand, "a proposal is only drawn");
        await page.click(await page.run(`const e = [...document.querySelectorAll("[role=checkbox]")].find((x) => x.textContent.includes("Rounder")); const r = e.getBoundingClientRect(); return [r.x + 10, r.y + 10];`));
        await page.until(button(w("assistant.keep-some", "1", "2")), "one of the two pieces");
        await page.press(w("assistant.keep-some", "1", "2"));
        await saved();
        const byBoth = sourcesOf(folder);
        assert.equal(byBoth["src/home.fletx"], byHand["src/home.fletx"].replace("We mill one tonne of wheat a week and sell what comes out of the oven.", "One tonne of wheat a week."));
        assert.equal(byBoth["src/site.moss"], byHand["src/site.moss"]);

        // Undone to the first file, byte for byte, then done again.
        const mod = process.platform === "darwin" ? 4 : 2;
        await page.click(await page.find("nav button", w("section.page")));
        for (let i = 0; i < 4; i++) { await page.key("z", mod); await sleep(150); }
        await saved();
        assert.deepEqual(sourcesOf(folder), first);
        for (let i = 0; i < 4; i++) { await page.key("z", mod + 8); await sleep(150); }
        await saved();
        assert.deepEqual(sourcesOf(folder), byBoth);

        // Opened again: the same project, and opening it writes nothing.
        await page.open("about:blank");
        await session.close();
        session = await start();
        await page.open(session.url);
        await drawn("One tonne of wheat a week.");
        await drawn("Bread, ground on Tuesday.");
        await sleep(500);
        assert.deepEqual(sourcesOf(folder), byBoth);

        // Previewed in a window of its own, then published: a page that stands without the Studio.
        await page.press(w("do.preview"));
        let preview = "";
        for (const end = Date.now() + 25000; Date.now() < end && !preview; await sleep(150)) { preview = (await page.windows()).find((u) => u.includes("home.html")) ?? ""; }
        assert.ok(preview.startsWith(session.preview), preview);
        await page.press(w("do.publish"));
        await page.until(`document.querySelector("[data-menu=published]")?.textContent.includes(${JSON.stringify(w("publish.site"))})`, "the published site", 40000);
        assert.ok(await page.run(`return document.querySelector("[data-menu=published]").textContent.includes(${JSON.stringify(w("review.good"))})`));
        assert.deepEqual(sourcesOf(folder), byBoth);
        assert.deepEqual(page.troubles, []);
        await page.open("about:blank");
        await session.close();

        const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml" };
        const host = http.createServer((q, a) => {
            try { const bytes = readFileSync(join(folder, "dist", new URL(q.url, "http://x").pathname)); a.setHeader("content-type", types[extname(q.url)] ?? "application/octet-stream"); a.end(bytes); } catch { a.statusCode = 404; a.end(); }
        });
        await new Promise((done) => host.listen(0, "127.0.0.1", done));
        await page.open(`http://127.0.0.1:${host.address().port}/home.html`);
        await page.until(`document.querySelector("h1")?.textContent === "Bread, ground on Tuesday."`, "the published page");
        assert.equal(await page.run(`return document.querySelector("a[href='visit.html']") !== null && document.querySelectorAll("iframe, [data-n]").length`), 0);
        host.closeAllConnections();
        host.close();
    } catch (e) {
        if (process.env.LILY_PICTURES) { await page.picture(join(process.env.LILY_PICTURES, "journey-failed.png")).catch(() => {}); }
        throw Object.assign(e, { message: `${e.message}\n${page.troubles.slice(0, 5).join("\n")}` });
    } finally {
        await page.close();
        await session.close().catch(() => {});
        model.closeAllConnections();
        model.close();
        rmSync(work, { recursive: true, force: true });
    }
});

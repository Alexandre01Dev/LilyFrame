// A real browser for the tests of the editor, driven by its own protocol: the mouse and the keyboard, no dependency.
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const KEYS = { Enter: 13, Escape: 27, Backspace: 8, Delete: 46, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Tab: 9 };
export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/// Starts the headless Chromium at `program` with one page of `width` by `height`.
export async function openBrowser(program, { width = 1512, height = 900 } = {}) {
    const profile = mkdtempSync(join(tmpdir(), "lily-browser-"));
    const child = spawn(program, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--hide-scrollbars", "--mute-audio", "--no-first-run", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
    const address = await new Promise((done, failed) => {
        let said = "";
        child.stderr.on("data", (d) => { said += d; const m = /ws:\/\/\S+/.exec(said); if (m) { done(m[0]); } });
        child.once("exit", () => failed(new Error(`the browser stopped: ${said.slice(0, 500)}`)));
        child.once("error", failed);
    });
    const socket = new WebSocket(address);
    await new Promise((done) => { socket.onopen = done; });
    let last = 0;
    const waiting = new Map(), contexts = new Map(), troubles = [];
    socket.onmessage = ({ data }) => {
        const m = JSON.parse(data), p = m.params;
        if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id); }
        else if (m.method === "Runtime.executionContextCreated") { contexts.set(p.context.id, p.context); }
        else if (m.method === "Runtime.executionContextDestroyed") { contexts.delete(p.executionContextId); }
        else if (m.method === "Runtime.executionContextsCleared") { contexts.clear(); }
        else if (m.method === "Runtime.exceptionThrown") { troubles.push(p.exceptionDetails.exception?.description ?? p.exceptionDetails.text); }
        else if (m.method === "Runtime.consoleAPICalled" && p.type === "error") { troubles.push(p.args.map((a) => a.value ?? a.description).join(" ")); }
        else if (m.method === "Log.entryAdded" && p.entry.level === "error") { troubles.push(`${p.entry.text} ${p.entry.url ?? ""}`); }
    };
    const send = (method, params = {}, sessionId) => new Promise((done, failed) => {
        waiting.set(++last, (m) => (m.error ? failed(new Error(`${method}: ${m.error.message}`)) : done(m.result)));
        socket.send(JSON.stringify({ id: last, method, params, sessionId }));
    });
    const { targetId } = await send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
    const say = (method, params) => send(method, params, sessionId);
    for (const domain of ["Page", "Runtime", "Log"]) { await say(`${domain}.enable`); }
    await say("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await say("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });

    const run = async (code, contextId) => {
        const r = await say("Runtime.evaluate", { expression: `(async () => { ${code} })()`, awaitPromise: true, returnByValue: true, ...(contextId ? { contextId } : {}) });
        if (r.exceptionDetails) { throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); }
        return r.result.value;
    };
    const mouse = (type, x, y, o = {}) => say("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: o.held || type === "mousePressed" ? 1 : 0, clickCount: o.count ?? (type === "mouseMoved" ? 0 : 1), modifiers: o.mod ?? 0, pointerType: "mouse" });

    const page = {
        troubles, run,
        async open(url) { await say("Page.navigate", { url }); },
        async until(code, what = code, most = 20000) {
            for (const end = Date.now() + most; Date.now() < end; await sleep(80)) { if (await run(`return !!(${code})`).catch(() => false)) { return; } }
            throw new Error(`waited in vain for: ${what}`);
        },
        /// The middle of the first visible element of `selector`, whose words or name are `words` when they are given.
        async find(selector, words = null) {
            const at = await run(`
                const wanted = ${JSON.stringify(words)};
                const e = [...document.querySelectorAll(${JSON.stringify(selector)})].find((x) => x.checkVisibility() && (wanted === null || x.textContent.trim() === wanted || x.getAttribute("aria-label") === wanted));
                if (!e) { return null; }
                e.scrollIntoView({ block: "nearest" });
                const r = e.getBoundingClientRect();
                return [r.x + r.width / 2, r.y + r.height / 2];`);
            if (!at) { throw new Error(`nothing to press: ${selector} ${words ?? ""}`); }
            return at;
        },
        /// Where an element of the page being drawn is on the screen: the smallest of the frame that holds `words`.
        async inFrame(frame, words, code = "") {
            const holder = await run(`const f = [...document.querySelectorAll('[data-frame="${frame}"] iframe')].find((x) => x.style.visibility === "visible"); if (!f) { return null; } const r = f.getBoundingClientRect(); return { src: f.src, x: r.x, y: r.y, scale: r.width / f.offsetWidth };`);
            for (const c of holder ? contexts.values() : []) {
                const found = await run(`
                    if (location.href !== ${JSON.stringify(holder.src)}) { return null; }
                    const all = [...document.body.querySelectorAll("*")].filter((x) => x.textContent.trim().includes(${JSON.stringify(words)}));
                    const e = all.at(-1);
                    if (!e) { return null; }
                    const r = e.getBoundingClientRect(), s = getComputedStyle(e);
                    return { x: r.x, y: r.y, width: r.width, height: r.height, text: e.textContent, value: (() => { ${code} })() };`, c.id).catch(() => null);
                if (found) { return { ...found, at: [holder.x + (found.x + found.width / 2) * holder.scale, holder.y + (found.y + found.height / 2) * holder.scale], scale: holder.scale }; }
            }
            return null;
        },
        async click([x, y], o = {}) {
            await mouse("mouseMoved", x, y);
            for (let count = 1; count <= (o.count ?? 1); count++) { await mouse("mousePressed", x, y, { ...o, count }); await mouse("mouseReleased", x, y, { ...o, count }); }
            await sleep(80);
        },
        async press(words, selector = "button, a, label") { await page.click(await page.find(selector, words)); },
        async drag(from, to) {
            await mouse("mouseMoved", ...from);
            await mouse("mousePressed", ...from);
            for (let i = 1; i <= 14; i++) { await mouse("mouseMoved", from[0] + (to[0] - from[0]) * i / 14, from[1] + (to[1] - from[1]) * i / 14, { held: true }); await sleep(12); }
            await mouse("mouseReleased", ...to);
            await sleep(120);
        },
        /// `mod`: 1 Alt, 2 Control, 4 Command, 8 Shift.
        async key(key, mod = 0) {
            const what = { key, code: key.length === 1 ? `Key${key.toUpperCase()}` : key, windowsVirtualKeyCode: KEYS[key] ?? key.toUpperCase().charCodeAt(0), modifiers: mod };
            await say("Input.dispatchKeyEvent", { type: key === "Enter" ? "keyDown" : "rawKeyDown", ...what, ...(key === "Enter" ? { text: "\r" } : {}) });
            await say("Input.dispatchKeyEvent", { type: "keyUp", ...what });
            await sleep(60);
        },
        async type(text) { await say("Input.insertText", { text }); await sleep(40); },
        async picture(path) { const { data } = await say("Page.captureScreenshot", { format: "png" }); writeFileSync(path, Buffer.from(data, "base64")); },
        /// The addresses of the windows the page opened.
        async windows() { return (await send("Target.getTargets")).targetInfos.filter((t) => t.type === "page" && t.targetId !== targetId).map((t) => t.url); },
        async close() {
            socket.close();
            const gone = new Promise((done) => child.once("exit", done));
            child.kill();
            await gone;
            rmSync(profile, { recursive: true, force: true, maxRetries: 8, retryDelay: 100 });
        },
    };
    return page;
}

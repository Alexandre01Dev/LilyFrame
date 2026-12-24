// Looks at built pages in a headless Chrome, and says what a reader would meet:
//
//   node Site/tools/look.mjs <folder> [options] page ...            (a page is its id: book/15-ref)
//
//   --widths 1280,375        the widths of the window
//   --themes light,dark      the theme of the reader's system
//   --script on,off          with the page's scripts, and without
//   --shots <folder>         a picture of each whole page
//   --against <folder>       another build of the site: how many pixels differ, and where
//   --next <page>            the page opened after each one (default: the first other page named)
//   --lang en
//
// For each page it gives the words one can read, the errors, what is wider than the window, and what was sent: the files,
// their size, and their size with Brotli. "then" is what the next page costs, once the first is in the browser's cache.
// It needs Chrome (its path in CHROME when it is not in the usual place) and nothing else.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { packed, serve } from "./serve.mjs";

const CHROMES = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/chromium",
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"];
const { setTimeout: wait } = await import("node:timers/promises");

/** A headless Chrome of its own, with an empty profile, that this process ends: { tab(), close() }. */
export async function browser() {
    const chrome = CHROMES.find((file) => file && fs.existsSync(file));
    if (!chrome) throw new Error("no Chrome here: give its path in CHROME");
    const profile = fs.mkdtempSync(path.join(os.tmpdir(), "look-"));
    const child = spawn(chrome, ["--headless=new", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check",
        "--disable-extensions", "--disable-background-networking", "--disable-component-update", "--disable-sync", "--no-pings", "--mute-audio",
        "--hide-scrollbars", "--force-color-profile=srgb", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1", "about:blank"], { stdio: "ignore" });
    const gone = new Promise((done) => child.on("exit", done));
    const clean = () => {
        child.kill("SIGKILL");
        fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    };
    // Whatever ends this process ends Chrome too.
    process.on("exit", clean);
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.once(signal, () => process.exit(1));
    const close = async () => {
        child.kill("SIGTERM");
        await Promise.race([gone, wait(3000)]);
        clean();
        process.off("exit", clean);
    };
    try {
        let port;
        for (let tries = 0; !port; tries++) {
            if (tries > 1200) throw new Error("Chrome did not start in two minutes");
            await wait(100);
            try { [port] = fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n"); } catch { /* not yet */ }
        }
        const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
        const socket = new WebSocket(webSocketDebuggerUrl);
        await new Promise((ready, fail) => { socket.onopen = ready; socket.onerror = fail; });
        let count = 0;
        const asked = new Map();
        const listeners = new Set();
        socket.onmessage = ({ data }) => {
            const message = JSON.parse(data);
            if (!message.id) return listeners.forEach((listener) => listener(message));
            const { ready, fail, method } = asked.get(message.id);
            asked.delete(message.id);
            if (message.error) fail(new Error(`${method}: ${message.error.message}`));
            else ready(message.result);
        };
        const ask = (method, params = {}, sessionId = undefined) => new Promise((ready, fail) => {
            asked.set(++count, { ready, fail, method });
            socket.send(JSON.stringify({ id: count, method, params, sessionId }));
        });
        const tab = async () => {
            const { browserContextId } = await ask("Target.createBrowserContext");
            const { targetId } = await ask("Target.createTarget", { url: "about:blank", browserContextId });
            const { sessionId } = await ask("Target.attachToTarget", { targetId, flatten: true });
            const events = [];
            const listen = (message) => { if (message.sessionId === sessionId) events.push(message); };
            listeners.add(listen);
            const send = (method, params) => ask(method, params, sessionId);
            for (const domain of ["Page", "Runtime", "Log", "Network"]) await send(`${domain}.enable`);
            const until = async (what, found) => {
                for (let tries = 0; tries < 2400; tries++) {
                    const value = await found();
                    if (value) return value;
                    await wait(50);
                }
                throw new Error(`${what}: nothing after two minutes`);
            };
            /** The value of an expression of the page, awaited. */
            const get = async (expression) => {
                const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true });
                if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
                return result.value;
            };
            return {
                send, events, get, until,
                /** Opens an address and waits until it is loaded, its fonts too. */
                async open(address) {
                    events.length = 0;
                    await send("Page.navigate", { url: address });
                    await until(address, () => events.some(({ method }) => method === "Page.loadEventFired"));
                    // A page whose scripts are off answers no promise: it gets a second to show its fonts.
                    if (this.script === false) await wait(1000);
                    else await get("document.fonts.ready.then(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))");
                },
                async picture(file) {
                    const { cssContentSize: { width, height } } = await send("Page.getLayoutMetrics");
                    const { data } = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true, clip: { x: 0, y: 0, width, height, scale: 1 } });
                    fs.mkdirSync(path.dirname(file), { recursive: true });
                    fs.writeFileSync(file, Buffer.from(data, "base64"));
                },
                async close() {
                    listeners.delete(listen);
                    await ask("Target.disposeBrowserContext", { browserContextId });
                },
            };
        };
        return { tab, close: async () => { socket.close(); await close(); } };
    } catch (error) {
        await close();
        throw error;
    }
}

/** The window: its width, the theme of the system, with scripts or without. */
export async function setWindow(tab, { width, theme, script }) {
    const phone = width < 700;
    await tab.send("Emulation.setDeviceMetricsOverride", { width, height: phone ? 812 : 800, deviceScaleFactor: 1, mobile: phone });
    await tab.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: theme }] });
    await tab.send("Emulation.setScriptExecutionDisabled", { value: !script });
    tab.script = script;
}

/** The files the last page asked for, but not those the browser had kept: [{ kind, name, raw, brotli }]. One that had not
 *  changed (304) is a request, and weighs nothing. */
export function received(tab, server) {
    const kept = new Set(tab.events.filter(({ method, params }) => method === "Network.requestServedFromCache" || (method === "Network.responseReceived" && params.response.fromDiskCache)).map(({ params }) => params.requestId));
    // Chrome reports the answer a 304 stands for; what the network said is in the event with the headers as they came.
    const same = new Set(tab.events.filter(({ method, params }) => method === "Network.responseReceivedExtraInfo" && params.statusCode === 304).map(({ params }) => params.requestId));
    return tab.events.filter(({ method, params }) => method === "Network.requestWillBeSent" && params.request.url.startsWith(server.address) && !kept.has(params.requestId)).map(({ params: { request, type, requestId } }) => {
        const file = server.file(request.url);
        const { bytes, sent } = file && !same.has(requestId) ? packed(file) : { bytes: "", sent: "" };
        const kind = { ".html": "HTML", ".js": "script", ".css": "style", ".woff2": "font" }[path.extname(new URL(request.url).pathname)] ?? type;
        return { kind, name: request.url.slice(server.address.length), raw: bytes.length, brotli: sent.length, missing: !file };
    });
}

/** How two pictures differ: the count of pixels, and the lines they are on. A picture of the difference goes to `file`. */
export async function compare(tab, one, other, file) {
    const load = (name) => `data:image/png;base64,${fs.readFileSync(name).toString("base64")}`;
    await tab.open("about:blank");
    const found = await tab.get(`(async () => {
        const images = await Promise.all([${JSON.stringify(load(one))}, ${JSON.stringify(load(other))}].map(async (address) => createImageBitmap(await (await fetch(address)).blob())));
        const [a, b] = images;
        const width = Math.max(a.width, b.width), height = Math.max(a.height, b.height);
        const read = (image) => { const canvas = new OffscreenCanvas(width, height); const pen = canvas.getContext("2d", { willReadFrequently: true }); pen.drawImage(image, 0, 0); return pen.getImageData(0, 0, width, height); };
        const [x, y] = [read(a), read(b)];
        let count = 0; const bands = [];
        for (let row = 0; row < height; row++) {
            let here = 0;
            for (let at = row * width * 4; at < (row + 1) * width * 4; at += 4) {
                const far = Math.max(Math.abs(x.data[at] - y.data[at]), Math.abs(x.data[at + 1] - y.data[at + 1]), Math.abs(x.data[at + 2] - y.data[at + 2]), Math.abs(x.data[at + 3] - y.data[at + 3]));
                if (far > 2) { here++; x.data[at] = 255; x.data[at + 1] = 0; x.data[at + 2] = 0; x.data[at + 3] = 255; } else { x.data[at + 3] = 60; }
            }
            count += here;
            if (here > 0) { const last = bands.at(-1); if (last && row - last[1] < 24) last[1] = row; else bands.push([row, row]); }
        }
        const canvas = new OffscreenCanvas(width, height); canvas.getContext("2d").putImageData(x, 0, 0);
        const bytes = new Uint8Array(await (await canvas.convertToBlob()).arrayBuffer());
        let text = ""; for (let at = 0; at < bytes.length; at += 32768) text += String.fromCharCode(...bytes.subarray(at, at + 32768));
        return { count, bands, sizes: [[a.width, a.height], [b.width, b.height]], picture: btoa(text) };
    })()`);
    if (found.count > 0 && file) fs.writeFileSync(file, Buffer.from(found.picture, "base64"));
    return found;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const args = process.argv.slice(2);
    const option = (name, fallback) => {
        const at = args.indexOf(name);
        return at < 0 ? fallback : args.splice(at, 2)[1];
    };
    const widths = option("--widths", "1280,375").split(",").map(Number);
    const themes = option("--themes", "light,dark").split(",");
    const scripts = option("--script", "on").split(",").map((word) => word === "on");
    const shots = option("--shots", "");
    const against = option("--against", "");
    const nextGiven = option("--next", "");
    const lang = option("--lang", "en");
    const [folder, ...ids] = args;
    if (!folder || ids.length === 0) {
        console.error("usage: node Site/tools/look.mjs <folder of a built site> [--widths 1280,375] [--themes light,dark] [--script on,off] [--shots <folder>] [--against <folder>] page ...");
        process.exit(1);
    }
    const keep = shots || fs.mkdtempSync(path.join(os.tmpdir(), "look-shots-"));
    const servers = [await serve(folder), ...(against ? [await serve(against)] : [])];
    const chrome = await browser();
    const size = (bytes) => `${(bytes / 1024).toFixed(1)} KB`;
    const sum = (files) => `${files.length} requests, ${size(files.reduce((total, file) => total + file.raw, 0))} (${size(files.reduce((total, file) => total + file.brotli, 0))} with Brotli)`;
    const kinds = (files) => ["HTML", "script", "style", "font"].map((kind) => [kind, files.filter((file) => file.kind === kind)]).filter(([, of]) => of.length > 0)
        .map(([kind, of]) => `${kind} ${size(of.reduce((total, file) => total + file.raw, 0))}/${size(of.reduce((total, file) => total + file.brotli, 0))}`).join(", ");
    let wrong = 0;
    try {
        for (const id of ids) {
            for (const width of widths) for (const theme of themes) for (const script of scripts) {
                const name = `${id.replaceAll("/", "-")}-${width}-${theme}${script ? "" : "-noscript"}`;
                const files = [];
                for (const [at, server] of servers.entries()) {
                    const tab = await chrome.tab();
                    await setWindow(tab, { width, theme, script });
                    await tab.open(`${server.address}/${lang}/${id}.html`);
                    const first = received(tab, server);
                    const { result: { value: seen } } = await tab.send("Runtime.evaluate", { returnByValue: true, expression: `({
                        words: (document.body.innerText.match(/\\S+/g) ?? []).length, blocks: document.querySelectorAll("figure pre").length,
                        wide: document.documentElement.scrollWidth > innerWidth ? document.documentElement.scrollWidth : 0 })` }).catch(() => ({ result: {} }));
                    const errors = tab.events.flatMap(({ method, params }) => (method === "Runtime.exceptionThrown" ? [params.exceptionDetails.exception?.description ?? params.exceptionDetails.text]
                        : method === "Log.entryAdded" && params.entry.level === "error" ? [`${params.entry.text} ${params.entry.url ?? ""}`]
                            : method === "Runtime.consoleAPICalled" && params.type === "error" ? [params.args.map((arg) => arg.value ?? arg.description).join(" ")] : []))
                        .filter((error) => !error.includes("favicon.ico"));
                    files.push(path.join(keep, `${name}${at ? "-against" : ""}.png`));
                    await tab.picture(files[at]);
                    const after = [nextGiven, ...ids].find((other) => other && other !== id);
                    if (after) await tab.open(`${server.address}/${lang}/${after}.html`);
                    const next = after ? `; then ${after}: ${sum(received(tab, server))}` : "";
                    await tab.close();
                    console.log(`${at ? "  against: " : `${name}: `}${seen ? `${seen.words} words, ${seen.blocks} blocks of code` : "no answer"}${seen?.wide ? `, ${seen.wide} px wide` : ""}; ${sum(first)}: ${kinds(first)}${next}`);
                    for (const error of errors) console.log(`    error: ${error}`);
                    wrong += errors.length;
                }
                if (against) {
                    const tab = await chrome.tab();
                    const found = await compare(tab, files[0], files[1], path.join(keep, `${name}-difference.png`));
                    await tab.close();
                    const [a, b] = found.sizes;
                    console.log(`  ${found.count} pixels differ${a.join() === b.join() ? "" : `, ${a.join(" x ")} against ${b.join(" x ")}`}${found.bands.length > 0 ? `, on lines ${found.bands.slice(0, 12).map(([from, to]) => (from === to ? from : `${from}-${to}`)).join(", ")}${found.bands.length > 12 ? "…" : ""}` : ""}`);
                }
            }
        }
    } finally {
        await chrome.close();
        for (const server of servers) server.close();
        if (!shots) fs.rmSync(keep, { recursive: true, force: true });
    }
    process.exit(wrong > 0 ? 1 : 0);
}

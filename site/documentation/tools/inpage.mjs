// What a reader gets when an example runs in the page itself: the compiler, the runtime and the command line that a page
// loads (the folder that --page names, made by design/page-compiler/build.sh), run here on the example. The build asks once
// for each example, and keeps the answer:
//   { way: "page" }           compiled and run by the page, it prints what its folder says
//   { way: "frog" }           the same with the command line, "frog run main.flet" over a disk in memory: files, arguments…
//   { way, wrong }            it is refused, as its folder says: the first errors, each with its place (column and length too, by the page)
//   { way, ends }             it stops, as its folder says: its last words
//   { way: "", why }          it does something else here than its folder says, or that a page cannot do: it is only shown
// Each works in a thread of its own, for a few seconds at most.
//
//   node Site/tools/inpage.mjs <page folder> <out.jsonl> [<n>/<parts>] <example folder>...     asks for every example below
import fs from "node:fs";
import path from "node:path";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import { fileURLToPath, pathToFileURL } from "node:url";

const LIMIT = 6000;
const even = (text) => text.replace(/\r\n?/g, "\n").split("\n").map((line) => line.trimEnd()).join("\n").trimEnd();
const said = (error) => error?.message ?? error?.v?.m ?? String(error);

/** The thread of the compiler and of the programs. In: { files, entry }. Out: { wrong }, or { text } for each line, then { ended, problem, screen }. */
async function programs({ folder }) {
    const { call } = await import(pathToFileURL(path.join(folder, "compiler.js")).href);
    const { froglet } = await import(pathToFileURL(path.join(folder, "froglet-run.js")).href);
    parentPort.on("message", ({ files, entry }) => {
        let answer;
        for (const { name, text } of files) call("pageAddFile", "/" + name, text);
        try { answer = JSON.parse(call("pageCompile", "/" + entry)); } catch (error) { return parentPort.postMessage({ ended: true, problem: `the compiler stopped: ${said(error)}` }); }
        for (const { name } of files) call("pageRemoveFile", "/" + name);
        if (!answer.module) return parentPort.postMessage({ wrong: answer.diagnostics.filter(({ severity }) => severity === "error").map(({ file, line, column, length, code, message }) => ({ file: file.slice(1), line, column, length, code, message })) });
        if (answer.screen) return parentPort.postMessage({ ended: true, screen: true, problem: "" });
        const timers = new Map();
        let lines = 0, id = 0, over = false, pending = 0, problem = "";
        const end = () => { if (over) return; over = true; for (const clear of timers.values()) clear(); parentPort.postMessage({ ended: true, problem }); };
        const rest = () => { if (pending === 0 && timers.size === 0) setImmediate(() => { if (pending === 0 && timers.size === 0) end(); }); };
        const print = (text) => { if (!over && lines++ < 4000) parentPort.postMessage({ text: String(text) }); };
        const later = (set, clear, again) => (work, ms) => {
            const own = ++id, timer = set(() => { if (!again) timers.delete(own); work(); rest(); }, ms);
            timers.set(own, () => clear(timer));
            return own;
        };
        const forget = (own) => { timers.get(own)?.(); timers.delete(own); rest(); };
        const none = () => undefined;
        try {
            froglet({
                limit: LIMIT, beat: (work) => setTimeout(work, 0), at: none, fail: (_, message, code) => { problem ||= code ? `${code}: ${message}` : message; },
                console: { log: print, error: print }, history: { pushState: none, replaceState: none, back: none, length: 1, state: null }, location: { pathname: "/", search: "", hash: "", href: "/" },
                setTimeout: later(setTimeout, clearTimeout, false), setInterval: later(setInterval, clearInterval, true), clearTimeout: forget, clearInterval: forget,
                queueMicrotask: (work) => { pending++; queueMicrotask(() => { pending--; if (!over) work(); rest(); }); },
                requestAnimationFrame: none, cancelAnimationFrame: none, window: undefined, document: undefined,
            })(answer.module);
        } catch (error) { problem ||= said(error); }
        rest();
    });
    parentPort.postMessage({ ready: true });
}

/** The thread of the command line: the worker of the page, with a stand-in for the page. */
async function commandLine({ folder }) {
    globalThis.self = { postMessage: (message) => parentPort.postMessage(message) };
    globalThis.fetch = async (address) => ({ json: async () => JSON.parse(fs.readFileSync(new URL(address), "utf8")) });
    await import(pathToFileURL(path.join(folder, "frog-worker.js")).href);
    parentPort.on("message", (data) => globalThis.self.onmessage({ data }));
    globalThis.self.onmessage({ data: { files: {}, cwd: "/", env: {} } });
}

if (!isMainThread) await (workerData.kind === "frog" ? commandLine : programs)(workerData);

export class InPage {
    constructor(folder) {
        this.folder = folder;
        this.threads = new Map();
        this.turn = 0;
    }
    /** Sends a question to a thread, and gives what hear(message) gives once it gives something; null when it took too long. */
    async ask(kind, question, hear) {
        if (!this.threads.has(kind)) {
            const made = new Worker(fileURLToPath(import.meta.url), { workerData: { kind, folder: this.folder }, resourceLimits: { stackSizeMb: 32, maxOldGenerationSizeMb: 2048 }, stderr: true });
            made.unref();
            this.threads.set(kind, new Promise((ready, fail) => { made.on("message", function first(message) { if (message.ready) { made.off("message", first); ready(made); } }); made.once("error", fail); }));
        }
        const thread = await this.threads.get(kind);
        return new Promise((done) => {
            const over = (answer) => {
                clearTimeout(timer);
                thread.off("message", heard).off("error", failed);
                if (answer === null || answer.failed) { this.threads.delete(kind); thread.terminate(); }
                done(answer);
            };
            const heard = (message) => { const answer = hear(message); if (answer) over(answer); };
            const failed = (error) => over({ failed: true, problem: said(error), out: "" });
            const timer = setTimeout(() => over(null), kind === "frog" ? 3 * LIMIT : 2 * LIMIT);
            thread.on("message", heard).on("error", failed);
            thread.postMessage(question);
        });
    }
    /** example: { id, files, expected, meta }, as examples.mjs reads it. */
    async of({ id, files, expected, meta }) {
        const codes = meta.expectCodes ?? [], out = [];
        const entry = ["main.fletx", "main.flet", "app.fletx"].find((name) => files.some((file) => file.name === name)) ?? files[0].name;
        const quick = await this.ask("page", { files, entry }, (message) => { if (message.text !== undefined) out.push(message.text); else return message.wrong || message.ended ? message : null; });
        if (quick?.wrong) {
            // What it is refused for must be what the folder says, all of it.
            if (codes.length > 0 && codes.every((code) => quick.wrong.some((one) => one.code === code))) return { way: "page", wrong: quick.wrong.slice(0, 4) };
        } else if (quick?.screen) return { way: "page" };
        else if (quick && !quick.failed) {
            if (!quick.problem && codes.length === 0 && even(out.join("\n")) === even(expected)) return { way: "page" };
            if (quick.problem && codes.some((code) => quick.problem.includes(code))) return { way: "page", ends: quick.problem, printed: out.join("\n") };
        }
        const why = quick?.wrong ? quick.wrong[0]?.message : quick ? quick.problem || "it prints something else" : "it does not end";
        if (entry !== "main.flet") return { way: "", why };
        const cwd = `/site/${id}`;
        let all = "";
        const slow = await this.ask("frog", { id: ++this.turn, args: ["run", "main.flet"], cwd, files: Object.fromEntries(files.map(({ name, text }) => [`${cwd}/${name}`, text])) }, (message) => {
            if (message.text !== undefined) all += message.text;
            else if (message.waits || message.code !== undefined) return message;
            return null;
        });
        all = all.replaceAll(cwd + "/", "");
        if (slow?.code !== undefined) {
            if (codes.length === 0 && slow.code === (meta.expectExit ?? 0) && even(all) === even(expected)) return { way: "frog" };
            if (codes.length > 0 && slow.code !== 0 && codes.every((code) => all.includes(code))) {
                const wrong = [...all.matchAll(/^error (\w+): (.*)\n +--> ([^:\n]+):(\d+)/gm)].map(([, code, message, file, line]) => ({ file, line: Number(line), code, message }));
                return wrong.length > 0 ? { way: "frog", wrong: wrong.slice(0, 4) } : { way: "frog", ends: all.trimEnd().split("\n").pop(), printed: all.trimEnd().split("\n").slice(0, -1).join("\n") };
            }
        }
        return { way: "", why };
    }
    async close() { for (const thread of this.threads.values()) (await thread.catch(() => null))?.terminate(); this.threads.clear(); }
}

if (isMainThread && process.argv[1] === fileURLToPath(import.meta.url)) {
    const { readExample } = await import("./examples.mjs");
    const site = path.resolve(path.dirname(fileURLToPath(import.meta.url)), ".."), [folder, out, ...rest] = process.argv.slice(2);
    const [part, parts] = /^\d+\/\d+$/.test(rest[0]) ? rest.shift().split("/").map(Number) : [0, 1];
    const find = (at) => (fs.existsSync(path.join(at, "example.json")) ? [at] : fs.readdirSync(at, { withFileTypes: true }).filter((entry) => entry.isDirectory()).flatMap((entry) => find(path.join(at, entry.name))));
    const page = new InPage(path.resolve(folder)), count = {};
    fs.writeFileSync(out, "");
    for (const at of rest.flatMap(find).filter((_, at) => at % parts === part)) {
        const example = readExample(site, path.relative(path.join(site, "examples"), path.resolve(at)));
        if (example.problems.length > 0) continue;
        const answer = await page.of(example), kind = `${answer.way || "only shown"}${answer.wrong ? ", refused" : answer.ends ? ", stops" : ""}`;
        count[kind] = (count[kind] ?? 0) + 1;
        fs.appendFileSync(out, JSON.stringify({ id: example.id, codes: example.meta.expectCodes, given: example.meta.run === false ? example.meta.reason : undefined, ...answer }) + "\n");
    }
    await page.close();
    console.log(JSON.stringify(count));
    process.exit(0);
}

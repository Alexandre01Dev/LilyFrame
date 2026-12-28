// Runs the flows of a project: Froglet functions built for JavaScript, whose steps (a request, a query, an e-mail) are
// answered here. The Studio runs them to try them; a published project runs them with this very file, through serve.mjs.
// No dependency: Node 22 or later.
//
// A flow is ordinary sequential code, so each run has its own thread: it sends a step, sleeps, and wakes with the
// answer. The thread holds nothing but the compiled program, which can reach nothing except these steps.

import { createHash, createHmac, pbkdf2Sync, randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import net from "node:net";
import { hostname } from "node:os";
import { dirname } from "node:path";
import tls from "node:tls";
import { MessageChannel, Worker, isMainThread, receiveMessageOnPort, workerData } from "node:worker_threads";
import { fileURLToPath } from "node:url";

const LARGEST_ANSWER = 8 * 1024 * 1024;
const refuse = (message) => { throw Object.assign(new Error(message), { said: true }); };

// ==== The thread of a run ====

if (!isMainThread && workerData?.studioFlow) {
    const { module, name, input, port, flag } = workerData;
    let program = null;
    const nothing = { setAttribute() {}, addEventListener() {}, body: { append() {} } };
    globalThis.document = { ...nothing, documentElement: nothing };
    globalThis.froglet = {
        send(step, text) {
            port.postMessage({ step, text });
            if (step.startsWith("studio-")) { return; }
            Atomics.wait(flag, 0, 0);
            Atomics.store(flag, 0, 0);
            const { answer, trouble } = receiveMessageOnPort(port).message;
            program.call("studioAnswered", answer, trouble);
        },
    };
    // The runtime says a failure on the console and throws it as well: once is enough.
    console.error = () => {};
    try {
        program = await import(module);
        const answer = input === null ? program.call(name) : program.call(name, input);
        port.postMessage({ end: true, answer: answer === null || answer === undefined ? "" : String(answer) });
    } catch (e) {
        const said = e?.v ?? e;
        port.postMessage({ end: true, trouble: String(said?.m ?? said?.message ?? said) });
    }
}

/// Runs a flow to its end: { answer, trouble, time }. `seen` hears what happens as it happens: { step, text } and, once a
/// step has its answer, { step, text, answer | trouble, time }.
export async function runFlow({ module, name, input = null, steps, wait = 60000, seen = () => {}, signal = null }) {
    const { port1, port2 } = new MessageChannel();
    const flag = new Int32Array(new SharedArrayBuffer(4));
    const started = Date.now();
    const worker = new Worker(fileURLToPath(import.meta.url), {
        workerData: { studioFlow: true, module, name, input, port: port2, flag }, transferList: [port2],
        resourceLimits: { maxOldGenerationSizeMb: 256 }, env: {}, stdout: true, stderr: true,
    });
    const stopped = new AbortController();
    return new Promise((done) => {
        let over = false;
        const end = (result) => {
            if (over) { return; }
            over = true;
            clearTimeout(timer);
            signal?.removeEventListener("abort", ask);
            stopped.abort();
            port1.close();
            worker.terminate();
            done({ answer: "", trouble: "", ...result, time: Date.now() - started });
        };
        const ask = () => end({ trouble: "stopped" });
        const timer = setTimeout(() => end({ trouble: `no end after ${Math.round(wait / 1000)} s` }), wait);
        signal?.addEventListener("abort", ask);
        worker.on("error", (e) => end({ trouble: e.message }));
        worker.on("exit", () => end({ trouble: "the flow stopped" }));
        port1.on("message", async (m) => {
            if (over) { return; }
            if (m.end) { end({ answer: m.answer ?? "", trouble: m.trouble ?? "" }); return; }
            if (m.step.startsWith("studio-")) { seen(m); return; }
            const from = Date.now();
            let answer = "", trouble = "";
            try { answer = String((await steps.answer(m.step, JSON.parse(m.text), stopped.signal)) ?? ""); }
            catch (e) { trouble = e.said ? e.message : e.name === "TimeoutError" ? "no answer in time" : (e.cause?.message || e.message || "failed"); }
            if (over) { return; }
            seen({ ...m, ...(trouble ? { trouble } : { answer }), time: Date.now() - from });
            port1.postMessage({ answer, trouble });
            Atomics.store(flag, 0, 1);
            Atomics.notify(flag, 0);
        });
    });
}

// ==== The steps ====

/// What answers the steps. `addresses` gives DATABASE_URL and SMTP_URL, `programs` the address of each backend, `secret`
/// the secrets, `store` the file of what is kept.
export class Steps {
    constructor({ addresses = () => process.env, programs = () => ({}), secret = async (n) => process.env[n] ?? null, store = "", say = () => {} } = {}) {
        Object.assign(this, { addresses, programs, secret, store, say });
        this.memory = null;
    }

    async answer(step, values, signal) {
        if (step === "request") { return this.request(...values, signal); }
        if (step === "program") {
            const [name, path, body] = values;
            const at = this.programs()[name] ?? refuse(`no program “${name}” in lily.connector.toml`);
            return this.request(body === "" ? "GET" : "POST", new URL(path, at).href, "Content-Type: application/json", body, signal);
        }
        if (step === "query") {
            const at = this.addresses().DATABASE_URL ?? refuse("no database: add Postgres in the server section");
            return JSON.stringify(await query(at, values[0], values.slice(1), signal));
        }
        if (step === "mail") {
            const at = this.addresses().SMTP_URL ?? refuse("no mailbox: add one in the server section");
            return sendMail(at, { to: values[0], subject: values[1], text: values[2], from: this.addresses().MAIL_FROM ?? "flow@localhost" }, signal);
        }
        if (step === "keep") { return this.keep(values[0], values[1]); }
        if (step === "kept") { return this.kept()[values[0]] ?? ""; }
        if (step === "secret") { return (await this.secret(values[0])) ?? refuse(`the secret ${values[0]} is not set`); }
        if (step === "wait") { return pause(Math.min(Math.max(Number(values[0]) || 0, 0), 3600000), signal); }
        if (step === "say") { this.say(values[0]); return ""; }
        return refuse(`unknown step ${step}`);
    }

    async request(method, address, headers, body, signal) {
        let url;
        try { url = new URL(address); } catch { return refuse(`“${address}” is not an address`); }
        if (url.protocol !== "https:" && url.protocol !== "http:") { refuse(`“${address}” is not an address`); }
        const given = Object.fromEntries(headers.split("\n").map((l) => l.split(/:(.*)/s)).filter((p) => p.length > 1).map(([k, v]) => [k.trim(), v.trim()]));
        const response = await fetch(url, {
            method, headers: given, body: method === "GET" || method === "HEAD" || body === "" ? undefined : body,
            signal: AbortSignal.any([AbortSignal.timeout(30000), signal]),
        });
        const parts = [];
        let size = 0;
        for await (const part of response.body ?? []) {
            size += part.length;
            if (size > LARGEST_ANSWER) { refuse("the answer is over 8 MB"); }
            parts.push(part);
        }
        const text = Buffer.concat(parts).toString("utf8");
        if (!response.ok) { refuse(`${url.host} answered ${response.status}${text ? `: ${text.slice(0, 200)}` : ""}`); }
        return /json/i.test(response.headers.get("content-type") ?? "") ? withCharacters(text) : text;
    }

    kept() {
        if (this.memory === null) {
            try { this.memory = JSON.parse(readFileSync(this.store, "utf8")); } catch { this.memory = {}; }
        }
        return this.memory;
    }

    keep(name, text) {
        const all = this.kept();
        Object.defineProperty(all, name, { value: text, enumerable: true, configurable: true, writable: true });
        if (this.store) {
            mkdirSync(dirname(this.store), { recursive: true });
            writeFileSync(`${this.store}.new`, JSON.stringify(all, null, 1));
            renameSync(`${this.store}.new`, this.store);
        }
        return "";
    }
}

/// JSON with its `\u00e9` written as the characters they stand for: flows/data.flet cannot make a character from its number.
export const withCharacters = (text) => text.replace(/((?:\\u[0-9a-fA-F]{4})+)|\\./g, (all, codes) => {
    if (!codes) { return all; }
    const made = JSON.parse(`"${codes}"`);
    return /[\x00-\x1f"\\]/.test(made) || !made.isWellFormed() ? all : made;
});

const pause = (ms, signal) => new Promise((done) => {
    const timer = setTimeout(() => done(""), ms);
    signal?.addEventListener("abort", () => { clearTimeout(timer); done(""); });
});

/// Bytes from a socket, asked for by length or up to a line's end.
function reader(socket) {
    let held = Buffer.alloc(0), wake = null, broken = null;
    const heard = () => { const w = wake; wake = null; w?.(); };
    socket.on("data", (b) => { held = Buffer.concat([held, b]); heard(); });
    socket.on("error", (e) => { broken = e; heard(); });
    socket.on("close", () => { broken ??= new Error("the connection was closed"); heard(); });
    const take = (n) => { const out = held.subarray(0, n); held = held.subarray(n); return out; };
    return {
        async bytes(n) { while (held.length < n) { if (broken) { throw broken; } await new Promise((w) => { wake = w; }); } return take(n); },
        async line() {
            for (;;) {
                const at = held.indexOf("\r\n");
                if (at >= 0) { return take(at + 2).toString("utf8").slice(0, -2); }
                if (broken) { throw broken; }
                await new Promise((w) => { wake = w; });
            }
        },
    };
}

async function connected(url, port, secure, signal) {
    const at = { host: url.hostname.replace(/^\[|\]$/g, ""), port: Number(url.port) || port };
    const socket = secure ? tls.connect({ ...at, servername: net.isIP(at.host) ? undefined : at.host }) : net.connect(at);
    signal?.addEventListener("abort", () => socket.destroy());
    socket.setTimeout(30000, () => socket.destroy(new Error("no answer in time")));
    await new Promise((done, failed) => { socket.once(secure ? "secureConnect" : "connect", done); socket.once("error", failed); });
    return socket;
}

// ==== E-mail ====

const plain = (text) => /^[\x20-\x7e]*$/.test(text);
const word = (text) => (plain(text) ? text : `=?utf-8?B?${Buffer.from(text).toString("base64")}?=`);

/// Sends one e-mail. `smtps://` is encrypted from the start; a name and a password are only given on such a connection or
/// to this computer.
export async function sendMail(address, { from, to, subject, text }, signal) {
    for (const a of [from, to]) { if (!/^[^\s<>@,;]+@[^\s<>@,;]+$/.test(a)) { refuse(`“${a}” is not an e-mail address`); } }
    const url = new URL(address), secure = url.protocol === "smtps:";
    const socket = await connected(url, secure ? 465 : 25, secure, signal);
    const from_ = reader(socket);
    const say = async (line, wanted) => {
        if (line !== null) { socket.write(line + "\r\n"); }
        let last;
        do { last = await from_.line(); } while (last[3] === "-");
        if (!last.startsWith(wanted)) { refuse(`the mailbox answered: ${last}`); }
    };
    try {
        await say(null, "2");
        await say(`EHLO ${hostname().replace(/[^A-Za-z0-9.-]/g, "") || "localhost"}`, "2");
        if (url.username) {
            if (!secure && !["127.0.0.1", "localhost", "[::1]"].includes(url.hostname)) { refuse("a password needs smtps://"); }
            await say(`AUTH PLAIN ${Buffer.from(`\0${decodeURIComponent(url.username)}\0${decodeURIComponent(url.password)}`).toString("base64")}`, "2");
        }
        await say(`MAIL FROM:<${from}>`, "2");
        await say(`RCPT TO:<${to}>`, "2");
        await say("DATA", "3");
        const lines = Buffer.from(text).toString("base64").match(/.{1,76}/g) ?? [""];
        await say([`From: <${from}>`, `To: <${to}>`, `Subject: ${word(subject.replace(/[\r\n]+/g, " "))}`, `Date: ${new Date().toUTCString()}`,
            `Message-ID: <${randomBytes(12).toString("hex")}@lilyframe>`, "MIME-Version: 1.0", "Content-Type: text/plain; charset=utf-8",
            "Content-Transfer-Encoding: base64", "", ...lines, "."].join("\r\n"), "2");
        socket.write("QUIT\r\n");
        return "";
    } finally { socket.end(); }
}

// ==== Postgres ====

const NUMBERS = new Set([20, 21, 23, 26, 700, 701]);

/// One statement on its own connection (protocol 3.0); its values travel apart from it. Answers the rows as objects.
export async function query(address, sql, values = [], signal = null) {
    const url = new URL(address);
    const user = decodeURIComponent(url.username || "postgres"), password = decodeURIComponent(url.password);
    const secure = ["require", "verify-full"].includes(url.searchParams.get("sslmode"));
    let socket = await connected(url, 5432, false, signal);
    if (secure) {
        socket.write(Buffer.from([0, 0, 0, 8, 4, 210, 22, 47]));
        const [yes] = await new Promise((done, failed) => { socket.once("data", done); socket.once("error", failed); });
        if (yes !== 83) { socket.destroy(); refuse("the database refuses an encrypted connection"); }
        const host = url.hostname;
        socket = tls.connect({ socket, servername: net.isIP(host) ? undefined : host });
        await new Promise((done, failed) => { socket.once("secureConnect", done); socket.once("error", failed); });
    }
    const from = reader(socket);
    const text = (s) => Buffer.from(`${s}\0`);
    const send = (type, ...parts) => {
        const body = Buffer.concat(parts.map((p) => (typeof p === "number" ? int(p, 2) : p)));
        socket.write(Buffer.concat([Buffer.from(type), int(body.length + 4, 4), body]));
    };
    const next = async () => {
        const head = await from.bytes(5);
        const body = await from.bytes(head.readInt32BE(1) - 4);
        const type = String.fromCharCode(head[0]);
        if (type === "E") {
            const said = Object.fromEntries(body.toString("utf8").split("\0").filter(Boolean).map((f) => [f[0], f.slice(1)]));
            refuse(`the database answered: ${said.M ?? "an error"}`);
        }
        return { type, body };
    };
    try {
        const opening = Buffer.concat([int(196608, 4), text("user"), text(user), text("database"), text(decodeURIComponent(url.pathname.slice(1)) || user), Buffer.from([0])]);
        socket.write(Buffer.concat([int(opening.length + 4, 4), opening]));
        let scram = null;
        for (;;) {
            const { type, body } = await next();
            if (type === "Z") { break; }
            if (type !== "R") { continue; }
            const kind = body.readInt32BE(0);
            if (kind === 3) { send("p", text(password)); }
            else if (kind === 5) { send("p", text("md5" + md5(Buffer.concat([Buffer.from(md5(Buffer.from(password + user))), body.subarray(4, 8)])))); }
            else if (kind === 10) {
                scram = { nonce: randomBytes(18).toString("base64") };
                const first = Buffer.from(`n,,n=,r=${scram.nonce}`);
                send("p", text("SCRAM-SHA-256"), int(first.length, 4), first);
            } else if (kind === 11) {
                const said = body.subarray(4).toString();
                const { r, s, i } = Object.fromEntries(said.split(",").map((p) => [p[0], p.slice(2)]));
                if (!r?.startsWith(scram.nonce) || !(Number(i) > 0 && Number(i) <= 1000000)) { refuse("the database's sign-in is not the expected one"); }
                const salted = pbkdf2Sync(password, Buffer.from(s, "base64"), Number(i), 32, "sha256");
                const hmac = (key, m) => createHmac("sha256", key).update(m).digest();
                const key = hmac(salted, "Client Key"), whole = `n=,r=${scram.nonce},${said},c=biws,r=${r}`;
                const sign = hmac(createHash("sha256").update(key).digest(), whole);
                scram.proof = hmac(hmac(salted, "Server Key"), whole).toString("base64");
                send("p", Buffer.from(`c=biws,r=${r},p=${key.map((b, n) => b ^ sign[n]).toString("base64")}`));
            } else if (kind === 12) { if (body.subarray(4).toString() !== `v=${scram.proof}`) { refuse("the database could not prove who it is"); } }
            else if (kind !== 0) { refuse("the database asks for a sign-in this step does not know"); }
        }
        send("P", text(""), text(sql), 0);
        const given = values.map((v) => { const b = Buffer.from(v); return Buffer.concat([int(b.length, 4), b]); });
        send("B", text(""), text(""), 0, values.length, ...given, 0);
        send("D", Buffer.from("P\0"));
        send("E", text(""), int(0, 4));
        send("S");
        let columns = [];
        const rows = [];
        for (;;) {
            const { type, body } = await next();
            if (type === "Z") { break; }
            if (type === "T") {
                columns = [];
                for (let n = body.readInt16BE(0), at = 2; n > 0; n--) {
                    const end = body.indexOf(0, at);
                    columns.push({ name: body.toString("utf8", at, end), type: body.readInt32BE(end + 7) });
                    at = end + 19;
                }
            }
            if (type === "D") {
                const row = {};
                let at = 2;
                for (const c of columns) {
                    const size = body.readInt32BE(at);
                    at += 4;
                    const held = size < 0 ? null : body.toString("utf8", at, at + size);
                    at += Math.max(size, 0);
                    row[c.name] = held === null ? null : c.type === 16 ? held === "t" : NUMBERS.has(c.type) && Number.isSafeInteger(Math.trunc(Number(held))) ? Number(held)
                        : c.type === 114 || c.type === 3802 ? JSON.parse(held) : held;
                }
                rows.push(row);
            }
        }
        send("X");
        return rows;
    } finally { socket.end(); }
}

const md5 = (b) => createHash("md5").update(b).digest("hex");
function int(value, size) {
    const b = Buffer.alloc(size);
    if (size === 4) { b.writeInt32BE(value); } else { b.writeInt16BE(value); }
    return b;
}

// ==== When ====

/// `page`, `hand`, `every 10m` or `at 07:30`: how many milliseconds from `now` to the next run, or null.
export function until(when, now = new Date()) {
    const every = /^every (\d{1,4})(s|m|h)$/.exec(when);
    if (every) { return Math.max(Number(every[1]) * { s: 1000, m: 60000, h: 3600000 }[every[2]], 10000); }
    const at = /^at ([01]\d|2[0-3]):([0-5]\d)$/.exec(when);
    if (!at) { return null; }
    const next = new Date(now);
    next.setHours(Number(at[1]), Number(at[2]), 0, 0);
    if (next <= now) { next.setDate(next.getDate() + 1); }
    return next - now;
}

// A long delay can take several host timers. Keep the original deadline.
export function atDeadline(ms, action, now = Date.now, later = setTimeout) {
    const end = now() + ms;
    function wait() {
        const left = end - now();
        if (left > 0) { later(wait, Math.min(left, 2 ** 31 - 1)); }
        else { action(); }
    }
    wait();
}

export const isFile = (path) => existsSync(path);

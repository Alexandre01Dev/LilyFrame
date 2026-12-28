// The flows of the editor: their steps against servers made here, a run in its thread, and one real project from the
// editor to the published server. That last part needs a Froglet compiler: set LILY_FROG to its path, or it is skipped.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, createHmac, pbkdf2Sync } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import net from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { pathToFileURL } from "node:url";
import { atDeadline, Steps, query, runFlow, sendMail, until, withCharacters } from "./editor/flow-host.mjs";

const work = mkdtempSync(join(tmpdir(), "lily-flows-"));
const open = [];
after(() => { for (const s of open) { s.closeAllConnections?.(); s.close(); } rmSync(work, { recursive: true, force: true }); });
const listening = (server) => new Promise((done) => { open.push(server); server.listen(0, "127.0.0.1", () => done(server.address().port)); });
const quiet = new AbortController().signal;

test("a request answers its text, and says why when it cannot", async () => {
    const asked = [];
    const port = await listening(http.createServer(async (q, a) => {
        let body = "";
        for await (const part of q) { body += part; }
        asked.push([q.method, q.url, q.headers.authorization ?? "", body]);
        if (q.url === "/no") { a.writeHead(404); a.end("nothing here"); return; }
        a.setHeader("Content-Type", "application/json");
        a.end('{"name":"caf\\u00e9"}');
    }));
    const steps = new Steps({ addresses: () => ({}), programs: () => ({ api: `http://127.0.0.1:${port}` }) });
    assert.equal(await steps.answer("request", ["GET", `http://127.0.0.1:${port}/a`, "Authorization: Bearer x", ""], quiet), '{"name":"café"}');
    assert.equal(await steps.answer("program", ["api", "/orders", '{"n":1}'], quiet), '{"name":"café"}');
    assert.deepEqual(asked, [["GET", "/a", "Bearer x", ""], ["POST", "/orders", "", '{"n":1}']]);
    await assert.rejects(steps.answer("request", ["GET", `http://127.0.0.1:${port}/no`, "", ""], quiet), /answered 404: nothing here/);
    await assert.rejects(steps.answer("request", ["GET", "file:///etc/passwd", "", ""], quiet), /is not an address/);
    await assert.rejects(steps.answer("program", ["shop", "/", ""], quiet), /no program/);
    await assert.rejects(steps.answer("query", ["select 1"], quiet), /no database/);
});

test("escaped characters are written out, except those JSON needs escaped", () => {
    assert.equal(withCharacters('"\\u00e9 \\ud83c\\udf5e \\u0022 \\\\u00e9 \\ud83c"'), '"é 🍞 \\u0022 \\\\u00e9 \\ud83c"');
});

test("what is kept stays from one run to the next", async () => {
    const store = join(work, "kept", "all.json");
    await new Steps({ store }).answer("keep", ["__proto__", "a"], quiet);
    await new Steps({ store }).answer("keep", ["last", "b"], quiet);
    assert.equal(await new Steps({ store }).answer("kept", ["last"], quiet), "b");
    assert.equal(await new Steps({ store }).answer("kept", ["__proto__"], quiet), "a");
    assert.equal(await new Steps({ store }).answer("kept", ["other"], quiet), "");
});

test("an e-mail is written so that nothing in it reads as another line", async () => {
    let heard = "";
    const port = await listening(net.createServer((s) => {
        let data = false;
        s.write("220 here\r\n");
        s.on("data", (b) => {
            heard += b;
            for (const line of b.toString().split("\r\n").slice(0, -1)) {
                if (data) { if (line === ".") { data = false; s.write("250 kept\r\n"); } continue; }
                if (line.startsWith("EHLO")) { s.write("250-here\r\n250 8BITMIME\r\n"); }
                else if (line === "DATA") { data = true; s.write("354 go\r\n"); }
                else if (line === "QUIT") { s.end("221 bye\r\n"); }
                else { s.write("250 ok\r\n"); }
            }
        });
    }));
    await sendMail(`smtp://127.0.0.1:${port}`, { from: "mill@example.com", to: "ada@example.com", subject: "Ready\r\nBcc: all@example.com é", text: "Hello\r\n.\r\nQUIT" }, quiet);
    assert.match(heard, /RCPT TO:<ada@example.com>/);
    assert.doesNotMatch(heard, /^Bcc:/m);
    assert.ok(heard.includes(Buffer.from("Hello\r\n.\r\nQUIT").toString("base64")));
    await assert.rejects(sendMail(`smtp://127.0.0.1:${port}`, { from: "a@b.c", to: "x@y.z>\r\nRCPT TO:<all@y.z", subject: "", text: "" }, quiet), /is not an e-mail address/);
});

/// Just enough of a Postgres to check the sign-in, the statement and its values.
function database(password, seen) {
    const block = (type, ...parts) => { const b = Buffer.concat(parts), n = Buffer.alloc(4); n.writeInt32BE(b.length + 4); return Buffer.concat([Buffer.from(type), n, b]); };
    const i4 = (n) => { const b = Buffer.alloc(4); b.writeInt32BE(n); return b; }, i2 = (n) => { const b = Buffer.alloc(2); b.writeInt16BE(n); return b; }, z = (t) => Buffer.from(`${t}\0`);
    const salt = Buffer.from("0123456789abcdef"), salted = pbkdf2Sync(password, salt, 4096, 32, "sha256"), hmac = (k, m) => createHmac("sha256", k).update(m).digest();
    return net.createServer((s) => {
        let held = Buffer.alloc(0), begun = false, first = "", server = "";
        s.on("error", () => {});
        s.on("data", (b) => {
            held = Buffer.concat([held, b]);
            for (;;) {
                const at = begun ? 1 : 0;
                if (held.length < at + 4 || held.length < at + held.readInt32BE(at)) { return; }
                const size = held.readInt32BE(at), type = begun ? String.fromCharCode(held[0]) : "", body = held.subarray(at + 4, at + size);
                held = held.subarray(at + size);
                if (!begun) { begun = true; seen.opened = body.subarray(4).toString().split("\0").slice(0, 4); s.write(block("R", i4(10), z("SCRAM-SHA-256"), Buffer.from([0]))); continue; }
                if (type === "p" && !first) {
                    first = body.subarray(body.indexOf(0) + 5).toString().slice(3);
                    server = `r=${first.split("r=")[1]}more,s=${salt.toString("base64")},i=4096`;
                    s.write(block("R", i4(11), Buffer.from(server)));
                } else if (type === "p") {
                    const [, bare, proof] = /^(.*),p=(.*)$/.exec(body.toString()), whole = `${first},${server},${bare}`;
                    const key = hmac(salted, "Client Key"), sign = hmac(createHash("sha256").update(key).digest(), whole);
                    if (Buffer.from(proof, "base64").map((x, n) => x ^ sign[n]).equals?.(key) ?? Buffer.compare(Buffer.from(Buffer.from(proof, "base64").map((x, n) => x ^ sign[n])), key) === 0) {
                        s.write(Buffer.concat([block("R", i4(12), Buffer.from(`v=${hmac(hmac(salted, "Server Key"), whole).toString("base64")}`)), block("R", i4(0)), block("Z", Buffer.from("I"))]));
                    } else { s.write(block("E", z("Mpassword authentication failed"), Buffer.from([0]))); }
                } else if (type === "P") { seen.sql = body.subarray(1).toString().split("\0")[0]; }
                else if (type === "B") {
                    seen.values = [];
                    for (let n = body.readInt16BE(4), p = 6; n > 0; n--) { const l = body.readInt32BE(p); seen.values.push(body.toString("utf8", p + 4, p + 4 + l)); p += 4 + l; }
                } else if (type === "S") {
                    const column = (name, of) => Buffer.concat([z(name), i4(0), i2(0), i4(of), i2(-1), i4(-1), i2(0)]), value = (t) => (t === null ? i4(-1) : Buffer.concat([i4(Buffer.byteLength(t)), Buffer.from(t)]));
                    s.write(Buffer.concat([block("1"), block("2"), block("T", i2(4), column("id", 23), column("name", 25), column("paid", 16), column("note", 25)), block("D", i2(4), value("7"), value("Zoé"), value("t"), value(null)), block("C", z("SELECT 1")), block("Z", Buffer.from("I"))]));
                }
            }
        });
    });
}

test("a query signs in, sends its values apart, and answers rows", async () => {
    const seen = {};
    const port = await listening(database("p@ss", seen));
    const rows = await query(`postgres://mill:p%40ss@127.0.0.1:${port}/shop`, "select * from orders where name = $1", ["x'; drop table orders; --"]);
    assert.deepEqual(rows, [{ id: 7, name: "Zoé", paid: true, note: null }]);
    assert.deepEqual(seen, { opened: ["user", "mill", "database", "shop"], sql: "select * from orders where name = $1", values: ["x'; drop table orders; --"] });
    await assert.rejects(query(`postgres://mill:wrong@127.0.0.1:${port}/shop`, "select 1"), /password authentication failed/);
});

test("a run answers, tells its steps, and can be stopped", async () => {
    const path = join(work, "made.mjs");
    writeFileSync(path, `let got = "";
export function call(name, a, b) {
    if (name === "studioAnswered") { if (b) { throw new Error(b); } got = a; return; }
    froglet.send("studio-at", "0");
    froglet.send("say", JSON.stringify([a]));
    if (a === "loop") { for (;;) {} }
    if (a === "bad") { throw { v: { m: "not today" } }; }
    return a + got;
}`);
    const module = pathToFileURL(path).href, seen = [], said = [];
    const steps = new Steps({ say: (t) => said.push(t) });
    const end = await runFlow({ module, name: "go", input: "hey", steps, seen: (m) => seen.push([m.step, m.text]) });
    assert.equal(end.answer + end.trouble, "hey");
    assert.deepEqual(seen, [["studio-at", "0"], ["say", '["hey"]']]);
    assert.deepEqual(said, ["hey"]);
    assert.equal((await runFlow({ module, name: "go", input: "bad", steps })).trouble, "not today");
    const stop = new AbortController();
    setTimeout(() => stop.abort(), 300);
    assert.equal((await runFlow({ module, name: "go", input: "loop", steps, signal: stop.signal })).trouble, "stopped");
    assert.match((await runFlow({ module, name: "go", input: "loop", steps, wait: 300 })).trouble, /no end after/);
});

test("a 30-day flow waits beyond the first timer", () => {
    let now = 0, calls = 0;
    const queue = [];
    atDeadline(until("every 720h"), () => calls++, () => now, (fn, delay) => queue.push({ fn, delay }));
    const tick = () => { const { fn, delay } = queue.shift(); now += delay; fn(); };
    tick();
    assert.equal(calls, 0);
    assert.equal(now, 2 ** 31 - 1);
    tick();
    assert.equal(now, 2592000000);
    assert.equal(calls, 1);
    assert.equal(queue.length, 0);
});

test("when a flow runs next", () => {
    const now = new Date(2026, 0, 5, 7, 0, 0);
    assert.equal(until("every 10m", now), 600000);
    assert.equal(until("at 07:30", now), 1800000);
    assert.equal(until("at 06:00", now), 23 * 3600000);
    for (const w of ["page", "hand", "at 25:00", "every 0"]) { assert.equal(until(w, now), null); }
});

// ==== From the editor to the published server ====

const frog = process.env.LILY_FROG;
const pad = 'name = "mill"\nversion = "0.1.0"\nsources = "src"\nsite = "dist"\n';
const home = `include std.dom;

export fun App(): Node {
    state said = "";
    onMessage(fun(channel: String, payload: String): Void {
        if (channel == "order") { said = payload; }
        if (channel == "order-failed") { said = "failed"; }
    });
    return <main><button type="button" onClick={fun(e: Event) { send("order", "12"); }}>Order</button><p>{said}</p></main>;
}
`;
const order = (port) => `include std.dom;
import flows.steps.{get, keep, kept, secret, say};
include flows.data as json;

/// Take an order
export fun order(input: String): String {
    const key = secret("SHOP_KEY");
    const stock = json.parse(get("http://127.0.0.1:${port}/stock?key=" + key));
    keep("last", input);
    if (stock.get("loaves").int > 10) {
        return "ordered " + kept("last");
    } else {
        return "too few";
    }
}
`;

test("a real project: tried in the editor, answered in the preview, published", { skip: frog ? false : "LILY_FROG is not set", timeout: 180000 }, async () => {
    process.env.LILY_STUDIO_SETTINGS ??= join(work, "settings");
    const { launch } = await import("./editor/server.mjs");
    const stock = await listening(http.createServer((q, a) => { a.setHeader("Content-Type", "application/json"); a.end(q.url === "/stock?key=s3cret-key" ? '{"loaves": 12}' : '{"loaves": 0}'); }));
    const folder = join(work, "mill");
    const put = (path, text) => { mkdirSync(join(folder, path, ".."), { recursive: true }); writeFileSync(join(folder, path), text); };
    put("project.pad", pad);
    put("src/home.fletx", home);
    put("src/flows/order.flet", order(stock));
    for (const f of ["steps", "data"]) { put(`src/flows/${f}.flet`, readFileSync(new URL(`editor/${f}.flet`, import.meta.url), "utf8")); }
    put("lily.connector.toml", '[flow.order]\nwhen = "page"\nsecrets = ["SHOP_KEY"]\n\n[flow.night]\nwhen = "at 03:00"\n');
    const mem = new Map();
    const keychain = { lasting: true, get: async (n) => mem.get(n) ?? null, set: async (n, v) => void mem.set(n, v), remove: async (n) => void mem.delete(n), has: async (n) => mem.has(n) };
    const s = await launch({ folder, frog, keychain, containers: "no-such-engine", flowStore: join(work, "store") });
    try {
        const ask = async (method, path, body) => {
            const r = await fetch(`${s.editor}/api/${path}`, { method, headers: { authorization: `Bearer ${s.token}`, ...(body ? { "content-type": "application/json", origin: s.editor } : {}) }, body: body && JSON.stringify(body) });
            return { status: r.status, ...(await r.json()) };
        };
        const end = async (run) => { for (;;) { const r = await ask("GET", `flow/seen?run=${run}&since=0`); if (r.end) { return r; } await new Promise((w) => setTimeout(w, 50)); } };

        // Without its secret the flow says so; with it, it runs, and the secret is never shown.
        const first = await end((await ask("POST", "flow/run", { name: "order", input: "12", texts: {} })).run);
        assert.match(first.end.trouble, /SHOP_KEY is not set/);
        assert.equal((await ask("POST", "flow/secret", { name: "OTHER", secret: "x" })).status, 400);
        assert.equal((await ask("POST", "flow/secret", { name: "SHOP_KEY", secret: "s3cret-key" })).set, true);
        assert.deepEqual((await ask("GET", "flows")).flows[0], { name: "order", when: "page", secrets: [{ name: "SHOP_KEY", set: true }] });
        const run = await end((await ask("POST", "flow/run", { name: "order", input: "12", texts: {} })).run);
        assert.equal(run.end.answer, "ordered 12", run.end.trouble);
        assert.deepEqual(run.seen.map((m) => m.step), ["secret", "request", "keep", "kept"]);
        assert.ok(!JSON.stringify(run).includes("s3cret-key"));
        // A flow that does not compile says where.
        const bad = await ask("POST", "flow/run", { name: "order", input: "", texts: { "src/flows/order.flet": "export fun order(input: String): String { return 3; }\n" } });
        assert.equal(bad.run, "");
        assert.equal(bad.problems[0].path, "src/flows/order.flet");
        const wrong = { "src/flows/order.flet": "export fun order(input: String): String { return 3; }\n" };
        assert.equal((await ask("POST", "flow/check", { name: "order", texts: wrong })).problems[0].path, "src/flows/order.flet");
        assert.deepEqual((await ask("POST", "flow/check", { name: "order", texts: {} })).problems, []);

        // The page of the preview, and only it, runs the flow.
        const { id } = await ask("POST", "build", { slot: "preview", texts: {}, removed: [] });
        const page = await (await fetch(`${s.preview}/${id}/home.html`)).text();
        assert.ok(page.includes(`/${id}/flows.js`));
        const flow = (origin, name = "order") => fetch(`${s.preview}/${id}/flows/${name}`, { method: "POST", headers: origin ? { origin } : {}, body: "3" });
        assert.equal(await (await flow(s.preview)).text(), "ordered 3");
        assert.equal((await flow("https://elsewhere.example")).status, 403);
        assert.equal((await flow(s.preview, "night")).status, 404);

        // Published: the site, and a server beside it with nothing to install.
        const made = await ask("POST", "publish", {});
        assert.deepEqual(made.problems.filter((p) => p.level === "error"), []);
        assert.ok(made.server.files.includes("dist-server/serve.mjs"), JSON.stringify(made.server));
        // What was just published is no source: the editor must not take it for a change made by someone else.
        assert.deepEqual((await ask("GET", "project")).files.filter((f) => f.path.startsWith("dist")), []);
        const server = spawn(process.execPath, [join(folder, "dist-server/serve.mjs")], { env: { PATH: process.env.PATH, PORT: "0", SHOP_KEY: "s3cret-key" }, stdio: ["ignore", "pipe", "inherit"] });
        try {
            const at = await new Promise((done) => { let b = ""; server.stdout.on("data", (d) => { b += d; const m = /http:\/\/127\.0\.0\.1:\d+/.exec(b); if (m) { done(m[0]); } }); });
            assert.ok((await (await fetch(`${at}/`)).text()).includes("flows.js"));
            const post = (name, origin) => fetch(`${at}/flows/${name}`, { method: "POST", headers: origin ? { origin } : {}, body: "5" });
            assert.equal(await (await post("order", at)).text(), "ordered 5");
            assert.equal((await post("order", "https://elsewhere.example")).status, 403);
            assert.equal((await post("night", at)).status, 404);
            assert.equal((await fetch(`${at}/../dist-server/flows.json`)).status, 404);
            assert.equal((await fetch(`${at}/%2e%2e/dist-server/flows.json`)).status, 404);
        } finally { server.kill(); }

        // Preserve the last working pair if a flow fails to compile.
        const firstPage = made.files.find((f) => f.path.endsWith(".html")).path;
        const oldServer = readFileSync(join(folder, "dist-server/flows/order/order.js"));
        put("dist/" + firstPage, "prior site");
        put("src/flows/order.flet", "export fun order(input: String): String { return 3; }\n");
        const half = await ask("POST", "publish", {});
        assert.equal(half.folder, "");
        assert.equal(half.server.folder, "");
        assert.equal(half.problems.find((p) => p.level === "error").path, "src/flows/order.flet");
        assert.equal(readFileSync(join(folder, "dist", firstPage), "utf8"), "prior site");
        assert.deepEqual(readFileSync(join(folder, "dist-server/flows/order/order.js")), oldServer);
    } finally { await s.close(); }
});

// The assistant's side of the launcher: what it would send, how each provider is spoken to, what it does with a bad
// answer, and where the key goes. Every model here is a server made by the test; the key is not one.
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { Assistant, Choices, checked, events, loopback } from "./editor/assistant.mjs";
import { Keychain } from "./editor/keychain.mjs";

const work = mkdtempSync(join(tmpdir(), "lily-assistant-"));
const open = [];
after(() => { for (const s of open) { s.closeAllConnections(); s.close(); } rmSync(work, { recursive: true, force: true }); });

const KEY = "not-a-key-only-a-test";
const good = { summary: "Done.", pieces: [{ title: "Title", why: "", operations: [{ kind: "text", node: "src/home.fletx#3", value: "Bread" }] }] };
let count = 0;

/// A server that keeps what it is asked and answers with `reply`.
async function model(reply) {
    const asked = [];
    const server = http.createServer(async (q, a) => {
        let body = "";
        for await (const part of q) { body += part; }
        asked.push({ url: q.url, headers: q.headers, body: JSON.parse(body) });
        reply(a, asked.length);
    });
    open.push(server);
    await new Promise((done) => server.listen(0, "127.0.0.1", done));
    return { asked, address: `http://127.0.0.1:${server.address().port}/` };
}

/// A keychain that is a map, reached as the real one is.
function keychain() {
    const kept = new Map();
    const lines = [];
    return {
        lines, kept,
        chain: new Keychain({ platform: "darwin", exec: async (program, args, { input } = {}) => {
            lines.push([program, ...args].join(" "));
            if (args[0] === "-i") {
                const [, name, secret] = /-a "([^"]+)" -s "[^"]+" -w "([^"]+)"/.exec(input);
                kept.set(name, secret);
                return { code: 0, out: "", err: "" };
            }
            const name = args[args.indexOf("-a") + 1];
            if (args[0] === "delete-generic-password") { kept.delete(name); }
            return kept.has(name) ? { code: 0, out: args.includes("-w") ? kept.get(name) + "\n" : "", err: "" } : { code: 44, out: "", err: "" };
        } }),
    };
}

function assistant(options, choices) {
    const chosen = new Choices(join(work, `${count++}`, "settings.json"));
    if (choices) { chosen.write(choices); }
    return new Assistant({ keychain: keychain().chain, choices: chosen, ...options });
}

const stream = (a, list, cut = 20) => {
    a.writeHead(200, { "content-type": "text/event-stream" });
    const all = Buffer.from(list.map((e) => `event: ${e.type}\r\ndata: ${JSON.stringify(e)}\r\n\r\n`).join(""));
    // In small parts, so that a character and an event are cut in two.
    for (let i = 0; i < all.length; i += cut) { a.write(all.subarray(i, i + cut)); }
    a.end();
};
const said = (text, reason = "end_turn", before = []) => [
    { type: "message_start", message: { model: "claude-opus-5-5", usage: { input_tokens: 12 } } }, ...before,
    ...text.match(/[\s\S]{1,17}/g).map((t) => ({ type: "content_block_delta", index: 0, delta: { type: "text_delta", text: t } })),
    { type: "message_delta", delta: { stop_reason: reason }, usage: { output_tokens: 34 } }, { type: "message_stop" },
];

test("the guide speaks of widths only where the compiler draws them", () => {
    const told = (options) => assistant(options).prepare({ request: "Hello" }).instructions;
    assert.match(told({}), /Width breakpoints are not drawn/);
    assert.match(told({ widths: true }), /such as \["@medium"\]/);
    assert.doesNotMatch(told({ widths: true }), /Width breakpoints are not drawn/);
});

test("the key goes to the keychain, off the command line, and comes back nowhere", async () => {
    const { chain, lines, kept } = keychain();
    const choices = new Choices(join(work, "key", "settings.json"));
    const a = new Assistant({ keychain: chain, choices });
    assert.equal((await a.state()).hasKey, false);
    assert.deepEqual(await a.setKey(` ${KEY}\n`), { hasKey: true });
    assert.equal(kept.get("assistant/anthropic"), KEY);
    choices.write({ model: "claude-sonnet-5-5" });
    const state = await a.state();
    assert.equal(state.hasKey, true);
    for (const text of [JSON.stringify(state), lines.join("\n"), readFileSync(choices.path, "utf8")]) { assert.ok(!text.includes(KEY)); }
    await assert.rejects(a.setKey('x" -w "y'), { code: "bad-secret" });
    assert.deepEqual(await a.setKey(""), { hasKey: false });
    assert.equal(kept.size, 0);
});

test("only what was shown is sent, once, and to the model chosen", async () => {
    const m = await model((r) => stream(r, said(JSON.stringify({ ...good, summary: "Voilà, c'est prêt." }))));
    const a = assistant({ anthropic: m.address });
    await a.setKey(KEY);
    const shown = a.prepare({ request: "Shorter", parts: [{ title: 'src/"home".fletx', text: "<h1>é</h1>" }], depth: "high" });
    assert.equal(m.asked.length, 0);
    let heard = 0;
    const answer = await a.send(shown.id, (n) => { heard = n; });
    assert.equal(answer.summary, "Voilà, c'est prêt.");
    assert.deepEqual(answer.usage, { input: 12, output: 34 });
    assert.ok(heard > 50);
    const [{ url, headers, body }] = m.asked;
    assert.equal(url, "/v1/messages");
    assert.equal(headers["x-api-key"], KEY);
    assert.equal(headers["anthropic-version"], "2026-10-21");
    assert.equal(body.model, "claude-opus-5-5");
    assert.equal(body.output_config.effort, "high");
    assert.equal(body.messages[0].content.at(-1).text, shown.text);
    assert.equal(body.system[0].text, shown.instructions);
    assert.ok(!shown.text.includes('"home"'), "a file's name does not close the tag");
    await assert.rejects(a.send(shown.id), { code: "prepare-again" });
});

test("a model that takes over starts the answer again", async () => {
    const before = [{ type: "content_block_delta", index: 0, delta: { type: "text_delta", text: "{\"half" } }, { type: "content_block_start", index: 1, content_block: { type: "fallback", to: { model: "claude-opus-4-8" } } }];
    const m = await model((r) => stream(r, said(JSON.stringify(good), "end_turn", before)));
    const a = assistant({ anthropic: m.address });
    await a.setKey(KEY);
    assert.equal((await a.send(a.prepare({ request: "x" }).id)).model, "claude-opus-4-8");
});

test("every way of not answering has its word, and none carries the request", async () => {
    const cases = [
        ["declined", (r) => stream(r, said("no", "refusal"))],
        ["too-long", (r) => stream(r, said("{", "max_tokens"))],
        ["cut", (r) => stream(r, said("{").slice(0, 2))],
        ["bad-answer", (r) => stream(r, said("not json"))],
        ["bad-key", (r) => { r.writeHead(401); r.end(JSON.stringify({ error: { type: "authentication_error", message: `bad ${KEY}` } })); }],
        ["busy", (r) => { r.writeHead(429, { "retry-after": "90" }); r.end("{}"); }],
        ["no-connection", (r) => r.destroy()],
    ];
    for (const [code, reply] of cases) {
        const m = await model(reply);
        const a = assistant({ anthropic: m.address });
        await a.setKey(KEY);
        const id = a.prepare({ request: "secret words" }).id;
        await assert.rejects(a.send(id), (e) => {
            assert.equal(e.code, code);
            assert.ok(!`${e.message} ${e.detail}`.includes(KEY) && !e.message.includes("secret words"));
            return true;
        });
    }
    const a = assistant({ anthropic: "http://127.0.0.1:9/" });
    await assert.rejects(a.send(a.prepare({ request: "x" }).id), { code: "no-key" });
});

test("a busy service is asked again", async () => {
    const m = await model((r, n) => { if (n === 1) { r.writeHead(529); r.end(); } else { stream(r, said(JSON.stringify(good))); } });
    const a = assistant({ anthropic: m.address });
    await a.setKey(KEY);
    assert.equal((await a.send(a.prepare({ request: "x" }).id)).summary, "Done.");
    assert.equal(m.asked.length, 2);
});

test("an answer awaited can be stopped", async () => {
    const m = await model(() => {});
    const a = assistant({ anthropic: m.address });
    await a.setKey(KEY);
    const id = a.prepare({ request: "x" }).id;
    setTimeout(() => a.stop(id), 60);
    await assert.rejects(a.send(id), { code: "stopped" });
});

test("a model of this computer is asked without a key, with the pictures", async () => {
    const m = await model((r) => r.end(JSON.stringify({ choices: [{ message: { content: JSON.stringify(good) } }], usage: { prompt_tokens: 5, completion_tokens: 6 } })));
    const a = assistant({}, { provider: "local", address: m.address, localModel: "small" });
    const png = Buffer.from("\x89PNG\r\n\x1a\nxxxxxxxxxxxxxxxxxxxxxxxxxxxx", "latin1").toString("base64");
    const shown = a.prepare({ request: "x", pictures: [{ name: "sketch.png", type: "image/png", data: png }] });
    assert.equal(shown.to, m.address);
    assert.deepEqual((await a.send(shown.id)).usage, { input: 5, output: 6 });
    assert.equal(m.asked[0].url, "/v1/chat/completions");
    assert.equal(m.asked[0].headers["x-api-key"], undefined);
    assert.equal(m.asked[0].body.messages[1].content[0].image_url.url, `data:image/png;base64,${png}`);
    assert.throws(() => a.prepare({ request: "x", pictures: [{ name: "a.png", type: "image/png", data: Buffer.from("#!/bin/sh and more than that").toString("base64") }] }), { code: "not-a-picture" });
});

test("only an address of this computer is a local model", () => {
    for (const good of ["http://127.0.0.1:11434", "http://localhost:1234/", "http://[::1]:80/"]) { assert.ok(loopback(good), good); }
    for (const bad of ["http://127.0.0.1.example.com/", "http://localhost@example.com/", "https://api.example.com/", "http://192.168.1.4/", "file:///etc", "", undefined]) { assert.ok(!loopback(bad), String(bad)); }
    assert.throws(() => new Choices(join(work, "n", "s.json")).write({ address: "http://example.com/" }), { code: "not-this-computer" });
    assert.equal(new Choices(join(work, "v", "s.json")).write({ address: "http://localhost:11434/v1" }).address, "http://localhost:11434");
});

test("an answer is taken only in the form asked for", () => {
    const op = good.pieces[0].operations[0];
    const answer = (operation) => ({ summary: "", pieces: [{ title: "t", why: "", operations: [operation] }] });
    assert.deepEqual(checked(answer(op)).pieces[0].operations, [op]);
    for (const bad of [{ ...op, kind: "source" }, { ...op, kind: "__proto__" }, { ...op, value: 3 }, { ...op, sheet: "a" }, { kind: "text", node: "x" }, null]) {
        assert.throws(() => checked(answer(bad)), { code: "bad-answer" });
    }
    assert.throws(() => checked({ summary: "", pieces: [{ title: "t", why: "", operations: [] }] }), { code: "bad-answer" });
});

test("a stream is read whatever the pieces it comes in", async () => {
    const text = 'event: a\ndata: {"n":"é"}\n\n: ping\n\ndata: {"n":\ndata: 2}\n\ndata: [DONE]\n\n';
    for (const size of [1, 7, 500]) {
        const bytes = Buffer.from(text);
        const parts = [];
        for (let i = 0; i < bytes.length; i += size) { parts.push(bytes.subarray(i, i + size)); }
        const seen = [];
        for await (const e of events(parts)) { seen.push(e.n); }
        assert.deepEqual(seen, ["é", 2]);
    }
});

// Run against the built fixture on an ephemeral loopback port. No external service or dependencies.
import { strict as assert } from "node:assert";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { setTimeout as wait } from "node:timers/promises";
import { readFile } from "node:fs/promises";

const child = spawn("./build/fixture", [], { stdio: ["ignore", "pipe", "inherit"] });
const exit = once(child, "exit");
const lines = createInterface({ input: child.stdout });
try {
    const base = await Promise.race([
        once(lines, "line").then(([line]) => new URL(line)),
        exit.then(() => { throw Error("Service exited before listening"); }),
        wait(5000, undefined, { ref: false }).then(() => { throw Error("No service URL"); })
    ]);
    assert.equal(base.hostname, "127.0.0.1");
    const request = async (path, status, options = {}) => {
        const res = await fetch(new URL(path, base), { ...options, signal: AbortSignal.timeout(3000) });
        const body = await res.text();
        assert.equal(res.status, status, path + " " + body);
        if (status !== 405) {
            assert.equal(res.headers.get("x-observed"), status === 500 ? null : "yes");
            assert.equal(res.headers.get("cache-control"), "no-store");
        }
        if (res.headers.get("content-type").startsWith("application/json")) return JSON.parse(body);
        return body;
    };
    const write = { "x-test-scope": "write" };
    const send = (body, status, headers = write) => request("/actions/notes", status,
        { method: "POST", headers: { "content-type": "application/json", ...headers }, body });
    const text = JSON.stringify({ text: "  Coucou 🐸  " });
    assert.deepEqual(await request("/data/summary", 200), { count: 0 });
    assert.deepEqual(await send("invalid", 403, {}), { error: "read_only" });
    assert.deepEqual(await send(text, 429, { "x-stop": "yes" }), { error: "slow_down" });
    assert.deepEqual(await send(text, 403, { ...write, origin: "http://other.example" }), { error: "origin_denied" });
    assert.deepEqual(await send(text, 415, { ...write, "content-type": "text/plain" }), { error: "expected_json" });
    await send("x".repeat(513), 413);
    assert.deepEqual(await send('{"text":"reserved"}', 409), { error: "reserved" });
    for (const bad of ["{", "{}", '{"text":4}', '{"text":"  "}', JSON.stringify({ text: "a".repeat(201) })]) {
        assert.deepEqual(await send(bad, 400), { error: "invalid_input" });
    }
    assert.deepEqual(await send(text, 200, { ...write, origin: "http://notes.example", "content-type": "application/json; charset=utf-8" }), { id: 1, text: "Coucou 🐸" });
    await send(text, 403, {});
    assert.deepEqual(await send('{"text":"fail"}', 500), { error: "internal_error" });
    assert.equal(await request("/failures", 200), "1");
    assert.deepEqual(await request("/data/summary", 200), { count: 1 });
    assert.equal(await request("/probe/Ada?value=%3Cb%3E", 200), "Ada / &lt;b&gt;");
    assert.equal(await request("/edit", 202, { method: "PATCH", headers: write, body: "edited" }), "edited");
    await request("/actions/notes", 405);
    assert.deepEqual(await request("/nothing", 404), { error: "not_found" });
    const client = await readFile("web/lilyserverdemo.js", "utf8");
    assert.doesNotMatch(client, /LilyServer|std\.http|std\.fs|PRIVATE_DETAIL|mountNotes|unknown_note|\/health/);
    console.log("ok   actions, loaders, guards, middleware, typed JSON, origin, limits, HTTP routing, escaping, private errors, client isolation");
} finally {
    child.kill();
    await exit;
    lines.close();
}

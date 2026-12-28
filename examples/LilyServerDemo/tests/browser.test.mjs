import { test } from "node:test";
import { strict as assert } from "node:assert";
import { readFile } from "node:fs/promises";
import { runInNewContext } from "node:vm";

const script = await readFile(new URL("../../../packages/lilyframe/browser.js", import.meta.url), "utf8");

function install() {
    const pending = [], answers = [], forwarded = [];
    const scope = {
        froglet: { send: (...args) => forwarded.push(args) },
        AbortController, MessageEvent, URL, setTimeout, clearTimeout,
        addEventListener() {},
        dispatchEvent: event => answers.push(event.data),
        fetch: (path, options) => new Promise((resolve, reject) => {
            pending.push({ path, options, reply: (status, body) => resolve(new Response(body, { status })) });
            options.signal.addEventListener("abort", () => reject(new Error("cancelled")));
        })
    };
    runInNewContext(script, scope);
    runInNewContext(script, scope);
    return { host: scope.froglet, pending, answers, forwarded };
}

const tick = () => new Promise(resolve => setImmediate(resolve));

test("reads and actions can complete out of order, preserving other LilyFrame channels", async () => {
    const { host, pending, answers, forwarded } = install();
    host.send("studio", "open");
    assert.deepEqual(forwarded, [["studio", "open"]]);
    host.send("lily-action", '1 /actions/notes {"text":"a b"}');
    host.send("lily-loader", "2 /data/summary ");
    assert.equal(pending[0].options.body, '{"text":"a b"}');
    assert.equal(pending[0].options.method, "POST");
    assert.equal(pending[0].options.mode, "same-origin");
    assert.equal(pending[1].options.method, "GET");
    assert.equal(pending[1].options.body, undefined);
    pending[1].reply(200, '{"count":0}');
    await tick();
    pending[0].reply(403, '{"error":"denied"}');
    await tick();
    assert.deepEqual(answers, ['2 200 {"count":0}', '1 403 {"error":"denied"}']);
});

test("cancel pending requests and reject a non-local action path", async () => {
    const { host, pending, answers } = install();
    host.send("lily-action", "3 //other.invalid/save {}");
    host.send("lily-loader", "4 /data/summary ");
    host.lilyActions.cancelAll();
    await tick();
    assert.equal(pending.length, 1);
    assert.deepEqual(answers, ["3 0 ", "4 0 "]);
});

test("external REST services require a named HTTPS origin and omit credentials", async () => {
    const { host, pending, answers } = install();
    host.send("lily-rest:catalog:GET", "1 /items/42 ");
    assert.equal(pending.length, 0);
    for (const bad of ["http://untrusted.invalid", "https://example.org/items", "https://user@example.org"]) {
        assert.throws(() => host.lilyActions.connect("catalog", bad));
    }
    host.lilyActions.connect("catalog", "https://example.org");
    assert.throws(() => host.lilyActions.connect("catalog", "https://other.invalid"));
    host.send("lily-rest:catalog:GET", "2 /items/42 ");
    const { path, options, reply } = pending[0];
    assert.equal(path, "https://example.org/items/42");
    assert.equal(options.credentials, "omit");
    assert.equal(options.mode, "cors");
    assert.equal(options.redirect, "error");
    reply(200, '{"title":"Frog","active":true}');
    host.send("lily-rest:local:PUT", '3 /items/2 {"x":3}');
    assert.equal(pending[1].options.method, "PUT");
    assert.equal(pending[1].options.body, '{"x":3}');
    pending[1].reply(401, "no");
    await tick();
    assert.deepEqual(answers, ["1 0 ", '2 200 {"title":"Frog","active":true}', "3 401 no"]);
});

test("only REST accepts relative paths with an encoded query", async () => {
    const { host, pending, answers } = install();
    host.send("lily-rest:local:GET", "1 /items?field=title&value=red%20apple ");
    host.send("lily-loader", "2 /items?limit=1 ");
    host.send("lily-action", "3 /items?limit=1 {}");
    host.send("lily-rest:local:GET", "4 /items?field=title?next ");
    host.send("lily-rest:local:GET", "5 /items?field=title#fragment ");
    assert.equal(pending.length, 1);
    assert.equal(pending[0].path, "/items?field=title&value=red%20apple");
    pending[0].reply(200, "[]");
    await tick();
    assert.deepEqual(answers, ["2 0 ", "3 0 ", "4 0 ", "5 0 ", "1 200 []"]);
});

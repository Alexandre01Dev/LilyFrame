// lily-origins.mjs, and lily-run answering by it: a page of this machine gives orders, a site does not.
//   node --test studio/tools/lily-origins.test.mjs

import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { allowedHost, allowedOrigin, isLoopback } from "./lily-origins.mjs";

const STUDIO = ["http://127.0.0.1:8766", "http://localhost:8766"];

test("a page of this machine, on Studio's port, may give orders", () => {
    for (const origin of [...STUDIO, "http://127.0.0.2:8766", "http://[::1]:8766"]) {
        assert.equal(allowedOrigin(origin, STUDIO), true, origin);
    }
});

test("a site whose name begins like a private address may not", () => {
    for (const host of ["127.example.com", "127a.example.com", "10.example.com", "10x.example.com", "100.64.0.1", "101.2.3.4",
        "192.168.example.com", "192a168b.example.com", "172.16.example.com", "172.2d.example.com", "localhost.example.com", "example.com"]) {
        assert.equal(allowedOrigin(`http://${host}:8766`, STUDIO), false, host);
    }
});

test("nor another machine of the network, another port, another scheme, or what is no origin", () => {
    for (const origin of ["http://192.168.1.20:8766", "http://10.0.0.1:8766", "http://172.20.0.1:8766", "http://127.0.0.1:8767", "http://127.0.0.1",
        "https://127.0.0.1:8766", "file://", "null", "", "http://127.0.0.1:8766/path", "http://user@127.0.0.1:8766", undefined]) {
        assert.equal(allowedOrigin(origin, STUDIO), false, String(origin));
    }
});

test("an address that was named is allowed, that one alone", () => {
    const known = ["http://192.168.1.20:8766"];
    assert.equal(allowedOrigin("http://192.168.1.20:8766", known), true);
    assert.equal(allowedOrigin("http://192.168.1.21:8766", known), false);
});

test("the Host header names this machine", () => {
    for (const host of ["127.0.0.1:8770", "localhost:8770", "[::1]:8770", "LOCALHOST"]) { assert.equal(allowedHost(host), true, host); }
    for (const host of ["site.example.com:8770", "127.example.com:8770", "192.168.1.20:8770", "", undefined, "a@127.0.0.1:8770", "127.0.0.1/x"]) {
        assert.equal(allowedHost(host), false, String(host));
    }
    assert.equal(isLoopback("127.0.0.1.example.com"), false);
});

const freePort = () => new Promise((done) => {
    const s = net.createServer();
    s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => done(port)); });
});

function ask(port, headers, method = "POST") {
    return new Promise((done, failed) => {
        const r = http.request({ host: "127.0.0.1", port, path: "/message", method, headers: { "content-type": "application/json", ...headers } }, (res) => {
            res.resume();
            res.on("end", () => done({ status: res.statusCode, allow: res.headers["access-control-allow-origin"] }));
        });
        r.on("error", failed);
        r.end(method === "POST" ? JSON.stringify({ channel: "run", payload: JSON.stringify({ op: "rien" }) }) : undefined);
    });
}

test("lily-run: an order from Studio is taken, one from a site is refused", async (t) => {
    const [port, app] = [await freePort(), await freePort()];
    const project = fs.mkdtempSync(path.join(os.tmpdir(), "lily-origins-"));
    const env = { ...process.env };
    delete env.LILY_RUN_ORIGINS;
    const runner = spawn(process.execPath, [path.join(import.meta.dirname, "lily-run.mjs"), "--projet", project, "--port", String(port), "--port-app", String(app)],
        { windowsHide: true, env, stdio: ["ignore", "pipe", "inherit"] });
    t.after(() => { runner.kill(); fs.rmSync(project, { recursive: true, force: true }); });
    await new Promise((done) => runner.stdout.once("data", done));

    assert.deepEqual(await ask(port, { origin: STUDIO[0] }), { status: 200, allow: STUDIO[0] });
    for (const origin of ["http://127.example.com:8766", "http://10x.example.com:8766", "http://192.168.1.20:8766", "null"]) {
        const answer = await ask(port, { origin });
        assert.equal(answer.status, 403, origin);
        assert.notEqual(answer.allow, origin, origin);
    }
    assert.equal((await ask(port, { host: `site.example.com:${port}` })).status, 403);
    assert.notEqual((await ask(port, { origin: "http://127.example.com:8766" }, "OPTIONS")).allow, "http://127.example.com:8766");
});

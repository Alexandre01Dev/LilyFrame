// Run the generated registration on an OS-assigned port, with the application's actual guards and domain logic.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { setTimeout as wait } from "node:timers/promises";
const child = spawn("./build/rest", [], { stdio: ["ignore", "pipe", "inherit"] });
const exit = once(child, "exit");
const lines = createInterface({ input: child.stdout });
try {
    const base = await Promise.race([
        once(lines, "line").then(([line]) => new URL(line)),
        exit.then(() => { throw Error("Server exited early"); }),
        wait(5000, undefined, { ref: false }).then(() => { throw Error("Startup timeout"); })
    ]);
    assert.equal(base.hostname, "127.0.0.1");
    const request = async (path, status, options) => {
        const response = await fetch(new URL(path, base), { signal: AbortSignal.timeout(3000), ...options });
        const bytes = await response.text();
        assert.equal(response.status, status, path + " " + bytes);
        return JSON.parse(bytes);
    };
    const create = (body, status, more = {}) => request("/actions/notes", status,
        { method: "POST", headers: { "content-type": "application/json", ...more }, body });
    await request("/notes/1", 404);
    await request("/notes/foo", 400);
    await create("{}", 400);
    await create('{"text":"  "}', 400);
    await create("invalid", 403, { origin: "https://other.invalid" });
    await create("invalid", 415, { "content-type": "text/plain" });
    const note = { id: 1, text: "Bonjour 🐸" };
    assert.deepEqual(await create('{"text":" Bonjour 🐸 "}', 200), note);
    assert.deepEqual(await request("/notes/1", 200), note);
    assert.deepEqual(await request("/data/summary", 200), { count: 1 });
    console.log("ok   generated typed GET, POST, validation, origin, content type and not found");
} finally {
    child.kill();
    await exit;
    lines.close();
}

// By which names a server may be called: against the built tests/names.flet, on loopback, each request written by hand for its Host.
import { strict as assert } from "node:assert";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { connect } from "node:net";

const child = spawn("./build/names", [], { stdio: ["ignore", "pipe", "inherit"] });
const exit = once(child, "exit");
let said = "";
child.stdout.setEncoding("utf8").on("data", (text) => { said += text; });
const lines = () => said.split("\n").filter((line) => line.startsWith("http://"));
// (The runtime has a line of its own for each request.)
const told = () => said.split("\n").filter((line) => line.startsWith("lilyframe: "));
const until = async (what) => {
    for (let i = 0; i < 100 && !what(); i++) await new Promise((resolve) => setTimeout(resolve, 50));
    assert.ok(what(), said);
};

/** The status and the body of a GET whose Host line is `host`; null: none, as HTTP/1.0 lets it. */
const ask = (port, host, path = "/open") => new Promise((resolve, reject) => {
    const socket = connect(port, "127.0.0.1", () => {
        socket.write(host === null ? `GET ${path} HTTP/1.0\r\n\r\n` : `GET ${path} HTTP/1.1\r\nHost: ${host}\r\nConnection: close\r\n\r\n`);
    });
    let text = "";
    socket.setEncoding("utf8").setTimeout(3000, () => socket.destroy(Error("No answer")));
    socket.on("data", (more) => { text += more; }).on("error", reject);
    socket.on("close", () => resolve({ status: +text.split(" ")[1], observed: /x-observed: yes/i.test(text), body: text.slice(text.indexOf("\r\n\r\n") + 4) }));
});

try {
    await until(() => lines().length === 3);
    const [named, free, ofOrigin] = lines().map((line) => +new URL(line).port);
    const here = (port) => [`127.0.0.1:${port}`, "127.0.0.1", "localhost", `LOCALHOST:${port}`, "app.localhost", "[::1]", `[::1]:${port}`, "192.168.1.20:8787", "localhost."];
    const own = ["notes.example.com", "NOTES.Example.COM", "notes.example.com.", "notes.example.com:8443", "second.example", "third.example"];
    const others = ["evil.example", "notes.example.com.evil.example", "127.0.0.1.evil.example", "localhost.evil.example", "1.2.3", "1.2.3.4.5", "1..2.3", "example.com", "0x7f.0.0.1"];
    for (const host of [...here(named), ...own, null, ""]) {
        assert.deepEqual(await ask(named, host), { status: 200, observed: true, body: "open" }, String(host));
    }
    for (const host of others) {
        const { status, observed, body } = await ask(named, host);
        assert.ok(status === 403 && observed, host + " " + status);
        assert.deepEqual(JSON.parse(body), { error: "name_denied", allow: `app.names(["${host}"]);` });
        assert.equal((await ask(named, host, "/nothing")).status, 403);
    }
    assert.deepEqual(told(), [], "a server with its names prints nothing");
    // Without a list: every name, and one line for the first that is not of this machine.
    for (const host of [...here(free), null, ""]) assert.equal((await ask(free, host)).status, 200, String(host));
    assert.deepEqual(told(), []);
    for (const host of ["Tunnel.Example:443", "evil.example", "tunnel.example"]) assert.equal((await ask(free, host)).body, "open");
    await until(() => told().length === 1);
    assert.equal(told()[0], 'lilyframe: this server was called "tunnel.example" and answered. If that is its name, add app.names(["tunnel.example"]); and it will answer to no other.');
    // The name of its origin is one the application gave.
    for (const host of ["notes.example.com", "notes.example.com:8443"]) assert.equal((await ask(ofOrigin, host)).status, 200);
    assert.equal(told().length, 1, said);
    assert.equal((await ask(ofOrigin, "evil.example")).status, 200);
    await until(() => told().length === 2);
    console.log("ok   names: the list, ports, capitals, a final dot, [::1], no Host, addresses, one line without a list");
} finally {
    child.kill();
    await exit;
}

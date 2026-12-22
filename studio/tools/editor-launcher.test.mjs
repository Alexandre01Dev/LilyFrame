// The editor's launcher: what it may read and write, what it does to the compiler's output, the services it starts, and
// who may talk to it. The containers are a program made up here: nothing is downloaded or started. The last test opens a
// real project and needs a Froglet compiler: set LILY_FROG to its path, or it is skipped.
import assert from "node:assert/strict";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";
import { drawsWidths, platformSelectors, problems, withMessages } from "./editor/compile.mjs";
import { ProjectFiles } from "./editor/files.mjs";
import { Keychain } from "./editor/keychain.mjs";
import { pngOf } from "./editor/native.mjs";
import { Services, addressesOf, declared, registryOf, words } from "./editor/services.mjs";
import { launch } from "./editor/server.mjs";

const work = mkdtempSync(join(tmpdir(), "lily-launcher-"));
after(() => rmSync(work, { recursive: true, force: true }));
let count = 0;
function project(files = {}) {
    const root = join(work, `project-${count++}`);
    for (const [path, text] of Object.entries({ "project.pad": "project {\n}\n", ...files })) {
        mkdirSync(join(root, path, ".."), { recursive: true });
        writeFileSync(join(root, path), text);
    }
    return root;
}
const PNG = Buffer.from("\x89PNG\r\n\x1a\n and more", "latin1");

test("nothing outside the project is read or written", () => {
    const root = project({ "src/home.fletx": "a", ".secret": "x" });
    writeFileSync(join(work, "outside.flet"), "outside");
    symlinkSync(join(work, "outside.flet"), join(root, "src/link.flet"));
    symlinkSync(work, join(root, "out-of-here"));
    const files = new ProjectFiles(root);
    for (const path of ["../outside.flet", "src/../../outside.flet", "/etc/passwd", ".secret", "src/.git/config", "src/link.flet", "out-of-here/outside.flet", "dist/home.html", "node_modules/a.js", "src\\home.fletx", "a\0b", "", 3]) {
        assert.throws(() => files.read(path), { code: "bad-path" }, String(path));
        assert.throws(() => files.save([{ path, text: "x", revision: "" }]), { code: "bad-path" }, String(path));
    }
    assert.deepEqual(files.list().map((f) => f.path), ["project.pad", "src/home.fletx"]);
    assert.throws(() => new ProjectFiles(work), { code: "not-a-project" });
    assert.equal(readFileSync(join(work, "outside.flet"), "utf8"), "outside");
});

test("the site is published inside the project, and what was published is no source", () => {
    const folder = mkdtempSync(join(tmpdir(), "lily-site-"));
    try {
        const pad = (site) => writeFileSync(join(folder, "project.pad"), `project { sources = "src" site = "x" }\nsite = "${site}"\n`.replace(/ site = "x"/, ""));
        pad("dist");
        const files = new ProjectFiles(folder);
        for (const [said, taken] of [["public", "public"], ["../elsewhere", "dist"], [".git/hooks", "dist"], ["/tmp/x", "dist"], [".", "dist"], ["src", "dist"]]) {
            pad(said);
            assert.equal(files.folders().site, taken, said);
        }
        pad("public");
        for (const p of ["public/home.html", "public-server/serve.mjs", "src/home.fletx"]) { mkdirSync(join(folder, p, ".."), { recursive: true }); writeFileSync(join(folder, p), "x"); }
        assert.deepEqual(files.list().map((f) => f.path), ["project.pad", "src/home.fletx"]);
        assert.throws(() => files.read("public/home.html"), { code: "bad-path" });
        symlinkSync(tmpdir(), join(folder, "out-link"));
        assert.throws(() => files.within(join(folder, "out-link", "site"), "out-link"), { code: "bad-path" });
    } finally { rmSync(folder, { recursive: true, force: true }); }
});

test("a save writes all of its files or none, and never over a change made elsewhere", () => {
    const root = project({ "src/a.moss": "a", "src/b.moss": "b" });
    const files = new ProjectFiles(root);
    const [a, b] = ["src/a.moss", "src/b.moss"].map((p) => files.read(p));
    writeFileSync(join(root, "src/b.moss"), "by someone else");
    assert.throws(() => files.save([{ ...a, text: "a2" }, { ...b, text: "b2" }]), { code: "changed-outside", detail: "src/b.moss" });
    assert.equal(files.read("src/a.moss").text, "a");
    const written = files.save([{ ...a, text: "a2" }, { path: "src/new/c.flet", text: "c", revision: "" }]);
    assert.equal(written[0].revision, files.read("src/a.moss").revision);
    assert.equal(files.read("src/new/c.flet").text, "c");
    files.save([{ ...files.read("src/new/c.flet"), text: null }]);
    assert.ok(!existsSync(join(root, "src/new/c.flet")));
    assert.deepEqual(readdirSync(join(root, "src")).sort(), ["a.moss", "b.moss", "new"], "no file is left beside");
    for (const path of ["run.sh", "src/a.mjs", "README.md"]) { assert.throws(() => files.save([{ path, text: "x", revision: "" }]), { code: "not-written-here" }); }
    files.save([{ path: "spec/brief.md", text: "# Brief", revision: "" }]);
});

test("a picture is one by its bytes, and takes a free name", () => {
    const files = new ProjectFiles(project());
    assert.equal(files.addPicture("src/pictures", "Mon Été.PNG", PNG).path, "src/pictures/mon-t.png");
    assert.equal(files.addPicture("src/pictures", "Mon Été.PNG", PNG).path, "src/pictures/mon-t.png");
    assert.equal(files.addPicture("src/pictures", "Mon Été.PNG", Buffer.concat([PNG, PNG])).path, "src/pictures/mon-t-2.png");
    assert.throws(() => files.addPicture("src/pictures", "a.png", Buffer.from("<script>")), { code: "not-a-picture" });
    assert.throws(() => files.addPicture("src/pictures", "a.svg", PNG), { code: "not-a-picture" });
});

test("the compiler's words become places in the project", () => {
    const said = "warning LF1201: grid is not drawn\n  --> /w/src/site.moss:4:5\n\nerror FLET1213: Undefined\n  --> /w/src/home.fletx:12:3\n   |\n   = help: import it\nerror: Compilation failed";
    assert.deepEqual(problems(said, "/w").map((p) => [p.level, p.code, p.path, p.line, p.column, p.help]), [["warning", "LF1201", "src/site.moss", 4, 5, ""], ["error", "FLET1213", "src/home.fletx", 12, 3, "import it"]]);
});

test("the platform blocks take the documented selectors, once", () => {
    const css = "[data-lily-platform~=ios] .a{b:c}[data-lily-platform~=mobile] .a{b:c}[data-lily-target=web] .a{b:c}[data-lily-platform~=print] .a{b:c}";
    const right = "[data-platform=ios] .a{b:c}[data-form-factor=mobile] .a{b:c}[data-platform=web] .a{b:c}@media print{.a{b:c}}";
    assert.equal(platformSelectors(css), right);
    assert.equal(platformSelectors(right), right);
    const runtime = "message(c,p){}\nconst fail=x=>x";
    assert.ok(withMessages(runtime).includes("h.message??="));
    assert.equal(withMessages("other"), "other");
});

test("a bitmap of the native engine is the same picture as a PNG", () => {
    // Two pixels wide, two high, lowest line first: red, green over blue, white.
    const head = Buffer.alloc(54);
    head.write("BM");
    head.writeUInt32LE(54, 10); head.writeInt32LE(2, 18); head.writeInt32LE(2, 22); head.writeUInt16LE(24, 28);
    const png = pngOf(Buffer.concat([head, Buffer.from([255, 0, 0, 255, 255, 255, 0, 0, 0, 0, 255, 0, 255, 0, 0, 0])]));
    const at = png.indexOf("IDAT");
    assert.deepEqual([...inflateSync(png.subarray(at + 4, at + 4 + png.readUInt32BE(at - 4)))], [0, 255, 0, 0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 255]);
    assert.throws(() => pngOf(Buffer.alloc(60)), { code: "engine-failed" });
});

test("a keychain that keeps nothing says so", async () => {
    const chain = new Keychain({ platform: "win32", exec: () => assert.fail("nothing to run") });
    await chain.set("a/b/C", "value");
    assert.equal(await chain.get("a/b/C"), "value");
    assert.equal(chain.lasting, false);
    await chain.remove("a/b/C");
    assert.equal(await chain.has("a/b/C"), false);
    for (const name of ['a" -w "b', "a\nb", ""]) { await assert.rejects(chain.set(name, "x"), { code: "bad-name" }); }
});

const TOML = `[local.postgres]
image = "postgres:16-alpine"
port = "45999:5432"
env = ["POSTGRES_HOST_AUTH_METHOD=trust"]
donnees = "data/orders.sql"
compte = "select count(*) from orders"

[local.bad]
image = "--privileged"

[backend.api]
command = "node -e \\"console.log(process.env.DATABASE_URL, process.env.KEY.length); setInterval(() => {}, 1000)\\""
secrets = ["KEY"]

[flow.order]
when = "page"
`;

test("the declared services are read, and what is not one is left", () => {
    const all = declared(TOML);
    assert.deepEqual([all.services.map((s) => s.name), all.backends.map((b) => b.name), all.flows.map((f) => [f.name, f.when])], [["postgres"], ["api"], [["order", "page"]]]);
    assert.deepEqual(addressesOf(all.services[0]), { DATABASE_URL: "postgres://postgres@127.0.0.1:45999/postgres" });
    assert.deepEqual(words('node "a b" \'c d\' e; rm'), ["node", "a b", "c d", "e;", "rm"]);
    assert.equal(registryOf("ghcr.io/a/b:1"), "ghcr.io");
    assert.match(registryOf("axllent/mailpit"), /Docker Hub/);
});

/// Containers that are only words: what is asked is kept, and the image is there once pulled.
function containers({ here = false, engine = "ready" } = {}) {
    const asked = [];
    let image = here, running = false;
    return { asked, exec: async (_, args, { input } = {}) => {
        asked.push(args.join(" ") + (input ? ` < ${input}` : ""));
        const ok = (out = "") => ({ code: 0, out, err: "" }), no = (err) => ({ code: 1, out: "", err });
        if (engine === "stopped") { return no("Cannot connect"); }
        if (engine === "missing") { return { code: -1, out: "", err: "spawn docker ENOENT" }; }
        if (args[0] === "ps") { return ok(running ? "lily\n" : ""); }
        if (args[0] === "image") { return image ? ok() : no("no such image"); }
        if (args[0] === "manifest") { return ok(JSON.stringify({ SchemaV2Manifest: { layers: [{ size: 1000 }, { size: 24 }] } })); }
        if (args[0] === "pull") { image = true; return ok(); }
        if (args[0] === "run") { running = true; return ok("id"); }
        if (args.includes("-tA")) { return ok("3\n"); }
        return ok();
    } };
}

test("nothing is downloaded before the user has read what and from where", async () => {
    const files = new ProjectFiles(project({ "lily.connector.toml": TOML, "data/orders.sql": "insert" }));
    const c = containers();
    const services = new Services(files, { exec: c.exec });
    assert.deepEqual(await services.start("postgres"), { started: false, download: { image: "postgres:16-alpine", from: "Docker Hub (hub.docker.com)", size: 1024 } });
    assert.ok(!c.asked.some((a) => /^(pull|run)/.test(a)));
    assert.deepEqual(await services.start("postgres", { download: true }), { started: true });
    const run = c.asked.find((a) => a.startsWith("run"));
    assert.match(run, /-p 127\.0\.0\.1:45999:5432 -e POSTGRES_HOST_AUTH_METHOD=trust postgres:16-alpine$/);
    assert.ok(c.asked.some((a) => a.endsWith("< insert")), "the test data are played");
    assert.deepEqual(await services.reset("postgres"), { count: 3 });
    await assert.rejects(services.start("other"), { code: "no-service" });
    for (const engine of ["stopped", "missing"]) {
        await assert.rejects(new Services(files, { exec: containers({ engine }).exec }).start("postgres"), { code: `engine-${engine}` });
    }
});

test("a backend gets its addresses and secrets, and ends with the editor", async () => {
    const files = new ProjectFiles(project({ "lily.connector.toml": TOML }));
    const chain = new Keychain({ platform: "none" });
    const services = new Services(files, { exec: containers().exec, keychain: chain });
    await assert.rejects(services.startBackend("api"), { code: "secret-missing", detail: "KEY" });
    await services.setSecret("api", "KEY", "12345");
    await assert.rejects(services.setSecret("api", "PATH", "x"), { code: "no-secret" });
    await services.startBackend("api");
    for (let i = 0; i < 60 && services.log(0, "api").length < 2; i++) { await new Promise((r) => setTimeout(r, 50)); }
    assert.equal(services.log(0, "api")[1].text, "postgres://postgres@127.0.0.1:45999/postgres 5");
    assert.ok(!JSON.stringify(await services.state()).includes("12345"));
    await services.close();
    assert.equal((await services.state()).backends[0].state, "stopped");
});

test("a service is added on a port nobody uses", async () => {
    const busy = http.createServer();
    await new Promise((r) => busy.listen(46379, "127.0.0.1", r).on("error", r));
    const services = new Services(new ProjectFiles(project({ "lily.connector.toml": TOML })), { exec: containers().exec });
    const { text } = await services.added("redis");
    assert.ok(text.startsWith(TOML));
    assert.equal(declared(text).services[1].name, "redis");
    assert.ok(Number(declared(text).services[1].port.split(":")[0]) > 46379);
    busy.close();
});

test("every word of the interface is in French and in English", () => {
    const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
    const [fr, en] = ["fr", "en"].map((l) => JSON.parse(read(`../locales/editor.${l}.json`)));
    assert.deepEqual(Object.keys(fr).sort(), Object.keys(en).sort());
    const holes = (text) => [...text.matchAll(/\{\d\}/g)].map((m) => m[0]).sort().join();
    for (const key of Object.keys(fr)) { assert.equal(holes(fr[key]), holes(en[key]), key); assert.notEqual(fr[key].trim() + en[key].trim(), "", key); }
    const folder = "../editor/src/";
    const missing = [];
    for (const name of readdirSync(new URL(folder, import.meta.url), { recursive: true })) {
        if (!/\.fletx?$/.test(name)) { continue; }
        const uses = [...read(folder + name).matchAll(/\bt{1,2}\("([a-z][\w.:-]*[\w])"|\bword="([\w.-]+)"|\b(?:say|run)\((?:"|\[op\], ")([a-z]+[.-][\w.-]*\w)"/g)];
        for (const [, a, b, c] of uses) { if (!((a ?? b ?? c) in fr)) { missing.push(`${name}: ${a ?? b ?? c}`); } }
    }
    assert.deepEqual(missing, []);
});

test("whether a compiler draws the blocks of a width is seen on what it writes", { skip: process.platform === "win32" && "the stand-in is a shell script" }, async () => {
    const compiler = (name, css) => {
        const path = join(work, name);
        writeFileSync(path, `#!/bin/sh\nwhile [ "$1" != "-o" ]; do shift; done\nmkdir -p "$2"\necho '${css}' > "$2/widths.css"\n`, { mode: 0o755 });
        return path;
    };
    assert.equal(await drawsWidths(compiler("draws", "@media (min-width:700px){.b{padding:2px}}"), join(work, "w1")), true);
    assert.equal(await drawsWidths(compiler("drops", ".b{padding:1px}"), join(work, "w2")), false);
    assert.equal(await drawsWidths(join(work, "no-such-program"), join(work, "w3")), false);
});

test("a real project: only the editor's own page may ask, and what is published is what was drawn", { skip: !process.env.LILY_FROG && "LILY_FROG is not set", timeout: 180000 }, async () => {
    const root = join(work, "alder-mill");
    cpSync(fileURLToPath(new URL("../exemples/alder-mill", import.meta.url)), root, { recursive: true });
    const before = readFileSync(join(root, "src/home.fletx"), "utf8");
    const s = await launch({ folder: root, frog: process.env.LILY_FROG, keychain: new Keychain({ platform: "none" }), flowStore: join(work, "flows") });
    try {
        const ask = (method, path, { body, token = s.token, origin = s.editor, type = "application/json" } = {}) =>
            fetch(`${s.editor}/api/${path}`, { method, headers: { ...(token && { authorization: `Bearer ${token}` }), ...(origin && { origin }), ...(body && { "content-type": type }) }, body: body && JSON.stringify(body) });
        assert.equal((await ask("GET", "project")).status, 200);
        assert.equal((await ask("GET", "project", { token: "" })).status, 403);
        assert.equal((await ask("GET", "project", { token: s.token.slice(1) + "x" })).status, 403);
        assert.equal((await ask("GET", "project", { origin: s.preview })).status, 403);
        const text = before.replace("Ground on Tuesday.", "Milled on Tuesday.");
        const change = { changes: [{ path: "src/home.fletx", text, revision: s.files.read("src/home.fletx").revision }] };
        assert.equal((await ask("POST", "save", { body: change, origin: "" })).status, 403);
        assert.equal((await ask("POST", "save", { body: change, type: "text/plain" })).status, 403);
        assert.equal(readFileSync(join(root, "src/home.fletx"), "utf8"), before);
        // Another site cannot reach the launcher by giving its own name to this computer.
        const named = await new Promise((done) => http.get(s.editor, { headers: { host: "example.com" } }, (r) => { r.resume(); done(r.statusCode); }));
        assert.equal(named, 403);

        const built = await (await ask("POST", "build", { body: { slot: "canvas", texts: { "src/home.fletx": text }, removed: [] } })).json();
        assert.deepEqual(built.problems.filter((p) => p.level === "error"), []);
        assert.equal(readFileSync(join(root, "src/home.fletx"), "utf8"), before, "a build writes nothing in the project");
        const page = await (await fetch(`${s.preview}/${built.id}/home.html`)).text();
        assert.match(page, /<script/);
        assert.equal((await fetch(`${s.preview}/${"0".repeat(24)}/home.html`)).status, 404);
        assert.equal((await fetch(`${s.preview}/${built.id}/..%2f..%2fproject.pad`)).status, 404);

        assert.equal((await ask("POST", "save", { body: change })).status, 200);
        assert.equal((await ask("POST", "save", { body: change })).status, 409, "the second one is about a text that is gone");
        const out = await (await ask("POST", "publish", { body: {} })).json();
        assert.match(out.folder, /[\\/]alder-mill[\\/]dist$/);
        for (const name of ["home.html", "flour.html", "visit.html"]) { assert.ok(existsSync(join(root, "dist", name)), name); }
        assert.match(readFileSync(join(root, "dist/home.js"), "utf8") + readFileSync(join(root, "dist/home.html"), "utf8"), /Milled on Tuesday/);
    } finally { await s.close(); }
});

// Tests of scripts/lily-dev.mjs: `node --test scripts/lily-dev.test.mjs`. With FROGLIGHT set to a FrogLight binary,
// also the loop against it: a site's style sheet saved, its change answered.
import test from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";
import { bytecodeOf, firstPage, hotReloadOf, isLogicSource, isSource, syncInto, tierOf, worthSaying } from "./lily-dev.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));

test("a HOTRELOAD line becomes a hotreload event, its status kept", () => {
    const line = 'HOTRELOAD {"event":"failed","kind":"reload","ms":3.5,"files":["index.html"],"error":"x"}';
    assert.deepEqual(hotReloadOf(line), { event: "hotreload", status: "failed", kind: "reload", ms: 3.5, files: ["index.html"], error: "x" });
    assert.equal(hotReloadOf("froglight: watching C:/site"), null);
    assert.equal(hotReloadOf("HOTRELOAD {broken"), null);
});

test("a #fletvm-tier line becomes a tier event: native, stale, failed", () => {
    assert.deepEqual(tierOf("#fletvm-tier 3 function(s) native from C:/c/fletvm-2-9-ab, 2412 ms after the build started"),
        { event: "tier", status: "native", functions: 3, folder: "C:/c/fletvm-2-9-ab", buildMs: 2412 });
    assert.deepEqual(tierOf("#fletvm-tier 3 function(s) native from C:/c/fletvm-2-9-ab"),
        { event: "tier", status: "native", functions: 3, folder: "C:/c/fletvm-2-9-ab", cached: true });
    assert.deepEqual(tierOf("#fletvm-tier stale build stopped after 640 ms (C:/c/fletvm-2-8-cd)"),
        { event: "tier", status: "stale", ms: 640, folder: "C:/c/fletvm-2-8-cd" });
    assert.equal(tierOf("#fletvm-tier build failed (exit 1), see C:/c/tier.log").status, "failed");
    assert.equal(tierOf("froglight: watching C:/site"), null);
});

test("the build's output and hidden folders are not sources", () => {
    const project = path.resolve("/p");
    const out = path.join(project, ".lily", "dev-site");
    assert.equal(isSource(project, out, "src/app.flet"), true);
    assert.equal(isSource(project, out, "style/site.css"), true);
    assert.equal(isSource(project, out, ".lily/dev-site/index.html"), false);
    assert.equal(isSource(project, out, ".git/index"), false);
    assert.equal(isSource(project, out, "node_modules/x/y.js"), false);
    const outside = path.resolve("/elsewhere/site");
    assert.equal(isSource(project, outside, "build/index.html"), true, "an output elsewhere leaves the project's files sources");
    assert.equal(isSource(project, path.join(project, "build"), "build/index.html"), false);
});

test("the page opened is a build's first page, else index.html", () => {
    const site = fs.mkdtempSync(path.join(os.tmpdir(), "lily-dev-page-"));
    assert.equal(firstPage(site), "index.html");
    fs.mkdirSync(path.join(site, "src"));
    fs.writeFileSync(path.join(site, "src", "tasks.html"), "");
    fs.writeFileSync(path.join(site, "src", "app.html"), "");
    assert.equal(firstPage(site), "src/app.html");
});

test("a build is copied file by file, only what changed", () => {
    const from = fs.mkdtempSync(path.join(os.tmpdir(), "lily-dev-from-"));
    const to = fs.mkdtempSync(path.join(os.tmpdir(), "lily-dev-to-"));
    fs.mkdirSync(path.join(from, "src"));
    fs.writeFileSync(path.join(from, "src", "app.html"), "<p>a</p>");
    fs.writeFileSync(path.join(from, "src", "app.css"), "p{}");
    assert.deepEqual(syncInto(from, to).sort(), ["src/app.css", "src/app.html"]);
    fs.writeFileSync(path.join(from, "src", "app.html"), "<p>a</p>");
    fs.writeFileSync(path.join(from, "src", "app.css"), "p{color:red}");
    assert.deepEqual(syncInto(from, to), ["src/app.css"], "the same bytes written again are no change");
    assert.equal(fs.readFileSync(path.join(to, "src", "app.css"), "utf8"), "p{color:red}");
});

test("--both writes the site for every browser again at each save", { skip: !process.env.UNBOUND_BROWSER && "UNBOUND_BROWSER" }, async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "lily-dev-both-"));
    const site = path.join(root, "site");
    const both = path.join(root, "public");
    fs.mkdirSync(site);
    fs.writeFileSync(path.join(site, "index.html"), '<!doctype html><title>x</title><script type="application/froglet" src="logic.flet"></script><p id="p">x</p>');
    fs.writeFileSync(path.join(site, "logic.flet"), 'include std.dom;\n\nexport fun start() { const p = document.getElementById("p"); if (p != null) { p.textContent = "y"; } }\n');
    fs.writeFileSync(path.join(site, "style.css"), "p{}");
    // (No FrogLight here: a program that waits.)
    const p = spawn(process.execPath, [path.join(here, "lily-dev.mjs"), "--site", site, "--both", both, "--froglight", path.join(root, "wait.sh")], { stdio: ["ignore", "pipe", "inherit"] });
    fs.writeFileSync(path.join(root, "wait.sh"), "#!/bin/sh\nexec sleep 30\n", { mode: 0o755 });
    try {
        const lines = readline.createInterface({ input: p.stdout })[Symbol.asyncIterator]();
        const next = async () => JSON.parse((await lines.next()).value);
        const first = await next();
        assert.deepEqual([first.event, first.status, first.both], ["build", "ok", both], JSON.stringify(first));
        for (const name of ["index.html", "logic.js", "logic.flet", "style.css", "froglet-vm.js"]) assert.ok(first.changed.includes(name), name);
        const html = fs.readFileSync(path.join(both, "index.html"), "utf8");
        assert.match(html, /<script type="module" src="logic\.js"><\/script>\s*<script type="application\/froglet" src="logic\.flet"><\/script>/);
        fs.writeFileSync(path.join(site, "style.css"), "p{color:red}");
        assert.deepEqual((await next()).changed, ["style.css"]);
    } finally {
        p.kill();
        fs.rmSync(root, { recursive: true });
    }
});

test("a Froglet page's logic goes beside its library as bytecode, rebuilt by its sources' saves", () => {
    const site = path.join(os.tmpdir(), "site");
    assert.equal(bytecodeOf(site, path.join(site, "logic.flet")), path.join(site, ".lily", "froglet", "logic.fletbc"));
    assert.equal(bytecodeOf(site, path.join(os.tmpdir(), "app", "shop.fletx")), path.join(site, ".lily", "froglet", "shop.fletbc"));
    assert.equal(isLogicSource("logic.flet"), true);
    assert.equal(isLogicSource(path.join("styles", "shop.moss")), true);
    assert.equal(isLogicSource(path.join(".lily", "froglet", "logic.flet")), false);
    assert.equal(isLogicSource("index.html"), false, "the page's markup FrogLight watches itself");
    assert.equal(isLogicSource(path.join(".lily", "froglet", "logic.fletbc")), false);
});

test("only what an agent should see is said", () => {
    assert.equal(worthSaying("scripts: ERROR: the page has scripts but no JS bridge"), true);
    assert.equal(worthSaying("console.warn: deprecated"), true);
    assert.equal(worthSaying("froglight: 13 nodes, window 800x600"), false);
    assert.equal(worthSaying('HOTRELOAD {"event":"failed","error":"x"}'), false);
});

test("the loop against FrogLight: a saved style sheet is answered", { skip: !process.env.FROGLIGHT && "FROGLIGHT names no FrogLight binary", timeout: 60_000 }, async () => {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), "lily-dev-"));
    const site = path.join(folder, "site");
    fs.mkdirSync(site);
    fs.writeFileSync(path.join(site, "index.html"), '<!DOCTYPE html><html><head><link rel="stylesheet" href="site.css"></head><body><h1>Dev</h1></body></html>');
    fs.writeFileSync(path.join(site, "site.css"), "h1 { color: green }");
    const shot = path.join(folder, "shot.bmp");
    const dev = spawn(process.execPath, [path.join(here, "lily-dev.mjs"), "--site", site, "--hidden", "--size", "640x480", "--capture", shot], {
        env: { ...process.env, LILYFRAME_CACHE: folder },
        stdio: ["ignore", "pipe", "inherit"],
    });
    const events = [];
    const waiters = [];
    readline.createInterface({ input: dev.stdout }).on("line", (l) => {
        events.push(JSON.parse(l));
        for (const w of waiters.splice(0)) w();
    });
    const until = async (pred, ms) => {
        const end = Date.now() + ms;
        while (!events.some(pred)) {
            assert.ok(Date.now() < end, `waited for an event, had ${JSON.stringify(events)}`);
            await new Promise((r) => { waiters.push(r); setTimeout(r, 200); });
        }
        return events.find(pred);
    };
    try {
        const ready = await until((e) => e.event === "ready", 20_000);
        assert.match(ready.inspector, /^ws:\/\/127\.0\.0\.1:\d+\/inspector\?token=/);
        await new Promise((r) => setTimeout(r, 1500));
        fs.writeFileSync(path.join(site, "site.css"), "h1 { color: red }");
        const reload = await until((e) => e.event === "hotreload", 15_000);
        assert.equal(reload.status, "reloaded");
        assert.equal(reload.kind, "restyle");
        assert.deepEqual(reload.files, ["site.css"]);
        assert.equal(reload.captured, true);
        assert.ok(fs.existsSync(shot));
    } finally {
        // (FrogLight with it: on Windows a kill ends node alone.)
        if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(dev.pid), "/T", "/F"]);
        else dev.kill();
    }
});

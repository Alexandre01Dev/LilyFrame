// Builds the project for the canvas, the preview and the published site, with the Froglet compiler of this machine.
//
// The canvas and the preview are built from a copy, so that the project's folder is never written and what is not
// saved yet can be seen. One build at a time; a newer request replaces the one that waits.

import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { constants, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative } from "node:path";
import { fail } from "./files.mjs";

const KEPT = 6;

/// Runs a program to its end: { code, out, err }.
export function run(program, args, { cwd, input = null, wait = 60000, env = process.env } = {}) {
    return new Promise((done) => {
        const child = spawn(program, args, { cwd, env, windowsHide: true });
        let out = "", err = "";
        const timer = setTimeout(() => child.kill("SIGKILL"), wait);
        child.stdout.on("data", (b) => { if (out.length < 4e6) { out += b; } });
        child.stderr.on("data", (b) => { if (err.length < 4e6) { err += b; } });
        child.on("error", (e) => { clearTimeout(timer); done({ code: -1, out, err: e.message }); });
        child.on("close", (code) => { clearTimeout(timer); done({ code: code ?? -1, out, err }); });
        child.stdin.on("error", () => {});
        child.stdin.end(input ?? "");
    });
}

/// The compiler's errors, each with its place: { code, message, path, line, column, help }.
export function problems(text, root) {
    const out = [];
    const lines = text.split(/\r?\n/);
    for (let i = 0; i < lines.length; i++) {
        const head = /^(error|warning) ([A-Z]+\d+): (.*)$/.exec(lines[i]);
        if (!head) { continue; }
        const found = { level: head[1], code: head[2], message: head[3], path: "", line: 0, column: 0, help: "" };
        for (let j = i + 1; j < Math.min(i + 12, lines.length) && !/^(error|warning)[ :]/.test(lines[j]); j++) {
            const at = /^\s*--> (.*):(\d+):(\d+)$/.exec(lines[j]);
            if (at && !found.path) {
                found.path = relative(root, at[1]).replaceAll("\\", "/");
                found.line = Number(at[2]);
                found.column = Number(at[3]);
            }
            const help = /^\s*= help: (.*)$/.exec(lines[j]);
            if (help) { found.help = help[1]; }
        }
        out.push(found);
    }
    return out;
}

const SYSTEMS = ["windows", "macos", "linux", "android", "ios"];
const FORMS = ["mobile", "tablet", "desktop"];

/// The self-compiled Froglet of 2026-12-21 writes a platform block under attributes no host sets
/// (`[data-lily-platform~=mobile]`); LilyFrame's hosts and the page's own runtime set `data-platform` and
/// `data-form-factor` (docs/moss.md, "Platforms"). This writes the documented selectors instead. A sheet that is
/// already right is left as it is.
export function platformSelectors(css) {
    return css
        .replace(/\[data-lily-platform~=reduced-motion\] ([^{}]*)\{([^{}]*)\}/g, "@media (prefers-reduced-motion:reduce){$1{$2}}")
        .replace(/\[data-lily-platform~=print\] ([^{}]*)\{([^{}]*)\}/g, "@media print{$1{$2}}")
        .replace(/\[data-lily-platform~=([a-z0-9]+)\]/g, (whole, name) =>
            SYSTEMS.includes(name) ? `[data-platform=${name}]` : FORMS.includes(name) ? `[data-form-factor=${name}]` : `[data-platform-version=${name}]`)
        .replaceAll("[data-lily-target=web]", "[data-platform=web]")
        .replaceAll("[data-lily-target=native]", ":where(:root):not([data-platform=web])");
}

/// Whether this Froglet draws the blocks of a style written for a width (`@medium`): the self-compiled one of 2026-12-21
/// leaves them out without a word, so one small page is built to see.
export async function drawsWidths(frog, folder) {
    mkdirSync(folder, { recursive: true });
    writeFileSync(join(folder, "widths.moss"), "breakpoints { narrow: 0px; roomy: 700px }\nstyle box { padding: 1px; @roomy { padding: 2px } }\n");
    writeFileSync(join(folder, "widths.fletx"), 'include "widths.moss" as s;\nexport fun App(): Node { return <p class={s.box}>{"-"}</p>; }\n');
    const out = join(folder, "out");
    const made = await run(frog, ["build", "--target", "web", "widths.fletx", "-o", out], { cwd: folder });
    if (made.code !== 0 || !existsSync(out)) { return false; }
    return readdirSync(out).some((name) => /\.(css|html|js)$/.test(name) && readFileSync(join(out, name), "utf8").includes("700px"));
}

function rewriteSheets(folder) {
    for (const entry of readdirSync(folder, { withFileTypes: true, recursive: true })) {
        if (!entry.isFile() || !entry.name.endsWith(".css")) { continue; }
        const path = join(entry.parentPath ?? entry.path, entry.name);
        const before = readFileSync(path, "utf8");
        const after = platformSelectors(before);
        if (after !== before) { writeFileSync(path, after); }
    }
}

/// The page runtime of the self-compiled Froglet of 2026-12-21 keeps the listeners of `onMessage` but gives no way to
/// reach them. The documented one is `froglet.message(channel, payload)` (Docs/froglet/web.md, "Hooks"): this adds it to a
/// runtime that lacks it.
export function withMessages(runtime) {
    if (runtime.includes(".message=") || !runtime.includes("message(c,p){") || !runtime.includes("const fail=x=>")) { return runtime; }
    return runtime.replace("const fail=x=>", "{const h=globalThis.froglet??={};h.message??=(c,p)=>$fl.message(c,p)}\nconst fail=x=>");
}

function completeRuntime(folder) {
    const path = join(folder, "froglet-vm.js");
    if (!existsSync(path)) { return; }
    const before = readFileSync(path, "utf8"), after = withMessages(before);
    if (after !== before) { writeFileSync(path, after); }
}

export class Compiler {
    constructor(files, frog) {
        this.files = files;
        this.frog = frog;
        this.work = mkdtempSync(join(realpathSync(tmpdir()), "lily-editor-"));
        this.builds = new Map();
        this.last = Promise.resolve();
        this.wanted = new Map();
        /// The sources of the last preview: its flows are built from the same.
        this.sources = new Map();
    }

    folders() { return this.files.folders(); }

    /// Builds with some files as the editor holds them. `slot` names what the build is for: a newer request of the same
    /// slot replaces one that has not started, which then answers `{ replaced: true }`.
    build(slot, texts, removed = []) {
        const ticket = Symbol();
        this.wanted.set(slot, ticket);
        const turn = this.last.then(() => (this.wanted.get(slot) === ticket ? this.make(texts, removed) : { replaced: true }));
        this.last = turn.catch(() => {});
        return turn;
    }

    /// Builds one module as a program of its own, every function kept: { out, problems }.
    program(path, texts, removed = []) {
        const turn = this.last.then(async () => {
            const { sources, copy } = this.copied(texts, removed);
            const out = join(this.work, randomBytes(12).toString("hex"));
            const r = await run(this.frog, ["build", "--target", "web", `${sources}/${path}`, "-o", out, "--keep-all"], { cwd: copy });
            if (r.code === 0 && existsSync(out)) { return { out, problems: [] }; }
            rmSync(out, { recursive: true, force: true });
            const found = problems(r.err + "\n" + r.out, copy);
            return { out: "", problems: found.length > 0 ? found : [{ level: "error", code: "", message: (r.err || r.out || "frog").trim().slice(0, 600), path: "", line: 0, column: 0, help: "" }] };
        });
        this.last = turn.catch(() => {});
        return turn;
    }

    /// The project as the editor holds it, in a folder of the editor's.
    copied(texts, removed) {
        const { sources } = this.folders();
        const copy = join(this.work, "project");
        rmSync(copy, { recursive: true, force: true });
        mkdirSync(join(copy, sources), { recursive: true });
        for (const f of this.files.list()) {
            if (removed.includes(f.path) || (f.path in texts)) { continue; }
            const to = join(copy, f.path);
            mkdirSync(dirname(to), { recursive: true });
            copyFileSync(this.files.place(f.path), to, constants.COPYFILE_FICLONE);
        }
        for (const [path, text] of Object.entries(texts)) {
            this.files.place(path);
            const to = join(copy, path);
            mkdirSync(dirname(to), { recursive: true });
            writeFileSync(to, text);
        }
        return { sources, copy };
    }

    async make(texts, removed) {
        const { sources, copy } = this.copied(texts, removed);
        const id = randomBytes(12).toString("hex");
        const out = join(this.work, id);
        const started = Date.now();
        const r = await run(this.frog, ["build", "--target", "web", sources, "-o", out], { cwd: copy });
        const found = problems(r.err + "\n" + r.out, copy);
        if (r.code !== 0 || !existsSync(out)) {
            rmSync(out, { recursive: true, force: true });
            if (!found.some((p) => p.level === "error")) {
                found.push({ level: "error", code: "", message: (r.err || r.out || "frog").trim().slice(0, 600), path: "", line: 0, column: 0, help: "" });
            }
            return { id: "", problems: found, time: Date.now() - started };
        }
        rewriteSheets(out);
        completeRuntime(out);
        this.builds.set(id, out);
        this.sources.set(id, { texts, removed });
        for (const [old, folder] of this.builds) {
            if (this.builds.size <= KEPT) { break; }
            this.builds.delete(old);
            this.sources.delete(old);
            rmSync(folder, { recursive: true, force: true });
        }
        return { id, problems: found, time: Date.now() - started };
    }

    /// A file of a build, or null.
    file(id, path) {
        const folder = this.builds.get(id);
        if (!folder || path.split("/").some((p) => p === "" || p.startsWith("."))) { return null; }
        const full = join(folder, path);
        return existsSync(full) && statSync(full).isFile() ? readFileSync(full) : null;
    }

    /// Builds what is saved and writes the site into the project's own folder for it. Only the files of the build are
    /// written; what else is in that folder stays, and is named in the answer.
    /// `transport`, when the project has flows, is the script that links its pages to them.
    async publish(transport = "") {
        const made = await this.build("publish", {});
        if (!made.id) { return { ...made, folder: "", files: [], others: [] }; }
        const { site } = this.folders();
        const to = this.files.within(join(this.files.root, site), site);
        const from = this.builds.get(made.id);
        const files = listed(from);
        for (const path of files) {
            mkdirSync(dirname(join(to, path)), { recursive: true });
            if (transport && path.endsWith(".html")) {
                writeFileSync(join(to, path), linked(readFileSync(join(from, path), "utf8"), "../".repeat(path.split("/").length - 1) + "flows.js"));
            } else { copyFileSync(join(from, path), join(to, path)); }
        }
        if (transport) { writeFileSync(join(to, "flows.js"), transport); files.push("flows.js"); }
        const others = listed(to).filter((p) => !files.includes(p));
        return { ...made, folder: to, files: files.map((path) => ({ path, size: statSync(join(to, path)).size })), others };
    }

    close() {
        rmSync(this.work, { recursive: true, force: true });
    }
}

/// A page with a script before every other one.
export const linked = (page, script) => page.replace(/<head>/i, (head) => `${head}\n<script src="${script}"></script>`);

function listed(folder) {
    return readdirSync(folder, { withFileTypes: true, recursive: true })
        .filter((e) => e.isFile() && !e.name.startsWith("."))
        .map((e) => relative(folder, join(e.parentPath ?? e.path, e.name)).replaceAll("\\", "/")).sort();
}

/// The compiler to use: the one asked for, else `frog` of the PATH. Answers its version, or fails.
export async function findFrog(asked) {
    const frog = asked || process.env.LILY_FROG || "frog";
    const r = await run(frog, ["--version"], { wait: 15000 });
    if (r.code !== 0) { fail(422, "no-compiler", frog); }
    return { frog, version: (r.out || r.err).trim().split("\n")[0] };
}

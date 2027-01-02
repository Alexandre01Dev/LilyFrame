// The Froglet programs that draw the site: frog compiles them (compile), and the build runs them here, in Node, on the
// document of document.mjs (load). No reader's browser runs what this file loads, but the block of code when it is edited.
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { Document, DocumentFragment, Element, HTMLTemplateElement, Node, Text, parse } from "./document.mjs";

/** Runs frog and gives what it says. The build may run several at once, so it waits for none. */
function run(frog, words, options) {
    return new Promise((done) => {
        // No cache: frog keeps it in the home folder, by the path of the file built, and a stage never has the same one twice.
        const child = spawn(frog, words, { ...options, env: { ...process.env, FROG_NO_CACHE: "1" } });
        let said = "";
        child.stdout.on("data", (text) => { said += text; });
        child.stderr.on("data", (text) => { said += text; });
        child.on("error", (error) => done({ ok: false, said: error.message }));
        child.on("close", (code) => done({ ok: code === 0, said }));
    });
}

/**
 * The folder where frog finds the programs to compile: a copy of the shell and of the page, at the same places as in Site/,
 * so that a file changed while the build runs changes nothing, and that the message of an error names a file of Site/.
 */
export class Stage {
    constructor(site, frog) {
        this.site = site;
        this.frog = frog;
        // What runs these programs reads their bytecode and froglet-vm.js (shared.mjs). A frog without the option writes that form.
        this.machine = /--no-direct-js/.test(spawnSync(frog, ["help", "build"], { encoding: "utf8" }).stdout ?? "") ? ["--no-direct-js"] : [];
        this.folder = path.join(site, ".stage", String(process.pid));
        this.count = 0;
        const clean = () => {
            fs.rmSync(this.folder, { recursive: true, force: true });
            try { fs.rmdirSync(path.dirname(this.folder)); } catch { /* another build is using it */ }
        };
        process.on("exit", clean);
        for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.exit(1));
        // What a build that was killed left behind.
        for (const old of fs.existsSync(path.dirname(this.folder)) ? fs.readdirSync(path.dirname(this.folder)) : []) {
            try { process.kill(Number(old), 0); } catch (error) { if (error.code === "ESRCH") fs.rmSync(path.join(path.dirname(this.folder), old), { recursive: true, force: true }); }
        }
        fs.mkdirSync(this.folder, { recursive: true });
        // The project without its packages: the frog written in Froglet did not always load them, so addModules puts their
        // sources in shell/, where `import frogengine.ribbit.…` finds them as modules of the project itself.
        const pad = fs.readFileSync(path.join(site, "project.pad"), "utf8");
        fs.writeFileSync(path.join(this.folder, "project.pad"), pad.replace(/^ *dependencies \{.*\r?\n/m, ""));
        fs.cpSync(path.join(site, "shell"), path.join(this.folder, "shell"), {
            recursive: true, filter: (file) => fs.statSync(file).isDirectory() || /\.(fletx?|moss|css|html)$/.test(file),
        });
    }

    file(name) { return path.join(this.folder, name); }

    write(name, text) {
        fs.mkdirSync(path.dirname(this.file(name)), { recursive: true });
        fs.writeFileSync(this.file(name), text);
    }

    /** What frog said, with the files of Site/ in place of their copies, and without what is not about the mistake. */
    message(said) {
        return said.replaceAll(this.folder + path.sep, "").replace(/^(help: Froglet's rules in one page|error: Compilation failed).*\n?/gm, "").replace(/\n{3,}/g, "\n\n").trim();
    }

    /** Compiles one page: the folder of its program, or the reason why there is none. */
    async page(name, text) {
        this.write(name, text);
        const out = this.file(`out/${++this.count}`);
        const { ok, said } = await run(this.frog, ["build", "--target", "web", this.file(name), "-o", out, ...this.machine], { cwd: this.folder });
        const program = path.join(out, path.basename(name, ".fletx"));
        if (!ok || !fs.existsSync(program + ".js")) return { why: this.message(said) || "frog wrote no page and said nothing" };
        return { program };
    }

    /** Compiles the screen of an example (app.fletx), in a project of its own: files is [{ name, text }]. */
    async screen(id, files) {
        const folder = `examples/${id}`;
        this.write(`${folder}/project.pad`, "project live { include std }\n");
        for (const { name, text } of files) this.write(`${folder}/${name}`, text);
        const out = this.file(`out/${++this.count}`);
        const { ok, said } = await run(this.frog, ["build", "--target", "web", this.file(`${folder}/app.fletx`), "-o", out, ...this.machine], { cwd: this.file(folder) });
        if (!ok || !fs.existsSync(path.join(out, "app.js"))) return { why: this.message(said) || "frog wrote no program and said nothing" };
        return { folder: out };
    }

    /**
     * Compiles a program of the shell whose functions the build, or the page, calls by their names: frog leaves out what
     * nothing calls, hence the list. frog writes the style sheets a program includes only beside an HTML page.
     */
    async shell(name, functions) {
        const folder = `programs/${name}`;
        this.write(`${folder}/index.html`, '<!doctype html><html><body><script type="application/froglet" src="main.fletx"></script></body></html>\n');
        this.write(`${folder}/main.fletx`, `import ${name}.{${functions.join(", ")}};\nexport fun start() { const kept: List<Any> = [${functions.join(", ")}]; }\n`);
        const out = this.file(`out/${name}`);
        const { ok, said } = await run(this.frog, ["build", "--target", "web", this.file(folder), "-o", out, ...this.machine], { cwd: this.folder });
        if (!ok || !fs.existsSync(path.join(out, "main.js"))) return { why: this.message(said) || "frog wrote no program and said nothing" };
        return { folder: out };
    }
}

/** Sources of another project, at one commit whatever its clone has checked out, as modules of the stage's shell/: folders
 *  says where each folder of the clone goes. */
export function addModules(stage, clone, commit, folders) {
    for (const [from, to] of Object.entries(folders)) {
        const folder = stage.file(`shell/${to}`);
        fs.mkdirSync(folder, { recursive: true });
        const archive = spawnSync("git", ["-C", clone, "archive", "--format=tar", `${commit}:${from}`], { maxBuffer: 64 << 20 });
        const unpacked = spawnSync("tar", ["-xf", "-", "-C", folder], { input: archive.stdout });
        if (archive.status !== 0 || unpacked.status !== 0) throw new Error(`cannot take ${from} from ${clone}\n${archive.stderr}${unpacked.stderr}`);
    }
}

/** The files of shell/ that a source needs, itself left out: what it imports and includes, and what those do. */
export function neededBy(shell, text, folder = shell, found = new Map()) {
    const names = [
        ...[...text.matchAll(/^\s*(?:import|include)\s+([\w.]+)/gm)].flatMap(([, module]) => [".flet", ".fletx"].map((kind) => path.join(shell, ...module.replace(/\.$/, "").split(".")) + kind)),
        ...[...text.matchAll(/^\s*include\s+"([^"]+)"/gm)].map(([, file]) => path.join(folder, file)),
    ];
    for (const file of names) {
        if (found.has(file) || !fs.existsSync(file)) continue;
        const source = fs.readFileSync(file, "utf8");
        found.set(file, source);
        if (/\.fletx?$/.test(file)) neededBy(shell, source, path.dirname(file), found);
    }
    return found;
}

// ---- Running a program

const describe = (error) => {
    const value = error?.v ?? error;
    return value?.e === 1 ? `${value.c}: ${value.m}` : value?.message ?? String(value);
};

/**
 * Loads what frog wrote (its templates in the .html, its module in the .js) on a document of its own. The program sees the
 * globals of a browser only while it runs; a timer never fires, and is counted with the listeners in document.wants.
 */
export async function load(file) {
    const document = new Document();
    const html = fs.readFileSync(fs.existsSync(file + ".html") ? file + ".html" : path.join(path.dirname(file), "index.html"), "utf8");
    const from = html.indexOf("<!--fletx-templates-->");
    if (from >= 0) {
        const templates = parse(html.slice(from, html.indexOf("<!--/fletx-templates-->")), document);
        for (const template of templates.children) document.templates.set(template.id, template);
    }
    const later = (what) => () => { document.wants.add(what); return 0; };
    const browser = {
        document, window: document, Node, Element, Text, Document, DocumentFragment, HTMLTemplateElement,
        setTimeout: later("a timer"), setInterval: later("a timer"), requestAnimationFrame: later("an animation"),
    };
    const inBrowser = async (work) => {
        const before = Object.fromEntries(Object.keys(browser).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]));
        const { error, log } = console;
        for (const [name, value] of Object.entries(browser)) Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
        console.error = console.log = () => {};
        try {
            return await work();
        } catch (problem) {
            throw new Error(describe(problem));
        } finally {
            Object.assign(console, { error, log });
            for (const [name, value] of Object.entries(before)) {
                if (value) Object.defineProperty(globalThis, name, value);
                else delete globalThis[name];
            }
        }
    };
    const program = await alone(() => inBrowser(() => import(pathToFileURL(file + ".js").href)));
    return { document, call: (name, ...values) => alone(() => inBrowser(() => program.call(name, ...values))) };
}

// Programs run one at a time: they share the globals of this process.
let last = Promise.resolve();
function alone(work) {
    const turn = last.then(work);
    last = turn.catch(() => {});
    return turn;
}

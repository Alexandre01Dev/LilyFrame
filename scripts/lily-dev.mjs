#!/usr/bin/env node
// lily dev: the edit-and-look loop of a LilyFrame site or app, for a person and for an agent (docs/froglight.md,
// "Hot reload"). FrogLight shows the page and brings each save up in its window (--watch); this script builds the app
// again when its sources change, and says what happened as one JSON object per line on stdout:
//
//   {"event":"ready","site":…,"page":…,"inspector":"ws://127.0.0.1:…","capture":…}
//   {"event":"build","status":"ok"|"failed","ms":…,"changed":[…],"output":[…]}   (with --project)
//   {"event":"hotreload","status":"reloaded"|"failed","kind":…,"ms":…,"files":[…],…} (FrogLight's HOTRELOAD)
//   {"event":"log","line":…}                                                     (FrogLight's errors and warnings)
//   {"event":"exit","code":…}
//
//   node scripts/lily-dev.mjs --site <folder> [--page index.html]
//   node scripts/lily-dev.mjs --project <folder> [--out <folder>] [--frog <frog>] [--moss-classes atomic]
//   options: [--froglight <exe>] [--size 1100x760] [--capture <shot.bmp>] [--hidden] [--app] [--verbose]
//
// --site: a folder FrogLight opens as it is. --project: a Froglet project, built with `frog build --target web` at the
// start and after each change of its files, into a folder of its own; then only the files whose bytes changed are
// copied into <out> (default <project>/.lily/dev-site), which FrogLight watches: a style sheet changed in the sources
// still keeps the page's state, and FrogLight never sees a build half written. The inspector's endpoint is always on (--inspect-port 0): its address is in `ready`, and the MCP bridge
// (scripts/inspector-mcp.py) finds it, `inspect_hot_reload` waiting for each change. Node only, no package.

import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const argv = process.argv.slice(2);
const arg = (name, fallback) => {
    const i = argv.indexOf(name);
    return i >= 0 && i + 1 < argv.length ? argv[i + 1] : fallback;
};
const flag = (name) => argv.includes(name);

export function say(event) {
    process.stdout.write(JSON.stringify(event) + "\n");
}

/// frog: --frog, else FROG, else the one frog setup installs (~/.frog/bin, which has `build --target web`), else
/// the PATH's.
export function findFrog(given = arg("--frog", process.env.FROG)) {
    if (given) return given;
    const exe = process.platform === "win32" ? "frog.exe" : "frog";
    const installed = path.join(os.homedir(), ".frog", "bin", exe);
    return fs.existsSync(installed) ? installed : exe;
}

/// FrogLight: --froglight, else FROGLIGHT, else the one frog installs (~/.frog/bin), else the PATH's.
export function findFroglight(given = arg("--froglight", process.env.FROGLIGHT)) {
    if (given) return given;
    const exe = process.platform === "win32" ? "froglight.exe" : "froglight";
    const installed = path.join(os.homedir(), ".frog", "bin", exe);
    return fs.existsSync(installed) ? installed : exe;
}

/// A HOTRELOAD line of FrogLight's as the event this script says; null for any other line.
export function hotReloadOf(line) {
    const at = line.indexOf("HOTRELOAD {");
    if (at < 0) return null;
    try {
        const report = JSON.parse(line.slice(at + "HOTRELOAD ".length));
        const { event: status, ...rest } = report;
        return { event: "hotreload", status, ...rest };
    } catch {
        return null;
    }
}

/// Whether a line of FrogLight's says something an agent should see: an error, a warning, a panic, the page's console.
export function worthSaying(line) {
    return /error|warn|panic|refused|console|not opened|cannot/i.test(line) && !/HOTRELOAD/.test(line);
}

/// The project's files whose change asks for a build: not the build's output, nor the hidden or generated folders.
export function isSource(project, out, file) {
    const full = path.resolve(project, file);
    const rel = path.relative(out, full);
    if (!rel.startsWith("..") && !path.isAbsolute(rel)) return false;
    return !file.split(/[\\/]/).some((part) => part.startsWith(".") || ["node_modules", "target", "bin", "obj"].includes(part));
}

/// Copies into `to` the files of `from` whose bytes differ there; answers their paths (`/`), relative.
export function syncInto(from, to) {
    const changed = [];
    const walk = (rel) => {
        for (const e of fs.readdirSync(path.join(from, rel), { withFileTypes: true })) {
            const r = path.join(rel, e.name);
            if (e.isDirectory()) {
                walk(r);
                continue;
            }
            const bytes = fs.readFileSync(path.join(from, r));
            const target = path.join(to, r);
            let same = false;
            try {
                same = fs.readFileSync(target).equals(bytes);
            } catch {}
            if (!same) {
                fs.mkdirSync(path.dirname(target), { recursive: true });
                fs.writeFileSync(target, bytes);
                changed.push(r.split(path.sep).join("/"));
            }
        }
    };
    walk("");
    return changed;
}

export function firstPage(site) {
    const src = path.join(site, "src");
    const pages = fs.existsSync(src) ? fs.readdirSync(src).filter((f) => f.endsWith(".html")).sort() : [];
    return pages.length ? `src/${pages[0]}` : "index.html";
}

function run(command, args, options) {
    return new Promise((resolve) => {
        const started = Date.now();
        const p = spawn(command, args, { ...options, shell: false });
        const lines = [];
        const keep = (d) => {
            for (const l of String(d).split(/\r?\n/)) if (l.trim()) lines.push(l);
            if (lines.length > 200) lines.splice(0, lines.length - 200);
        };
        p.stdout.on("data", keep);
        p.stderr.on("data", keep);
        p.on("error", (e) => resolve({ code: -1, ms: Date.now() - started, lines: [String(e.message)] }));
        p.on("close", (code) => resolve({ code, ms: Date.now() - started, lines }));
    });
}

async function main() {
    const siteArg = arg("--site");
    const projectArg = arg("--project");
    if (!siteArg === !projectArg) {
        process.stderr.write("lily dev: give --site <folder> or --project <folder> (one of them)\n");
        process.exit(2);
    }
    const project = projectArg && path.resolve(projectArg);
    const site = siteArg ? path.resolve(siteArg) : path.resolve(arg("--out", path.join(project, ".lily", "dev-site")));
    const frog = findFrog();
    // The build's own folder: never the one FrogLight watches.
    const staging = path.join(os.tmpdir(), `lily-dev-build-${process.pid}`);

    let building = null;
    let again = false;
    const build = async () => {
        if (building) {
            again = true;
            return building;
        }
        building = (async () => {
            do {
                again = false;
                fs.mkdirSync(staging, { recursive: true });
                // Stable MOSS classes (frog --moss-classes, docs/moss.md "Classes"): a value edited in a .moss changes
                // the CSS alone, and FrogLight restyles the page instead of reloading it. A frog without it ignores it.
                const env = { ...process.env, FROGLET_MOSS_CLASSES: arg("--moss-classes", "stable") };
                const r = await run(frog, ["build", "--target", "web", "-o", staging], { cwd: project, env });
                const ok = r.code === 0;
                const changed = ok ? syncInto(staging, site) : [];
                say({ event: "build", status: ok ? "ok" : "failed", ms: r.ms, changed, output: r.lines.slice(-30) });
            } while (again);
        })();
        await building;
        building = null;
    };

    if (project) {
        await build();
        let timer = null;
        fs.watch(project, { recursive: true }, (_, file) => {
            if (!file || !isSource(project, site, String(file))) return;
            clearTimeout(timer);
            timer = setTimeout(build, 80);
        });
    }

    // The page: --page, else a build's first page (src/*.html, as the Studio's Run opens it), else index.html.
    const page = arg("--page") ?? firstPage(site);
    const capture = arg("--capture", path.join(os.tmpdir(), `lily-dev-${process.pid}.bmp`));
    const args = ["--site", site, "--page", page, "--watch-capture", capture, "--inspect-port", "0", "--size", arg("--size", "1100x760")];
    if (flag("--hidden")) args.push("--hidden");
    if (flag("--app")) args.push("--app");
    // (Not run in the site: the engine writes its log where it runs.)
    const froglight = spawn(findFroglight(), args, { cwd: os.tmpdir(), stdio: ["ignore", "pipe", "pipe"] });
    let readySaid = false;
    const verbose = flag("--verbose");
    const onLine = (line) => {
        const reload = hotReloadOf(line);
        if (reload) return say(reload);
        const agents = line.match(/agents at (ws:\/\/\S+)/);
        if (agents && !readySaid) {
            readySaid = true;
            return say({ event: "ready", site, page, inspector: agents[1], capture });
        }
        if (verbose || worthSaying(line)) say({ event: "log", line });
    };
    readline.createInterface({ input: froglight.stdout }).on("line", onLine);
    readline.createInterface({ input: froglight.stderr }).on("line", onLine);
    froglight.on("error", (e) => {
        say({ event: "exit", code: -1, error: `FrogLight did not start: ${e.message}` });
        process.exit(1);
    });
    froglight.on("close", (code) => {
        say({ event: "exit", code });
        process.exit(code ?? 0);
    });
    const stop = () => froglight.kill();
    process.on("SIGINT", stop);
    process.on("SIGTERM", stop);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    main();
}

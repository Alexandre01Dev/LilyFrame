#!/usr/bin/env node
// lily dev: the edit-and-look loop of a LilyFrame site or app, for a person and for an agent (docs/froglight.md,
// "Hot reload"). FrogLight shows the page and brings each save up in its window (--watch); this script builds the app
// again when its sources change, and says what happened as one JSON object per line on stdout:
//
//   {"event":"ready","site":…,"page":…,"inspector":"ws://127.0.0.1:…","capture":…}
//   {"event":"build","status":"ok"|"failed","ms":…,"changed":[…],"output":[…]}   (with --project)
//   {"event":"hotreload","status":"reloaded"|"failed","kind":…,"ms":…,"files":[…],…} (FrogLight's HOTRELOAD)
//   {"event":"tier","status":"native"|"stale"|"failed"|…,…}                       (with --logic: FletVm's native tier)
//   {"event":"log","line":…}                                                     (FrogLight's errors and warnings)
//   {"event":"exit","code":…}
//
//   node scripts/lily-dev.mjs --site <folder> [--page index.html]
//   node scripts/lily-dev.mjs --site <folder> --logic <logic.flet> --fletvm <fletvm_page library>
//   node scripts/lily-dev.mjs --project <folder> [--out <folder>] [--frog <frog>] [--moss-classes atomic]
//   node scripts/lily-dev.mjs --site <folder> --both <folder> [--unbound <unbound-browser>]
//   options: [--froglight <exe>] [--size 1100x760] [--capture <shot.bmp>] [--hidden] [--app] [--verbose]
//
// --site: a folder FrogLight opens as it is. --project: a Froglet project, built with `frog build --target web` at the
// start and after each change of its files, into a folder of its own; then only the files whose bytes changed are
// copied into <out> (default <project>/.lily/dev-site), which FrogLight watches: a style sheet changed in the sources
// still keeps the page's state, and FrogLight never sees a build half written. --logic: a native Froglet page's logic,
// built as bytecode (`frog build --bytecode`) into <site>/.lily/froglet at the start and after each save of a .flet,
// .fletx or .moss file of its folder; FrogLight runs it on FletVm (--fletvm, else FLETVM_PAGE, granted froglet-native)
// and reloads the page with each build. FletVm compiles the bytecode's pure Int/Float/Bool functions to a library in
// the background with the same frog (FLETVM_FROG), and moves their calls there once it is built, the page still
// running: a `tier` event says when (`native`, with `functions` and `buildMs`), or that a newer build made one
// `stale`. The inspector's endpoint is always on (--inspect-port 0): its address is in `ready`, and the MCP bridge
// (scripts/inspector-mcp.py) finds it, `inspect_hot_reload` waiting for each change. Node only, no package.
//
// --both, with --site: the site written for a server too, at the start and after each change of its files, each page
// naming its logic twice: the JavaScript frog makes of its .flet, for the browsers, and the .flet itself, which
// unbound-browser runs on FletVm in place of the JavaScript (`unbound-browser --double`, whose `build` events have
// `"both"`: the folder).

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

/// unbound-browser, whose --double writes both versions of a site: --unbound, else UNBOUND_BROWSER, else the one its
/// install puts in ~/.frog/bin, else the PATH's.
export function findUnbound(given = arg("--unbound", process.env.UNBOUND_BROWSER)) {
    if (given) return given;
    const installed = path.join(os.homedir(), ".frog", "bin", "unbound-browser");
    return fs.existsSync(installed) ? installed : "unbound-browser";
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

/// A `#fletvm-tier` line of FletVm's native tier (FLETVM_TIER_VERBOSE) as a `tier` event: `native` when the page's
/// functions moved to their library (`functions`, and `buildMs` from the build's start, or `cached`), `stale` when a
/// newer bytecode stopped the build, `failed`, else `info` with the line.
export function tierOf(line) {
    const at = line.indexOf("#fletvm-tier ");
    if (at < 0) return null;
    const text = line.slice(at + "#fletvm-tier ".length).trim();
    let m = text.match(/^(\d+) function\(s\) native from (.+?)(?:, (\d+) ms after the build started)?$/);
    if (m) {
        const event = { event: "tier", status: "native", functions: Number(m[1]), folder: m[2] };
        return m[3] === undefined ? { ...event, cached: true } : { ...event, buildMs: Number(m[3]) };
    }
    m = text.match(/^stale build stopped after (\d+) ms \((.+)\)$/);
    if (m) return { event: "tier", status: "stale", ms: Number(m[1]), folder: m[2] };
    if (/failed|could not start|refused/.test(text)) return { event: "tier", status: "failed", line: text };
    if (/^no function leaves/.test(text)) return { event: "tier", status: "none", line: text };
    return { event: "tier", status: "info", line: text };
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

/// Where a native Froglet page's logic goes as bytecode, which FrogLight runs on FletVm (--fletvm): beside its library,
/// `<site>/.lily/froglet/<name>.fletbc` (docs/froglight.md, "Hot reload").
export function bytecodeOf(site, logic) {
    return path.join(site, ".lily", "froglet", path.basename(logic).replace(/\.fletx?$/, "") + ".fletbc");
}

/// Whether a save in the logic's folder asks for its bytecode again: Froglet sources, not a hidden folder's.
export function isLogicSource(file) {
    return /\.(flet|fletx|moss)$/.test(file) && !file.split(/[\\/]/).some((part) => part.startsWith("."));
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
    // --logic, a native Froglet page's (with --site): its logic built as bytecode into the site at the start and after
    // each save of its sources; FrogLight runs it on FletVm's page runner (--fletvm, else FLETVM_PAGE) and reloads the
    // page with each new build, no native code compiled.
    const fletvm = arg("--fletvm", process.env.FLETVM_PAGE);
    const logic = arg("--logic") && path.resolve(arg("--logic"));
    if (logic && (!siteArg || !fletvm)) {
        process.stderr.write("lily dev: --logic goes with --site, and runs on FletVm: give --fletvm <fletvm_page library> (or FLETVM_PAGE)\n");
        process.exit(2);
    }
    const bytecode = logic && bytecodeOf(site, logic);
    const both = arg("--both") && path.resolve(arg("--both"));
    if (both && !siteArg) {
        process.stderr.write("lily dev: --both goes with --site\n");
        process.exit(2);
    }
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
                let r, changed;
                if (both) {
                    r = await run(findUnbound(), ["--double", site, "-o", staging], { env: { UNBOUND_FROG: frog, ...env } });
                    changed = r.code === 0 ? syncInto(staging, both) : [];
                    say({ event: "build", both, status: r.code === 0 ? "ok" : "failed", ms: r.ms, changed, output: r.lines.slice(-30) });
                }
                if (!logic && !project) continue;
                if (logic) {
                    // (frog writes the bytecode beside and moves it over: FrogLight never reads half of it.)
                    const before = fs.existsSync(bytecode) ? fs.readFileSync(bytecode) : null;
                    r = await run(frog, ["build", "--bytecode", logic, "-o", bytecode], { cwd: path.dirname(logic), env });
                    const same = r.code === 0 && before !== null && fs.readFileSync(bytecode).equals(before);
                    changed = r.code === 0 && !same ? [path.relative(site, bytecode).split(path.sep).join("/")] : [];
                } else {
                    r = await run(frog, ["build", "--target", "web", "-o", staging], { cwd: project, env });
                    changed = r.code === 0 ? syncInto(staging, site) : [];
                }
                const ok = r.code === 0;
                say({ event: "build", status: ok ? "ok" : "failed", ms: r.ms, changed, output: r.lines.slice(-30) });
            } while (again);
        })();
        await building;
        building = null;
    };

    if (project || logic || both) {
        await build();
        let timer = null;
        const folder = project ?? (both ? site : path.dirname(logic));
        const asks = (file) => (project ? isSource(project, site, file) : both ? isSource(site, both, file) : isLogicSource(file));
        fs.watch(folder, { recursive: true }, (_, file) => {
            if (!file || !asks(String(file))) return;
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
    // (The page's logic is the user's own, run from its site: granted as a native Froglet page's library is.)
    if (fletvm) args.push("--fletvm", fletvm, "--grant", "froglet-native");
    // (Not run in the site: the engine writes its log where it runs.)
    // (FletVm's native tier builds the page's library with the frog that built its bytecode, and says what it did.)
    const env = fletvm
        ? { ...process.env, FLETVM_FROG: process.env.FLETVM_FROG ?? frog, FLETVM_TIER_VERBOSE: process.env.FLETVM_TIER_VERBOSE ?? "1" }
        : process.env;
    const froglight = spawn(findFroglight(), args, { cwd: os.tmpdir(), env, stdio: ["ignore", "pipe", "pipe"] });
    let readySaid = false;
    const verbose = flag("--verbose");
    const onLine = (line) => {
        const reload = hotReloadOf(line);
        if (reload) return say(reload);
        const tier = tierOf(line);
        if (tier) return say(tier);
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

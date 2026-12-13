// Start the two local services for a trusted project. Only built web assets go in the public directory.
import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import path from "node:path";
import os from "node:os";
import { once } from "node:events";
import { createInterface } from "node:readline";

const [root, studio, kassina, executable, frog = "frog"] = process.argv.slice(2);
if (!executable) {
    console.error("Usage: node with-kassina.mjs PROJECT STUDIO_SITE KASSINA_SITE KASSINA_CORE [FROG]");
    process.exit(2);
}

const project = path.resolve(root);
const core = path.resolve(executable);
const children = new Set();
let stopping = false;

function stop(code) {
    if (stopping) return;
    stopping = true;
    process.exitCode = code;
    for (const child of children) child.kill();
}

function start(exe, args, env) {
    const child = spawn(exe, args, { env, windowsHide: true, stdio: ["ignore", "pipe", "inherit"] });
    children.add(child);
    child.once("error", err => {
        console.error(err.message);
        stop(1);
    });
    child.once("exit", () => {
        children.delete(child);
        stop(1);
    });
    return child;
}

async function launch() {
    await Promise.all([
        path.join(project, "project.pad"), path.join(project, "spec"),
        path.join(studio, "src", "studio.html"), path.join(studio, "src", "test-proposals.js"),
        path.join(kassina, "embed.html"), core
    ].map(file => fs.access(file)));

    const dist = await fs.mkdtemp(path.join(os.tmpdir(), "studio-kassina-"));
    await fs.cp(kassina, dist, { recursive: true, errorOnExist: true, force: false });
    await fs.cp(studio, path.join(dist, "studio"), { recursive: true, errorOnExist: true, force: false });
    console.log("Web assets", dist);
    const runner = start(process.execPath, [path.join(import.meta.dirname, "lily-run.mjs"),
        "--projet", project, "--frog", frog], process.env);
    const ready = await Promise.race([once(runner.stdout, "data").then(() => true),
        once(runner, "exit").then(() => false)]);
    if (!ready || stopping) return;
    runner.stdout.resume();

    const server = start(core, ["view", project, "--port", "8766", "--no-window"],
        { ...process.env, FROGSPAWN_VIEW_DIST: dist });
    const output = createInterface({ input: server.stdout });
    for await (const line of output) {
        const match = line.match(/http:\/\/127\.0\.0\.1:8766\/(#token=[\w-]{43})$/);
        if (!match) continue;
        // As in frogspawn view, print the local session link only to its owner's terminal.
        console.log("Open this private link locally. Keep this terminal open. Ctrl+C stops both services.");
        console.log("http://127.0.0.1:8766/studio/src/studio.html" + match[1]);
    }
}
process.on("SIGINT", () => stop(0));
process.on("SIGTERM", () => stop(0));
launch().catch(error => {
    console.error(error.message);
    stop(1);
});

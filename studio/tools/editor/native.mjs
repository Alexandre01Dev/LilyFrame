// A page of a build as LilyFrame's own engine draws it: FrogLight opens the built site in a hidden window at the size
// and with the platform asked for, writes a picture and ends. This is what an application built for that platform
// draws, where the canvas shows what a browser draws.

import { existsSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { randomBytes } from "node:crypto";
import { run } from "./compile.mjs";
import { fail } from "./files.mjs";

const PLATFORMS = ["windows", "macos", "linux", "android", "ios"];
const FORMS = ["mobile", "tablet", "desktop"];

export function findEngine(asked) {
    const beside = fileURLToPath(new URL("../../../native/froglight/target/release/froglight", import.meta.url));
    return [asked, process.env.LILY_FROGLIGHT, beside, beside + ".exe"].find((p) => p && existsSync(p)) ?? "";
}

export async function nativePicture(engine, compiler, { build, page, width, height, platform, form }) {
    if (!engine) { fail(404, "no-engine"); }
    const site = compiler.builds.get(build) ?? fail(404, "no-build");
    const size = (n) => Number.isInteger(n) && n >= 200 && n <= 4096;
    if (!/^[\w-]+(\/[\w-]+)*\.html$/.test(page) || !size(width) || !size(height) || !PLATFORMS.includes(platform) || !FORMS.includes(form)) { fail(400, "bad-request"); }
    const picture = join(compiler.work, `${randomBytes(8).toString("hex")}.bmp`);
    const r = await run(engine, ["--site", site, "--page", page, "--size", `${width}x${height}`, "--device", form, "--platform", platform, "--capture", picture, "--frames", "3"], { cwd: compiler.work, wait: 30000 });
    if (!existsSync(picture)) { fail(502, "engine-failed", (r.err + r.out).trim().split("\n").slice(-1)[0].slice(0, 300)); }
    const bytes = readFileSync(picture);
    rmSync(picture, { force: true });
    return bytes;
}

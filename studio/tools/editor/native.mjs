// A page of a build as LilyFrame's own engine draws it: FrogLight opens the built site in a hidden window at the size
// and with the platform asked for, writes a picture and ends. This is what an application built for that platform
// draws, where the canvas shows what a browser draws. A frame of the web is drawn as an application of this computer.

import { existsSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { randomBytes } from "node:crypto";
import { crc32, deflateSync } from "node:zlib";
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
    if (!/^[\w-]+(\/[\w-]+)*\.html$/.test(page) || !size(width) || !size(height) || (platform !== "web" && !PLATFORMS.includes(platform)) || !FORMS.includes(form)) { fail(400, "bad-request"); }
    const picture = join(compiler.work, `${randomBytes(8).toString("hex")}.bmp`);
    const r = await run(engine, ["--site", site, "--page", page, "--size", `${width}x${height}`, "--device", form, ...(platform === "web" ? [] : ["--platform", platform]), "--capture", picture, "--frames", "3"], { cwd: compiler.work, wait: 30000 });
    if (!existsSync(picture)) { fail(502, "engine-failed", (r.err + r.out).trim().split("\n").slice(-1)[0].slice(0, 300)); }
    const bytes = readFileSync(picture);
    rmSync(picture, { force: true });
    return pngOf(bytes);
}

/// The engine writes plain bitmaps, some twelve megabytes for a page: the same picture, packed.
export function pngOf(bmp) {
    const [from, width, tall, bits] = [bmp.readUInt32LE(10), bmp.readInt32LE(18), bmp.readInt32LE(22), bmp.readUInt16LE(28)];
    if (bmp.toString("latin1", 0, 2) !== "BM" || (bits !== 24 && bits !== 32)) { fail(502, "engine-failed", "bitmap"); }
    const height = Math.abs(tall), step = bits / 8, line = Math.ceil(width * step / 4) * 4;
    const rows = Buffer.alloc(height * (1 + width * 3));
    for (let y = 0; y < height; y++) {
        let at = from + (tall > 0 ? height - 1 - y : y) * line;
        let to = y * (1 + width * 3) + 1;
        for (let x = 0; x < width; x++, at += step, to += 3) {
            rows[to] = bmp[at + 2];
            rows[to + 1] = bmp[at + 1];
            rows[to + 2] = bmp[at];
        }
    }
    const part = (name, data) => {
        const out = Buffer.alloc(12 + data.length);
        out.writeUInt32BE(data.length, 0);
        out.write(name, 4, "latin1");
        data.copy(out, 8);
        out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length);
        return out;
    };
    const head = Buffer.alloc(13);
    head.writeUInt32BE(width, 0);
    head.writeUInt32BE(height, 4);
    head.set([8, 2, 0, 0, 0], 8);
    return Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), part("IHDR", head), part("IDAT", deflateSync(rows, { level: 4 })), part("IEND", Buffer.alloc(0))]);
}

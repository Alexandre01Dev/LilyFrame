// The files of the open project, read and written for the editor.
//
// A path is always relative to the project, with forward slashes. Reading stays inside the folder, links included.
// Writing takes the revision the editor last saw of each file: when one of them changed on the disk meanwhile, nothing
// is written and the editor is told which. A file is replaced as a whole, through a temporary file beside it.

import { createHash, randomBytes } from "node:crypto";
import { closeSync, existsSync, fsyncSync, lstatSync, mkdirSync, openSync, readFileSync, readdirSync, realpathSync,
    renameSync, rmSync, statSync, unlinkSync, writeFileSync } from "node:fs";
import { dirname, extname, join, sep } from "node:path";

export function fail(status, code, detail = "") {
    throw Object.assign(new Error(detail ? `${code}: ${detail}` : code), { status, code, detail });
}

const TEXTS = new Set([".flet", ".fletx", ".moss", ".html", ".css", ".js", ".json", ".toml", ".pad", ".md", ".sql", ".txt", ".redis", ".svg"]);
/// What the editor itself changes. The rest is shown, never written.
const WRITTEN = new Set([".flet", ".fletx", ".moss", ".html", ".json", ".toml", ".pad"]);
const PICTURES = new Set([".png", ".jpg", ".jpeg", ".webp", ".gif", ".avif", ".svg"]);
const SKIPPED = new Set(["node_modules", "dist", "out", "target", "bin", "obj"]);
const LARGEST_TEXT = 1024 * 1024;
const LARGEST_PICTURE = 12 * 1024 * 1024;
const MOST_FILES = 2000;

export const revisionOf = (bytes) => createHash("sha256").update(bytes).digest("hex").slice(0, 24);

export class ProjectFiles {
    constructor(folder) {
        if (!existsSync(folder) || !statSync(folder).isDirectory()) { fail(404, "no-project", folder); }
        this.root = realpathSync(folder);
        if (!existsSync(join(this.root, "project.pad"))) { fail(422, "not-a-project", folder); }
    }

    /// The folder the project keeps its modules in, and the one its site is published to (project.pad). A name that
    /// leaves the project or hides is not taken.
    folders() {
        const pad = readFileSync(join(this.root, "project.pad"), "utf8");
        const word = (name, otherwise) => {
            const said = new RegExp(`^\\s*${name}\\s*=\\s*"([^"]+)"`, "m").exec(pad)?.[1] ?? otherwise;
            return said.split(/[\\/]/).some((p) => p === "" || p.startsWith(".")) ? otherwise : said;
        };
        const sources = word("sources", "src"), site = word("site", "dist");
        return { sources, site: (sources + "/").startsWith(site + "/") ? "dist" : site };
    }

    /// Where the site is published, and the server beside it: what the Studio wrote itself is no source.
    published() {
        const { site } = this.folders();
        return [site, `${site}-server`];
    }

    /// The place of `path` on the disk, checked: inside the project, no hidden folder, no link that leaves it.
    place(path) {
        if (typeof path !== "string" || path === "" || path.length > 300 || /[\\\0-\x1f\x7f:*?"<>|]/.test(path)) { fail(400, "bad-path", String(path)); }
        const parts = path.split("/");
        if (parts.some((p) => p === "" || p === "." || p === ".." || p.startsWith(".")) || SKIPPED.has(parts[0]) || this.published().some((p) => (path + "/").startsWith(p + "/"))) { fail(400, "bad-path", path); }
        return this.within(join(this.root, ...parts), path);
    }

    /// `full`, when no link of its folders leaves the project.
    within(full, path) {
        let above = full;
        while (!existsSync(above)) { above = dirname(above); }
        const real = realpathSync(above);
        if (real !== this.root && !real.startsWith(this.root + sep)) { fail(400, "bad-path", path); }
        return full;
    }

    /// Every file of the project the editor may show: { path, kind: "text" | "picture" | "other", size }.
    list() {
        const out = [], published = this.published();
        const walk = (folder, prefix, depth) => {
            for (const entry of readdirSync(folder, { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1))) {
                if (entry.name.startsWith(".") || out.length >= MOST_FILES) { continue; }
                const path = prefix + entry.name;
                if (entry.isDirectory()) {
                    if (!SKIPPED.has(entry.name) && !published.includes(path) && depth < 12) { walk(join(folder, entry.name), path + "/", depth + 1); }
                } else if (entry.isFile()) {
                    const extension = extname(entry.name).toLowerCase();
                    const size = statSync(join(folder, entry.name)).size;
                    const kind = PICTURES.has(extension) ? "picture" : TEXTS.has(extension) && size <= LARGEST_TEXT ? "text" : "other";
                    out.push({ path, kind, size });
                }
            }
        };
        walk(this.root, "", 0);
        return out;
    }

    read(path) {
        const full = this.place(path);
        if (!existsSync(full) || !lstatSync(full).isFile()) { fail(404, "no-file", path); }
        const bytes = readFileSync(full);
        if (bytes.length > LARGEST_TEXT) { fail(413, "too-large", path); }
        return { path, text: bytes.toString("utf8"), revision: revisionOf(bytes) };
    }

    /// The source files the editor works on, with their text.
    sources() {
        return this.list().filter((f) => f.kind === "text" && !f.path.endsWith(".svg")).map((f) => this.read(f.path));
    }

    revision(path) {
        const full = this.place(path);
        return existsSync(full) ? revisionOf(readFileSync(full)) : "";
    }

    /// Writes changes: [{ path, text (null removes), revision ("" for a new file) }]. All of them or none.
    save(changes) {
        if (!Array.isArray(changes) || changes.length === 0 || changes.length > 200) { fail(400, "bad-change"); }
        const stale = [];
        for (const c of changes) {
            if (!c || (c.text !== null && typeof c.text !== "string") || typeof c.revision !== "string") { fail(400, "bad-change"); }
            if (!WRITTEN.has(extname(this.place(c.path))) && !/^spec\/[^/]+\.md$/.test(c.path)) { fail(400, "not-written-here", c.path); }
            if (c.text !== null && Buffer.byteLength(c.text) > LARGEST_TEXT) { fail(413, "too-large", c.path); }
            if (this.revision(c.path) !== c.revision) { stale.push(c.path); }
        }
        if (stale.length > 0) { throw Object.assign(new Error("changed-outside"), { status: 409, code: "changed-outside", detail: stale.join("\n") }); }
        const written = [];
        const kept = [];
        try {
            for (const c of changes) {
                const full = this.place(c.path);
                kept.push({ full, bytes: existsSync(full) ? readFileSync(full) : null });
                if (c.text === null) { unlinkSync(full); } else { replace(full, c.text); }
                written.push({ path: c.path, revision: c.text === null ? "" : revisionOf(Buffer.from(c.text)) });
            }
        } catch (e) {
            for (const k of kept.reverse()) {
                if (k.bytes === null) { rmSync(k.full, { force: true }); } else { writeFileSync(k.full, k.bytes); }
            }
            fail(500, "not-saved", e.code || "");
        }
        return written;
    }

    /// Adds a picture the user chose: into `folder`, under a free name made from its own.
    addPicture(folder, name, bytes) {
        const extension = extname(name).toLowerCase();
        if (!PICTURES.has(extension) || extension === ".svg") { fail(400, "not-a-picture", name); }
        if (bytes.length === 0 || bytes.length > LARGEST_PICTURE) { fail(413, "too-large", name); }
        if (!isPicture(bytes)) { fail(400, "not-a-picture", name); }
        const stem = name.slice(0, -extension.length).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40) || "picture";
        for (let i = 1; i < 1000; i++) {
            const path = `${folder}/${stem}${i === 1 ? "" : `-${i}`}${extension}`;
            const full = this.place(path);
            if (existsSync(full)) {
                if (revisionOf(readFileSync(full)) === revisionOf(bytes)) { return { path }; }
                continue;
            }
            mkdirSync(dirname(full), { recursive: true });
            writeFileSync(full, bytes, { flag: "wx" });
            return { path };
        }
        return fail(409, "file-exists", name);
    }
}

function isPicture(b) {
    const head = b.subarray(0, 12).toString("latin1");
    return head.startsWith("\x89PNG") || head.startsWith("\xff\xd8\xff") || head.startsWith("GIF8") ||
        (head.startsWith("RIFF") && head.slice(8) === "WEBP") || head.slice(4, 12) === "ftypavif";
}

function replace(full, text) {
    mkdirSync(dirname(full), { recursive: true });
    const beside = `${full}.${randomBytes(6).toString("hex")}.tmp`;
    const mode = existsSync(full) ? statSync(full).mode : 0o644;
    const file = openSync(beside, "wx", mode);
    try {
        writeFileSync(file, text);
        fsyncSync(file);
    } finally { closeSync(file); }
    try { renameSync(beside, full); } catch (e) { rmSync(beside, { force: true }); throw e; }
}

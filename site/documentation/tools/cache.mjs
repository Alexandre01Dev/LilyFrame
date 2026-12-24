// What a build keeps for the next one: the text of each page, its blocks of code, the compiled programs of the shell, the
// examples that ran as they should. Each is kept with the key it was made from, a hash of all it depends on, never a
// date. A folder for each frog, the last five (12 MB each for the whole site); several builds may use it at once. Deleting
// it only costs time.
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

export function hash(...parts) {
    const sum = createHash("sha256");
    for (const part of parts) {
        const text = typeof part === "string" || Buffer.isBuffer(part) ? part : JSON.stringify(part);
        sum.update(`${text.length}:`).update(text);
    }
    return sum.digest("hex").slice(0, 16);
}

/** Writes a file at once: another process never reads half of it. Nothing is written when it says the same already. */
export function writeFile(file, content) {
    const bytes = Buffer.from(content);
    try {
        if (fs.readFileSync(file).equals(bytes)) return false;
    } catch { /* there is none yet */ }
    fs.mkdirSync(path.dirname(file), { recursive: true });
    const part = `${file}.${process.pid}.part`;
    fs.writeFileSync(part, bytes);
    fs.renameSync(part, file);
    return true;
}

/** What a build wrote in <out>/, and from what: the next one leaves alone a page that would be the same. A file that somebody
 *  else changed, or took away, is written again. */
export class Made {
    constructor(cache, out) {
        this.file = path.join(cache.folder, "made", `${hash(path.resolve(out))}.json`);
        this.kept = this.read();
        this.now = {};
    }

    read() { try { return JSON.parse(fs.readFileSync(this.file, "utf8")); } catch { return {}; } }

    /** What was kept with this file when it was made from the same key; else null. */
    same(name, file, key) {
        const kept = this.kept[name];
        const there = kept?.key === key && fs.statSync(file, { throwIfNoEntry: false });
        return there && there.size === kept.size && there.mtimeMs === kept.at ? kept.value : null;
    }

    /** key is null for a file that the next build has to look at again. */
    keep(name, file, key, value) {
        const { size, mtimeMs } = fs.statSync(file);
        this.now[name] = { key, size, at: mtimeMs, value };
        return value;
    }

    /** Another build may have written there meanwhile: its pages are kept too. */
    save() { writeFile(this.file, JSON.stringify({ ...this.read(), ...this.now })); }
}

export class Cache {
    constructor(folder, frog) {
        this.folder = path.join(folder, frog);
        fs.mkdirSync(this.folder, { recursive: true });
        // The folder hides itself from Git.
        writeFile(path.join(folder, ".gitignore"), "*\n");
        const now = new Date();
        fs.utimesSync(this.folder, now, now);
        const age = (name) => fs.statSync(path.join(folder, name)).mtimeMs;
        const others = fs.readdirSync(folder, { withFileTypes: true }).filter((entry) => entry.isDirectory() && entry.name !== frog).map((entry) => entry.name);
        for (const old of others.sort((a, b) => age(b) - age(a)).slice(4)) fs.rmSync(path.join(folder, old), { recursive: true, force: true });
    }

    file(kind, name) { return path.join(this.folder, kind, name.replaceAll("/", "~") + ".json"); }

    /** What was kept under this name, if it was made from the same key; else null. */
    read(kind, name, key) {
        try {
            const kept = JSON.parse(fs.readFileSync(this.file(kind, name), "utf8"));
            return kept.key === key ? kept.value : null;
        } catch {
            return null;
        }
    }

    write(kind, name, key, value) { writeFile(this.file(kind, name), JSON.stringify({ key, value })); }
}

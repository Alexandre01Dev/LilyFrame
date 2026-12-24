// The languages of the site and their texts.
//
//   node Site/tools/locales.mjs                      what is translated, what is still to do, what is out of date
//   node Site/tools/locales.mjs --todo fr            each text to translate in a language, with the English one
//   node Site/tools/locales.mjs --fill               gives every file the keys of today, with the English text for now
//   node Site/tools/locales.mjs --done fr            says that what differs from English in fr.json translates the English
//                                                    of today; name the keys whose text is the same in both languages
//   node Site/tools/locales.mjs --done fr --page book/15-ref     the same for a page, content/fr/book/15-ref.fletx
//
// locales/<language>.json holds the texts of one language: {"key": "message"}. A key with a dot is a text of the
// interface: LilyFrame's lily.app.strings makes a function of it (tools/texts.flet), and its message is written as that
// module reads it, {name} for a value. A key with a slash is a title or a group of coverage/, whose English is there and
// not in en.json: page/std/json, group/std/Every program, part/std, chapters/IV; or why an example is only shown, whose
// English is in its example.json: reason/A page starts no other program.
//
// locales/from/<language>.json says from which English text each one was translated, by its hash. A text that is not there
// is not translated: the site shows the English. When the English changes, the translation stays, and the build says so.
// locales/from/en.json has every English text there has been: a copy of an old one is no translation.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { hash } from "./cache.mjs";
import { held } from "./french.mjs";
import { titles } from "./pages.mjs";
import { readSettings } from "./settings.mjs";

const short = (text) => hash(text).slice(0, 8);
/** What a page's translation is made from: the English file without its comments. */
export const pageHash = (source) => short(source.split(/\r?\n/).filter((line) => !/^\s*\/\//.test(line)).join("\n").trim());
/** The line a translated page starts with. */
export const fromLine = /^\/\/ from: ([0-9a-f]{8})$/m;

export class Locales {
    constructor(site, codes) {
        this.folder = path.join(site, "locales");
        this.codes = codes;
        this.source = codes[0];
        this.interface = this.read(`${this.source}.json`) ?? stop(`Site/locales/${this.source}.json is missing`);
        const wrong = Object.keys(this.interface).filter((key) => !/^[a-z][A-Za-z0-9]*(\.[a-z][A-Za-z0-9]*)+$/.test(key));
        if (wrong.length > 0) stop(`Site/locales/${this.source}.json: a key is two words with a dot between them, such as search.open, not ${wrong.join(", ")}`);
        /** Every text of the site in English: the interface, then the titles of coverage/. */
        this.english = new Map([...Object.entries(this.interface), ...titles(site)]);
        this.texts = new Map(codes.map((code) => [code, code === this.source ? this.interface : this.read(`${code}.json`) ?? {}]));
        // French needs its signs held to its words, however its file is written.
        const french = this.texts.get("fr") ?? {};
        for (const [key, text] of Object.entries(french)) french[key] = held(text);
        this.from = new Map(codes.map((code) => [code, this.read(`from/${code}.json`) ?? {}]));
    }

    read(name) {
        const file = path.join(this.folder, name);
        if (!fs.existsSync(file)) return null;
        try {
            return JSON.parse(fs.readFileSync(file, "utf8"));
        } catch (error) {
            return stop(`Site/locales/${name}: ${error.message}`);
        }
    }

    /** "done", "old" (the English has changed since) or "todo". */
    state(code, key) {
        if (code === this.source) return "done";
        const from = this.from.get(code)[key];
        if (from === undefined || this.texts.get(code)[key] === undefined) return "todo";
        return from === short(this.english.get(key) ?? "") ? "done" : "old";
    }

    /** A text as it is written, in English when it has no translation. */
    text(code, key) {
        const english = this.english.get(key);
        if (english === undefined) throw new Error(`no text has the key ${key} (Site/locales/${this.source}.json)`);
        return code === this.source || this.state(code, key) === "todo" ? english : this.texts.get(code)[key];
    }

    /** A text with its values in place of {name}. One that has a plural is said by shell/frame.fletx. */
    say(code, key, values = {}) {
        const text = this.text(code, key);
        if (/\{\w+,\s*(plural|select)/.test(text)) throw new Error(`${key} has a plural: only shell/frame.fletx can say it`);
        return text.replace(/\{(\w+)(?:,\s*number)?\}/g, (all, name) => values[name] ?? all);
    }

    name(code) { return this.texts.get(code)["language.name"] ?? code; }
    direction(code) { return /^(ar|fa|he|ur)\b/.test(code) ? "rtl" : "ltr"; }

    /** The keys of a language that are to do or out of date: { todo, old }, each { interface: [...], titles: [...] }. */
    left(code) {
        const found = { todo: { interface: [], titles: [] }, old: { interface: [], titles: [] } };
        for (const key of this.english.keys()) {
            const state = this.state(code, key);
            if (state !== "done") found[state][key.includes("/") ? "titles" : "interface"].push(key);
        }
        return found;
    }

    /** A language is offered in the menu when its interface is translated: before, one would choose it and read English. */
    ready(code) { return this.left(code).todo.interface.length === 0; }

    /** What lily.app.strings is given: the interface alone, every language with every key. */
    files() {
        const keys = Object.keys(this.interface);
        return this.codes.map((code) => ({ locale: code, file: `Site/locales/${code}.json`, keys, messages: keys.map((key) => this.text(code, key)) }));
    }

    write(name, value) {
        const file = path.join(this.folder, name);
        fs.mkdirSync(path.dirname(file), { recursive: true });
        // The spaces that nobody sees are written so that one sees them.
        fs.writeFileSync(file, JSON.stringify(value, null, 4).replace(/[\u00a0\u202f\u200e\u200f]/g, (space) => `\\u${space.codePointAt(0).toString(16).padStart(4, "0")}`) + "\n");
    }

    /** Gives a language the keys of today, in the order of the English: its translations, and the English elsewhere. */
    fill(code) {
        const own = this.texts.get(code);
        const from = this.from.get(code);
        const texts = {};
        const kept = {};
        for (const [key, english] of this.english) {
            texts[key] = this.state(code, key) === "todo" && !this.differs(code, key) ? english : own[key];
            if (from[key] !== undefined) kept[key] = from[key];
        }
        this.write(`${code}.json`, texts);
        if (Object.keys(kept).length > 0) this.write(`from/${code}.json`, kept);
        this.texts.set(code, texts);
        this.from.set(code, kept);
    }

    /** Whether a text is none of the English ones there have been: somebody translated it. */
    differs(code, key) {
        const own = this.texts.get(code)[key];
        return own !== undefined && own !== this.english.get(key) && !(this.from.get(this.source)[key] ?? []).includes(short(own));
    }

    /** Writes down the English of today, before it is copied into the files of the other languages. */
    remember() {
        const before = this.from.get(this.source);
        const now = Object.fromEntries([...this.english].map(([key, text]) => [key, [...new Set([...(before[key] ?? []), short(text)])]]));
        this.write(`from/${this.source}.json`, now);
        this.from.set(this.source, now);
    }

    /** Declares translations: every text that differs from the English, and those that are named. */
    done(code, named) {
        const from = { ...this.from.get(code) };
        const same = [];
        for (const [key, english] of this.english) {
            if (named.includes(key) || this.differs(code, key)) from[key] = short(english);
            else if (from[key] === undefined) same.push(key);
        }
        const ordered = Object.fromEntries([...this.english.keys()].filter((key) => from[key] !== undefined).map((key) => [key, from[key]]));
        this.write(`from/${code}.json`, ordered);
        this.from.set(code, ordered);
        return same;
    }
}

function stop(why) { throw new Error(why); }

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const site = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
    const locales = new Locales(site, readSettings(site).languages);
    const args = process.argv.slice(2);
    const others = locales.codes.slice(1);
    const known = (code) => (others.includes(code) ? code : stop(`${code ?? "(nothing)"} is not a language of the site to translate into: ${others.join(", ")}`));
    const count = (state) => `${state.interface.length} of the interface, ${state.titles.length} titles`;
    try {
        if (args[0] === "--fill") {
            locales.remember();
            for (const code of others) locales.fill(code);
            console.log(`${others.join(", ")}: ${locales.english.size} texts each`);
        } else if (args[0] === "--todo") {
            const { todo, old } = locales.left(known(args[1]));
            for (const [title, state] of [["To translate", todo], ["The English has changed", old]]) {
                const keys = [...state.interface, ...state.titles];
                if (keys.length > 0) console.log(`${title}:\n${keys.map((key) => `  ${key}\t${locales.english.get(key)}`).join("\n")}`);
            }
        } else if (args[0] === "--done" && args[2] === "--page") {
            const code = known(args[1]);
            for (const id of args.slice(3)) {
                const file = path.join(site, "content", code, `${id}.fletx`);
                const line = `// from: ${pageHash(fs.readFileSync(path.join(site, "content", locales.source, `${id}.fletx`), "utf8"))}`;
                const page = fs.readFileSync(file, "utf8");
                fs.writeFileSync(file, fromLine.test(page) ? page.replace(fromLine, line) : `${line}\n${page}`);
                console.log(`content/${code}/${id}.fletx: ${line}`);
            }
        } else if (args[0] === "--done") {
            const code = known(args[1]);
            const strange = args.slice(2).filter((key) => !locales.english.has(key));
            if (strange.length > 0) stop(`no text has the key ${strange.join(", ")}`);
            const same = locales.done(code, args.slice(2));
            console.log(`${code}: ${locales.english.size - same.length} of ${locales.english.size} texts are translated`);
            if (same.length > 0) console.log(`The same as in English. When that is the translation, name them after --done ${code}:\n  ${same.join(" ")}`);
        } else if (args.length === 0) {
            for (const code of others) {
                const { todo, old } = locales.left(code);
                const undeclared = [...todo.interface, ...todo.titles].filter((key) => locales.differs(code, key)).length;
                console.log(`${code.padEnd(8)} to translate: ${count(todo)}${old.interface.length + old.titles.length > 0 ? `; out of date: ${count(old)}` : ""}`
                    + (undeclared > 0 ? `; ${undeclared} written and not declared: --done ${code}` : "") + (locales.ready(code) ? "" : "; not in the menu yet"));
            }
        } else stop("the first lines of Site/tools/locales.mjs say what this command does");
    } catch (error) {
        console.error(error.message);
        process.exitCode = 1;
    }
}

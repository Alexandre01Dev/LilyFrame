// What the site is made of, read from coverage/: its pages in reading order, the tree they form (entry, part, group), the
// course's table, the pages that explain each error code, the words of the glossary, the pages that were dropped. The
// records given to shell/frame.fletx are made here: siteData once for each language, pageData for each page.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { reasons } from "./examples.mjs";
import { readSettings } from "./settings.mjs";

/** The rows of a .tsv file whose first line names its columns. A line that starts with "# " is a note. */
export function table(file) {
    const [head, ...rows] = fs.readFileSync(file, "utf8").split(/\r?\n/).filter((line) => line.trim() && !line.startsWith("# "));
    const names = head.split("\t");
    return rows.map((row) => Object.fromEntries(row.split("\t").map((value, at) => [names[at] ?? `column ${at + 1}`, value.trim()])));
}

/** The files of coverage/ that say what the site holds. */
function read(site) {
    const rows = (name) => table(path.join(site, "coverage", name));
    const list = rows("pages.tsv").map(({ page, level, title, group, question }) => ({ id: page, level, title, group: group ?? "", question: question ?? "" }));
    const parts = rows("entries.tsv").map(({ entry, part, title, pages, door, line }) => ({ entry, id: part, title, door: door ?? "", line: line ?? "", names: pages.split(/\s+/), groups: new Map() }));
    // A page belongs to the part whose list names it the most precisely.
    for (const page of list) {
        let best = 0;
        for (const part of parts) {
            for (const name of part.names) {
                const here = name.endsWith("/") ? page.id.startsWith(name) : page.id === name;
                if (here && name.length > best) {
                    best = name.length;
                    page.part = part;
                }
            }
        }
        if (!page.part) throw new Error(`coverage/entries.tsv: no part has the page ${page.id}`);
        if (!page.part.groups.has(page.group)) page.part.groups.set(page.group, []);
        page.part.groups.get(page.group).push(page);
    }
    // The course: a chapter is "id" or "id@branch", and its number is the one its id starts with.
    const course = rows("parts.tsv").map(({ numeral, title, blurb, chapters }) => ({
        numeral, title, blurb,
        chapters: chapters.split(/\s+/).map((chapter) => ({ id: chapter.split("@")[0], branch: chapter.split("@")[1] ?? "" })),
    }));
    return { list, parts, course, glossary: rows("glossary.tsv"), redirects: rows("redirects.tsv") };
}

// The course has one name, the text course.name, wherever the interface names it: its part, and its first page. Which part and
// which page that is: settings.json, course.
const { course: COURSE, name: NAME } = readSettings(path.resolve(path.dirname(fileURLToPath(import.meta.url)), ".."));
/** The number of a chapter is the one that its id starts with: "book/07-structs". */
const NUMBER = new RegExp(`^${COURSE.part}/0*(\\d+)-`);

/** The titles that coverage/ gives in English, and what the examples say of themselves, as [key, text]: what each language
 *  has to translate (locales.mjs). */
export function titles(site) {
    const { list, parts, course } = read(site);
    return [
        ...parts.filter((part) => part.id !== COURSE.part).map((part) => [`part/${part.id}`, part.title]),
        ...[...new Set(parts.map((part) => part.door).filter(Boolean))].map((door) => [`door/${door}`, door]),
        ...parts.filter((part) => part.line).map((part) => [`line/${part.id}`, part.line]),
        ...parts.flatMap((part) => [...part.groups.keys()].filter(Boolean).map((group) => [`group/${part.id}/${group}`, group])),
        ...course.map((part) => [`chapters/${part.numeral}`, part.blurb]),
        ...list.filter((page) => page.id !== COURSE.page).map((page) => [`page/${page.id}`, page.title]),
        // The question that a page answers, in the words of the reader (column "question").
        ...list.filter((page) => page.question).map((page) => [`question/${page.id}`, page.question]),
        ...reasons(site).map((reason) => [`reason/${reason}`, reason]),
    ];
}

/** The site in one language. The pages are the English ones; a page has words in this language, or shows the English. */
export class Pages {
    constructor(site, locales, language) {
        this.name = NAME;
        this.locales = locales;
        this.language = language;
        this.content = path.join(site, "content", locales.source);
        this.translations = path.join(site, "content", language);
        const { list, parts, course, glossary, redirects } = read(site);
        Object.assign(this, { list, parts, course });
        this.byId = new Map(list.map((page) => [page.id, page]));
        this.glossary = new Set(glossary.map((row) => Object.values(row)[0]));
        /** Where the links to a page that was dropped go now: a page, or an address elsewhere. */
        this.dropped = new Map(redirects.map(({ from, to }) => [from, to]));
        const has = (folder) => new Set(list.map((page) => page.id).filter((id) => fs.existsSync(path.join(folder, id + ".fletx"))));
        this.files = has(this.content);
        this.translated = language === locales.source ? this.files : has(this.translations);
        /** The pages whose words are all texts of the interface: they are in every language (draw.mjs, facts.wordless). */
        this.wordless = new Set();
        this.chapters = new Map(course.flatMap((part) => part.chapters.map((chapter) => [chapter.id, part])));
        this.codes = this.readCodes();
    }

    /** The English file of a page. */
    source(id) { return path.join(this.content, id + ".fletx"); }
    /** Whether the page is written: its English file is there. */
    written(id) { return this.files.has(id); }
    /** The language of the words of a page: this one, or English when it has no translation. */
    wordsOf(id) { return this.translated.has(id) || this.wordless.has(id) ? this.language : this.locales.source; }

    /** Where each diagnostic code is explained, read from the generated index of the diagnostics. */
    readCodes() {
        const found = new Map();
        const index = this.source("reference/diagnostics/index");
        if (!fs.existsSync(index)) return found;
        for (const [, page, code] of fs.readFileSync(index, "utf8").matchAll(/href\("(reference\/diagnostics\/[a-z-]+)"\) \+ "#([A-Za-z0-9]+)"/g)) {
            if (!found.has(code)) found.set(code, page);
        }
        return found;
    }

    title(id, language = this.language) { return this.locales.text(language, id === COURSE.page ? "course.name" : `page/${id}`); }
    question(id) { return this.byId.get(id)?.question ? this.locales.text(this.language, `question/${id}`) : ""; }
    partTitle(id) { return this.locales.text(this.language, id === COURSE.part ? "course.name" : `part/${id}`); }
    groupTitle(part, group) { return group && this.locales.text(this.language, `group/${part}/${group}`); }

    /** A page as a menu names it: a chapter by its number and the start of its title. */
    link(id) {
        if (!this.byId.has(id)) return { id, title: id, number: "", written: false };
        const chapter = this.chapters.has(id);
        const title = this.title(id);
        return {
            id, written: this.written(id),
            title: chapter ? title.split(/\s*[:\uff1a]/)[0] : title,
            number: chapter ? (NUMBER.exec(id)?.[1] ?? "") : "",
            level: this.byId.get(id).level, question: this.question(id),
        };
    }

    /** shell/frame.fletx, record Site. */
    siteData({ version, release }) {
        const entries = [];
        for (const part of this.parts) {
            let entry = entries.find((other) => other.title === part.entry);
            if (!entry) entries.push(entry = { title: part.entry, parts: [] });
            entry.parts.push({
                id: part.id, title: this.partTitle(part.id), line: part.line && this.locales.text(this.language, `line/${part.id}`),
                groups: [...part.groups].map(([group, pages]) => ({ title: this.groupTitle(part.id, group), pages: pages.map((page) => this.link(page.id)) })),
            });
        }
        // The words of the bar, in the order of their first part: one part alone, or several under the word that they share.
        const doors = [];
        for (const part of this.parts.filter((one) => one.id !== "front")) {
            const entry = entries.find((other) => other.title === part.entry);
            const door = part.door && doors.find((other) => other.id === part.door);
            if (!door) doors.push({ id: part.door || part.id, title: part.door && this.locales.text(this.language, `door/${part.door}`), entries: [entry] });
            else if (!door.entries.includes(entry)) door.entries.push(entry);
        }
        const course = this.course.map((part) => ({
            numeral: part.numeral, title: this.groupTitle(COURSE.part, part.title), blurb: this.locales.text(this.language, `chapters/${part.numeral}`),
            chapters: part.chapters.map(({ id, branch }) => ({ page: this.link(id), branch })),
        }));
        const date = release && new Intl.DateTimeFormat(this.language, { dateStyle: "long", timeZone: "UTC" }).format(new Date(release.date));
        return { language: this.language, version, entries, doors, book: course, release: release ? { address: release.address, date, commands: release.commands } : { address: "", date: "", commands: [] } };
    }

    /** The written page before and after this one, in the order of its part. */
    neighbours(id) {
        const none = { id: "", title: "", number: "", written: false };
        const page = this.byId.get(id);
        if (page.part.id === "front") return { previous: none, next: none, nextPart: "" };
        const order = [...page.part.groups.values()].flat().map((other) => other.id).filter((other) => other === id || this.written(other));
        const at = order.indexOf(id);
        const next = order[at + 1];
        const nextPart = this.chapters.get(next);
        return {
            previous: at > 0 ? this.link(order[at - 1]) : none,
            next: next ? this.link(next) : none,
            nextPart: nextPart && nextPart !== this.chapters.get(id) ? nextPart.numeral : "",
        };
    }

    /** The languages a page can be read in, for its menu: the one it is in, and those whose interface is translated. A page is
     *  offered in a language that has its own words for it, other than the one that these words are in. */
    languages(id, translatedIn) {
        return this.locales.codes.filter((code) => code === this.language || this.locales.ready(code)).map((code) => ({
            code, name: this.locales.name(code), offer: translatedIn(code) && code !== this.wordsOf(id) ? this.locales.text(code, "language.offer") : "",
        }));
    }

    /** shell/frame.fletx, record PageData, for a page and what its program drew (draw.mjs, facts). */
    pageData(id, facts, translatedIn) {
        const page = this.byId.get(id);
        const words = this.wordsOf(id);
        return {
            id, cover: facts.cover, title: this.title(id, words), level: page.level === "all" ? "" : page.level,
            minutes: facts.minutes, chapter: this.link(id).number, upcoming: facts.upcoming,
            needs: facts.needs.map((need) => ({ ...this.link(need), title: this.byId.has(need) ? this.title(need) : need })),
            headings: facts.headings, entry: page.part.entry, part: page.part.id, group: this.groupTitle(page.part.id, page.group), ...this.neighbours(id),
            words, direction: this.locales.direction(words), outdated: facts.outdated ?? false, languages: this.languages(id, translatedIn),
        };
    }
}

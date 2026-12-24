// The index of the search, one for each language: what web/search.js loads when a reader first asks for something.
//
// It is in two files. The first is light and comes first: the parts, the pages, their sections, the names that they define
// (names.mjs) and the words of other languages (coverage/search-words.tsv). The second holds the text of each section, in
// the same order. Two languages that show the same texts share the second.
import path from "node:path";
import { held } from "./french.mjs";
import { table } from "./pages.mjs";

/**
 * The words that other languages have for what Froglet has: coverage/search-words.tsv, a line for each thing.
 *   say       what people type, one form after the other with " | " between them
 *   to        where the answer is, pages of the site ("std/json", "reference/statements/try#finally"), the best first; or
 *             "-" for the words that ask and say nothing of the subject (how, the, with)
 *   language  the language of these words, or nothing when they are the same everywhere (println, goroutine)
 */
export function readWords(site) {
    const rows = table(path.join(site, "coverage", "search-words.tsv")).map(({ say, to, language }) => ({
        say: say.split(" | ").map((words) => words.trim()).filter(Boolean), to: to.split(/\s+/), language: language ?? "",
    }));
    return { rows: rows.filter(({ to }) => to[0] !== "-"), idle: rows.filter(({ to }) => to[0] === "-") };
}

/**
 * Checks these words against the site: { problems, waiting }. waiting are the lines whose pages are all still to write.
 * sections(id) gives the addresses of a page, or null when nobody has drawn it here.
 */
export function checkWords({ rows }, pages, sections) {
    const problems = [];
    const waiting = [];
    const known = new Set();
    for (const { say, to, language } of rows) {
        const written = to.map((place) => place.split("#")).filter(([id, section]) => {
            if (!pages.byId.has(id)) problems.push(`"${say[0]}" leads to ${id}, which is not a page of the site`);
            else if (section && pages.written(id) && sections(id) && !sections(id).includes(section)) problems.push(`"${say[0]}" leads to ${id}#${section}, and that page has no such section`);
            return pages.byId.has(id) && pages.written(id);
        });
        if (written.length === 0) waiting.push(say[0]);
        for (const words of say) {
            const key = `${language} ${words.toLowerCase()}`;
            if (known.has(key)) problems.push(`"${words}" is there twice`);
            known.add(key);
        }
    }
    return { problems, waiting };
}

/**
 * The index of a language: { index, texts }, both to be written as JSON. read(id) gives what is known of a page:
 * { facts, text }, text being what extract.mjs read of it, or null when nobody has drawn it here: its title is then all
 * that the search knows.
 */
export function searchIndex(pages, read, words) {
    const { locales, language } = pages;
    const mine = ({ language: own }) => !own || own === language;
    const index = { parts: [], pages: [], sections: [], names: [], words: [], idle: words.idle.filter(mine).flatMap(({ say }) => say) };
    const texts = [];
    const partAt = new Map();
    const pageAt = new Map();
    for (const { id, part } of pages.list) {
        const page = pages.written(id) && read(id);
        // The search and the error page say nothing that one looks for.
        if (!pages.written(id) || page?.facts.wordless) continue;
        if (!partAt.has(part.id)) {
            partAt.set(part.id, index.parts.length);
            index.parts.push(part.id === "front" ? pages.name : pages.partTitle(part.id));
        }
        const at = index.pages.length;
        pageAt.set(id, at);
        const title = pages.title(id);
        const english = pages.title(id, locales.source);
        // A page is found by its title in the reader's language, and by the English one too.
        index.pages.push([id, title, partAt.get(part.id), ...(english === title ? [] : [english])]);
        for (const { id: section, title: name, text } of page?.text.sections ?? [{ id: "", title: "", text: "" }]) {
            index.sections.push(name ? [at, section, name] : [at]);
            texts.push(pages.wordsOf(id) === "fr" ? held(text) : text);
        }
        for (const { name, id: row, note } of page?.facts.names ?? []) index.names.push(note ? [name, at, row, note] : [name, at, row]);
    }
    for (const { say, to } of words.rows.filter(mine)) {
        const places = to.map((place) => place.split("#")).filter(([id]) => pageAt.has(id)).map(([id, section]) => (section ? [pageAt.get(id), section] : [pageAt.get(id)]));
        if (places.length > 0) index.words.push([say.join("|"), ...places]);
    }
    return { index, texts };
}

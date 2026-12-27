// Finds in the pages the words that jamais.json forbids. The build imports forbiddenIn; by hand:
//
//   node data/check.mjs          every page, the words of the menus, the examples: exit code 1 when one of them says it
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
// The edge of a word, in every language: \\b does not know é.
const EDGE = "(?:(?<![\\p{L}\\d])(?=[\\p{L}\\d])|(?<=[\\p{L}\\d])(?![\\p{L}\\d]))";
const rules = JSON.parse(fs.readFileSync(path.join(here, "jamais.json"), "utf8")).rules.map((rule) => ({
    ...rule,
    any: new RegExp([rule.pattern, rule.fr].filter(Boolean).join("|").replace(/ /g, "\\s+").replaceAll("\\b", EDGE), "giu"),
}));

/** The forbidden words of a file: [{ line, words, rule }]. */
export function forbiddenIn(file) {
    // A word may be in a tag of its own: the tags become blanks, and every place stays the same.
    const text = fs.readFileSync(file, "utf8").replace(/<\/?[a-z][^<>\n]*>|\{" "\}/gi, (tag) => " ".repeat(tag.length));
    return rules.flatMap((rule) => [...text.matchAll(rule.any)].map((match) => ({ line: text.slice(0, match.index).split("\n").length, words: match[0], rule })));
}

const walk = (folder) => (fs.existsSync(folder) ? fs.readdirSync(folder, { withFileTypes: true }).flatMap((one) => (one.isDirectory() ? walk(path.join(folder, one.name)) : [path.join(folder, one.name)])) : []);

/** Every text that a reader can see: [{ file, line, words, rule }]. */
export function forbiddenEverywhere(site = path.dirname(here)) {
    // The pages, and what was built of them: the search keeps its own copy of every sentence.
    const seen = ["content", "locales", "shell", "examples", "reference", "ai", "../maquettes/site"].flatMap((name) => walk(path.join(site, name))).filter((name) => /\.(fletx|flet|json|html|md|txt|tsv|js)$/.test(name) && !name.includes("/node_modules/"));
    return seen.flatMap((file) => forbiddenIn(file).map((found) => ({ file: path.relative(site, file), ...found })));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const found = forbiddenEverywhere();
    for (const { file, line, words, rule } of found) console.log(`${file}:${line}: "${words.replace(/\s+/g, " ")}". ${rule.why} Say: ${rule.instead}`);
    console.log(found.length ? `${found.length} to change` : "no page says what it should not");
    process.exit(found.length ? 1 : 0);
}

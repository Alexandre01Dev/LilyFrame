// The text of a page: draw() runs the page's own program and writes down what it draws, with what the site must know of it
// (facts). That is slow, since frog compiled the program first, so the build keeps it (cache.mjs) until the page changes.
import { misplaced, serialize } from "./document.mjs";
import { define } from "./names.mjs";
import { load } from "./programs.mjs";

const slug = (text) => text.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "section";
const words = (element) => element.textContent.replace(/\s+/g, " ").trim();

/** About how long the page takes to read, in minutes: 230 words each, or 400 characters of Chinese or Japanese, and half a
 *  minute an example. */
function minutes(root, examples) {
    const text = words(root);
    const characters = (text.match(/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/gu) ?? []).length;
    const count = text.split(" ").filter((word) => /\p{L}/u.test(word) && !/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(word)).length;
    return Math.max(1, Math.round(count / 230 + characters / 400 + examples / 2));
}

/**
 * Runs the program of a page: { html, facts, problems }. In html, a block of code is an empty <figure data-example> or
 * <figure data-code>, a link is still "page:<id>" and a text of the interface <span data-words="its key">: finish()
 * replaces them. english is what was drawn of the English page, for a translation: its sections keep the same addresses.
 */
export async function draw(program, id, english = null) {
    const { document } = await load(program);
    const root = document.body.firstElementChild;
    if (!root?.hasAttribute("data-page")) return { problems: ["App() does not return a <Page> or a <Cover>"] };
    const problems = [...document.wants].map((want) => `it asks for ${want}, but a page's program runs when the site is built, not in the reader's browser: put what reacts in an example with an app.fletx, and show it with <Live example="…"/>`);
    const elements = [root, ...root.elements()];
    for (const element of elements) {
        for (const mark of ["data-fx", "data-key"]) element.removeAttribute(mark);
    }

    // Every heading the page writes can be linked to. Those of the shell's own boxes have a class.
    const ids = new Set();
    for (const element of elements) {
        if (!element.id) continue;
        if (ids.has(element.id)) problems.push(`two elements have the id "${element.id}"`);
        ids.add(element.id);
    }
    const own = elements.filter((element) => ["h2", "h3"].includes(element.localName) && !element.className);
    const same = english && own.map((heading) => heading.localName).join() === english.facts.sections.map(({ level }) => level).join();
    const headings = [];
    const sections = [];
    for (const [at, heading] of own.entries()) {
        if (!heading.id) {
            const name = same ? english.facts.sections[at].id : slug(words(heading));
            let id = name;
            for (let n = 2; ids.has(id); n++) id = `${name}-${n}`;
            ids.add(id);
            heading.id = id;
        }
        sections.push({ level: heading.localName, id: heading.id });
        if (heading.localName === "h2") headings.push({ id: heading.id, title: words(heading) });
    }
    const names = define(root, ids, /^(std|canon)\//.test(id));
    problems.push(...misplaced(root));
    const live = root.querySelectorAll("[data-live]").map((place) => place.getAttribute("data-live"));
    if (new Set(live).size < live.length) problems.push("the same <Live> program is there twice: a page can hold it once");

    const blocks = root.querySelectorAll("figure[data-example], figure[data-code]");
    const examples = blocks.map((block) => block.getAttribute("data-example")).filter(Boolean);
    const facts = {
        cover: root.getAttribute("data-page") === "cover",
        home: root.hasAttribute("data-home"),
        needs: (root.getAttribute("data-needs") ?? "").split(" ").filter(Boolean),
        upcoming: root.getAttribute("data-upcoming") ?? "",
        headings, sections, names,
        ids: [...ids],
        examples,
        codes: blocks.map((block) => block.getAttribute("data-code")).filter((code) => code !== null),
        live,
        minutes: minutes(root, examples.length),
        // A page all of whose words are texts of the interface is in every language: the search, the error page.
        wordless: words(root) === "" && blocks.length === 0,
        // A translation whose sections are not those of the English page: a link to one of them may lose its way.
        otherSections: Boolean(english) && !same,
    };
    for (const mark of ["data-page", "data-needs", "data-upcoming", "data-home"]) root.removeAttribute(mark);
    return { html: serialize(root), facts, problems };
}

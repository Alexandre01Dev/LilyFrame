// The whole page, in one language: the blocks of code, the texts of the interface, the frame and the links put around the
// text that draw.mjs kept. It is quick, and done again whenever something around the text has changed: this is what makes a
// page change when only the frame or another page did.
import path from "node:path";
import { Element, Text, parse, serialize } from "./document.mjs";
import { inlineType, paint } from "../shell/parts/paint.js";
import { hold } from "./french.mjs";

/**
 * The whole page as its reader gets it, without the <head>: { html, links, planned, problems }. links are the sections it
 * leads to, which the build checks once every page is drawn. planned are the pages its text names that are not written
 * yet. pages is the site in the language of the page. block(figure) gives the HTML of a block of code, live(id) that of a
 * program one can use and the address of its script, frame is the program of shell/frame.fletx. root is where the site
 * starts on its host, "/", for a page that is served at another address than its own (the error page): its links then
 * start there too. translatedIn(code) says whether the page has words in a language. links are the addresses beside the
 * documentation (settings.json), and file(address) gives the way to a picture, "picture:…", or to a file of the page's own folder,
 * "own:…", with the size of a picture.
 */
export async function finish(id, { html, facts }, { pages, frame, block, live, translatedIn, root = "", links: beside = {}, file = () => null }) {
    const problems = [];
    const { locales, language } = pages;
    const words = pages.wordsOf(id);
    const content = parse(html).firstElementChild;
    for (const place of content.querySelectorAll("[data-fill]")) place.replaceWith(...(await frame.call(place.getAttribute("data-fill"))).childNodes);
    // Paint short expressions before inserting the numbered blocks. File names,
    // keyboard labels and other literal words keep their ordinary code style.
    for (const code of content.querySelectorAll("code")) {
        if (code.parentElement?.localName === "pre" || code.firstElementChild) continue;
        const text = code.textContent, type = inlineType(text);
        if (!type) continue;
        const ink = parse(paint(text, type));
        if (ink.textContent === text) code.replaceChildren(...ink.childNodes);
    }
    for (const figure of content.querySelectorAll("figure[data-example], figure[data-code]")) {
        const drawn = await block(figure);
        if (drawn) figure.replaceWith(parse(drawn));
    }
    // What concerns one side only of the applications of a page (<InFroglet>, <InHtml>): each thing in it says so itself.
    for (const box of content.querySelectorAll("[data-only]")) {
        for (const child of box.children) child.setAttribute("data-written", box.getAttribute("data-only"));
        box.replaceWith(...box.childNodes);
    }
    // The texts of the interface that are in the text itself speak its language.
    const say = (element, mark) => {
        try {
            return locales.say(words, element.getAttribute(mark), { name: element.getAttribute("data-name") ?? "" });
        } catch (error) {
            problems.push(error.message);
            return "";
        }
    };
    for (const place of content.querySelectorAll("[data-words]")) place.replaceWith(new Text(null, say(place, "data-words")));
    for (const element of content.querySelectorAll("[data-label]")) {
        element.setAttribute("aria-label", say(element, "data-label"));
        for (const mark of ["data-label", "data-name"]) element.removeAttribute(mark);
    }
    for (const place of content.querySelectorAll("[data-live]")) {
        const program = await live(place.getAttribute("data-live"));
        if (!program) continue;
        place.append(parse(program.html));
        place.setAttribute("data-live", program.script);
    }
    if (words !== language) {
        content.setAttribute("lang", words);
        content.setAttribute("dir", locales.direction(words));
    }

    const text = new Set([content, ...content.elements()]);
    const slot = new Element(null, "div");
    const whole = await frame.call("drawFrame", JSON.stringify(pages.pageData(id, facts, translatedIn)), slot);
    slot.replaceWith(...(facts.cover && !facts.home && words === language ? [...content.childNodes] : [content]));
    // What the frame puts in the text itself, after its first element of a kind: data-after=".lead".
    for (const guest of whole.querySelectorAll("[data-after]")) {
        const host = content.querySelector(guest.getAttribute("data-after"));
        guest.removeAttribute("data-after");
        host?.after(guest);
    }

    const links = [];
    const filed = new Set();
    const planned = new Set();
    const folder = path.posix.dirname(id);
    const place = (target) => (root ? `${root}${language}/${target}.html` : path.posix.relative(folder, target + ".html"));
    /** The way to a page or a code of the site, "" when the page is only planned, null when it is no address of ours. */
    const way = (address, element) => {
        const [, kind, name, anchor] = /^(page|diag|lang|site):([^#]*)(#.*)?$/.exec(address) ?? [];
        if (!kind) return null;
        // What is beside the documentation: an address, or a way from the folder of the site.
        if (kind === "site") {
            if (!(name in beside)) problems.push(`it links to site:${name}, which tools/settings.json (links) does not name`);
            const to = (beside[name] ?? "").replaceAll("{language}", language);
            return !to || /^(https?:|\/)/.test(to) ? to : (root || "../".repeat(id.split("/").length)) + to;
        }
        // The same page in another language; without a name, in the one it was written in.
        if (kind === "lang") return `${root || "../".repeat(id.split("/").length)}${name || locales.source}/${id}.html`;
        const target = kind === "diag" ? pages.codes.get(name) : name;
        if (kind === "diag" && !target) problems.push(`<Diag code="${name}"/>: the diagnostics index does not have this code`);
        else if (pages.dropped.has(target)) problems.push(`it links to ${target}, a page that was dropped: ${pages.dropped.get(target)} is in its place (coverage/redirects.tsv)`);
        else if (!pages.byId.has(target)) problems.push(`it links to ${target}, which is not a page of the site (coverage/pages.tsv)`);
        else if (pages.written(target)) {
            const section = kind === "diag" ? `#${name}` : anchor ?? "";
            if (section) links.push({ to: target, section: section.slice(1) });
            return (target === id && section) || place(target) + section;
        }
        else if (text.has(element)) planned.add(target);
        return "";
    };
    for (const element of [whole, ...whole.elements()]) {
        // What the runtime puts beside an {if} or a {for}, to find its place again when a value changes: nothing does here.
        if (element.localName === "template" && element.attributes.size === 0 && element.content.childNodes.length === 0) {
            element.remove();
            continue;
        }
        for (const mark of ["data-fx", "data-key"]) element.removeAttribute(mark);
        for (const [name, value] of [...element.attributes].filter(([, value]) => /^(picture|own):/.test(value))) {
            const { to, width, height, why } = file(value) ?? { why: `it asks for ${value}` };
            if (why) problems.push(why);
            element.setAttribute(name, to ?? "");
            if (name === "href") filed.add(element);
            // The place of a picture is known before it is there: the text under it does not jump.
            if (width && name === "src" && !element.hasAttribute("width")) for (const [side, size] of [["width", width], ["height", height]]) element.setAttribute(side, size);
        }
        const address = element.getAttribute("href");
        if (address === null || element.namespaceURI || filed.has(element)) continue;
        const to = way(address, element);
        if (to) element.setAttribute("href", to);
        else if (to === "") unlink(element);
        // "Skip to the text" leads to the frame's own <main id="text">.
        else if (address === "#text" && !text.has(element)) continue;
        else if (/^#\S/.test(address)) links.push({ to: id, section: address.slice(1) });
        else if (!/^(https?|mailto):/.test(address)) problems.push(`it links to ${address}: write the page's id, <Xref page="…"> or href("…")`);
    }
    hold(whole, language);
    return { html: serialize(whole, true), links, planned: [...planned], problems };
}

/** A link to a page that is not written: its words stay, and its box when it has a class. */
function unlink(element) {
    const plain = new Element(element.ownerDocument, "span");
    if (element.className) plain.className = element.className;
    plain.setAttribute("data-planned", "");
    plain.append(...element.childNodes);
    element.replaceWith(...(element.className ? [plain] : [...plain.childNodes]));
}

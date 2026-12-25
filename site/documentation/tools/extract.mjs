// What is read of a drawn page without its code: a description made of its first sentences, and its text, section by
// section, for the search.
import { Element, Text, parse } from "./document.mjs";

const LISTS = new Set(["ul", "ol", "table"]);
const LINES = new Set(["p", "li", "tr", "dt", "dd", "h4", "caption", "blockquote"]);

/** The words of an element, without the lists and tables inside it, which have lines of their own. */
function words(node) {
    if (node instanceof Text) return node.data;
    if (LISTS.has(node.localName) || node.localName === "figure" || node.hasAttribute?.("data-words")) return "";
    const inside = node.childNodes.map(words);
    return node.localName === "tr" ? node.children.map((cell) => words(cell).trim()).filter(Boolean).join(" · ") : inside.join("");
}
const line = (node) => words(node).replace(/\s+/g, " ").trim().normalize("NFC");

/** The first sentences of a text, as many as fit in a description. */
function firstSentences(text, most = 170) {
    let kept = "";
    for (const sentence of text.split(/(?<=[.!?\u3002\u061f])\s+(?=[\p{Lu}\p{Lo}\p{N}"\u201c\u00ab])/u)) {
        const next = kept ? `${kept} ${sentence}` : sentence;
        if (next.length > most) break;
        kept = next;
    }
    if (kept.length >= 40) return kept;
    return text.length <= most ? text : text.slice(0, text.lastIndexOf(" ", most)).replace(/[\s,;:]+$/, "") + "…";
}

/** { description, sections: [{ id, title, text }] }: the first section is what comes before any title. */
export function extract(html) {
    const root = parse(html).firstElementChild;
    const sections = [{ id: "", title: "", lines: [] }];
    const walk = (node) => {
        for (const child of node.children) {
            if ((child.localName === "h2" || child.localName === "h3") && child.id && !child.className) {
                // An entry of the error codes is a <section> that has the address, and its title inside.
                const box = child.parentNode instanceof Element && child.parentNode.id && child.parentNode.firstElementChild === child ? child.parentNode : child;
                sections.push({ id: box.id, title: line(child), lines: [] });
                continue;
            }
            // The titles of the columns of a table say nothing by themselves.
            if (LINES.has(child.localName) && !(child.localName === "tr" && child.children.every((cell) => cell.localName === "th"))) {
                const text = line(child);
                if (text) sections.at(-1).lines.push(text);
            }
            walk(child);
        }
    };
    walk(root);

    // The running text of the page: not an aside, not a label.
    const paragraphs = root.querySelectorAll("p").filter((p) => (!p.className || p.hasAttribute("data-dropcap")) && !p.closest("aside") && !p.closest("li"));
    let start = "";
    for (const paragraph of paragraphs) {
        start = `${start} ${line(paragraph)}`.trim();
        if (start.length >= 60) break;
    }
    return { description: firstSentences(start), sections: sections.map(({ id, title, lines }) => ({ id, title, text: lines.join("\n") })) };
}

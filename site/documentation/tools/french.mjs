// French puts a space before some of its signs, and no line may begin with one of them. A page and its texts are written
// with plain spaces: the space that holds a sign to its word is put here, when the page is drawn (finish.mjs), when the
// texts of locales/fr.json are read (locales.mjs) and in what the search shows (search.mjs). Code is never touched.
import { Text } from "./document.mjs";

const HELD = "\u00a0";
// A sign, and not the operator of a language: "?? et ??=" in a title, or ":hover".
const BEFORE = /[ \t\r\n]+(?=»|(?:\?!|[:;!?])(?![\w:;!?=.&|<>*-]))/g;
const AFTER = /«[ \t\r\n]+/g;
/** 10 000, 1 000 000, 20 %. */
const NUMBER = /(?<!\d ?)\d{1,3}(?: \d{3})+(?! ?\d)|\d %/g;
const CODE = new Set(["code", "kbd", "samp", "pre", "script", "style", "template"]);

/** A text in French, with its signs held to its words. */
export const held = (text) => text.replace(BEFORE, HELD).replace(AFTER, `«${HELD}`).replace(NUMBER, (number) => number.replaceAll(" ", HELD));

/** The same for what an element shows, where it is in French: not its code, its drawings, nor what frog says (data-says). */
export function hold(element, language) {
    for (const node of element.childNodes) {
        if (node instanceof Text) {
            if (language === "fr") node.data = held(node.data);
        } else if (!node.namespaceURI && !CODE.has(node.localName) && !node.hasAttribute("data-says")) hold(node, node.getAttribute("lang") ?? language);
    }
}

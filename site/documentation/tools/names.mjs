// The names that a page defines: the functions, types, options and variables that the rows of its tables start with. Each
// of these rows gets an address of its own, so that List.pop is std/collections.html#List.pop, for a link and for the
// search (search.mjs).
import { Text } from "./document.mjs";

const words = (node) => node.textContent.replace(/\s+/g, " ").trim();
const cut = (text, most = 160) => (text.length <= most ? text : text.slice(0, text.lastIndexOf(" ", most)) + "…");

/** The name that a piece of code defines, as a table of a reference writes it: "pop(): T" is pop. "" when it is none. */
function nameOf(code) {
    const text = code.trim();
    const found = /^(?:export )?(?:record|enum|class|struct|interface|fun|type) ([A-Za-z_]\w*)/.exec(text) // record Reply<T>
        ?? /^(--[a-z][\w-]*)/.exec(text)                                        // --target platform
        ?? /^(data-[a-z][\w-]*)/.exec(text)                                     // data-text="path"
        ?? /^([A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)(?:=.*)?$/.exec(text)               // FROG_HOME, NO_COLOR=1
        ?? /^([A-Za-z_]\w*(?:\.[a-z]\w*)*)(?:<[^()]*>)?\(/.exec(text)           // decode<T>(text), Future.resolved(value)
        ?? /^([A-Z]\w*)<.*>$/.exec(text)                                        // Map<K, V>
        ?? /^([A-Za-z_]\w*)\??: /.exec(text)                                    // length: Int
        ?? /^([a-z][\w-]*\.[a-z]+)$/.exec(text)                                 // frog.lock
        ?? /^([A-Za-z_]\w{2,})$/.exec(text);                                    // textContent
    return found?.[1] ?? "";
}

// What stands before a ( in a sentence about a type and is no member of it.
const GLOBAL = new Set(["fun", "if", "for", "while", "match", "print", "str", "len", "typeOf", "assert", "panic", "sleep"]);

/**
 * Gives an address to the rows that define a name, and lists the names: [{ name, id, note }], id being the address of the
 * row, or of the section for a name that a sentence introduces. ids are the addresses that the page has already. sentences
 * says whether to read the sentences too: those of a page of the library tell the members of its types.
 */
export function define(root, ids, sentences = false) {
    const found = [];
    // A heading such as "Map", or "Walking a Json", says whose members the rows are, when the page's code knows that type.
    const types = new Set(root.querySelectorAll("code").flatMap((code) => code.textContent.match(/\b[A-Z]\w*[a-z]\w*/g) ?? []));
    const typeIn = (title) => {
        // "Semaphore and Permit" shares its members between two types: nobody knows here whose they are.
        const named = (title.match(/\w+/g) ?? []).filter((word) => types.has(word));
        return named.length === 1 ? named[0] : "";
    };
    const qualified = (name, type) => (type && /^[a-z]/.test(name) && !/[.-]/.test(name) ? `${type}.${name}` : name);
    let type = "";
    let section = "";
    for (const element of [...root.elements()]) {
        const tag = element.localName;
        if ((tag === "h2" || tag === "h3") && element.id) {
            // "Sorting", under "List", still speaks of the lists.
            const own = typeIn(words(element));
            if (own || tag === "h2") type = own;
            section = element.id;
        }
        if (tag === "tr") {
            const cell = element.children[0];
            const starts = cell?.childNodes.find((node) => !(node instanceof Text) || node.data.trim());
            if (cell?.localName !== "td" || starts?.localName !== "code") continue;
            const names = cell.children.filter((child) => child.localName === "code").map((code) => qualified(nameOf(code.textContent), type)).filter(Boolean);
            if (names.length === 0) continue;
            if (!element.id && !ids.has(names[0])) {
                element.id = names[0];
                ids.add(names[0]);
            }
            const note = cut(element.children.slice(1).map(words).filter(Boolean).join(" · "));
            for (const name of names) found.push({ name, id: element.id || section, note });
        }
        // "pushBack(value) and pushFront(value) add at either end": members told in a sentence, under the name of their type.
        if (sentences && (tag === "p" || tag === "li") && type && !element.closest("table")) {
            for (const code of element.querySelectorAll("code")) {
                const member = /^([a-z]\w*)\(/.exec(code.textContent)?.[1];
                if (member && !GLOBAL.has(member)) found.push({ name: `${type}.${member}`, id: section, note: "" });
            }
        }
    }
    const once = new Set();
    return found.filter(({ name }) => !once.has(name) && once.add(name));
}

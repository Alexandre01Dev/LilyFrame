// The mistakes of a page and of a style sheet that a browser passes over in silence: a tag or a brace that is never closed, a
// missing ";", a value that a property does not take. What a compiler says of a program, this says of HTML and CSS, in the
// same form: { file, line, column, length, message, severity, code }, line and column from 1. A script needs none of it: the
// browser names its mistakes (page.js).
//
//   import { check } from "./check.js";
//   const problems = check(files, { locale: "fr" });

const WORDS = {
    en: {
        open: "<{0}> is never closed: </{0}> is missing.", closes: "</{0}> closes nothing.", instead: "</{0}> comes before the end of <{1}>, which begins line {2}.",
        tag: "This tag has no end: “>” is missing.", quote: "This attribute has no end: a quotation mark is missing.", comment: "This comment has no end: “{0}” is missing.",
        brace: "This block has no end: “}” is missing.", extra: "This “}” closes nothing.", text: "This text has no end: a quotation mark is missing.",
        semicolon: "“;” is missing at the end of the line.", colon: "“:” is missing after the name of the property.", value: "“{0}” does not take the value “{1}”.", property: "There is no property “{0}”.",
    },
    fr: {
        open: "<{0}> n’est jamais fermé : il manque </{0}>.", closes: "</{0}> ne ferme rien.", instead: "</{0}> arrive avant la fin de <{1}>, qui commence ligne {2}.",
        tag: "Cette balise n’a pas de fin : il manque « > ».", quote: "Cet attribut n’a pas de fin : il manque un guillemet.", comment: "Ce commentaire n’a pas de fin : il manque « {0} ».",
        brace: "Ce bloc n’a pas de fin : il manque « } ».", extra: "Ce « } » ne ferme rien.", text: "Ce texte n’a pas de fin : il manque un guillemet.",
        semicolon: "Il manque « ; » à la fin de la ligne.", colon: "Il manque « : » après le nom de la propriété.", value: "« {0} » n’accepte pas la valeur « {1} ».", property: "La propriété « {0} » n’existe pas.",
    },
};

/** What a browser knows of CSS; nothing in Node, where only the form is read. */
const known = globalThis.CSS?.supports ? (name, value) => CSS.supports(name, value) : null;

export function check(files, { locale = "en", supports = known } = {}) {
    const words = WORDS[/^fr/i.test(locale) ? "fr" : "en"], found = [];
    for (const [file, text] of Object.entries(files)) {
        const starts = [0];
        for (let at = text.indexOf("\n"); at >= 0; at = text.indexOf("\n", at + 1)) starts.push(at + 1);
        const lineOf = (at) => { let line = starts.length; while (starts[line - 1] > at) line--; return line; };
        const wrong = (at, length, what, ...values) => {
            const line = lineOf(at), message = words[what].replace(/\{(\d)\}/g, (all, index) => values[index]).replace(/ (?=[:;!?»])|(?<=«) /g, "\u00a0");
            found.push({ file, line, column: at - starts[line - 1] + 1, length: Math.max(1, Math.min(length, (starts[line] ?? text.length + 1) - 1 - at)), message, severity: what === "property" ? "warning" : "error", code: /\.html?$/.test(file) ? "HTML" : "CSS" });
        };
        if (/\.html?$/.test(file)) html(text, wrong, lineOf, (css, at) => sheet(css, (place, ...rest) => wrong(at + place, ...rest), supports));
        else if (/\.css$/.test(file)) sheet(text, wrong, supports);
    }
    return found;
}

const EMPTY = new Set("area base br col embed hr img input link meta source track wbr".split(" "));
/** Those that HTML closes by itself. */
const ENDS = new Set("html head body p li dt dd option optgroup tr td th thead tbody tfoot colgroup caption rt rp".split(" "));
const RAW = new Set("script style textarea title".split(" "));

function html(text, wrong, lineOf, style) {
    const open = [];
    let at = 0;
    for (;;) {
        at = text.indexOf("<", at);
        if (at < 0) break;
        if (text.startsWith("<!--", at)) {
            const end = text.indexOf("-->", at + 4);
            if (end < 0) return wrong(at, 4, "comment", "-->");
            at = end + 3;
            continue;
        }
        const [start, slash, name] = /^<(\/?)([a-z][\w:-]*)/i.exec(text.slice(at, at + 80)) ?? [];
        if (!start) { at += 1; continue; }
        let end = at + start.length;
        for (let sign = ""; ; end++) {
            const one = text[end];
            if (one === undefined) return wrong(at, start.length, sign ? "quote" : "tag");
            if (sign) { if (one === sign) sign = ""; continue; }
            if ((one === '"' || one === "'") && /=\s*$/.test(text.slice(at, end))) sign = one;
            else if (one === ">") break;
            else if (one === "<") return wrong(at, start.length, "tag");
        }
        const lower = name.toLowerCase(), whole = text.slice(at, end + 1);
        // A quotation mark that is missing takes the next one: the tag then holds a line break and another "=".
        if (slash) {
            const place = open.findLastIndex((one) => one.lower === lower);
            const over = open.slice(place + 1).findLast((one) => !ENDS.has(one.lower));
            if (place < 0) { if (!["br", "p"].includes(lower)) wrong(at, whole.length, "closes", name); }
            else if (over) { wrong(over.at, over.name.length + 1, "open", over.name); open.length = place; }
            else open.length = place;
        } else if (!EMPTY.has(lower) && !(whole.endsWith("/>") && (open.some((one) => one.lower === "svg" || one.lower === "math") || lower === "svg"))) {
            if (RAW.has(lower)) {
                const last = new RegExp(`</${name}\\s*>`, "i").exec(text.slice(end + 1));
                if (!last) return wrong(at, start.length, "open", name);
                if (lower === "style") style(text.slice(end + 1, end + 1 + last.index), end + 1);
                end += last.index + last[0].length;
            } else open.push({ name, lower, at });
        }
        at = end + 1;
    }
    for (const one of open.reverse()) if (!ENDS.has(one.lower)) { wrong(one.at, one.name.length + 1, "open", one.name); break; }
}

/** The at-rules whose block holds rules, or the declarations of the rule they are in. */
const GROUP = /^@(media|supports|layer|container|scope|starting-style|(-webkit-)?keyframes)\b/i;

function sheet(text, wrong, supports) {
    // The text without its comments, its strings and what stands between parentheses, in the same places.
    let plain = "", at = 0;
    const blank = (from, to, sign) => { plain += text.slice(from, to).replace(/[^\n]/g, sign); };
    const depth = [];
    while (at < text.length) {
        const one = text[at];
        if (text.startsWith("/*", at)) {
            const end = text.indexOf("*/", at + 2);
            if (end < 0) return wrong(at, 2, "comment", "*/");
            blank(at, end + 2, " ");
            at = end + 2;
        } else if (one === '"' || one === "'") {
            let end = at + 1;
            while (end < text.length && text[end] !== one && text[end] !== "\n") end += text[end] === "\\" ? 2 : 1;
            if (text[end] !== one) return wrong(at, 1, "text");
            blank(at, end + 1, "s");
            at = end + 1;
        } else {
            if (one === "(") depth.push(at);
            if (one === ")") depth.pop();
            plain += depth.length > 0 && one !== "(" && !/[\n{}]/.test(one) ? "x" : one;
            at += 1;
        }
    }
    const blocks = []; // the blocks one is in: { at, checks }
    let from = 0;
    const declaration = (start, end) => {
        const lead = /^\s*/.exec(plain.slice(start, end))[0].length, first = start + lead, words = plain.slice(first, end).trimEnd();
        if (!words || words.startsWith("@") || blocks.length === 0) return;
        const colon = words.indexOf(":"), next = /\n\s*[\w-]+\s*:(?!:)/.exec(words.slice(colon + 1));
        const ends = (length) => { const line = words.slice(0, length).trimEnd().length; wrong(first + Math.max(0, line - 1), 1, "semicolon"); };
        if (colon < 0 || (next && colon > words.indexOf("\n") && words.includes("\n"))) return words.includes("\n") && /:/.test(words) ? ends(words.indexOf("\n")) : wrong(first, words.split("\n")[0].length, "colon");
        if (next) return ends(colon + 1 + next.index);
        const name = words.slice(0, colon).trim(), value = text.slice(first + colon + 1, first + words.length).replace(/\/\*[\s\S]*?\*\//g, " ").replace(/!\s*important\s*$/i, "").trim();
        if (!supports || !blocks.at(-1).checks || !/^[a-z][\w-]*$/i.test(name)) return;
        if (!supports(name, "inherit")) return wrong(first, name.length, "property", name);
        if (value && !/\b(var|env|attr)\(|^-\w+-|\s-(webkit|moz|ms|lily)-/i.test(value) && !supports(name, value)) wrong(first + words.length - words.slice(colon + 1).trimStart().length, words.slice(colon + 1).trim().length, "value", name, value.replace(/\s+/g, " "));
    };
    for (let place = 0; place < plain.length; place++) {
        const one = plain[place];
        if (one === "{") {
            // A line that has no ";" before a rule in a rule.
            const head = plain.slice(from, place), begun = from + /^\s*/.exec(head)[0].length;
            const group = GROUP.test(head.trim());
            blocks.push({ at: place, begun, checks: head.trim().startsWith("@") ? group && (blocks.length === 0 || blocks.at(-1).checks) : true });
            from = place + 1;
        } else if (one === ";" || one === "}") {
            declaration(from, place);
            if (one === "}") { if (blocks.length === 0) return wrong(place, 1, "extra"); blocks.pop(); }
            from = place + 1;
        }
    }
    if (blocks.length > 0) wrong(blocks.at(-1).begun, plain.slice(blocks.at(-1).begun, blocks.at(-1).at + 1).split("\n")[0].length, "brace");
}

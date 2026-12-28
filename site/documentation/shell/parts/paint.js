// The colours of code: paint(text, type) gives HTML, whose classes are in web/site.css. The build paints the blocks of the
// pages with it (shell/blocks.mjs), and a page loads it when its reader changes a line (edit.js). It is the painter of the
// part "AI" too, so the whole documentation has one set of colours.
const safe = (text) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;");

// A language is one regular expression whose named groups are the colours; what no group takes stays as it is.
const by = (rule) => (text) => {
    let out = "", at = 0;
    for (const found of text.matchAll(rule)) {
        const [colour, word] = Object.entries(found.groups).find(([, taken]) => taken !== undefined);
        out += safe(text.slice(at, found.index)) + `<span class="c-${colour}">${safe(word)}</span>`;
        at = found.index + word.length;
    }
    return out + safe(text.slice(at));
};

const js = by(/(?<co>\/\/.*|\/\*[\s\S]*?\*\/)|(?<st>"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)|(?<kw>\b(?:const|let|var|function|class|extends|return|if|else|for|while|of|in|new|this|import|from|export|default|async|await|try|catch|finally|throw|switch|case|break|continue|typeof|instanceof|true|false|null|undefined)\b)|(?<nu>\b\d[\d_]*(?:\.\d+)?\b)|(?<fn>[A-Za-z_$][\w$]*(?=\())|(?<pr>(?<=\.)[A-Za-z_$][\w$]*)|(?<ty>\b[A-Z][a-z]\w*\b)|(?<pu>[{}()[\];,.:])|(?<op>[=+\-*/<>!?&|%]+)/g);
const program = by(/(?<co>\/\/.*|\/\*[\s\S]*?\*\/)|(?<st>"(?:\\.|[^"\\\n])*")|(?<tg>(?<!\w)<\/?[A-Za-z][\w.-]*(?=[\s/>])|\/>|(?<=["'\w}])(?<!\w<[\w<, ]*)>(?!=))|(?<at>(?<=\s)[\w-]+(?==["{]))|(?<kw>(?<=^\s*|\n\s*)(?:state|derived)(?=\s+\w+\s*[:=])|\b(?:include|import|export|extern|abstract|native|as|fun|var|const|record|struct|class|enum|init|this|ref|return|if|else|for|while|in|is|match|when|key|break|continue|try|catch|finally|throw|async|await|spawn|true|false|null)\b)|(?<nu>\b\d[\d_]*(?:\.\d+)?\b)|(?<ty>\b(?:Int|Float|Bool|String|List|Map|Set|Any|Node|Element|[A-Z][a-z]\w*)\b(?!\())|(?<fn>[A-Za-z_]\w*(?=\())|(?<pr>(?<=\.)[A-Za-z_]\w*)|(?<pu>[{}()[\];,.:])|(?<op>[=+\-*/<>!?&|%]+)/g);
/** A program of Froglet, whose tags may hold words: what stands between two tags is text, and has no colour. */
function flet(text) {
    // What one is in, from the outside in: code, a tag, one that closes, or the words between two of them.
    const within = ["code"];
    let at = 0, start = 0, whole = "";
    const cut = (words) => {
        const part = text.slice(start, at);
        whole += words ? safe(part) : program(part);
        start = at;
    };
    while (at < text.length) {
        const now = within.at(-1), rest = text.slice(at, at + 3);
        const opens = /^<\/?(?:[A-Za-z]|>)/.test(rest) && (now === "words" || !/[\w)\]]/.test(text[at - 1] ?? ""));
        if (now === "words" && !opens && rest[0] !== "{") {
            at++;
            continue;
        }
        if (now === "words") cut(true);
        if (opens && now !== "tag" && now !== "closing") {
            within.push(rest[1] === "/" ? "closing" : "tag");
            at++;
        } else if (rest[0] === "\"") at += /^"(?:\\[^]|[^"\\\n])*"?/.exec(text.slice(at))[0].length;
        else if (now === "code" && /^\/[/*]/.test(rest)) at += /^(?:\/\/.*|\/\*[^]*?(?:\*\/|$))/.exec(text.slice(at))[0].length;
        else if (rest[0] === "{") {
            within.push("code");
            at++;
        } else if (rest[0] === "}") {
            if (within.length > 1) within.pop();
            at++;
            if (within.at(-1) === "words") cut(false);
        } else if (now === "tag" && rest.startsWith("/>")) {
            within.pop();
            at += 2;
            if (within.at(-1) === "words") cut(false);
        } else if ((now === "tag" || now === "closing") && rest[0] === ">") {
            within.pop();
            // The end of an element ends its words too.
            if (now === "tag") within.push("words");
            else within.pop();
            at++;
            if (within.at(-1) === "words") cut(false);
        } else at++;
    }
    cut(within.at(-1) === "words");
    return whole;
}
const css = by(/(?<co>\/\*[\s\S]*?\*\/)|(?<kw>@[\w-]+[^{;]*)|(?<tg>[^\s{};:,][^{};,]*(?=[^{};]*\{))|(?<pr>[\w-]+(?=\s*:))|(?<st>"[^"\n]*"|'[^'\n]*')|(?<nu>#[0-9A-Fa-f]{3,8}\b|(?<![\w-])-?\d*\.?\d+(?:px|em|rem|fr|vw|vh|cqi|deg|ms|s|%)?(?![\w-]))|(?<fn>[a-z][\w-]*(?=\())|(?<pu>[{}:;,()])/g);
const moss = by(/(?<co>\/\/.*)|(?<kw>\b(?:style|tokens|breakpoints|page|variant|default|extends|when|in|export)\b|@\w+)|(?<tg>:[a-z][\w-]*(?=\s*\{)|(?<=style )\w+)|(?<pr>[\w-]+(?=\s*:))|(?<st>"[^"\n]*")|(?<nu>#[0-9A-Fa-f]{3,8}\b|(?<![\w-])-?\d*\.?\d+(?:px|em|rem|fr|vw|vh|deg|ms|s|%)?(?![\w-]))|(?<fn>[a-z][\w-]*(?=\())|(?<pu>[{}:;,()|])/g);
const json = by(/(?<pr>"(?:\\.|[^"\\])*"(?=\s*:))|(?<st>"(?:\\.|[^"\\])*")|(?<nu>-?\b\d+(?:\.\d+)?\b)|(?<kw>\b(?:true|false|null)\b)|(?<pu>[{}[\],:…])/g);
const toml = by(/(?<co>#.*)|(?<tg>^\s*\[[^\]\n]*\])|(?<pr>^\s*[\w.-]+(?=\s*=))|(?<st>"[^"\n]*"|'[^'\n]*')|(?<nu>\b\d[\d_]*(?:\.\d+)?\b)|(?<kw>\b(?:true|false)\b)|(?<pu>[=[\]{},])/gm);
const sh = by(/(?<co>(?<=^|\s)#.*)|(?<st>"[^"]*"|'[^']*')|(?<at>(?<=\s)--?[a-z][\w-]*)|(?<fn>^[\w./-]+)/gm);
const words = by(/(?<tg>^#+ .*)|(?<st>`[^`\n]+`)|(?<pu>^\s*(?:-|\d+\.)(?= ))/gm);
const md = (text) => text.split("\n").map((line) => (/^ {5,}\S/.test(line) ? line.match(/^ +/)[0] + sh(line.trimStart()) : words(line))).join("\n");
const tags = by(/(?<co><!--[\s\S]*?-->)|(?<kw><!doctype [^>]*>)|(?<tg><\/?[a-z][\w-]*|(?<=[\w"'\s/-])>|(?<=<[a-z]+)>)|(?<at>[\w-]+(?==["']))|(?<st>(?<==)"[^"]*")/gi);
const html = (text) => text.split(/((?<=<style[^>]*>)[\s\S]*?(?=<\/style>)|(?<=<script[^>]*>)[\s\S]*?(?=<\/script>))/)
    .map((part, at, all) => (at % 2 === 0 ? tags(part) : /<style[^>]*>$/.test(all[at - 1]) ? css(part) : js(part))).join("");
// What a command answers: what passed, what failed, a place in a file, a text between quotes.
const answer = by(/(?<good>(?<=^ {2})ok(?=  ))|(?<bad>(?<=^ {2})FAIL(?=  )|^error \w+)|(?<at>[\w./-]+\.(?:fletx?|ts|js|html|css|moss):\d+(?::\d+)?)|(?<st>"(?:\\.|[^"\\\n])*")/gm);

const LANGUAGES = { js, mjs: js, cjs: js, ts: js, css, moss, json, toml, sh, bash: sh, md, html, htm: html, svg: html, xml: html, answer, flet, fletx: flet, pad: flet, rs: js, cs: js, c: js, cpp: js, h: js, swift: js, py: toml };
export const paint = (text, type) => (LANGUAGES[type] ?? safe)(text);
/** The type of a file, by the ending of its name. */
export const typeOf = (name) => /\.(\w+)$/.exec(name)?.[1].toLowerCase() ?? "";

/** A painted text cut into lines, so that a line can carry a number or a mark; a colour that goes on is closed and opened again. */
export function lines(painted) {
    let open = "";
    return painted.split("\n").map((line) => {
        const whole = open + line;
        open = "";
        for (const [tag] of whole.matchAll(/<span[^>]*>|<\/span>/g)) open = tag === "</span>" ? "" : tag;
        return whole + (open && "</span>");
    });
}

/** "3-5,9" as a set of numbers. */
const numbers = (runs) => new Set((runs ?? "").split(",").filter(Boolean).flatMap((run) => {
    const [from, to = from] = run.split("-").map(Number);
    return Array.from({ length: to - from + 1 }, (_, at) => from + at);
}));

/**
 * The lines of a text as a block shows them, each in its <span class="l">. from numbers them, from that number; marks names the
 * lines that are lit; signs has a letter for each line, "-" one that goes and "+" one that comes; near leaves out of the short
 * view the lines that are further than that from a marked one; answer folds long lines, set back under their own beginning.
 */
export function inLines(text, type, { from = 0, marks = "", signs = "", near = -1, answer: folds = false } = {}) {
    const painted = lines(paint(text, type));
    const ends = text.endsWith("\n");
    if (ends) painted.pop();
    const plain = text.split("\n");
    const lit = numbers(marks);
    const last = painted.length - 1;
    // An answer that is a table keeps its columns: it scrolls, where a sentence folds.
    const table = folds && /[│─]/.test(text);
    const number = (at) => at + (from || 1);
    const kept = (at) => near < 0 || [...lit].some((one) => Math.abs(one - number(at)) <= near);
    return painted.map((line, at) => {
        const names = table ? ["l", "wide"] : ["l"];
        if (signs[at] === "-") names.push("out");
        if (signs[at] === "+") names.push("in");
        if (lit.has(number(at))) names.push("marked");
        if (!kept(at)) names.push("same");
        else if (at > 0 && !kept(at - 1)) names.push("gap");
        const shown = signs ? ` data-n="${signs[at] === " " ? "" : signs[at]}"` : from ? ` data-n="${number(at)}"` : "";
        const back = folds ? ` style="--in:${Math.max(0, plain[at].search(/\S|$/)) + 2}"` : "";
        return `<span class="${names.join(" ")}"${shown}${back}>${folds ? line.replace(/,(?=<|&|")/g, ",<wbr>") : line}${at < last || ends ? "\n" : ""}</span>`;
    }).join("");
}

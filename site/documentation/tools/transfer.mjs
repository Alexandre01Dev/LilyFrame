// Brings the part "AI" into the documentation. Another team writes it as pages of their own, <from>/ai/<page>.html, each with
// its text in every language, and with pieces that a reader can use. This makes of each one a page of the site,
// content/<language>/ai/<page>.fletx, and puts what the pieces need in the folder ai/ of the site.
//
//   node tools/transfer.mjs <from> [page …]     from: the folder that holds ai/, driver/ and paint.js. No page named: all of them
//
// It can be run again as long as nobody has changed these pages here: it writes them anew. When it meets something that it does
// not know, it says so and writes nothing. ENGINE.md has the steps that come before it and after it.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Element, Text, parse } from "./document.mjs";
import { fromLine, pageHash } from "./locales.mjs";

const site = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const [from, ...named] = process.argv.slice(2);
if (!from || !fs.existsSync(path.join(from, "ai"))) stop("node tools/transfer.mjs <folder that holds ai/, driver/ and paint.js> [page …]");
const read = (...parts) => fs.readFileSync(path.join(...parts), "utf8");
function stop(message) {
    process.stderr.write(`${message}\n`);
    process.exit(1);
}
const problems = [];
/** The places outside the documentation that the settings name (links), by their address without the way up to them. */
const places = new Map(Object.entries(JSON.parse(read(site, "tools/settings.json")).links).map(([name, address]) => [address.replace(/^(?:\.\.\/)+/, ""), name]));

// ---- Markup: a page of HTML written as a page of the site

/** A string of Froglet, where "${" would open a value. */
const string = (text) => JSON.stringify(text).replaceAll("${", "\\${");
/** Text between two elements: a brace is written as a string, for it opens a value there. */
const plain = (text) => text.replace(/\s*\n\s*/g, " ").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/[{}](?:[^{}&]*[{}])*/g, (part) => `{${string(part)}}`);
/** A text of several lines, one string a line: a change is then a line in what Git shows. */
const lines = (text) => { const all = text.split("\n"); return `{${all.map((line, at) => string(line + (at < all.length - 1 ? "\n" : ""))).join(" +\n            ")}}`; };
const attributes = (element, change = (name, value) => value) => [...element.attributes].map(([name, value]) => ` ${name}=${string(change(name, value))}`).join("");

class Page {
    constructor(id, language) {
        this.id = `${id} (${language})`;
        this.language = language;
        this.used = new Set(["Page"]);
    }
    wrong(what) { problems.push(`${this.id}: ${what}`); return ""; }
    use(name) { this.used.add(name); return name; }

    /** The address of a link: another page of the part, or somewhere else. */
    link(address) {
        const [, page, section] = /^(?:\.\/)?([\w-]+)\.html(#.*)?$/.exec(address) ?? [];
        if (page) return { page: `ai/${page}${section ?? ""}` };
        if (/(^|\/)(en|fr)\/ai\.html$/.test(address)) return { href: "site:froglet-ai" };
        const place = places.get(address.replace(/^(?:\.\.\/)+/, "").replace(/([?&]lang=)(?:en|fr)\b/, "$1{language}"));
        if (place) return { href: `site:${place}` };
        return /^(#|https?:|mailto:|page:|site:)/.test(address) ? { href: address } : { href: this.wrong(`a link leads to ${address}`) };
    }

    inline(node) {
        return node.childNodes.map((one) => {
            if (one instanceof Text) return plain(one.data);
            if (!(one instanceof Element)) return "";
            const inside = this.inline(one);
            if (one.localName === "a") {
                const { page, href } = this.link(one.getAttribute("href") ?? "");
                // The letter is named by its title, which has changed since these pages were written.
                return page ? `<${this.use("Xref")} page=${string(page)}>${inside}</Xref>` : `<a href=${string(href)}>${href === "site:froglet-ai" ? letter[this.language] : inside}</a>`;
            }
            if (one.className === "yet") return inside ? `<${this.use("Yet")}>${inside}</Yet>` : `<${this.use("Yet")}/>`;
            if (["code", "em", "strong", "b", "i", "kbd"].includes(one.localName) && !one.className) return `<${one.localName}>${inside}</${one.localName}>`;
            if (["br", "wbr"].includes(one.localName)) return `<${one.localName}/>`;
            return this.wrong(`<${one.localName}${one.className && ` class="${one.className}"`}> in a line of text`);
        }).join("");
    }

    /** A block of code: a command and its answer, a question to the inspector, a change, or a piece of a file. */
    code(pre) {
        const typed = pre.querySelector("kbd")?.textContent ?? null, whole = pre.textContent;
        const text = (typed === null ? whole : whole.slice(typed.length)).replace(/^\n/, "").trimEnd();
        const says = (name) => pre.getAttribute(`data-${name}`);
        if (typed !== null) {
            const asks = pre.className === "ask", name = this.use(asks ? "Ask" : "Run");
            return `<${name} ${asks ? "question" : "command"}=${lines(typed)}${text ? ` answer=${lines(text)}` : ""}/>`;
        }
        if (pre.className === "change") return `<${this.use("Change")} file=${string(says("file") ?? "")} text=${lines(text)}/>`;
        if (pre.className) return this.wrong(`<pre class="${pre.className}">`);
        const file = says("file"), own = file ? path.extname(file).slice(1) : "";
        const marks = [["file", file && string(file)], ["type", says("type") && says("type") !== own && string(says("type"))], ["from", says("from") && `{${says("from")}}`], ["fold", says("fold") && `{${says("fold")}}`], ["mark", says("mark") && string(says("mark"))]];
        return `<${this.use("Code")}${marks.map(([name, value]) => (value ? ` ${name}=${value}` : "")).join("")} text=${lines(text)}/>`;
    }

    shot(figure) {
        const img = figure.querySelector("img"), spot = figure.querySelector(".spot"), caption = figure.querySelector("figcaption");
        const name = this.use("Shot"), place = /left:([^;]+);top:([^;]+);width:([^;]+);height:([^;]+)/.exec(spot?.getAttribute("style") ?? "")?.slice(1).map(string).join(", ");
        if (spot && !place) this.wrong("the place of a .spot is not left, top, width, height");
        const start = `<${name} src=${string(picture(img.getAttribute("src")))} alt=${string(img.getAttribute("alt") ?? "")}${place ? ` spot={[${place}]}` : ""}`;
        return caption ? `${start}>${this.inline(caption)}</${name}>` : `${start}/>`;
    }

    /** A piece that a reader can use, or a box: it stays as it is, and the files it names are found from the page. */
    piece(element, indent) {
        const inside = element.children.map((one) => this.block(one, indent + "    ")).filter(Boolean);
        const start = `<${element.localName}${attributes(element, (name, value) => (/^data-.*/.test(name) && /\.\w+$/.test(value) ? (/^pictures\//.test(value) ? `picture:${picture(value)}` : `own:pieces/${value}`) : value))}>`;
        return inside.length ? `${start}\n${inside.map((one) => `${indent}    ${one}`).join("\n")}\n${indent}</${element.localName}>` : `${start}</${element.localName}>`;
    }

    table(table, indent) {
        const row = (tr) => `<tr>${tr.children.map((cell) => `<${cell.localName}>${cell.children.some((one) => one.localName === "dl") ? this.list(cell) : this.inline(cell)}</${cell.localName}>`).join("")}</tr>`;
        const part = (name) => { const one = table.querySelector(name); return one ? [`${indent}    <${name}>`, ...one.children.map((tr) => `${indent}        ${row(tr)}`), `${indent}    </${name}>`] : []; };
        return [`<table>`, ...part("thead"), ...part("tbody"), `${indent}</table>`].join("\n");
    }
    list(cell) { return cell.children.map((dl) => `<dl>${dl.children.map((one) => `<${one.localName}>${this.inline(one)}</${one.localName}>`).join("")}</dl>`).join(""); }

    block(element, indent) {
        const name = element.localName, kind = element.className;
        const component = { lead: "Lead", said: "Said", care: "Care", "run-note": "Aside" }[kind];
        if (name === "h1") return "";
        if (["h2", "h3"].includes(name)) return `${name === "h2" ? "\n" + indent : ""}<${name}${element.id ? ` id=${string(element.id)}` : ""}>${this.inline(element)}</${name}>`;
        if (name === "p" && component) return `<${this.use(component)}>${this.inline(element)}</${component}>`;
        if (name === "p" && !kind) return `<p>${this.inline(element)}</p>`;
        if (["ul", "ol"].includes(name) && !kind) return `<${name}>\n${element.children.map((li) => `${indent}    <li>${this.inline(li)}</li>`).join("\n")}\n${indent}</${name}>`;
        if (name === "pre") return this.code(element);
        if (name === "table") return this.table(element, indent);
        if (kind === "shot") return this.shot(element);
        if (kind === "pair") return `<${this.use("Pair")}>\n${element.children.map((one) => `${indent}    ${this.block(one, indent + "    ")}`).join("\n")}\n${indent}</Pair>`;
        if (["div", "figure"].includes(name) && kind) return this.piece(element, indent);
        return this.wrong(`<${name}${kind && ` class="${kind}"`}>`);
    }

    write(article, last) {
        const body = [...article.children.map((one) => this.block(one, "        ")).filter(Boolean), ...last(this)];
        const scripts = article.querySelectorAll("div, figure").some((one) => one.className && !["shot", "pair", "wide"].includes(one.className)) ? ' scripts="ai"' : "";
        return `include std.dom;\nimport site.{${[...this.used].join(", ")}};\n\nexport fun App(): Node {\n    return <Page${scripts}>\n${body.map((one) => (one.startsWith("\n") ? one : `        ${one}`)).join("\n")}\n    </Page>;\n}\n`;
    }
}

/** Where a picture of the part is kept in the site: with what the examples of the other pages have drawn. */
const picture = (name) => `examples/ai/${name}`;

// ---- The pages

const files = new Map();
const scripts = {};
const all = fs.readdirSync(path.join(from, "ai")).filter((name) => name.endsWith(".html")).map((name) => name.slice(0, -5));
const table = read(site, "coverage", "pages.tsv");
const letter = { en: "Where we stand on AI", fr: "Notre rapport à l’IA" };
for (const name of named.length ? named : all) {
    if (!all.includes(name)) stop(`there is no page ${name} in ${path.join(from, "ai")}`);
    const id = `ai/${name}`, html = read(from, "ai", `${name}.html`);
    if (!new RegExp(`^${id}\t`, "m").test(table)) problems.push(`${id}: it is not in coverage/pages.tsv`);
    scripts[name] = [...html.matchAll(/<script\b[^>]*\ssrc="([^"]+)"/g)].map(([, one]) => one).filter((one) => !one.endsWith("docs.js"));
    let english = "";
    for (const [, language, inside] of html.matchAll(/<article lang="([\w-]+)">([\s\S]*?)<\/article>/g)) {
        const article = parse(`<article>${inside.trim()}</article>`).firstElementChild, page = new Page(id, language);
        // The first page of the part ends with a link to what the owner of LilyFrame thinks of AI: one link, and no more.
        const last = () => (name === "index" && !article.querySelectorAll("a").some((one) => /\/ai\.html$/.test(one.getAttribute("href") ?? "")) ? [`<p><a href="site:froglet-ai">${letter[language]}</a></p>`] : []);
        const text = page.write(article, last), title = article.querySelector("h1")?.textContent;
        if (language === "en") english = text;
        const said = language === "en" ? new RegExp(`^${id}\t[^\t]*\t([^\t]*)`, "m").exec(table)?.[1] : JSON.parse(read(site, "locales", `${language}.json`))[`page/${id}`];
        if (title !== said) problems.push(`${id} (${language}): its title is “${title}”, and the site says “${said}” (${language === "en" ? "coverage/pages.tsv" : `locales/${language}.json`})`);
        files.set(path.join("content", language, `${id}.fletx`), language === "en" ? text : `// from: ${pageHash(english)}\n${text}`);
    }
}

// ---- What the pieces need: their scripts and the pages they run, in the folder ai/; their pictures, with those of the examples

const copies = new Map();
const copy = (folder, to, leaves = () => false) => {
    for (const entry of fs.readdirSync(path.join(from, folder), { recursive: true, withFileTypes: true })) {
        const file = path.relative(path.join(from, folder), path.join(entry.parentPath, entry.name)).split(path.sep).join("/");
        if (entry.isFile() && !entry.name.startsWith(".") && !leaves(file)) copies.set(path.posix.join(to, file), path.join(from, folder, file));
    }
};
copy("ai", "ai/pieces", (file) => /\.(html|css)$/.test(file) && !file.includes("/") || file.startsWith("pictures/"));
copy("ai/pictures", "examples/ai/pictures");
if (fs.existsSync(path.join(from, "driver"))) copy("driver", "ai/driver", (file) => /^(check\/|NOTES\.md|index\.html|driver\.css)/.test(file));
copies.set("ai/paint.js", path.join(from, "paint.js"));

// The colours that the pieces write are those of the pond at night: here they are the tokens of shell/docs.moss, so that the
// pieces have a day too. What lies on a picture of a page keeps its own, for the picture does not change.
const tokens = { "#cfe9e41a": "veil", "#cfe9e41c": "veil", "#cfe9e430": "veilMore", "#cfe9e433": "veilMore", "#cfe9e43d": "veilMore", "#ffffff26": "veilMore", "#ffcf5c": "focus", "#07161b": "ground", "#0a2129": "deep", "#5f8c8a": "pad", "#8fb0ad": "faint", "#72cede": "water", "#7fd6a066": "glow" };
const onPicture = /\.(screen|outline|spot)\b/;
const dressed = read(from, "ai", "ai.css").replace(/([^{}]*)\{([^{}]*)\}/g, (rule, head, body) => {
    const named = body.replace(/var\(--(soft|ink|words|lead|faint|thin|line|water|pink|lamp|good|deep|lit|veil|out|over|margin)\b/g, (all, name) => (["out", "over", "margin"].includes(name) ? all : `var(--lf-${name}`));
    const coloured = onPicture.test(head) ? named : named.replace(/#[0-9a-f]{3,8}\b/gi, (colour) => (tokens[colour.toLowerCase()] ? `var(--lf-${tokens[colour.toLowerCase()]})` : colour));
    return `${head}{${coloured.replace(/\bFira,sans-serif/g, "var(--lf-textFont)").replace(/\bJB,monospace/g, "var(--lf-monoFont)").replace(/\bNews,Georgia,serif/g, "var(--lf-saidFont)")}}`;
});
const driver = fs.existsSync(path.join(from, "driver", "driver.css")) ? read(from, "driver", "driver.css").replace(/\bJB,/g, '"JetBrains Mono",') : "";
files.set("ai/style.css", `/* Made by tools/transfer.mjs, from ai.css and driver.css of the part "AI". */\n${dressed}\n${driver}\n/* The driver is a stage: it has its own night, by day too. */\n:root:not([data-theme="dark"]) .driver-here{padding:26px clamp(14px,2.4vw,34px) 30px;border-radius:14px;background:#07161B;color-scheme:dark}\n@media(max-width:760px){:root:not([data-theme="dark"]) .driver-here{margin-left:calc(var(--margin)*-1);margin-right:calc(var(--margin)*-1);border-radius:0}}\n`);
files.set("ai/page.js", `// Made by tools/transfer.mjs. The scripts of each page of the part "AI".\nconst scripts = ${JSON.stringify(scripts)};\nconst page = location.pathname.split("/").at(-1).replace(/\\.html$/, "") || "index";\nfor (const one of scripts[page] ?? []) import(\`./pieces/\${one}\`);\n`);

if (problems.length) stop(`${problems.join("\n")}\nNothing is written.`);
for (const [name, text] of files) {
    fs.mkdirSync(path.dirname(path.join(site, name)), { recursive: true });
    fs.writeFileSync(path.join(site, name), text);
}
for (const [name, file] of copies) {
    fs.mkdirSync(path.dirname(path.join(site, name)), { recursive: true });
    fs.copyFileSync(file, path.join(site, name));
}
process.stdout.write(`${[...files.keys()].filter((name) => name.startsWith("content/")).length} pages, ${copies.size} files of the pieces\n`);

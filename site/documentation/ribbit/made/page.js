// The files of a small application as one page, that a frame can draw. Text in, text out: nothing here touches a document,
// and it is the same in Node (tests/page.test.mjs).
//
//   import { pageOf } from "./page.js";
//   const { html, bare, sheets } = pageOf(files, { page: "index.html", others: { "lily.png": "data:image/png;base64,…" } });
//   frame.setAttribute("sandbox", "allow-scripts allow-forms allow-modals");   // the page sees nothing of yours
//   frame.srcdoc = html;
//
// Style sheets, scripts, modules, workers, pictures and fetch() find the files of the folder by their names. What Froglet's
// compiler made of the folder's programs comes in `made` (maker.js): the page is then the one that `frog build --target
// web` writes. The lines of index.html keep their numbers, so that a mistake in the page has the place that the reader sees.
//
// The page talks to its frame's owner in a few messages, { ribbit: … } (keeper, below); preview.js is the other end.

import { guard } from "./guard.js";

const KINDS = { css: "text/css", js: "text/javascript", mjs: "text/javascript", json: "application/json", svg: "image/svg+xml", html: "text/html", txt: "text/plain", md: "text/plain" };
const kindOf = (name) => KINDS[/\.(\w+)$/.exec(name)?.[1].toLowerCase()] ?? "text/plain";
/** A text as an address. An apostrophe is written as a sign too: the address may stand between two of them. */
const inline = (kind, text, name = "") => `data:${kind};charset=utf-8${name && `;file=${encodeURIComponent(name).replaceAll("'", "%27")}`},${encodeURIComponent(text).replaceAll("'", "%27")}`;
const script = (name) => /\.m?js$/.test(name);
/** A program of Froglet, which a compiler reads, not a page. */
export const isProgram = (name) => /\.fletx?$/.test(name);

/** The name of a file that another one asks for: "./primes.js", from "js/main.js". */
export function near(name, from = "") {
    const way = name.startsWith("/") ? [] : from.split("/").slice(0, -1);
    for (const step of name.replace(/[?#].*$/, "").replace(/^\//, "").split("/")) {
        if (step === "..") way.pop();
        else if (step !== ".") way.push(step);
    }
    return way.join("/");
}

const TAG = /<script\b[^>]*\btype=["']application\/froglet["'][^>]*>\s*<\/script>/gi;
const srcOf = (tag) => /\bsrc=["'](?:\.\/)?([^"']+)["']/.exec(tag)?.[1] ?? "";

/** The page of a folder: the one that was asked for, index.html, or the only one there is; "" when it has none. */
export function firstPage(files, page = "") {
    if (page in files) return page;
    if ("index.html" in files) return "index.html";
    return Object.keys(files).find((name) => name.endsWith(".html")) ?? "";
}

/** The programs of Froglet that a folder starts: those that its page names, else main. */
export function programsOf(files, page = "") {
    const named = [...(files[firstPage(files, page)] ?? "").matchAll(TAG)].map(([tag]) => srcOf(tag)).filter((name) => name in files);
    if (named.length > 0) return named;
    const main = ["main.fletx", "main.flet", "app.fletx"].find((name) => name in files) ?? Object.keys(files).find((name) => name.endsWith(".fletx")) ?? Object.keys(files).find(isProgram);
    return main ? [main] : [];
}

/**
 * The page of a folder: { html, bare, sheets, title, prints }. bare is the page without what its style sheets say, and sheets the text
 * of each: when two pages have the same bare, only sheets have changed, and the page that runs can take them as it is. prints: a program without a screen, and what it prints.
 *   files    { name: text }
 *   page     which page, when the folder has several
 *   others   the files that are no text, { name: address }: "data:…", or an address that any page may read
 *   ahead    a script that runs before those of the page (a stand-in for what a browser has not)
 *   css      a last hand on the text of a style sheet: (text, name) => text
 *   made     [{ entry, module }], what compile() of froglet-page.js answered for each program
 *   runtime  the text of froglet-run.js, with made
 */
export function pageOf(files, { page, others = {}, ahead = "", css = (text) => text, made = [], runtime = "" } = {}) {
    const texts = { ...files };
    for (const name of Object.keys(files).filter(script)) texts[name] = guard(files[name]);
    let name = firstPage(files, page), templates = "", moss = "";
    const starts = (entry) => `<script type="module" src="${jsOf(entry)}"></script>`;
    for (const { entry, module } of made) {
        texts[jsOf(entry)] = programScript(module);
        texts[VM] = runtime;
        for (const [id, html] of Object.entries(module.templates ?? {})) templates += `<template id="${id}">${html}</template>`;
        moss += module.css ?? "";
    }
    if (moss) for (const one of ["main.moss", ...Object.keys(files).filter((one) => one.endsWith(".moss"))]) texts[one.replace(/\.moss$/, ".css")] ??= moss;
    if (made.length > 0) {
        const own = files[name];
        if (own && TAG.test(own)) {
            TAG.lastIndex = 0;
            texts[name] = own.replace(TAG, (tag) => (srcOf(tag) in files ? starts(srcOf(tag)) : tag)).replace('<script type="module"', (tag) => templates + tag);
        } else if (own) texts[name] = own.replace(/(?=<\/body>)|$/i, () => templates + starts(made[0].entry));
        else {
            name = "main.html";
            texts[name] = shell(`${moss ? '<link rel="stylesheet" href="main.css">' : ""}${made.some(({ module }) => !module.screen) ? `<style>${PRINTED}</style>` : ""}`, templates + starts(made[0].entry));
        }
    } else if (!name) {
        // A folder without a page: all its sheets, and its script.
        name = "index.html";
        const main = ["main.js", "index.js"].find((one) => one in files) ?? Object.keys(files).find(script);
        texts[name] = shell(Object.keys(files).filter((one) => one.endsWith(".css")).map((one) => `<link rel="stylesheet" href="${one}">`).join(""), main ? `<script type="module" src="${main}"></script>` : "");
    }
    return new Folder(texts, files, others, css).page(name, ahead, made.some(({ module }) => !module.screen));
}

const VM = "froglet-vm.js";
const jsOf = (entry) => entry.replace(/\.fletx?$/, ".js");
const shell = (head, body) => `<!doctype html>\n<html>\n<head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1">\n<title>main</title>\n${head}</head>\n<body>\n${body}\n</body>\n</html>\n`;
/** What a program without a screen prints. */
const PRINTED = "html{background:#101114;color:#e9e9e6}body{margin:0}.printed{margin:0;padding:16px 18px;font:13.5px/1.65 'JetBrains Mono',ui-monospace,Menlo,Consolas,monospace;white-space:pre-wrap;overflow-wrap:anywhere;tab-size:4}";

/** The script of a program: the one that the compiler gave, and what a page lends it. */
const programScript = ({ program, screen, lines }) => `import { froglet } from "./${VM}";
const files = ${JSON.stringify(lines?.files ?? [])}, places = ${JSON.stringify(lines?.at ?? [])};
const at = (ip, from) => {
let a = 0, b = places.length / 4;
while (a < b) { const m = (a + b) >> 1; if (places[m * 4] <= ip) a = m + 1; else b = m; }
return a > 0 && places[a * 4 - 4] >= from ? places.slice(a * 4 - 3, a * 4) : null;
};
const fail = (stopped, message, code) => {
const [file, line, column] = stopped?.at ?? [];
ribbit.wrong({ file: files[file]?.replace(/^\\//, "") ?? "", line, column, message, code });
};
const print = ${screen ? "console" : `{ log: ribbit.print, error: ribbit.print }`};
const history = { pushState() {}, replaceState() {}, back() {}, length: 1, state: null }, location = { pathname: "/", search: "", hash: "", href: "/" };
export const { call } = froglet({ limit: 1000, beat: (work) => setTimeout(work, 0), at, fail, document, window, console: print, history, location, setTimeout, setInterval, clearTimeout, clearInterval, queueMicrotask, requestAnimationFrame, cancelAnimationFrame, IntersectionObserver, ResizeObserver, MutationObserver })(${JSON.stringify(program)});
`;

/** An address that stands for a style sheet in `bare`. */
const placeOf = (name) => `ribbit-sheet:${encodeURIComponent(name)}`;

class Folder {
    constructor(texts, files, others, css) {
        this.texts = texts;
        this.files = files; // as the reader wrote them
        this.others = others;
        this.css = css;
    }
    has(name) { return name in this.texts || name in this.others; }
    /** The address that a file has in the page: the file itself. inside: the files that hold this one. */
    address(name, inside = []) {
        if (name in this.others) return this.others[name];
        const text = script(name) ? this.script(name, inside) : name.endsWith(".css") ? this.sheet(name, inside) : this.texts[name];
        return inline(kindOf(name), text);
    }
    /** A style sheet, with the pictures and the sheets that it asks for. */
    sheet(name, inside = []) {
        if (inside.includes(name)) return "";
        const within = [...inside, name];
        const whole = this.css(this.texts[name], name).replace(/@import\s+(?:url\()?["']([^"']+)["']\)?\s*;/g, (all, other) => (near(other, name) in this.texts ? this.sheet(near(other, name), within) : all));
        return whole.replace(/url\((["']?)([^"')]+)\1\)/g, (all, sign, other) => (this.has(near(other, name)) ? `url("${this.address(near(other, name), within)}")` : all));
    }
    /** A script for a worker, which has no map of the modules: each one it imports is an address in it. It may turn as long as
     *  it likes: nobody waits for it. */
    script(name, inside = []) {
        const within = [...inside, name];
        return (this.files[name] ?? this.texts[name]).replace(IMPORTS, (all, before, sign, other) => (this.asks(other, name) && !within.includes(near(other, name)) ? `${before}${sign}${this.address(near(other, name), within)}${sign}` : all));
    }
    /** A script of the page: a module of the folder has the name app:/<file>, and the page a map of them. */
    module(name, text = this.texts[name]) {
        return text.replace(IMPORTS, (all, before, sign, other) => (this.asks(other, name) ? `${before}${sign}app:/${encodeURI(near(other, name))}${sign}` : all));
    }
    /** The address of a script of the page. It says its name in two ways: a browser reads the last line of a script only when
     *  the script has no mistake. */
    named(name, text) { return inline("text/javascript", `${text}\n//# sourceURL=app:/${encodeURI(name)}`, name); }
    asks(other, name) { return /^\.{0,2}\//.test(other) && near(other, name) in this.texts; }

    page(page, ahead, prints) {
        const sheets = {}, names = Object.keys(this.texts), scripts = names.filter(script);
        const modules = {};
        for (const name of scripts) modules[`app:/${encodeURI(name)}`] = this.named(name, this.module(name));
        let all = scripts.filter((name) => name !== VM).map((name) => this.texts[name]).join("\n");
        // Every change stays on its line.
        let bare = this.texts[page].replace(/<link\b[^>]*>/gi, (tag) => {
            const name = near(value(tag, "href"), page);
            if (!/\bstylesheet\b/i.test(value(tag, "rel"))) return /\bicon\b|\bmanifest\b/i.test(value(tag, "rel")) ? keepLines(tag) : tag;
            if (!(name in this.texts)) return tag;
            sheets[name] = this.sheet(name);
            const media = value(tag, "media");
            return `<link rel="stylesheet"${media ? ` media="${media}"` : ""} data-file="${name}" href="${placeOf(name)}">${keepLines(tag)}`;
        }).replace(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi, (whole, words, inside) => {
            const asked = value(words, "src"), name = near(asked, page), module = /\bmodule\b/i.test(value(words, "type"));
            if (!asked) {
                all += inside;
                if (module) return `<script${words}>${this.module(page, guard(inside))}</script>`;
                return /^$|javascript/i.test(value(words, "type")) ? `<script${words}>${guard(inside)}</script>` : whole;
            }
            if (!(name in this.texts)) return whole;
            if (module) return `<script type="module" data-file="${name}">import "app:/${encodeURI(name)}";</script>${keepLines(whole)}`;
            const waits = /\b(defer|async)\b/i.exec(words.replace(/=\s*("[^"]*"|'[^']*')/g, ""))?.[1];
            return `<script${waits ? ` ${waits}` : ""} src="${this.named(name, this.texts[name])}"></script>${keepLines(whole)}`;
        }).replace(/(<(?:img|source|video|audio|image|input|track)\b[^>]*?\s(?:src|href|poster)=)(["'])([^"']+)\2/gi, (whole, start, sign, name) => (this.has(near(name, page)) ? `${start}${sign}${this.address(near(name, page))}${sign}` : whole));
        // What a server would give, for a page that asks for it. The sources of a program are not there, nor what is made of them.
        const asks = /\bnew Worker\(|\bfetch\(|"std\.http\b/.test(all), given = Object.keys(this.files).filter((name) => !/\.(fletx?|moss|pad)$/.test(name));
        const served = asks ? Object.fromEntries([...given, ...Object.keys(this.others)].map((name) => [name, this.address(name)])) : {};
        const told = { page, pages: names.filter((name) => name.endsWith(".html")), served, prints };
        const before = `<script src="${inline("text/javascript", `(${keeper})(${JSON.stringify(told)})`)}"></script>`
            + (ahead ? `<script src="${inline("text/javascript", ahead)}"></script>` : "")
            + (scripts.length > 0 ? `<script type="importmap">${JSON.stringify({ imports: modules })}</script>` : "");
        const after = [/<head[^>]*>/i, /<html[^>]*>/i, /<!doctype[^>]*>/i].find((one) => one.test(bare));
        bare = after ? bare.replace(after, (tag) => tag + before) : before + bare;
        let html = bare;
        for (const [name, text] of Object.entries(sheets)) html = html.replaceAll(`"${placeOf(name)}"`, () => `"${inline("text/css", text)}"`);
        return { html, bare, sheets, prints, title: (/<title[^>]*>([^<]*)<\/title>/i.exec(bare)?.[1] ?? "").trim() };
    }
}

const IMPORTS = /(\bfrom\s*|\bimport\s*\(?\s*)(["'])([^"'\n]+)\2/g;
const keepLines = (text) => "\n".repeat(text.split("\n").length - 1);
function value(tag, name) {
    return new RegExp(`(?:^|\\s)${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "i").exec(tag)?.slice(1).find((one) => one !== undefined) ?? "";
}

/**
 * What runs in the page before its own scripts; it is written there as it is here, so it calls nothing of this file.
 *   it says    ready { empty }, wrong { file, line, column, message, code, late }, was { fields, at }, open { page | link }, escape
 *   it hears   sheet { name, text }, asks, takes { fields, at }
 */
function keeper({ page, pages, served, prints }) {
    const say = (ribbit, what = {}) => parent.postMessage({ ribbit, ...what }, "*");
    let started = false, printed = 0;

    // ---- What goes wrong, with its place in the reader's files
    const nameOf = (address) => {
        if (address.startsWith("app:/")) return decodeURI(address.slice(5));
        const [, name] = /^data:[^,]*;file=([^,;]*),/.exec(address) ?? [];
        if (name) return decodeURIComponent(name);
        return address === "about:srcdoc" ? page : "";
    };
    // The first place of the reader's files that an error went through.
    const placeOf = (error) => {
        for (const [, address, line, column] of String(error?.stack ?? "").matchAll(/((?:app:|data:|about:srcdoc)[^\s()]*?):(\d+):(\d+)/g)) if (nameOf(address)) return { file: nameOf(address), line: Number(line), column: Number(column) };
        return { file: "" };
    };
    const wrong = (problem) => say("wrong", { late: started, ...problem });
    addEventListener("error", (event) => {
        if (!(event instanceof ErrorEvent)) return;
        const file = nameOf(event.filename ?? "");
        wrong({ ...(file ? { file, line: event.lineno, column: event.colno } : placeOf(event.error)), message: event.message.replace(/^Uncaught (?:\w*Error: )?/, ""), code: event.error?.name ?? "" });
    });
    addEventListener("unhandledrejection", ({ reason }) => {
        wrong({ ...placeOf(reason), message: String(reason?.message ?? reason), code: reason?.name ?? "" });
    });
    let turns = 0, since = 0;
    globalThis.ribbit = {
        wrong,
        /** Each loop calls it at each turn (guard.js). */
        turn() {
            if (++turns & 15) return;
            const now = performance.now();
            if (!since) { since = now; queueMicrotask(() => { since = 0; }); }
            if (now - since < 1000) return;
            since = 0;
            throw Object.assign(new Error("This loop turned for more than a second, so it was stopped."), { name: "Loop" });
        },
        print(text) {
            if (++printed > 1000) return;
            const place = document.querySelector("pre.printed") ?? document.body.appendChild(Object.assign(document.createElement("pre"), { className: "printed" }));
            place.append(printed === 1000 ? "…" : String(text), "\n");
            if (started && printed === 1) say("ready", { empty: false });
        },
    };

    // ---- What a page in a frame of its own has not: a place to keep things, a server, an address
    for (const name of ["localStorage", "sessionStorage"]) {
        const kept = new Map();
        const store = { get length() { return kept.size; }, key: (at) => [...kept.keys()][at] ?? null, getItem: (key) => kept.get(String(key)) ?? null, setItem: (key, text) => { kept.set(String(key), String(text)); }, removeItem: (key) => { kept.delete(String(key)); }, clear: () => kept.clear() };
        try { Object.defineProperty(window, name, { value: store, configurable: true }); } catch { /* the browser's own is there */ }
    }
    if (Object.keys(served).length > 0) {
        const own = (name) => served[String(name).replace(/^\.?\//, "").replace(/[?#].*$/, "")] ?? name, Work = window.Worker, get = window.fetch;
        window.Worker = function (name, options) { return new Work(own(name), options); };
        window.fetch = (name, options) => get(typeof name === "string" ? own(name) : name, options);
    }
    addEventListener("click", (event) => {
        const link = event.target.closest?.("a[href]"), to = link?.getAttribute("href") ?? "";
        if (!link || event.defaultPrevented) return;
        event.preventDefault();
        if (to.startsWith("#")) (to === "#" ? document.documentElement : document.getElementById(decodeURIComponent(to.slice(1))))?.scrollIntoView();
        else if (/^https?:/.test(to)) say("open", { link: to });
        else if (pages.includes(to.replace(/^\.?\//, "").replace(/[?#].*$/, ""))) say("open", { page: to.replace(/^\.?\//, "").replace(/[?#].*$/, "") });
    });
    addEventListener("keydown", (event) => { if (event.key === "Escape" && !event.defaultPrevented) say("escape"); });

    // ---- The page that comes after this one goes on from where the reader is
    const touched = new Set(), fields = () => [...document.querySelectorAll("input:not([type=file]), textarea, select")];
    const kind = (field) => (/^(checkbox|radio)$/.test(field.type) ? "checked" : "value");
    addEventListener("input", (event) => { if (event.isTrusted) touched.add(event.target); }, true);
    addEventListener("message", ({ data, source }) => {
        if (source !== parent || !data?.ribbit) return;
        if (data.ribbit === "sheet") for (const link of document.querySelectorAll("link[data-file]")) {
            if (link.dataset.file !== data.name) continue;
            let style = link.nextElementSibling;
            if (style?.dataset.sheet !== data.name) {
                style = Object.assign(document.createElement("style"), { media: link.media });
                style.dataset.sheet = data.name;
                link.after(style);
            }
            style.textContent = data.text;
            link.disabled = true;
        }
        if (data.ribbit === "asks") say("was", { count: fields().length, fields: fields().map((field, at) => (touched.has(field) ? [at, field[kind(field)]] : null)).filter(Boolean), at: [scrollX, scrollY] });
        if (data.ribbit === "takes") {
            const now = fields();
            if (now.length === data.count) for (const [at, text] of data.fields) {
                const field = now[at];
                touched.add(field);
                if (field[kind(field)] === text) continue;
                field[kind(field)] = text;
                field.dispatchEvent(new Event("input", { bubbles: true }));
            }
            scrollTo(...data.at);
        }
    });

    // A program that is started by the page has had its first turn when the page is loaded.
    addEventListener("load", () => setTimeout(() => {
        started = true;
        say("ready", { empty: prints && printed === 0 });
    }));
}

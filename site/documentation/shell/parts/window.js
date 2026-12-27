// The window of a lesson: the page of an application as one text, that the reader's own browser can draw in a frame. The build
// makes the first one, which is in the HTML of the page (shell/blocks.mjs); edit.js makes the next ones, when the reader
// changes a line. Nothing here touches a page: it is text in, text out, the same in Node and in a browser.
import { STAND_IN } from "./stand-in.js";

const KINDS = { css: "text/css", js: "text/javascript", mjs: "text/javascript", json: "application/json", svg: "image/svg+xml", html: "text/html", txt: "text/plain", png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", ico: "image/x-icon", woff2: "font/woff2", mp4: "video/mp4", webm: "video/webm", mp3: "audio/mpeg", m4a: "audio/mp4", wav: "audio/wav", ogg: "audio/ogg", flac: "audio/flac" };
/** A text as an address. An apostrophe is written as a sign too: the address may stand between two of them. */
const inline = (kind, text) => `data:${kind};charset=utf-8,${encodeURIComponent(text).replaceAll("'", "%27")}`;
const kindOf = (name) => KINDS[/\.(\w+)$/.exec(name)?.[1].toLowerCase()] ?? "application/octet-stream";

/** The name of a file that another one asks for: "./primes.js", from "js/main.js". */
function near(name, from = "") {
    const way = name.startsWith("/") ? [] : from.split("/").slice(0, -1);
    for (const step of name.replace(/[?#].*$/, "").replace(/^\//, "").split("/")) {
        if (step === "..") way.pop();
        else if (step !== ".") way.push(step);
    }
    return way.join("/");
}

/** An application: the name of its folder, its files of text, [{ name, text }], and the others, [{ name, data }] in base64.
 *  window is what example.json says of its window. */
export class Folder {
    constructor(folder, files, others = [], window = {}) {
        this.folder = folder;
        this.texts = new Map(files.map(({ name, text }) => [name, text]));
        this.others = new Map(others.map(({ name, data }) => [name, data]));
        this.window = window;
    }
    has(name) { return this.texts.has(name) || this.others.has(name); }
    /** The address that a file has in the page: the file itself. */
    address(name) {
        if (this.others.has(name)) return `data:${kindOf(name)};base64,${this.others.get(name)}`;
        const text = /\.m?js$/.test(name) ? this.script(name) : /\.css$/.test(name) ? this.sheet(name) : this.texts.get(name);
        return inline(kindOf(name), text);
    }
    /** A style sheet with the pictures and the sheets it asks for. Where the page draws its own title bar, it is told where the
     *  buttons of the window are, as it is in LilyFrame. */
    sheet(name, text = this.texts.get(name)) {
        const inside = text.replace(/@import\s+(?:url\()?["']([^"']+)["']\)?\s*;/g, (all, other) => (this.texts.has(near(other, name)) ? this.sheet(near(other, name)) : all));
        const placed = this.window.bar === "page" ? inside.replace(/env\(\s*titlebar-area-(x|y|height|width)\b[^()]*\)/g, (all, what) => ({ x: "76px", y: "0px", height: "44px", width: "calc(100vw - 76px)" })[what]) : inside;
        return placed.replace(/url\((["']?)([^"')]+)\1\)/g, (all, sign, other) => (this.has(near(other, name)) ? `url("${this.address(near(other, name))}")` : all));
    }
    /** A script whose modules are addresses of their own. */
    script(name, text = this.texts.get(name)) {
        const known = (all, before, sign, other) => (/^\.{0,2}\//.test(other) && this.has(near(other, name)) ? `${before}${sign}${this.address(near(other, name))}${sign}` : all);
        return text.replace(/(\bfrom\s*|\bimport\s*\(?\s*)(["'])([^"'\n]+)\2/g, known);
    }
    /** Whether the page is an application with a name: it links a manifest that is there. */
    named(page) {
        const link = /<link\b[^>]*\brel="manifest"[^>]*>/i.exec(this.texts.get(page) ?? "")?.[0];
        return Boolean(link) && this.texts.has(near(value(link, "href"), page));
    }
    /** The title of the window, as FrogLight gives it: the one of the page, or the name in its manifest, for an application that
     *  has one; else its own name and the folder's. */
    title(page) {
        if (!this.named(page)) return `FrogLight — ${this.folder}`;
        const text = this.texts.get(page);
        const own = (/<title[^>]*>([\s\S]*?)<\/title>/i.exec(text)?.[1] ?? "").trim();
        if (own) return own;
        try { return JSON.parse(this.texts.get(near(value(/<link\b[^>]*\brel="manifest"[^>]*>/i.exec(text)[0], "href"), page))).name ?? this.folder; } catch { return this.folder; }
    }
    /** The ground of a page: what its sheets say of body, or of html, when it is a colour alone. The water under the window
     *  takes it. */
    light(page) {
        const text = this.texts.get(page) ?? "";
        const sheets = [...text.matchAll(/<link\b[^>]*\bhref="([^"]+\.css)"[^>]*>|<style[^>]*>([\s\S]*?)<\/style>/gi)].map(([, name, inside]) => inside ?? this.texts.get(near(name, page)) ?? "").join("\n").replace(/\/\*[\s\S]*?\*\//g, "");
        let found = "";
        for (const [, body] of sheets.matchAll(/(?:^|[}\s,])(?:html|body)\s*\{([^}]*)\}/g)) found = /(?:^|[;\s])background(?:-color)?\s*:\s*((?:#[\da-f]{3,8}|[a-z]+|(?:rgb|hsl|oklch|oklab|lch|lab|color|light-dark|color-mix)\((?:[^()]|\([^()]*\))*\)))\s*(?:;|$)/i.exec(body)?.[1] ?? found;
        return found || "#ffffff";
    }
}

/** What the page finds in the place of a server or of a disk: its own files, by their names. */
const served = (folder, names) => `{
const files = ${JSON.stringify(Object.fromEntries(names.map((name) => [name, folder.address(name)])))};
const own = (name) => files[String(name).replace(/^\\.?\\//, "").replace(/[?#].*$/, "")];
const worker = window.Worker, get = window.fetch;
window.Worker = function (name, options) { return new worker(own(name) ?? name, options); };
window.fetch = (name, options) => get(own(name) ?? name, options);
}`;

// The page and the documentation around it, in a few messages. A changed sheet takes the place of the old one, and nothing else
// moves; before the page starts again it says what is written in its fields, and it finds it there afterwards. This is what
// LilyFrame does with --watch. The title of the window follows the one of the page. A link would be read from the address of the
// documentation: one to a place of the page (#…) goes there, and another goes nowhere, since a window here has one page.
const KEEPER = `{
const fields = () => [...document.querySelectorAll("input:not([type=file]), textarea, select")];
const kind = (field) => (/^(checkbox|radio)$/.test(field.type) ? "checked" : "value");
addEventListener("message", (event) => {
const { data, source } = event;
if (source !== parent || !data || !data.lesson) return;
event.stopImmediatePropagation();
if (data.sheet) for (const style of document.querySelectorAll("style[data-file]")) if (style.dataset.file === data.sheet) style.textContent = data.text;
if (data.scheme && /light.*dark|dark.*light/.test(getComputedStyle(document.documentElement).colorScheme + document.documentElement.style.colorScheme.replace(/^(light|dark)$/, "light dark"))) document.documentElement.style.colorScheme = data.scheme;
if (data.asks) parent.postMessage({ lesson: true, fields: fields().map((field) => field[kind(field)]), at: [scrollX, scrollY] }, "*");
if (data.fields) {
fields().forEach((field, at) => { if (data.fields[at] !== undefined && field[kind(field)] !== data.fields[at]) { field[kind(field)] = data.fields[at]; field.dispatchEvent(new Event("input", { bubbles: true })); } });
scrollTo(...data.at);
}
});
addEventListener("DOMContentLoaded", () => {
const title = document.querySelector("title");
if (title) new MutationObserver(() => parent.postMessage({ lesson: true, title: document.title }, "*")).observe(title, { childList: true });
});
addEventListener("click", (event) => {
const to = event.defaultPrevented ? null : event.target.closest?.("a[href]")?.getAttribute("href");
if (!to) return;
event.preventDefault();
if (to[0] === "#") location.hash = to;
});
}`;

function value(tag, name) {
    return new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "i").exec(tag)?.slice(1).find((one) => one !== undefined) ?? "";
}
const close = (code, name) => code.replaceAll(`</${name}`, `<\\/${name}`);

/** What a page of LilyFrame finds and a browser has not, when these scripts ask for it: a script to run before them, or "". */
export const standIn = (scripts) => (/\blilyframe\b|\blocalStorage\b/.test(scripts) ? STAND_IN : "");

/** The page of an application, whole: { html, title, light }. */
export function whole(folder, page) {
    const text = folder.texts.get(page) ?? "";
    let scripts = "";
    let html = text.replace(/<link\b[^>]*>/gi, (tag) => {
        const name = near(value(tag, "href"), page);
        if (/\bstylesheet\b/i.test(value(tag, "rel"))) return folder.texts.has(name) ? `<style data-file="${name}">${close(folder.sheet(name), "style")}</style>` : tag;
        return "";
    }).replace(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi, (all, words, inside) => {
        const asked = value(words, "src"), name = near(asked, page);
        const module = /\bmodule\b/i.test(value(words, "type"));
        const code = asked ? (folder.texts.has(name) ? folder.script(name) : null) : module ? folder.script(page, inside) : inside;
        if (code === null) return all;
        scripts += asked ? folder.texts.get(name) : inside;
        // A script that waits for the page is an address of its own here.
        if (asked && (module || /\b(defer|async)\b/i.test(words))) return `<script${module ? ' type="module"' : " defer"} src="${inline("text/javascript", code)}"></script>`;
        return `<script${module ? ' type="module"' : ""}>${close(code, "script")}</script>`;
    }).replace(/(<(?:img|source|video|audio|image)\b[^>]*?\s(?:src|href|poster)=)(["'])([^"']+)\2/gi, (all, start, sign, name) => (folder.has(near(name, page)) ? `${start}${sign}${folder.address(near(name, page))}${sign}` : all))
        .replace(/(\ssrcset=)(["'])([^"']+)\2/gi, (all, start, sign, list) => start + sign + list.split(",").map((one) => { const [name, ...size] = one.trim().split(/\s+/); return [folder.has(near(name, page)) ? folder.address(near(name, page)) : name, ...size].join(" "); }).join(", ") + sign);
    for (const [name, other] of folder.texts) if (/\.m?js$/.test(name)) scripts += other;
    const asks = /\bnew Worker\(|\bfetch\(/.test(scripts);
    const ahead = [KEEPER];
    if (asks) ahead.push(served(folder, [...folder.texts.keys(), ...folder.others.keys()].filter((name) => !name.endsWith(".html"))));
    if (standIn(scripts)) ahead.push(standIn(scripts));
    const before = ahead.map((code) => `<script>${close(code, "script")}</script>`).join("");
    html = /<head[^>]*>/i.test(html) ? html.replace(/<head[^>]*>/i, (tag) => tag + before) : before + html;
    return { html, title: folder.title(page), light: folder.window.light ?? folder.light(page) };
}

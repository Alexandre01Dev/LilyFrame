// What LilyFrame has, read from its sources: every property, selector, element, interface, function, message and name that a page of the
// reference must hold.
//
//   node coverage/inventory.mjs <a clone of LilyFrame>     writes coverage/features.tsv: family, name
//
// check.mjs then looks for each name, in <code>, on the pages of its family, in English and in French.
import { readFileSync, readdirSync, writeFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url)), repo = process.argv[2];
if (!repo) { console.error("usage: node coverage/inventory.mjs <a clone of LilyFrame>"); process.exit(64); }
const read = (...at) => readFileSync(join(repo, ...at), "utf8");
const features = new Map();
const put = (family, names, least) => {
    const set = new Set([...names].map((name) => name.trim()).filter(Boolean));
    if (set.size < least) throw new Error(`${family}: ${set.size} names, at least ${least} expected. The source has moved.`);
    features.set(family, [...set].sort((a, b) => (a < b ? -1 : 1)));
};
const list = (source, start) => { const at = source.indexOf(start); if (at < 0) throw new Error(`Not found: ${start}`); return [...source.slice(at, source.indexOf("];", at)).matchAll(/"([^"]+)"/g)].map((m) => m[1]); };
const plain = (name) => !name.startsWith("-");

// CSS
const compiler = (...at) => read("native", "lilyframe-compiler", "src", ...at);
put("css-property", compiler("supported.txt").split("\n").flatMap((line) => line.split("|")[0].split(" ")).filter(plain), 300);
const selector = compiler("selector.rs");
put("css-pseudo-class", ["AT_REST", "STRUCTURAL", "WITH_ARGUMENTS"].flatMap((name) => list(selector, `const ${name}:`)).filter(plain).map((name) => `:${name}`), 60);
put("css-pseudo-element", list(selector, "const PSEUDO_ELEMENTS:").map((name) => `::${name}`), 20);
const rules = readdirSync(join(repo, "native", "lilyframe-compiler", "src")).filter((name) => name.endsWith(".rs")).map((name) => compiler(name)).join("\n");
put("css-rule", ["media", "supports", "layer", "container", "scope", "keyframes", "starting-style", "function", "import", "font-face", "property", "counter-style", "position-try", "view-transition", "namespace", "page", "font-feature-values", "font-palette-values"].filter((name) => rules.includes(`"${name}"`)).map((name) => `@${name}`), 8);

// HTML
const html = read("native", "lilyframe-jsbridge", "src", "dom", "js", "03-html.js");
const old = new Set("acronym basefont big center nobr noembed noframes plaintext rb rtc strike tt listing xmp dir font frame frameset marquee param applet bgsound blink isindex keygen multicol nextid spacer menuitem image command content element shadow".split(" "));
const generic = html.slice(html.indexOf("class HTMLUnknownElement"), html.indexOf("HTML_INTERFACES[t] = HTMLElement;"));
put("html-element", [...html.matchAll(/(?:iface|htmlInterface)\('HTML\w+', '([^']+)'/g)].flatMap((m) => m[1].split(" ")).concat([...generic.matchAll(/'([a-z0-9 ]+)'/g)].flatMap((m) => m[1].split(" "))).filter((name) => /^[a-z][a-z0-9]*$/.test(name) && !old.has(name)), 90);

// The interfaces that a page's scripts have
const inner = new Set("BlobRecord ChildNodeMixin CSSRuleList ExactDecimal FormFields IdbReader IdbWriter NonDocumentTypeChildNodeMixin OpaqueRange ParentNodeMixin Slot Stamp TextDecoderImpl TextEncoderImpl VideoPlaybackQuality WebGLObject HTMLUnknownElement".split(" "));
const dom = join("native", "lilyframe-jsbridge", "src", "dom", "js");
const scripts = [...readdirSync(join(repo, dom)).filter((name) => name.endsWith(".js")).map((name) => read(dom, name)), ...["media.js", "webgl.js", "wasm.js"].map((name) => read("native", "lilyframe-jsbridge", "src", name))].join("\n");
put("web-interface", [...scripts.matchAll(/^\s*class ([A-Z]\w+)/gm)].map((m) => m[1]).filter((name) => !inner.has(name)).concat("TextDecoder", "TextEncoder", "WebAssembly", "Intl"), 150);

// window.lilyframe, member by member
const host = read(dom, "09-host.js"), from = host.indexOf("makeLilyframe = "), to = host.indexOf("lilyframeObject = Object.freeze");
if (from < 0 || to < from) throw new Error("window.lilyframe has moved");
const parts = {};
let part = "";
for (const line of host.slice(from, to).split("\n")) {
    const begins = /^\s{4}const (fs|pty|node|plugins|dialog|shell|menu) = /.exec(line);
    if (begins) part = begins[1];
    const member = /^\s{6}(?:async )?([a-zA-Z0-9]+)(?::|\()/.exec(line);
    if (part && member) (parts[part] ??= new Set()).add(member[1]);
}
put("host-member", Object.entries(parts).flatMap(([name, members]) => [...members].map((member) => `${name}.${member}`)), 20);

// The C library
const header = read("native", "lilyframe-embed", "include", "lilyframe_embed.h").replace(/\/\*[\s\S]*?\*\//g, "");
put("c-function", [...header.matchAll(/\b(lfe_\w+)\s*\(/g)].map((m) => m[1]).filter((name) => !/^lfe_(wake|function|gl_function|view|reply)$/.test(name)), 45);
put("c-type", [...header.matchAll(/typedef struct (lfe_\w+)/g)].map((m) => m[1]).concat([...header.matchAll(/^\s*(LFE_[A-Z0-9_]+)\s*(?:=|,)/gm)].map((m) => m[1]), [...header.matchAll(/^#define (LFE_[A-Z0-9_]+)[ \t]+\S/gm)].map((m) => m[1])).filter((name) => !/^LFE_(API|CALL|EXPORT|H)$/.test(name)), 20);

// The inspector
const messages = ["native/lilyframe-host/src/inspect.rs", "native/froglight/src/inspector.rs", "native/lilyframe-host/src/inspect_panels.rs", "native/lilyframe-host/src/inspect_agent.rs", "native/lilyframe-host/src/inspect_device.rs"].filter((file) => existsSync(join(repo, file))).map((file) => read(file)).join("\n");
put("inspector-message", [...messages.matchAll(/"((?:agent|attr|class|console|device|idb|inline|network|node|overlay|paint|prefs|sources|storage|style|tree)\.[a-zA-Z]+)"/g)].map((m) => m[1]).filter((name) => !/\.(?:css|js|json|html|get)$/.test(name) || name === "device.get").concat("hello", "stats", "changes", "undo", "dock", "open", "close"), 40);

// The packages: what each one exports
for (const [name, folder] of [["lily.app"], ["lily.router"], ["lily.workspace"], ["lilyframe.webgl"], ["lilyframe.graphic"], ["lilyframe.willow"], ["graphic.angle"], ["graphic.willow"], ["engine.shader"]].map(([n]) => [n, join("packages", n)])) {
    const files = readdirSync(join(repo, folder), { recursive: true }).map(String).filter((file) => /\.fletx?$/.test(file) && !/(^|[\\/])(native|tests?|examples?|\.lily)[\\/]|_test\.flet$|\.native\.|\.web\./.test(file));
    const found = files.flatMap((file) => [...read(folder, file).matchAll(/^export (?:async )?(?:fun|record|class|const|let|var|enum|interface|type|store|struct|object)\s+([A-Za-z]\w*)/gm)].map((m) => m[1]));
    put(`package:${name}`, found, 1);
}

const lines = [...features].flatMap(([family, names]) => names.map((name) => `${family}\t${name}`));
writeFileSync(join(here, "features.tsv"), "# What LilyFrame has, written by inventory.mjs from its sources. Do not change it by hand.\nfamily\tname\n" + lines.join("\n") + "\n");
for (const [family, names] of features) console.log(`${String(names.length).padStart(4)}  ${family}`);
console.log(`${lines.length} names`);

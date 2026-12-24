// A document for Node, small enough to read: what a compiled page needs to draw itself, and nothing more. The build runs
// each page's program once on it (programs.mjs) and writes down the elements the program made. There is no layout, no
// style and no event here: a program that asks for the size of an element is told that nobody knows it yet, and a
// listener or a timer is only counted, so that the build can say which page wants to live in the browser (`wants`).
//
// parse() reads the HTML that frog and this file write: closed elements, quoted attributes. It is not a browser's parser
// and stops on anything else. misplaced() lists what a browser would move while reading the same HTML.

const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
const RAW = new Set(["script", "style"]);
const SVG = "http://www.w3.org/2000/svg";
const NAMED = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0" };

export const escapeText = (text) => text.replace(/&/g, "&amp;").replace(/\u00a0/g, "&nbsp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
export const escapeAttribute = (text) => text.replace(/&/g, "&amp;").replace(/\u00a0/g, "&nbsp;").replace(/"/g, "&quot;");
const unescape = (text) => text.replace(/&(?:#(\d+)|#x([0-9a-f]+)|(\w+));/gi, (all, decimal, hex, name) =>
    decimal ? String.fromCodePoint(+decimal) : hex ? String.fromCodePoint(parseInt(hex, 16)) : NAMED[name] ?? all);

export class Node {
    constructor(document, nodeType, nodeName) {
        this.ownerDocument = document;
        this.nodeType = nodeType;
        this.nodeName = nodeName;
        this.parentNode = null;
        this.childNodes = [];
    }
    get parentElement() { return this.parentNode instanceof Element ? this.parentNode : null; }
    get firstChild() { return this.childNodes[0] ?? null; }
    get lastChild() { return this.childNodes.at(-1) ?? null; }
    get nextSibling() { return this.parentNode?.childNodes[this.parentNode.childNodes.indexOf(this) + 1] ?? null; }
    get children() { return this.childNodes.filter((node) => node instanceof Element); }
    get childElementCount() { return this.children.length; }
    get firstElementChild() { return this.children[0] ?? null; }
    get lastElementChild() { return this.children.at(-1) ?? null; }
    get textContent() { return this.childNodes.map((node) => node.textContent).join(""); }
    set textContent(text) {
        this.replaceChildren();
        if (text !== "") this.appendChild(new Text(this.ownerDocument, String(text)));
    }
    contains(node) {
        for (let at = node; at; at = at.parentNode) if (at === this) return true;
        return false;
    }
    /** Puts nodes (or strings, or the children of a fragment) before `next`, or last when it is null. */
    insert(items, next) {
        for (const item of items) {
            const node = item instanceof Node ? item : new Text(this.ownerDocument, String(item));
            if (node.contains(this)) throw new Error(`a <${node.nodeName.toLowerCase()}> cannot be put inside itself`);
            if (node instanceof DocumentFragment) {
                this.insert([...node.childNodes], next);
                continue;
            }
            node.remove();
            const at = next ? this.childNodes.indexOf(next) : this.childNodes.length;
            if (at < 0) throw new Error("the node to insert before is not a child of this element");
            this.childNodes.splice(at, 0, node);
            node.parentNode = this;
        }
    }
    append(...items) { this.insert(items, null); }
    prepend(...items) { this.insert(items, this.firstChild); }
    appendChild(node) { this.insert([node], null); return node; }
    insertBefore(node, next) { this.insert([node], next ?? null); return node; }
    before(...items) { this.parentNode?.insert(items, this); }
    after(...items) { this.parentNode?.insert(items, this.nextSibling); }
    replaceWith(...items) {
        const parent = this.parentNode;
        if (!parent) return;
        parent.insert(items, this);
        if (!items.includes(this)) this.remove();
    }
    replaceChildren(...items) {
        for (const node of this.childNodes) node.parentNode = null;
        this.childNodes = [];
        this.append(...items);
    }
    remove() {
        if (!this.parentNode) return;
        this.parentNode.childNodes.splice(this.parentNode.childNodes.indexOf(this), 1);
        this.parentNode = null;
    }
    cloneNode(deep = false) {
        const copy = this.bare();
        if (deep) for (const node of this.childNodes) copy.appendChild(node.cloneNode(true));
        return copy;
    }
    /** Every element below this one, in the order of the text. */
    *elements() {
        for (const node of this.childNodes) {
            if (!(node instanceof Element)) continue;
            yield node;
            yield* node.elements();
        }
    }
    querySelectorAll(selector) {
        const test = matcher(selector);
        return [...this.elements()].filter(test);
    }
    querySelector(selector) {
        const test = matcher(selector);
        for (const element of this.elements()) if (test(element)) return element;
        return null;
    }
    addEventListener(type) { this.ownerDocument.wants.add(`a listener of "${type}" on ${this.nodeName.toLowerCase()}`); }
    removeEventListener() {}
}

export class Text extends Node {
    constructor(document, data) {
        super(document, 3, "#text");
        this.data = data;
    }
    get textContent() { return this.data; }
    set textContent(text) { this.data = String(text); }
    bare() { return new Text(this.ownerDocument, this.data); }
}

export class DocumentFragment extends Node {
    constructor(document) { super(document, 11, "#document-fragment"); }
    bare() { return new DocumentFragment(this.ownerDocument); }
}

/** An element's style attribute, a property at a time. */
class Style {
    constructor(element) {
        this.element = element;
        this.text = "";
        this.values = new Map();
    }
    read() {
        const text = this.element.getAttribute("style") ?? "";
        if (text !== this.text) {
            this.text = text;
            this.values = new Map();
            // A value may hold a ; between quotes or parentheses: the name of a font, an address.
            for (const [, name, value] of text.matchAll(/([-\w]+)\s*:\s*((?:"[^"]*"|'[^']*'|\([^)]*\)|[^;"'(])*)/g)) this.values.set(name, value.trim());
        }
        return this.values;
    }
    write() {
        this.text = [...this.values].map(([name, value]) => `${name}:${value}`).join(";");
        if (this.text) this.element.setAttribute("style", this.text);
        else this.element.removeAttribute("style");
    }
    getPropertyValue(name) { return this.read().get(name) ?? ""; }
    getPropertyPriority() { return ""; }
    setProperty(name, value) {
        this.read().set(name, String(value));
        this.write();
    }
    removeProperty(name) {
        this.read().delete(name);
        this.write();
    }
}

export class Element extends Node {
    constructor(document, name, namespace = null) {
        super(document, 1, namespace ? name : name.toUpperCase());
        this.localName = namespace ? name : name.toLowerCase();
        this.namespaceURI = namespace;
        this.attributes = new Map();
    }
    get tagName() { return this.nodeName; }
    get id() { return this.getAttribute("id") ?? ""; }
    set id(value) { this.setAttribute("id", value); }
    get className() { return this.getAttribute("class") ?? ""; }
    set className(value) { this.setAttribute("class", value); }
    get classes() { return this.className.split(/\s+/).filter(Boolean); }
    get classList() {
        const write = (names) => { this.className = [...names].join(" "); };
        return {
            contains: (name) => this.classes.includes(name),
            add: (...names) => write(new Set([...this.classes, ...names])),
            remove: (...names) => write(this.classes.filter((name) => !names.includes(name))),
            toggle: (name, on = !this.classes.includes(name)) => {
                write(on ? new Set([...this.classes, name]) : this.classes.filter((other) => other !== name));
                return on;
            },
            replace: (from, to) => write(this.classes.map((name) => (name === from ? to : name))),
        };
    }
    get style() { return (this.styles ??= new Style(this)); }
    get value() { return this.getAttribute("value") ?? ""; }
    set value(value) { this.setAttribute("value", value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    setAttribute(name, value) { this.attributes.set(name, String(value)); }
    removeAttribute(name) { this.attributes.delete(name); }
    hasAttribute(name) { return this.attributes.has(name); }
    toggleAttribute(name, on = !this.hasAttribute(name)) {
        if (!on) this.removeAttribute(name);
        else if (!this.hasAttribute(name)) this.setAttribute(name, "");
        return on;
    }
    get nextElementSibling() { return this.parentNode?.children[this.parentNode.children.indexOf(this) + 1] ?? null; }
    get previousElementSibling() { return this.parentNode?.children[this.parentNode.children.indexOf(this) - 1] ?? null; }
    matches(selector) { return matcher(selector)(this); }
    closest(selector) {
        const test = matcher(selector);
        for (let at = this; at instanceof Element; at = at.parentNode) if (test(at)) return at;
        return null;
    }
    focus() {}
    blur() {}
    bare() {
        const copy = this.localName === "template" ? new HTMLTemplateElement(this.ownerDocument) : new Element(this.ownerDocument, this.localName, this.namespaceURI);
        for (const [name, value] of this.attributes) copy.attributes.set(name, value);
        if (copy.content) copy.content = this.content.cloneNode(true);
        return copy;
    }
}
for (const name of ["offsetWidth", "offsetHeight", "offsetLeft", "offsetTop", "clientWidth", "clientHeight", "scrollWidth", "scrollHeight", "getBoundingClientRect"]) {
    Object.defineProperty(Element.prototype, name, { get() { throw new Error(`${name}: nobody knows the size of an element when the site is built`); } });
}

export class HTMLTemplateElement extends Element {
    constructor(document) {
        super(document, "template");
        this.content = new DocumentFragment(document);
    }
}

export class Document extends Node {
    constructor() {
        super(null, 9, "#document");
        /** What the program asked of a browser: its listeners and its timers. */
        this.wants = new Set();
        this.documentElement = new Element(this, "html");
        this.head = new Element(this, "head");
        this.body = new Element(this, "body");
        this.documentElement.append(this.head, this.body);
        this.appendChild(this.documentElement);
        this.activeElement = null;
        this.title = "";
        this.templates = new Map();
    }
    get ownerDocument() { return this; }
    set ownerDocument(value) {}
    createElement(name) { return name.toLowerCase() === "template" ? new HTMLTemplateElement(this) : new Element(this, name); }
    createElementNS(namespace, name) { return new Element(this, name, namespace); }
    createTextNode(text) { return new Text(this, String(text)); }
    createDocumentFragment() { return new DocumentFragment(this); }
    getElementById(id) { return this.templates.get(id) ?? this.querySelector(`#${id}`); }
}

// ---- Selectors: names, #id, .class, [attribute="value"], a list with commas, a descendant or a child.

const matchers = new Map();
function matcher(selector) {
    if (!matchers.has(selector)) matchers.set(selector, compile(selector));
    return matchers.get(selector);
}
function compile(selector) {
    const simple = (text) => {
        const parts = [...text.matchAll(/^([\w-]+|\*)|#([\w-]+)|\.([\w-]+)|\[([\w-]+)(?:="([^"]*)"|=([\w-]+))?\]/g)];
        if (parts.map((part) => part[0]).join("") !== text) throw new Error(`the build's document does not know the selector ${selector}`);
        return (element) => parts.every(([, name, id, cls, attribute, quoted, plain]) =>
            name ? name === "*" || element.localName === name.toLowerCase() : id ? element.id === id : cls ? element.classes.includes(cls)
                : (quoted ?? plain) === undefined ? element.hasAttribute(attribute) : element.getAttribute(attribute) === (quoted ?? plain));
    };
    const alternatives = selector.split(",").map((alternative) => {
        const words = alternative.trim().split(/\s*(>)\s*|\s+/).filter(Boolean);
        const tests = words.map((word) => (word === ">" ? word : simple(word)));
        const test = (element, at) => {
            if (!tests[at](element)) return false;
            if (at === 0) return true;
            if (tests[at - 1] === ">") return element.parentNode instanceof Element && test(element.parentNode, at - 2);
            for (let up = element.parentNode; up instanceof Element; up = up.parentNode) if (test(up, at - 1)) return true;
            return false;
        };
        return (element) => test(element, tests.length - 1);
    });
    return (element) => alternatives.some((test) => test(element));
}

// ---- HTML in and out.

/** Reads HTML into a fragment of `document`. */
export function parse(html, document = new Document()) {
    const root = document.createDocumentFragment();
    let open = root;
    const stack = [];
    let at = 0;
    const stop = (why) => { throw new Error(`${why}, at "${html.slice(at, at + 60)}"`); };
    while (at < html.length) {
        const tag = html.indexOf("<", at);
        const end = tag < 0 ? html.length : tag;
        if (end > at) {
            let text = unescape(html.slice(at, end));
            // A browser drops the line break that opens a <pre>; serialize() writes one more for it.
            if (open.localName === "pre" && open.childNodes.length === 0) text = text.replace(/^\n/, "");
            if (text) open.appendChild(new Text(document, text));
        }
        if (tag < 0) break;
        at = tag;
        if (html.startsWith("<!--", at)) {
            const close = html.indexOf("-->", at);
            if (close < 0) stop("a comment is not closed");
            at = close + 3;
            continue;
        }
        const closing = /^<\/([\w:-]+)\s*>/.exec(html.slice(at, at + 200));
        if (closing) {
            const parent = stack.pop();
            const name = open.namespaceURI ? open.localName : open.localName?.toLowerCase();
            if (!parent || name !== (open.namespaceURI ? closing[1] : closing[1].toLowerCase())) stop(`</${closing[1]}> closes <${name ?? "nothing"}>`);
            open = parent;
            at += closing[0].length;
            continue;
        }
        const opening = /<([a-zA-Z][\w:-]*)((?:\s+[^\s=>/"']+(?:\s*=\s*(?:"[^"]*"|'[^']*'))?)*)\s*(\/?)>/y;
        opening.lastIndex = at;
        const found = opening.exec(html);
        if (!found) stop("a tag is not one the build can read");
        const [whole, name, attributes, self] = found;
        const namespace = name === "svg" ? SVG : open.namespaceURI ?? null;
        const element = namespace ? document.createElementNS(namespace, name) : document.createElement(name);
        for (const [, key, double, single] of attributes.matchAll(/([^\s=>/"']+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'))?/g)) element.attributes.set(key, unescape(double ?? single ?? ""));
        open.appendChild(element);
        at += whole.length;
        if (VOID.has(element.localName) || (self && namespace)) continue;
        if (RAW.has(element.localName)) {
            const close = html.indexOf(`</${element.localName}`, at);
            if (close < 0) stop(`<${element.localName}> is not closed`);
            element.appendChild(new Text(document, html.slice(at, close)));
            at = html.indexOf(">", close) + 1;
            continue;
        }
        // The children of a template are in its content.
        stack.push(open);
        open = element.content ?? element;
        if (element.content) open.localName = "template";
    }
    if (stack.length > 0) stop(`<${open.localName}> is not closed`);
    return root;
}

const LINES = new Set(("article aside blockquote details div dl dd dt figure footer form h1 h2 h3 h4 header hr li main nav ol p pre section table "
    + "thead tbody tr ul").split(" "));
/** The HTML of a node, itself included; of a fragment, its children. lines puts each block of the page on a line of its own. */
export function serialize(node, lines = false) {
    if (node instanceof Text) return RAW.has(node.parentNode?.localName) ? node.data : escapeText(node.data);
    const inside = (node.content ?? node).childNodes.map((child) => serialize(child, lines && node.localName !== "pre")).join("");
    if (!(node instanceof Element)) return inside;
    const attributes = [...node.attributes].map(([name, value]) => (value === "" ? ` ${name}` : ` ${name}="${escapeAttribute(value)}"`)).join("");
    const open = `${lines && LINES.has(node.localName) ? "\n" : ""}<${node.localName}${attributes}>`;
    if (VOID.has(node.localName) && !node.namespaceURI) return open;
    const first = node.localName === "pre" && node.firstChild instanceof Text && node.firstChild.data.startsWith("\n") ? "\n" : "";
    return `${open}${first}${inside}</${node.localName}>`;
}

// A program can put a <figure> in a <p>, but a browser that reads the same HTML ends the <p> first, and the page is not the
// one that was drawn. These are the rules of the HTML standard that move an element, for what a page of text can hold.
const ENDS_P = new Set(("address article aside blockquote details dialog dir div dl fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 "
    + "header hgroup hr li main menu nav ol p pre search section summary table ul dd dt").split(" "));
const SCOPE = new Set(["button", "caption", "table", "td", "th", "template", "svg", "object"]);
const ENDS_ITSELF = { li: ["li"], dt: ["dt", "dd"], dd: ["dt", "dd"] };
const TABLE = { table: ["caption", "colgroup", "thead", "tbody", "tfoot"], thead: ["tr"], tbody: ["tr"], tfoot: ["tr"], tr: ["td", "th"] };
const HEADING = /^h[1-6]$/;

/** Where a browser would read another tree than this one: a sentence for each place. */
export function misplaced(root) {
    const found = [];
    const what = (element) => {
        const id = element.getAttribute("data-example");
        const text = element.textContent.replace(/\s+/g, " ").trim();
        return id ? `<Example id="${id}"/>` : element.hasAttribute("data-code") ? "<Code>" : `<${element.localName}>${text ? ` ("${text.length > 50 ? text.slice(0, 50) + "…" : text}")` : ""}`;
    };
    const inside = (parent, element, why = "a browser ends the first where the second begins") => found.push(`${what(element)} stands in a <${parent}>: ${why}`);
    /** The nearest element around this one that has one of these names, without leaving what `closed` says. */
    const around = (element, names, closed) => {
        for (let up = element.parentNode; up instanceof Element && !closed(up.localName); up = up.parentNode) if (names.includes(up.localName)) return up.localName;
        return null;
    };
    for (const element of root.elements()) {
        const name = element.localName;
        const parent = element.parentNode instanceof Element ? element.parentNode.localName : "";
        if (ENDS_P.has(name) && around(element, ["p"], (up) => SCOPE.has(up))) inside("p", element);
        if (["a", "button", "form"].includes(name) && around(element, [name], () => false)) inside(name, element);
        const same = ENDS_ITSELF[name] && around(element, ENDS_ITSELF[name], (up) => !["address", "div", "p", "li", "dt", "dd"].includes(up) && ENDS_P.has(up));
        if (same) inside(same, element);
        if (HEADING.test(name) && HEADING.test(parent)) inside(parent, element);
        if (TABLE[parent] && !TABLE[parent].includes(name)) inside(parent, element, `it holds ${TABLE[parent].map((tag) => `<${tag}>`).join(", ")} only`);
        if (["tr", "td", "th", "thead", "tbody", "tfoot"].includes(name) && !TABLE[parent]) inside(parent || "page", element, "its place is in a <table>");
        if (TABLE[name] && element.childNodes.some((node) => node instanceof Text && node.data.trim())) found.push(`a <${name}> holds words that are in none of its cells: ${what(element)}`);
    }
    return found;
}

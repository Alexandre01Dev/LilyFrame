// The document a page's scripts run on: its nodes, made from the engine's tree. Each change becomes a record for the engine
// (INTERFACE.md, 5), which lays out and draws. What elements do of their own is in elements.js, where they are in boxes.js.
import { Target, handlers } from './events.js';
import { selector } from './selectors.js';
import { Style, Names, dataset } from './style.js';

export const HTML = 'http://www.w3.org/1999/xhtml', SVG = 'http://www.w3.org/2000/svg';
const VOID = /^(area|base|br|col|embed|hr|img|input|link|meta|param|source|track|wbr)$/, RAW = /^(script|style|noscript)$/, LOADS = /^(style|src|srcset|poster|(xlink:)?href)$/;
const wrong = (message, name) => { throw new DOMException(message, name); };

/** The nodes in a node, as they are now: a script that keeps the list sees it change. */
export class NodeList extends Array {
  item(at) { return this[at] ?? null; }
  namedItem(name) { return this.find(one => one.id === name || one.getAttribute?.('name') === name) || null; }
}
const NONE = Object.freeze(new NodeList());

export class Node extends Target {
  constructor(doc = globalThis.document) {
    super();
    Object.assign(this, { $doc: doc || this, $parent: null, $kids: NONE, $n: doc ? doc.$next++ : 0 });
  }
  get ownerDocument() { return this.$doc === this ? null : this.$doc; }
  get parentNode() { return this.$parent; }
  get parentElement() { return this.$parent?.nodeType === 1 ? this.$parent : null; }
  get childNodes() { return this.$kids; }
  get firstChild() { return this.$kids[0] || null; }
  get lastChild() { return this.$kids.at(-1) || null; }
  get nextSibling() { return this.$beside(1); }
  get previousSibling() { return this.$beside(-1); }
  get isConnected() { const root = this.getRootNode(); return root === this.$doc || !!root.$host?.isConnected; }
  get nodeValue() { return null; }
  get baseURI() { return this.$doc.$base; }
  $beside(step) { return this.$parent?.$kids[this.$parent.$kids.indexOf(this) + step] || null; }
  $above() { return this.$parent; }
  /** The element around it, through the edge of a shadow tree. */
  get $around() { return this.$parent?.$host || this.parentElement; }
  getRootNode() {
    let at = this;
    while (at.$parent) at = at.$parent;
    return at;
  }
  hasChildNodes() { return this.$kids.length > 0; }
  isSameNode(other) { return this === other; }
  contains(other) {
    while (other && other !== this) other = other.$parent;
    return !!other;
  }
  compareDocumentPosition(other) {
    if (this === other) return 0;
    if (this.getRootNode() !== other.getRootNode()) return 35;
    return this.contains(other) ? 20 : other.contains(this) ? 10 : follows(this, other) ? 4 : 2;
  }

  // ---- Its place among others ----
  remove() { this.$parent?.$take(this); }
  before(...nodes) { this.$parent?.$put(this.$doc.$together(nodes), this); }
  after(...nodes) { this.$parent?.$put(this.$doc.$together(nodes), this.nextSibling); }
  replaceWith(...nodes) {
    const parent = this.$parent, next = this.nextSibling;
    if (!parent) return;
    parent.$take(this);
    parent.$put(this.$doc.$together(nodes), nodes.includes(next) ? null : next);
  }
  appendChild(node) { return this.insertBefore(node, null); }
  insertBefore(node, next) {
    if (!(node instanceof Node)) throw new TypeError('This is not a node.');
    if (next && next.$parent !== this) wrong('The node before which this one goes is not a child of this node.', 'NotFoundError');
    this.$put(node, next);
    return node;
  }
  removeChild(node) {
    if (node?.$parent !== this) wrong('The node to be removed is not a child of this node.', 'NotFoundError');
    this.$take(node);
    return node;
  }
  replaceChild(node, old) {
    if (old?.$parent !== this) wrong('The node to be replaced is not a child of this node.', 'NotFoundError');
    old.replaceWith(node);
    return old;
  }
  normalize() {
    for (const one of [...this.$kids]) {
      const next = one.nextSibling;
      if (one.nodeType !== 3) one.normalize();
      else if (!one.data) one.remove();
      else if (next?.nodeType === 3) { next.data = one.data + next.data; one.remove(); }
    }
  }

  // ---- The two ways a tree changes ----
  $put(node, next = null) {
    if (this.$kids === NONE && !this.$holds) wrong('This node cannot have children.', 'HierarchyRequestError');
    if (node.contains(this)) wrong('The new child contains the parent.', 'HierarchyRequestError');
    if (node.nodeType === 11) return void [...node.$kids].forEach(one => this.$put(one, next));
    if (next === node) next = node.nextSibling;
    const doc = this.$doc, was = node.isConnected;
    if (was) doc.$leaving(node);
    const old = node.$parent;
    if (old) old.$detach(node);
    this.$kids.splice(next ? this.$kids.indexOf(next) : this.$kids.length, 0, node);
    node.$parent = this;
    const here = this.isConnected;
    if (here || was) doc.$ids = null;
    if (here) {
      if (this.$raw) doc.$tell({ o: 'raw', i: this.$n, x: this.textContent });
      else if (node.$n && !this.$shadow) doc.$tell({ o: 'insert', p: this.$n, b: numbered(node.nextSibling), n: node.$given(this.getRootNode().$host) });
      if (!was) doc.$entered(node);
    } else if (was && node.$n && !old.$shadow) doc.$tell({ o: 'remove', p: old.$n, i: node.$n });
    if (was && !here) doc.$left(node);
    doc.$saw({ type: 'childList', target: this, addedNodes: [node], nextSibling: next, previousSibling: node.previousSibling });
  }
  $take(node) {
    const doc = this.$doc, here = this.isConnected, next = node.nextSibling;
    if (here) doc.$leaving(node);
    if (node.$parent !== this) return;                        // a listener of `blur` moved it
    this.$detach(node);
    if (here) {
      doc.$ids = null;
      if (this.$raw) doc.$tell({ o: 'raw', i: this.$n, x: this.textContent });
      else if (node.$n && !this.$shadow) doc.$tell({ o: 'remove', p: this.$n, i: node.$n });
      doc.$left(node);
    }
    doc.$saw({ type: 'childList', target: this, removedNodes: [node], nextSibling: next });
  }
  $detach(node) {
    const at = this.$kids.indexOf(node);
    this.$kids.copyWithin(at, at + 1).length--;
    node.$parent = null;
  }
}
Object.entries({ ELEMENT_NODE: 1, TEXT_NODE: 3, COMMENT_NODE: 8, DOCUMENT_NODE: 9, DOCUMENT_FRAGMENT_NODE: 11, DOCUMENT_POSITION_DISCONNECTED: 1, DOCUMENT_POSITION_PRECEDING: 2, DOCUMENT_POSITION_FOLLOWING: 4, DOCUMENT_POSITION_CONTAINS: 8, DOCUMENT_POSITION_CONTAINED_BY: 16 }).forEach(([name, value]) => { Node[name] = Node.prototype[name] = value; });

/** The engine knows no comment: the next node it knows. */
const numbered = node => {
  while (node && !node.$n) node = node.nextSibling;
  return node?.$n;
};
/** Whether `b` comes after `a` in the document. */
export function follows(a, b) {
  const way = node => { const all = []; for (let at = node; at; at = at.$parent) all.unshift(at); return all; };
  const one = way(a), other = way(b);
  let depth = 0;
  while (one[depth] && one[depth] === other[depth]) depth++;
  if (!one[depth] || !other[depth]) return one.length < other.length;
  const kids = one[depth - 1]?.$kids || [];
  return kids.indexOf(one[depth]) < kids.indexOf(other[depth]);
}

class CharacterData extends Node {
  constructor(data = '', doc) { super(doc); this.$text = String(data); }
  get data() { return this.$text; }
  set data(value) {
    const old = this.$text;
    this.$text = value === null ? '' : String(value);
    if (old !== this.$text && this.$n && this.isConnected) {
      this.$doc.$tell(this.$parent.$raw ? { o: 'raw', i: this.$parent.$n, x: this.$parent.textContent } : { o: 'data', i: this.$n, x: this.$text });
    }
    this.$doc.$saw({ type: 'characterData', target: this, oldValue: old });
  }
  get nodeValue() { return this.$text; }
  set nodeValue(value) { this.data = value; }
  get textContent() { return this.$text; }
  set textContent(value) { this.data = value; }
  get length() { return this.$text.length; }
  get nextElementSibling() { return beside(this, 1); }
  get previousElementSibling() { return beside(this, -1); }
  appendData(more) { this.data += more; }
  deleteData(at, count) { this.replaceData(at, count, ''); }
  insertData(at, more) { this.replaceData(at, 0, more); }
  replaceData(at, count, more) { this.data = this.$text.slice(0, at) + more + this.$text.slice(at + count); }
  substringData(at, count) { return this.$text.substr(at, count); }
}
export class Text extends CharacterData {
  get nodeType() { return 3; }
  get nodeName() { return '#text'; }
  get wholeText() { return this.$text; }
  splitText(at) {
    const rest = new Text(this.$text.slice(at), this.$doc);
    this.data = this.$text.slice(0, at);
    this.after(rest);
    return rest;
  }
  cloneNode() { return new Text(this.$text, this.$doc); }
  $given() { return { i: this.$n, x: this.$text }; }
}
export class Comment extends CharacterData {
  constructor(data, doc) { super(data, doc); this.$n = 0; }
  get nodeType() { return 8; }
  get nodeName() { return '#comment'; }
  cloneNode() { return new Comment(this.$text, this.$doc); }
}

function beside(node, step) {
  const kids = node.$parent?.$kids || NONE;
  for (let at = kids.indexOf(node) + step; at >= 0 && kids[at]; at += step) if (kids[at].nodeType === 1) return kids[at];
  return null;
}

/** What has children: an element, a fragment, the document. */
export class Parent extends Node {
  constructor(doc) { super(doc); this.$kids = new NodeList(); this.$holds = true; }
  get children() { return this.$kids.filter(one => one.nodeType === 1); }
  get childElementCount() { return this.children.length; }
  get firstElementChild() { return this.$kids.find(one => one.nodeType === 1) || null; }
  get lastElementChild() { return this.$kids.findLast(one => one.nodeType === 1) || null; }
  get textContent() { return this.$kids.reduce((all, one) => (one.nodeType === 8 ? all : all + one.textContent), ''); }
  set textContent(value) {
    const text = value === null || value === undefined ? '' : String(value), only = this.$kids[0];
    if (this.$kids.length === 1 && only.nodeType === 3 && text && !this.$raw) {
      // one text for another: a new node, as the standard says, in one record
      if (this.isConnected) this.$doc.$leaving(only);
      this.$detach(only);
      const node = new Text(text, this.$doc);
      this.$kids.push(node);
      node.$parent = this;
      if (this.isConnected) this.$doc.$tell({ o: 'text', i: this.$n, x: text, t: node.$n });
      this.$doc.$saw({ type: 'childList', target: this, addedNodes: [node], removedNodes: [only] });
    } else this.replaceChildren(...(text ? [text] : []));
  }
  append(...nodes) { this.$put(this.$doc.$together(nodes)); }
  prepend(...nodes) { this.$put(this.$doc.$together(nodes), this.firstChild); }
  replaceChildren(...nodes) {
    const put = nodes.length ? this.$doc.$together(nodes) : null;
    for (const one of [...this.$kids]) this.$take(one);
    if (put) this.$put(put);
  }
  /** Every element in it, in the document's order. */
  $elements(all = []) {
    for (const one of this.$kids) if (one.nodeType === 1) { all.push(one); one.$elements(all); }
    return all;
  }
  querySelector(text) {
    const fits = selector(text);
    for (const one of this.$elements()) if (fits(one, this.$scope)) return one;
    return null;
  }
  querySelectorAll(text) {
    const fits = selector(text), found = new NodeList();
    for (const one of this.$elements()) if (fits(one, this.$scope)) found.push(one);
    return found;
  }
  getElementsByTagName(tag) { return NodeList.from(this.$elements()).filter(one => tag === '*' || one.localName === tag.toLowerCase()); }
  getElementsByClassName(names) { return this.querySelectorAll(names.trim().split(/\s+/).map(name => '.' + CSS.escape(name)).join('')); }
  get $scope() { return this; }
}

export class DocumentFragment extends Parent {
  get nodeType() { return 11; }
  get nodeName() { return '#document-fragment'; }
  cloneNode(deep) { return copyKids(this, new DocumentFragment(this.$doc), deep); }
  getElementById(id) { return NodeList.from(this.$elements()).find(one => one.id === id) || null; }
}

/** A tree of its own in an element: the page's styles and selectors stop at it. It shows in place of what the element holds itself
 *  (there are no slots here). */
export class ShadowRoot extends DocumentFragment {
  constructor(host, mode) { super(host.$doc); Object.assign(this, { $host: host, mode, $n: host.$n }); }
  get host() { return this.$host; }
  get innerHTML() { return this.$kids.map(markup).join(''); }
  set innerHTML(value) { this.replaceChildren(this.$doc.$parsed(String(value), this.$host)); }
  get activeElement() { return this.contains(this.$doc.$focused) ? this.$doc.$focused : null; }
  $above(event) { return event.composed ? this.$host : null; }
}

const copyKids = (from, to, deep) => {
  if (deep) for (const one of from.$kids) to.$put(one.cloneNode(true));
  return to;
};

export class Element extends Parent {
  constructor(tag, space, doc) {
    super(doc);
    Object.assign(this, { $tag: tag, $space: space, $attributes: new Map(), $raw: RAW.test(tag) });
  }
  get nodeType() { return 1; }
  get localName() { return this.$tag; }
  get namespaceURI() { return this.$space; }
  get tagName() { return this.$space === HTML ? this.$tag.toUpperCase() : this.$tag; }
  get nodeName() { return this.tagName; }
  get nextElementSibling() { return beside(this, 1); }
  get previousElementSibling() { return beside(this, -1); }

  // ---- Attributes ----
  /** (The engine reads every name in small letters, `viewBox` too.) */
  getAttribute(name) { return this.$attributes.get(String(name).toLowerCase()) ?? null; }
  hasAttribute(name) { return this.$attributes.has(String(name).toLowerCase()); }
  setAttribute(name, value) {
    if (!/^[^\s"'>/=\0]+$/.test(name)) wrong(`'${name}' is not a valid attribute name.`, 'InvalidCharacterError');
    this.$set(name.toLowerCase(), String(value));
  }
  removeAttribute(name) { this.$set(String(name).toLowerCase(), null); }
  toggleAttribute(name, on = !this.hasAttribute(name)) {
    if (!on) this.removeAttribute(name);
    else if (!this.hasAttribute(name)) this.setAttribute(name, '');
    return !!on;
  }
  getAttributeNames() { return [...this.$attributes.keys()]; }
  hasAttributes() { return this.$attributes.size > 0; }
  get attributes() { return NodeList.from([...this.$attributes].map(([name, value]) => ({ name, localName: name, value, ownerElement: this }))); }
  getAttributeNS(space, name) { return this.getAttribute(name) ?? this.getAttribute('xlink:' + name); }
  setAttributeNS(space, name, value) { this.setAttribute(name, value); }
  removeAttributeNS(space, name) { this.removeAttribute(name); }
  $set(name, value) {
    const old = this.getAttribute(name);
    if (value === null) this.$attributes.delete(name); else this.$attributes.set(name, value);
    if (old !== value) {
      if (this.isConnected) {
        if (name === 'id') this.$doc.$ids = null;
        this.$doc.$tell({ o: 'attr', i: this.$n, n: name, v: this.$told(name, value) });
      }
      this.$changed(name, old, value);
    }
    if (old !== null || value !== null) this.$doc.$saw({ type: 'attributes', target: this, attributeName: name, oldValue: old });
  }
  /** As the engine reads it: it knows the site's files by their path, not by their full address; and a box that is cut keeps its cut when
   *  it is moved only if its transform is a matrix (defect 49 of LilyFrame): turned by nothing one can see, it is one. */
  $told(name, value) {
    if (!value || !LOADS.test(name) || this.$tag === 'a') return value;
    if (/(^|; )clip-path: (?!none)/.test(value)) value = value.replace(/(^|; )transform: (?!none)([^;]+)/, '$1transform: $2 rotate(.00001deg)');
    return value.replaceAll(this.$doc.$origin, '/');
  }
  /** What an element does when one of its attributes changes (elements.js). */
  $changed() {}

  get id() { return this.getAttribute('id') || ''; }
  set id(value) { this.setAttribute('id', value); }
  get className() { return this.getAttribute('class') || ''; }
  set className(value) { this.setAttribute('class', value); }
  get slot() { return this.getAttribute('slot') || ''; }
  get classList() { return (this.$classes ||= new Names(this, 'class')); }
  set classList(value) { this.className = value; }
  get part() { return (this.$parts ||= new Names(this, 'part')); }
  get style() { return (this.$style ||= Style.of(this)); }
  set style(value) { this.setAttribute('style', value); }
  get dataset() { return (this.$data ||= dataset(this)); }

  // ---- Selectors ----
  matches(text) { return selector(text)(this, this); }
  closest(text) {
    const fits = selector(text);
    for (let at = this; at; at = at.parentElement) if (fits(at, this)) return at;
    return null;
  }

  // ---- Markup ----
  get innerHTML() { return this.$inside.$kids.map(markup).join(''); }
  set innerHTML(value) { this.$inside.replaceChildren(this.$doc.$parsed(value === null ? '' : String(value), this)); }
  get outerHTML() { return markup(this); }
  set outerHTML(value) { this.replaceWith(this.$doc.$parsed(String(value), this.parentElement)); }
  insertAdjacentHTML(where, text) { this.$adjacent(where, this.$doc.$parsed(String(text), /^(before|after)end|afterbegin$/i.test(where) ? this : this.parentElement)); }
  insertAdjacentElement(where, node) { this.$adjacent(where, node); return node; }
  insertAdjacentText(where, text) { this.$adjacent(where, new Text(text, this.$doc)); }
  $adjacent(where, node) {
    const how = { beforebegin: 'before', afterbegin: 'prepend', beforeend: 'append', afterend: 'after' }[where.toLowerCase()];
    if (!how) wrong(`'${where}' is not a place.`, 'SyntaxError');
    this[how](node);
  }
  /** Where its children are: a template's are in its content. */
  get $inside() { return this; }

  cloneNode(deep) {
    const copy = this.$doc.$element(this.$tag, this.$space);
    for (const [name, value] of this.$attributes) copy.$set(name, value);
    this.$copied?.(copy, deep);
    return copyKids(this, copy, deep);
  }
  attachShadow({ mode }) {
    if (this.$shadow) wrong('This element has a shadow tree already.', 'NotSupportedError');
    if (this.isConnected) {
      for (const one of this.$kids) if (one.$n) this.$doc.$tell({ o: 'remove', p: this.$n, i: one.$n });
      this.$doc.$tell({ o: 'shadow', i: this.$n });
    }
    return (this.$shadow = new ShadowRoot(this, mode));
  }
  get shadowRoot() { return this.$shadow?.mode === 'open' ? this.$shadow : null; }
  /** Itself, as the engine reads it; `host`: the element whose shadow tree it is in. */
  $given(host) {
    const given = { i: this.$n, t: this.$tag, a: Object.fromEntries([...this.$attributes].map(([name, value]) => [name, this.$told(name, value)])) }, inside = this.$shadow || this.$inside;
    if (host) given.s = host.$n;
    if (this.$shadow) given.h = [];
    if (this.$raw) given.r = this.textContent; else given.c = inside.$kids.filter(one => one.$n).map(one => one.$given(inside.$host || host));
    return given;
  }
  /** `onclick="…"`: its listener, made when it is first needed. */
  $prepare(type) {
    const text = this.getAttribute('on' + type);
    if (text === null || this.$handler(type) || this.$written?.[type] === text) return;
    (this.$written ||= {})[type] = text;
    this.$setHandler(type, new Function('event', text));
  }
}
handlers(Element, 'click dblclick auxclick contextmenu mousedown mouseup mousemove mouseover mouseout mouseenter mouseleave pointerdown pointerup pointermove pointerover pointerout pointerenter pointerleave pointercancel wheel keydown keyup keypress beforeinput input change submit reset focus blur scroll scrollend select load error toggle beforetoggle close cancel transitionrun transitionstart transitionend transitioncancel animationstart animationend animationiteration animationcancel');

const escape = text => text.replaceAll('&', '&amp;').replaceAll('\u00a0', '&nbsp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
/** A node's own markup. */
export function markup(node) {
  if (node.nodeType === 3) return node.$parent?.$raw ? node.data : escape(node.data);
  if (node.nodeType === 8) return `<!--${node.data}-->`;
  const open = [...node.$attributes].map(([name, value]) => ` ${name}="${escape(value).replaceAll('"', '&quot;')}"`).join('');
  return `<${node.$tag}${open}>` + (VOID.test(node.$tag) ? '' : `${node.innerHTML}</${node.$tag}>`);
}

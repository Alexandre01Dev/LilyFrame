// The document itself: made from the engine's tree, it finds and creates nodes, knows who has the keyboard, and keeps the records
// that wait for the engine. A question to the engine first gives them, so that its answer is about the page as it is now.
import { Parent, Text, Comment, DocumentFragment, Node, NodeList, HTML, SVG } from './dom.js';
import { HTMLElement, HTMLUnknownElement, SVGElement, KINDS, isOff } from './elements.js';
import { Event, FocusEvent } from './events.js';
import { Range, Selection, TreeWalker, caretAt } from './ranges.js';
import { forget } from './canvas.js';
import { Fonts } from './fonts.js';
import './boxes.js';
import './svg.js';

const KNOWN = /^(abbr|address|article|aside|audio|b|bdi|bdo|blockquote|body|br|canvas|caption|center|cite|code|col|colgroup|data|datalist|dd|del|dfn|dl|dt|em|embed|figcaption|figure|footer|h[1-6]|head|header|hgroup|hr|html|i|iframe|ins|kbd|legend|main|map|mark|menu|meter|nav|noscript|object|optgroup|picture|q|rp|rt|ruby|s|samp|search|section|slot|small|source|strong|sub|sup|tbody|td|tfoot|th|thead|time|title|track|u|var|video|wbr)$/;

export class Document extends Parent {
  constructor(engine, address) {
    super(null);
    Object.assign(this, { $engine: engine, $address: address, $origin: URL.parse(address)?.origin + '/', $next: 1, $records: [], $nodes: new Map(), $watchers: new Set(), $canvases: new Set(), $away: new Set(), $hovered: null, $behind: false, $pressed: null, $clicked: null, $under: null, $captured: null, $focused: null, $from: null, $ringed: false, $awake: false, readyState: 'loading', currentScript: null });
    const tree = engine.document();
    this.$next = largest(tree) + 1;
    this.$n = tree.i;
    this.$fill(this, tree.c, HTML);
    this.$walk(this, node => this.$known(node));
  }
  get nodeType() { return 9; }
  get nodeName() { return '#document'; }
  get textContent() { return null; }
  $above(event) { return event.type === 'load' ? null : this.$window; }

  // ---- From the engine's tree to nodes ----
  $made({ i, t, a = {}, c = [], r, x }, space) {
    if (t === undefined || t === '#comment') {
      const node = t ? new Comment(x, this) : new Text(x, this);
      if (i && !t) node.$n = i;
      return node;
    }
    space = t === 'svg' ? SVG : space;
    const element = this.$element(t, space);
    if (i) element.$n = i;
    for (const name in a) if (!name.startsWith('data-lily-')) element.$attributes.set(name, a[name]);   // (those are the engine's own marks)
    this.$fill(element.$inside, r === undefined ? c : r ? [{ x: r }] : [], t === 'foreignobject' ? HTML : space);
    return element;
  }
  /** (As a browser's parser: no space before the head, one text where the engine has two in a row.) */
  $fill(parent, children, space) {
    if (parent.localName === 'html') children = children.slice(children.findIndex(one => one.t));
    for (const one of children) {
      const last = parent.lastChild;
      if (one.t === undefined && last?.nodeType === 3) { last.$text += one.x; continue; }
      const node = this.$made(one, space);
      node.$parent = parent;
      parent.$kids.push(node);
    }
  }
  $element(tag, space = HTML) {
    if (space !== HTML) return new SVGElement(tag, this);
    const Kind = KINDS[tag] || (KNOWN.test(tag) || tag.includes('-') ? HTMLElement : HTMLUnknownElement);
    return new Kind(tag, this);
  }
  /** Markup, read by the engine as inside `element`. */
  $parsed(text, element) {
    const fragment = this.createDocumentFragment(), drawn = element?.namespaceURI === SVG;
    const tree = text && this.$ask(drawn ? `parse div <svg>${text}</svg>` : `parse ${element?.localName || 'div'} ${text}`);
    this.$fill(fragment, tree ? (drawn ? tree.c[0].c : tree.c) : text ? [{ x: text }] : [], drawn ? SVG : HTML);
    return fragment;
  }
  /** Several nodes and texts as one thing to put. */
  $together(nodes) {
    const all = nodes.map(one => (one instanceof Node ? one : new Text(String(one), this)));
    if (all.length === 1) return all[0];
    const fragment = this.createDocumentFragment();
    all.forEach(one => fragment.$put(one));
    return fragment;
  }
  $walk(node, each) {
    each(node);
    for (const one of [...node.$kids, ...(node.$shadow?.$kids || [])]) this.$walk(one, each);
  }

  // ---- To the engine ----
  $tell(record) {
    if (!this.$records.length) this.$engine.ask?.();
    this.$records.push(record);
  }
  $flush() { return this.$records.splice(0); }
  $ask(question) {
    const waiting = this.$flush();
    if (waiting.length) this.$engine.apply(waiting);
    return this.$engine.question?.(question) ?? null;
  }
  $node(number) { return this.$nodes.get(number) || null; }
  $known(node) {
    if (node.$n) this.$nodes.set(node.$n, node);
    node.$named?.();
  }
  /** What is not an attribute but shows: a value, a box checked, what is over the page. */
  $prop(element, name, value) { if (element.isConnected) this.$tell({ o: 'prop', i: element.$n, n: name, v: value }); }

  // ---- What comes in and goes out ----
  $entered(node) {
    this.$walk(node, one => {
      this.$known(one);
      if (one.$value !== undefined) this.$prop(one, 'value', one.$value);
      if (one.$checked !== undefined) this.$prop(one, 'checked', one.$checked);
      if (one.$selected !== undefined) this.$prop(one, 'selected', one.$selected);
      this.$window?.$arrived(one);
    });
  }
  /** It goes, or goes elsewhere in the page: the element with the keys is told while it is still there; the one pressed gets no click, and
   *  what is around the one under the pointer gets the mouse's event. */
  $leaving(node) {
    if (holds(node, this.$under)) this.$under = node.$around;
    if (holds(node, this.$clicked)) this.$clicked = null;
    if (!holds(node, this.$focused)) return;
    this.$focus(null);
    this.$from = before(node);
  }
  $left(node) {
    this.$walk(node, one => {
      this.$nodes.delete(one.$n);
      if (one.$own) forget(this.$engine, one.$n);
    });
    for (const name of ['$hovered', '$pressed', '$captured']) if (holds(node, this[name])) this[name] = null;
  }
  $saw(change) { for (const watcher of this.$watchers) watcher.$saw(change); }
  /** Where a box is, or the page. (The engine says every one that a script scrolled, those that did not move too.) `$away`: not at its start. */
  $scrolls(target, x, y) {
    const [left, top] = target.$scrolled || [0, 0];
    if (x === left && y === top) return;
    target.$scrolled = [x, y];
    this.$away[x || y ? 'add' : 'delete'](target);
    for (const type of ['scroll', 'scrollend']) target.dispatchEvent(Object.assign(new Event(type, { bubbles: target === this }), { isTrusted: true }));
  }
  $picture(image) { this.$window?.$picture(image); }
  $go(address, how) { this.$window?.$go(address, how); }
  $submit(form, button) { this.$window?.$submit(form, button); }

  // ---- Who has the keyboard ----
  /** The modal dialog in front, which leaves the rest of the page out. */
  get $dialog() { return this.querySelectorAll('dialog[open]').findLast(one => one.$modal); }
  /** Out of reach: in a part that is `inert`, or behind that dialog. */
  $inert(element) {
    const { $dialog } = this;
    for (let at = element; at; at = at.$around) if (at === $dialog) return false; else if (at.inert) return true;
    return !!$dialog;
  }
  get activeElement() { return outside(this.$focused) || this.body; }
  hasFocus() { return this.$awake; }
  /** (`$from`: where Tab goes on from when nobody has the keys.)
   *  `ring`: shown as with the keyboard. `any`: whatever it is (a dialog). `told`: the engine did it already. While the keys are elsewhere,
   *  nobody hears of it: `$told` says it when they come. */
  $focus(element, { ring = this.$ringed || !this.$byPointer, any, told, still } = {}) {
    const old = this.$focused;
    if (element && (!element.isConnected || isOff(element) || this.$inert(element) || (!any && !element.$takesFocus && !element.hasAttribute('tabindex') && !element.isContentEditable))) return;
    if (element === old) return;
    this.$focused = null;
    if (!told) this.$ask(element ? `focus ${element.$n}${ring ? ' 1' : ''}` : 'blur');
    if (element && !still && !told) element.scrollIntoView({ block: 'nearest' });
    if (old && this.$awake) {
      if (old.$turned?.()) old.dispatchEvent(Object.assign(new Event('change', { bubbles: true }), { isTrusted: true }));
      say(old, 'blur', element, false);
      say(old, 'focusout', element, true);
    }
    if (!element || this.$focused || !element.isConnected) return;
    this.$focused = this.$from = element;
    this.$ringed = !!ring;
    if (!this.$awake) return;
    say(element, 'focus', old, false);
    if (this.$focused === element) say(element, 'focusin', old, true);
  }

  /** The whole page gets the keys, or loses them: the window and the element that has them hear it, in a browser's order. */
  $told(on, view) {
    const element = this.$focused, tell = types => { for (const type of types) if (element) say(element, type, null, type.length > 5); };
    if (!on) tell(['blur', 'focusout']);
    say(view, on ? 'focus' : 'blur', null, false);
    if (on) tell(['focus', 'focusin']);
  }

  // ---- What it finds ----
  get documentElement() { return this.firstElementChild; }
  get head() { return this.$part('head'); }
  get body() { return this.$part('body'); }
  $part(tag) { return this.documentElement?.children.find(one => one.localName === tag) || null; }
  get $scope() { return this.documentElement; }
  getElementById(id) {
    if (!this.$ids) {
      this.$ids = new Map();
      for (const one of this.$elements()) if (one.id && !this.$ids.has(one.id)) this.$ids.set(one.id, one);
    }
    return this.$ids.get(String(id)) || null;
  }
  getElementsByName(name) { return NodeList.from(this.$elements()).filter(one => one.getAttribute('name') === name); }
  get forms() { return this.querySelectorAll('form'); }
  get images() { return this.querySelectorAll('img'); }
  get links() { return this.querySelectorAll('a[href], area[href]'); }
  get scripts() { return this.querySelectorAll('script'); }
  elementFromPoint(x, y) {
    const found = this.$node(this.$ask(`at ${x} ${y}`));
    return outside(found?.$shape?.(x, y) || found);
  }
  elementsFromPoint(x, y) { const all = []; for (let at = this.elementFromPoint(x, y); at; at = at.parentElement) all.push(at); return all; }
  caretPositionFromPoint(x, y) { return caretAt(this, x, y); }
  get scrollingElement() { return this.documentElement; }

  // ---- What it makes ----
  createElement(tag) {
    tag = String(tag).toLowerCase();
    if (!/^[a-z][^\s/>\0]*$/.test(tag)) throw new DOMException(`'${tag}' is not a valid name.`, 'InvalidCharacterError');
    return this.$element(tag);
  }
  createElementNS(space, tag) { return this.$element(tag, space); }
  createTextNode(text) { return new Text(text, this); }
  createComment(text) { return new Comment(text, this); }
  createDocumentFragment() { return new DocumentFragment(this); }
  createRange() { return new Range(this); }
  createTreeWalker(root, what, filter) { return new TreeWalker(root, what, filter); }
  getSelection() { return (this.$selection ||= new Selection(this)); }
  importNode(node, deep) { return node.cloneNode(deep); }
  adoptNode(node) { node.remove(); return node; }

  // ---- What it is ----
  get defaultView() { return this.$window?.$as || null; }
  get location() { return this.$window.location; }
  set location(address) { this.$window.location.href = address; }
  get URL() { return this.$address; }
  get documentURI() { return this.$address; }
  get $base() { const base = this.querySelector('base[href]'); return base ? new URL(base.getAttribute('href'), this.$address).href : this.$address; }
  get referrer() { return ''; }
  get cookie() { return ''; }
  set cookie(text) {}
  get compatMode() { return 'CSS1Compat'; }
  get characterSet() { return 'UTF-8'; }
  get contentType() { return 'text/html'; }
  get visibilityState() { return 'visible'; }
  get hidden() { return false; }
  get dir() { return this.documentElement.dir; }
  set dir(value) { this.documentElement.dir = value; }
  get title() { return (this.querySelector('title')?.textContent || '').replace(/\s+/g, ' ').trim(); }
  set title(text) {
    const element = this.querySelector('title') || this.head.appendChild(this.createElement('title'));
    element.textContent = text;
    this.$ask(`title ${this.title}`);
  }
  get fonts() { return (this.$fonts ||= new Fonts(this)); }

  /** What a script asks of a field as if it were typed, or of what is selected. */
  execCommand(name, ui, text = '') {
    const field = this.$focused;
    switch (name.toLowerCase()) {
      case 'copy': case 'cut': {
        const from = field?.selectionStart, said = from === undefined ? String(this.getSelection()) : field.value.slice(from, field.selectionEnd);
        if (said) this.$window.$copy(said);
        if (name === 'cut' && from !== undefined) return this.execCommand('delete');
        return !!said;
      }
      case 'selectall': field?.select?.(); return !!field;
      case 'delete': case 'inserttext': {
        if (field?.selectionStart === undefined || field.readOnly) return false;
        const at = field.selectionStart + text.length;
        field.$before ??= field.value;
        field.setRangeText(text);
        field.setSelectionRange(at);
        this.$window.$typed(field, text, name === 'delete' ? 'deleteContentBackward' : 'insertText');
        return true;
      }
    }
    return false;
  }
}

const say = (target, type, relatedTarget, bubbles) => target.dispatchEvent(Object.assign(new FocusEvent(type, { bubbles, relatedTarget, composed: true }), { isTrusted: true }));
/** An element, or the one that holds the shadow tree it is in. */
const outside = element => { while (element?.getRootNode().$host) element = element.getRootNode().$host; return element; };
/** Whether an element is inside a node, or in a shadow tree of something inside it. */
const holds = (node, element) => { while (element && !node.contains(element)) element = element.getRootNode().$host; return !!element; };
/** The last thing before a node, in the document's order. */
const before = node => { let at = node.previousSibling; while (at?.lastChild) at = at.lastChild; return at || node.parentNode; };
const largest = node => (node.c || []).reduce((most, one) => Math.max(most, largest(one)), node.i || 0);

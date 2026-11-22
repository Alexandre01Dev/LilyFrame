// LilyFrame's emulated DOM, run first in a world created with LFJS_DOM (see include/lilyframe_jsbridge.h). The DOM holds
// the page's tree; the host gives it the page (__lily_load) and applies what scripts change (__lily_mutations).
(function () {
  'use strict';
  const host = globalThis.__lily_host;
  const evalScript = globalThis.__lily_eval;
  delete globalThis.__lily_host;
  delete globalThis.__lily_eval;
  const call = (op, arg) => host(op, arg === undefined ? undefined : typeof arg === 'string' ? arg : JSON.stringify(arg));
  const json = (op, arg) => { const r = call(op, arg); return r === undefined || r === '' ? undefined : JSON.parse(r); };

  let mutations = [];
  let nextId = -1;
  let clock = 0;
  let location0 = 'about:blank';
  let frameName = '';
  let viewport = [300, 150, 1];
  let readyState = 'loading';
  let parse = null; // while scripts run as the page is read: {order: Map(node -> index), limit}
  const byId = new Map(); // id -> node, every node the page or its scripts made
  const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);
  const RAW = new Set(['script', 'style']);

  // ---------------------------------------------------------------------------------------------------------- nodes

  function register(node, id) {
    node._id = id === undefined ? nextId-- : id;
    byId.set(node._id, node);
    return node;
  }

  const attached = (node) => { for (let n = node; n; n = n._parent) if (n === documentObject) return true; return false; };
  const visible = (node) => !parse || !parse.order.has(node) || parse.order.get(node) <= parse.limit;
  const record = (node, m) => { if (attached(node)) mutations.push(m); };

  function serialize(node) {
    if (node.nodeType === 3) return { i: node._id, x: node._data };
    if (node.nodeType === 11 || node.nodeType === 9) return { i: node._id, t: '#fragment', a: {}, c: node._children.map(serialize) };
    const a = {};
    for (const [k, v] of node._attrs) a[k] = v;
    if (RAW.has(node._tag)) return { i: node._id, t: node._tag, a, r: node._raw };
    return { i: node._id, t: node._tag, a, c: node._children.map(serialize) };
  }

  function build(n) {
    if ('x' in n && !('t' in n)) return register(Object.assign(Object.create(Text.prototype), { _data: String(n.x), _parent: null }), n.i);
    const e = Object.assign(Object.create(HTMLElement.prototype), { _tag: n.t, _attrs: new Map(Object.entries(n.a || {})), _children: [], _parent: null, _raw: n.r || '' });
    register(e, n.i);
    for (const c of n.c || []) { const child = build(c); child._parent = e; e._children.push(child); }
    return e;
  }

  class Event {
    constructor(type, init) {
      init = init || {};
      this.type = String(type);
      this.bubbles = !!init.bubbles;
      this.cancelable = !!init.cancelable;
      this.composed = !!init.composed;
      this.defaultPrevented = false;
      this.target = null;
      this.currentTarget = null;
      this.eventPhase = 0;
      this.isTrusted = false;
      this.timeStamp = clock;
      this._stop = false;
      this._stopNow = false;
    }
    preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
    stopPropagation() { this._stop = true; }
    stopImmediatePropagation() { this._stop = true; this._stopNow = true; }
    composedPath() { return this._path ? this._path.slice() : []; }
  }
  Event.NONE = 0; Event.CAPTURING_PHASE = 1; Event.AT_TARGET = 2; Event.BUBBLING_PHASE = 3;
  class CustomEvent extends Event { constructor(type, init) { super(type, init); this.detail = init && 'detail' in init ? init.detail : null; } }
  class UIEvent extends Event {}
  class MouseEvent extends UIEvent {
    constructor(type, init) {
      super(type, init);
      init = init || {};
      for (const k of ['clientX', 'clientY', 'screenX', 'screenY', 'pageX', 'pageY', 'offsetX', 'offsetY', 'button', 'buttons', 'detail']) this[k] = init[k] || 0;
      for (const k of ['altKey', 'ctrlKey', 'metaKey', 'shiftKey']) this[k] = !!init[k];
    }
  }
  class KeyboardEvent extends UIEvent {
    constructor(type, init) {
      super(type, init);
      init = init || {};
      this.key = init.key || ''; this.code = init.code || ''; this.repeat = !!init.repeat;
      for (const k of ['altKey', 'ctrlKey', 'metaKey', 'shiftKey']) this[k] = !!init[k];
    }
  }
  class InputEvent extends UIEvent { constructor(type, init) { super(type, init); this.data = init && init.data || null; } }
  class FocusEvent extends UIEvent {}

  const listeners = new WeakMap();
  const handlers = new WeakMap();

  class EventTarget {
    addEventListener(type, callback, options) {
      if (typeof callback !== 'function' && !(callback && typeof callback.handleEvent === 'function')) return;
      const capture = typeof options === 'boolean' ? options : !!(options && options.capture);
      const once = !!(options && typeof options === 'object' && options.once);
      let byType = listeners.get(this);
      if (!byType) listeners.set(this, byType = new Map());
      let entries = byType.get(type);
      if (!entries) byType.set(type, entries = []);
      if (!entries.some((e) => e.callback === callback && e.capture === capture)) entries.push({ callback, capture, once });
    }
    removeEventListener(type, callback, options) {
      const capture = typeof options === 'boolean' ? options : !!(options && options.capture);
      const entries = listeners.get(this)?.get(type);
      if (!entries) return;
      const i = entries.findIndex((e) => e.callback === callback && e.capture === capture);
      if (i >= 0) { entries[i].removed = true; entries.splice(i, 1); }
    }
    dispatchEvent(event) { dispatch(this, event); return !event.defaultPrevented; }
  }

  function parentOf(target) {
    if (target === globalThis) return null;
    if (target === documentObject) return globalThis;
    return target._parent || null;
  }

  function invoke(target, event, phase) {
    const entries = listeners.get(target)?.get(event.type);
    const handler = handlers.get(target)?.get(event.type);
    event.currentTarget = target;
    if (entries) {
      for (const entry of entries.slice()) {
        if (entry.removed) continue;
        if (phase === 'capture' && !entry.capture) continue;
        if (phase === 'bubble' && entry.capture) continue;
        if (entry.once) target.removeEventListener(event.type, entry.callback, entry.capture);
        try {
          if (typeof entry.callback === 'function') entry.callback.call(target, event);
          else entry.callback.handleEvent(event);
        } catch (e) { reportError(e); }
        if (event._stopNow) return;
      }
    }
    if (handler && phase !== 'capture') {
      try { if (handler.call(target, event) === false) event.preventDefault(); } catch (e) { reportError(e); }
    }
  }

  function dispatch(target, event) {
    event.target = target;
    const path = [];
    for (let t = target; t; t = parentOf(t)) path.push(t);
    event._path = path;
    for (let i = path.length - 1; i > 0 && !event._stop; i--) { event.eventPhase = 1; invoke(path[i], event, 'capture'); }
    if (!event._stop) { event.eventPhase = 2; invoke(target, event, 'target'); }
    if (event.bubbles) for (let i = 1; i < path.length && !event._stop; i++) { event.eventPhase = 3; invoke(path[i], event, 'bubble'); }
    event.eventPhase = 0;
    event.currentTarget = null;
    // A click on a <label> clicks its control; on a submit button inside a form, the form is submitted (an event only).
    return !event.defaultPrevented;
  }

  function reportError(e) {
    const text = e && e.stack ? (e.message || String(e)) + '\n' + e.stack : String(e);
    call('console', ['error', 'Uncaught ' + text]);
  }

  class Node extends EventTarget {
    get nodeName() { return this.nodeType === 1 ? this.tagName : this.nodeType === 3 ? '#text' : this.nodeType === 9 ? '#document' : '#document-fragment'; }
    get nodeValue() { return this.nodeType === 3 ? this._data : null; }
    set nodeValue(v) { if (this.nodeType === 3) this.data = v; }
    get ownerDocument() { return this === documentObject ? null : documentObject; }
    get parentNode() { return this._parent && visible(this) ? this._parent : null; }
    get parentElement() { const p = this.parentNode; return p && p.nodeType === 1 ? p : null; }
    get childNodes() { return (this._children || []).filter(visible); }
    get firstChild() { return this.childNodes[0] || null; }
    get lastChild() { const c = this.childNodes; return c[c.length - 1] || null; }
    get nextSibling() { const p = this._parent; if (!p) return null; const c = p.childNodes; return c[c.indexOf(this) + 1] || null; }
    get previousSibling() { const p = this._parent; if (!p) return null; const c = p.childNodes; const i = c.indexOf(this); return i > 0 ? c[i - 1] : null; }
    get isConnected() { return attached(this); }
    get textContent() {
      if (this.nodeType === 3) return this._data;
      if (this.nodeType === 1 && RAW.has(this._tag)) return this._raw;
      let s = '';
      const walk = (n) => { for (const c of n._children) { if (c.nodeType === 3) s += c._data; else if (RAW.has(c._tag)) s += c._raw; else walk(c); } };
      walk(this);
      return s;
    }
    set textContent(value) {
      value = value === null || value === undefined ? '' : String(value);
      if (this.nodeType === 3) { this.data = value; return; }
      if (this.nodeType === 1 && RAW.has(this._tag)) { this._raw = value; record(this, { o: 'raw', i: this._id, x: value }); return; }
      for (const c of this._children) c._parent = null;
      this._children = [];
      let t;
      if (value.length > 0) {
        t = register(Object.assign(Object.create(Text.prototype), { _data: value, _parent: this }));
        this._children.push(t);
      }
      record(this, t ? { o: 'text', i: this._id, t: t._id, x: value } : { o: 'text', i: this._id, x: '' });
    }
    hasChildNodes() { return this.childNodes.length > 0; }
    contains(other) { for (let n = other; n; n = n._parent) if (n === this) return true; return false; }
    getRootNode() { let n = this; while (n._parent) n = n._parent; return n; }
    appendChild(child) { return this.insertBefore(child, null); }
    insertBefore(child, before) {
      if (!(child instanceof Node)) throw new TypeError("Failed to execute 'insertBefore': parameter 1 is not of type 'Node'.");
      if (this.nodeType === 3) throw domError('HierarchyRequestError', 'A text node has no children.');
      if (child.contains(this)) throw domError('HierarchyRequestError', 'The new child contains the parent.');
      if (before && before._parent !== this) throw domError('NotFoundError', 'The node before which the new node is to be inserted is not a child of this node.');
      if (child.nodeType === 11) { for (const c of child._children.slice()) this.insertBefore(c, before); return child; }
      if (child._parent) child._parent.removeChild(child);
      const at = before ? this._children.indexOf(before) : this._children.length;
      this._children.splice(at, 0, child);
      child._parent = this;
      record(this, { o: 'insert', p: this._id, b: before ? before._id : null, n: serialize(child) });
      return child;
    }
    removeChild(child) {
      const i = this._children.indexOf(child);
      if (i < 0) throw domError('NotFoundError', 'The node to be removed is not a child of this node.');
      record(this, { o: 'remove', p: this._id, i: child._id });
      this._children.splice(i, 1);
      child._parent = null;
      return child;
    }
    replaceChild(child, old) { this.insertBefore(child, old); this.removeChild(old); return old; }
    remove() { if (this._parent) this._parent.removeChild(this); }
    append(...items) { for (const i of items) this.appendChild(toNode(i)); }
    prepend(...items) { const first = this.firstChild; for (const i of items) this.insertBefore(toNode(i), first); }
    replaceChildren(...items) { for (const c of this._children.slice()) this.removeChild(c); this.append(...items); }
    before(...items) { const p = this._parent; if (p) for (const i of items) p.insertBefore(toNode(i), this); }
    after(...items) { const p = this._parent; if (!p) return; const next = this.nextSibling; for (const i of items) p.insertBefore(toNode(i), next); }
    replaceWith(...items) { this.before(...items); this.remove(); }
    cloneNode(deep) {
      if (this.nodeType === 3) return documentObject.createTextNode(this._data);
      if (this.nodeType === 11) { const f = documentObject.createDocumentFragment(); if (deep) for (const c of this._children) f.appendChild(c.cloneNode(true)); return f; }
      const e = documentObject.createElement(this._tag);
      for (const [k, v] of this._attrs) e._attrs.set(k, v);
      e._raw = this._raw;
      if (deep) for (const c of this._children) e.appendChild(c.cloneNode(true));
      return e;
    }
    isEqualNode(other) { return !!other && serializeHtml(this, true) === serializeHtml(other, true) && this.nodeType === other.nodeType; }
    compareDocumentPosition(other) {
      if (other === this) return 0;
      if (this.contains(other)) return 20;
      if (other.contains(this)) return 10;
      const all = [];
      const walk = (n) => { all.push(n); for (const c of n._children || []) walk(c); };
      walk(this.getRootNode());
      const a = all.indexOf(this), b = all.indexOf(other);
      return a < 0 || b < 0 ? 1 : a < b ? 4 : 2;
    }
  }
  Node.ELEMENT_NODE = 1; Node.TEXT_NODE = 3; Node.COMMENT_NODE = 8; Node.DOCUMENT_NODE = 9; Node.DOCUMENT_FRAGMENT_NODE = 11;
  Node.DOCUMENT_POSITION_PRECEDING = 2; Node.DOCUMENT_POSITION_FOLLOWING = 4; Node.DOCUMENT_POSITION_CONTAINS = 8; Node.DOCUMENT_POSITION_CONTAINED_BY = 16;

  const toNode = (i) => i instanceof Node ? i : documentObject.createTextNode(String(i));
  function domError(name, message) { const e = new Error(message); e.name = name; return e; }

  class CharacterData extends Node {
    get nodeType() { return 3; }
    get data() { return this._data; }
    set data(v) { this._data = String(v); record(this, { o: 'data', i: this._id, x: this._data }); }
    get length() { return this._data.length; }
    get wholeText() { return this._data; }
    appendData(s) { this.data = this._data + s; }
  }
  class Text extends CharacterData {}

  class DocumentFragment extends Node {
    constructor() { super(); this._children = []; this._parent = null; register(this); }
    get nodeType() { return 11; }
    querySelector(s) { return this.querySelectorAll(s)[0] || null; }
    querySelectorAll(s) { return select(this, s); }
    getElementById(id) { return descendants(this).find((e) => e.getAttribute('id') === id) || null; }
    get children() { return this._children.filter((n) => n.nodeType === 1); }
  }

  class DOMTokenList {
    constructor(element, attribute) { this._e = element; this._a = attribute; }
    _get() { return (this._e.getAttribute(this._a) || '').split(/\s+/).filter(Boolean); }
    _set(tokens) { this._e.setAttribute(this._a, tokens.join(' ')); }
    get length() { return this._get().length; }
    get value() { return this._e.getAttribute(this._a) || ''; }
    set value(v) { this._e.setAttribute(this._a, v); }
    item(i) { return this._get()[i] ?? null; }
    contains(token) { return this._get().includes(token); }
    add(...tokens) { const t = this._get(); let changed = false; for (const x of tokens) if (!t.includes(x)) { t.push(x); changed = true; } if (changed || !this._e.hasAttribute(this._a)) this._set(t); }
    remove(...tokens) { const t = this._get(); const kept = t.filter((x) => !tokens.includes(x)); if (kept.length !== t.length) this._set(kept); }
    toggle(token, force) {
      const has = this.contains(token);
      const want = force === undefined ? !has : !!force;
      if (want && !has) this.add(token); else if (!want && has) this.remove(token);
      return want;
    }
    replace(a, b) { const t = this._get(); const i = t.indexOf(a); if (i < 0) return false; t[i] = b; this._set(t); return true; }
    forEach(fn, thisArg) { this._get().forEach(fn, thisArg); }
    toString() { return this.value; }
    [Symbol.iterator]() { return this._get()[Symbol.iterator](); }
  }

  const kebab = (name) => name.startsWith('--') ? name : name.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()).replace(/^(webkit|moz|ms)-/, '-$1-');
  function parseStyle(text) {
    const map = new Map();
    for (const part of (text || '').split(';')) {
      const i = part.indexOf(':');
      if (i < 0) continue;
      const name = part.slice(0, i).trim().toLowerCase();
      if (name) map.set(name, part.slice(i + 1).trim());
    }
    return map;
  }
  const writeStyle = (map) => [...map].map(([k, v]) => k + ': ' + v).join('; ');
  function styleOf(element) {
    const target = {
      getPropertyValue(name) { return parseStyle(element.getAttribute('style')).get(String(name).toLowerCase()) || ''; },
      getPropertyPriority() { return ''; },
      setProperty(name, value) {
        const map = parseStyle(element.getAttribute('style'));
        name = String(name).toLowerCase();
        if (value === null || value === undefined || value === '') map.delete(name); else map.set(name, String(value));
        element.setAttribute('style', writeStyle(map));
      },
      removeProperty(name) { const old = this.getPropertyValue(name); this.setProperty(name, ''); return old; },
      get cssText() { return element.getAttribute('style') || ''; },
      set cssText(value) { element.setAttribute('style', String(value)); },
      get length() { return parseStyle(element.getAttribute('style')).size; },
      item(i) { return [...parseStyle(element.getAttribute('style')).keys()][i] || ''; },
    };
    return new Proxy(target, {
      get(t, prop) { if (prop in t || typeof prop === 'symbol') return Reflect.get(t, prop); if (/^\d+$/.test(prop)) return t.item(+prop); return t.getPropertyValue(kebab(prop)); },
      set(t, prop, value) { if (prop in t) return Reflect.set(t, prop, value); t.setProperty(kebab(prop), value); return true; },
    });
  }

  const BOOLEAN = ['hidden', 'checked', 'disabled', 'selected', 'readonly', 'required', 'multiple', 'autofocus', 'open'];
  const REFLECT = { id: 'id', className: 'class', title: 'title', lang: 'lang', dir: 'dir', href: 'href', src: 'src', alt: 'alt', name: 'name', type: 'type', placeholder: 'placeholder', htmlFor: 'for', rel: 'rel', target: 'target', action: 'action', method: 'method', role: 'role', tabIndex: 'tabindex' };

  class Element extends Node {
    get nodeType() { return 1; }
    get tagName() { return this._tag.toUpperCase(); }
    get localName() { return this._tag; }
    get classList() { return new DOMTokenList(this, 'class'); }
    get style() { return styleOf(this); }
    set style(v) { this.setAttribute('style', String(v)); }
    get dataset() {
      const e = this;
      return new Proxy({}, {
        get(_, k) { return typeof k === 'string' ? e.getAttribute('data-' + kebab(k)) ?? undefined : undefined; },
        set(_, k, v) { e.setAttribute('data-' + kebab(k), v); return true; },
        deleteProperty(_, k) { e.removeAttribute('data-' + kebab(k)); return true; },
        has(_, k) { return e.hasAttribute('data-' + kebab(k)); },
        ownKeys() { return [...e._attrs.keys()].filter((n) => n.startsWith('data-')).map((n) => n.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase())); },
        getOwnPropertyDescriptor(_, k) { return e.hasAttribute('data-' + kebab(k)) ? { enumerable: true, configurable: true, value: e.getAttribute('data-' + kebab(k)) } : undefined; },
      });
    }
    get value() {
      if (this._tag === 'textarea') return this._value ?? this.textContent;
      if (this._tag === 'select') { const o = this.querySelector('option[selected]') || this.querySelector('option'); return o ? o.value : ''; }
      if (this._tag === 'option') return this.getAttribute('value') ?? this.textContent;
      return this._value ?? this.getAttribute('value') ?? '';
    }
    set value(v) { this._value = String(v); if (this._tag === 'input') this.setAttribute('value', this._value); else if (this._tag === 'textarea') this.textContent = this._value; }
    get innerText() { return this.textContent; }
    set innerText(v) { this.textContent = v; }
    get outerText() { return this.textContent; }
    get innerHTML() { return RAW.has(this._tag) ? this._raw : this._children.map((c) => serializeHtml(c)).join(''); }
    set innerHTML(v) {
      if (RAW.has(this._tag)) { this.textContent = v; return; }
      for (const c of this._children.slice()) this.removeChild(c);
      for (const n of parseHtml(String(v))) this.appendChild(n);
    }
    get outerHTML() { return serializeHtml(this); }
    set outerHTML(v) { const p = this._parent; if (!p) return; for (const n of parseHtml(String(v))) p.insertBefore(n, this); this.remove(); }
    get children() { return this.childNodes.filter((n) => n.nodeType === 1); }
    get childElementCount() { return this.children.length; }
    get firstElementChild() { return this.children[0] || null; }
    get lastElementChild() { const c = this.children; return c[c.length - 1] || null; }
    get nextElementSibling() { for (let n = this.nextSibling; n; n = n.nextSibling) if (n.nodeType === 1) return n; return null; }
    get previousElementSibling() { for (let n = this.previousSibling; n; n = n.previousSibling) if (n.nodeType === 1) return n; return null; }
    get attributes() {
      const list = [...this._attrs].map(([name, value]) => ({ name, value, localName: name, nodeName: name, specified: true }));
      list.getNamedItem = (n) => list.find((a) => a.name === String(n).toLowerCase()) || null;
      list.item = (i) => list[i] || null;
      return list;
    }
    getAttribute(name) { const v = this._attrs.get(String(name).toLowerCase()); return v === undefined ? null : v; }
    getAttributeNames() { return [...this._attrs.keys()]; }
    hasAttribute(name) { return this._attrs.has(String(name).toLowerCase()); }
    hasAttributes() { return this._attrs.size > 0; }
    setAttribute(name, value) {
      name = String(name).toLowerCase();
      if (!/^[^\s"'>\/=]+$/.test(name)) throw domError('InvalidCharacterError', `'${name}' is not a valid attribute name.`);
      value = String(value);
      if (this._attrs.get(name) === value) return;
      this._attrs.set(name, value);
      if (name.startsWith('on')) setHandler(this, name.slice(2), compileHandler(value));
      record(this, { o: 'attr', i: this._id, n: name, v: value });
    }
    removeAttribute(name) {
      name = String(name).toLowerCase();
      if (!this._attrs.delete(name)) return;
      if (name.startsWith('on')) setHandler(this, name.slice(2), null);
      record(this, { o: 'attr', i: this._id, n: name, v: null });
    }
    toggleAttribute(name, force) {
      const has = this.hasAttribute(name);
      const want = force === undefined ? !has : !!force;
      if (want && !has) this.setAttribute(name, ''); else if (!want && has) this.removeAttribute(name);
      return want;
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
    querySelectorAll(selector) { return select(this, selector); }
    getElementsByTagName(tag) { return this.querySelectorAll(String(tag)); }
    getElementsByClassName(names) { return this.querySelectorAll(String(names).trim().split(/\s+/).map((n) => '.' + CSS.escape(n)).join('')); }
    matches(selector) { return compile(selector)(this); }
    closest(selector) { const test = compile(selector); for (let n = this; n && n.nodeType === 1; n = n._parent) if (test(n)) return n; return null; }
    getBoundingClientRect() {
      const r = json('box', String(this._id)) || [0, 0, 0, 0];
      return { x: r[0], y: r[1], left: r[0], top: r[1], width: r[2], height: r[3], right: r[0] + r[2], bottom: r[1] + r[3], toJSON() { return this; } };
    }
    getClientRects() { return [this.getBoundingClientRect()]; }
    get offsetWidth() { return Math.round(this.getBoundingClientRect().width); }
    get offsetHeight() { return Math.round(this.getBoundingClientRect().height); }
    get offsetLeft() { return Math.round(this.getBoundingClientRect().left); }
    get offsetTop() { return Math.round(this.getBoundingClientRect().top); }
    get offsetParent() { return this._parent && this._parent.nodeType === 1 ? this._parent : null; }
    get clientWidth() { return this.offsetWidth; }
    get clientHeight() { return this.offsetHeight; }
    get scrollWidth() { return this.offsetWidth; }
    get scrollHeight() { return this.offsetHeight; }
    get scrollTop() { return 0; }
    set scrollTop(v) {}
    get scrollLeft() { return 0; }
    set scrollLeft(v) {}
    scrollIntoView() {}
    click() { dispatch(this, new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 })); }
    focus() { call('focus', String(this._id)); dispatch(this, new FocusEvent('focus', {})); }
    blur() { dispatch(this, new FocusEvent('blur', {})); }
    insertAdjacentHTML(where, html) {
      const nodes = parseHtml(String(html));
      where = String(where).toLowerCase();
      if (where === 'beforebegin') this.before(...nodes);
      else if (where === 'afterbegin') this.prepend(...nodes);
      else if (where === 'beforeend') this.append(...nodes);
      else if (where === 'afterend') this.after(...nodes);
    }
    insertAdjacentText(where, text) { this.insertAdjacentHTML(where, escapeText(String(text))); }
    insertAdjacentElement(where, element) {
      where = String(where).toLowerCase();
      if (where === 'beforebegin') this.before(element);
      else if (where === 'afterbegin') this.prepend(element);
      else if (where === 'beforeend') this.append(element);
      else if (where === 'afterend') this.after(element);
      return element;
    }
  }
  for (const [property, attribute] of Object.entries(REFLECT)) {
    Object.defineProperty(Element.prototype, property, {
      configurable: true,
      get() { return this.getAttribute(attribute) ?? (property === 'tabIndex' ? -1 : ''); },
      set(v) { this.setAttribute(attribute, v); },
    });
  }
  for (const attribute of BOOLEAN) {
    const property = attribute === 'readonly' ? 'readOnly' : attribute;
    Object.defineProperty(Element.prototype, property, {
      configurable: true,
      get() { return attribute === 'checked' && this._checked !== undefined ? this._checked : this.hasAttribute(attribute); },
      set(v) { if (attribute === 'checked') this._checked = !!v; if (v) this.setAttribute(attribute, ''); else this.removeAttribute(attribute); },
    });
  }
  class HTMLElement extends Element {}

  // Event handler properties (onclick…) and attributes.
  const eventNames = ['click', 'dblclick', 'mousedown', 'mouseup', 'mousemove', 'mouseover', 'mouseout', 'mouseenter',
    'mouseleave', 'keydown', 'keyup', 'keypress', 'input', 'change', 'submit', 'focus', 'blur', 'load', 'scroll',
    'wheel', 'contextmenu', 'pointerdown', 'pointerup', 'pointermove', 'resize', 'error', 'animationend', 'transitionend'];
  function setHandler(target, type, fn) {
    let byType = handlers.get(target);
    if (!byType) handlers.set(target, byType = new Map());
    if (typeof fn === 'function') byType.set(type, fn); else byType.delete(type);
  }
  function compileHandler(code) {
    try { return new Function('event', 'with (this) { ' + code + '\n}'); } catch (e) { reportError(e); return null; }
  }
  for (const type of eventNames) {
    const property = { configurable: true, get() { return handlers.get(this)?.get(type) || null; }, set(fn) { setHandler(this, type, fn); } };
    Object.defineProperty(HTMLElement.prototype, 'on' + type, property);
    Object.defineProperty(globalThis, 'on' + type, property);
  }

  // ---------------------------------------------------------------------------------------------------------- HTML

  const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', copy: '©', reg: '®', hellip: '…', mdash: '—', ndash: '–', laquo: '«', raquo: '»', euro: '€', middot: '·', times: '×' };
  const decode = (s) => s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) =>
    e[0] === '#' ? String.fromCodePoint(e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : +e.slice(1)) : ENTITIES[e.toLowerCase()] ?? m);
  const escapeText = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/ /g, '&nbsp;');
  const escapeAttr = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/ /g, '&nbsp;');

  // A fragment as nodes (what innerHTML and insertAdjacentHTML take): elements, attributes, text, comments left out.
  function parseHtml(html) {
    const root = { _children: [] };
    const stack = [root];
    const top = () => stack[stack.length - 1];
    const add = (n) => { const p = top(); n._parent = p === root ? null : p; p._children.push(n); };
    let i = 0;
    while (i < html.length) {
      const lt = html.indexOf('<', i);
      if (lt < 0 || lt > i) {
        const end = lt < 0 ? html.length : lt;
        add(documentObject.createTextNode(decode(html.slice(i, end))));
        i = end;
        continue;
      }
      if (html.startsWith('<!--', i)) { const e = html.indexOf('-->', i + 4); i = e < 0 ? html.length : e + 3; continue; }
      if (html.startsWith('<!', i) || html.startsWith('<?', i)) { const e = html.indexOf('>', i); i = e < 0 ? html.length : e + 1; continue; }
      const close = /^<\/([a-zA-Z][^\s>\/]*)\s*>/.exec(html.slice(i));
      if (close) {
        const name = close[1].toLowerCase();
        for (let k = stack.length - 1; k > 0; k--) if (stack[k]._tag === name) { stack.length = k; break; }
        i += close[0].length;
        continue;
      }
      const open = /^<([a-zA-Z][^\s>\/]*)((?:\s+[^\s"'>\/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*)\s*(\/?)>/.exec(html.slice(i));
      if (!open) { add(documentObject.createTextNode('<')); i++; continue; }
      const tag = open[1].toLowerCase();
      const element = documentObject.createElement(tag);
      const attrs = /([^\s"'>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
      let m;
      while ((m = attrs.exec(open[2]))) element._attrs.set(m[1].toLowerCase(), decode(m[2] ?? m[3] ?? m[4] ?? ''));
      i += open[0].length;
      if (tag === 'p' && top()._tag === 'p') stack.pop();
      add(element);
      if (RAW.has(tag) || tag === 'textarea' || tag === 'title') {
        const end = html.toLowerCase().indexOf('</' + tag, i);
        const text = html.slice(i, end < 0 ? html.length : end);
        if (RAW.has(tag)) element._raw = text; else if (text) { const t = documentObject.createTextNode(decode(text)); t._parent = element; element._children.push(t); }
        i = end < 0 ? html.length : html.indexOf('>', end) + 1;
        continue;
      }
      if (!open[3] && !VOID.has(tag)) stack.push(element);
    }
    for (const n of root._children) n._parent = null;
    return root._children;
  }

  function serializeHtml(node, plain) {
    if (node.nodeType === 3) {
      const p = node._parent;
      return p && p.nodeType === 1 && RAW.has(p._tag) ? node._data : escapeText(node._data);
    }
    if (node.nodeType === 11 || node.nodeType === 9) return node._children.map((c) => serializeHtml(c, plain)).join('');
    let s = '<' + node._tag;
    for (const [k, v] of node._attrs) s += ' ' + k + '="' + escapeAttr(v) + '"';
    s += '>';
    if (VOID.has(node._tag)) return s;
    s += RAW.has(node._tag) ? node._raw : node._children.map((c) => serializeHtml(c, plain)).join('');
    return s + '</' + node._tag + '>';
  }

  // ---------------------------------------------------------------------------------------------------------- selectors

  // Selectors 4 as scripts use them: type, universal, #id, .class, [attr] with = ~= |= ^= $= *= (and i), the four
  // combinators, :first-child, :last-child, :only-child, :nth-child(), :nth-last-child(), :first-of-type,
  // :last-of-type, :nth-of-type(), :not(), :is(), :where(), :has(), :empty, :root, :checked, :disabled, :enabled,
  // :scope, :link. Others are a SyntaxError, as an unknown selector is in a browser.
  const cache = new Map();
  function compile(text) {
    text = String(text);
    let fn = cache.get(text);
    if (fn) return fn;
    let i = 0;
    const s = text;
    const fail = () => { throw domError('SyntaxError', `'${text}' is not a valid selector.`); };
    const ws = () => { while (i < s.length && /\s/.test(s[i])) i++; };
    const ident = () => {
      const m = /^-?(?:[a-zA-Z_ -￿]|\\.)(?:[\w -￿-]|\\.)*/.exec(s.slice(i));
      if (!m) fail();
      i += m[0].length;
      return m[0].replace(/\\(.)/g, '$1');
    };
    const nth = (arg) => {
      arg = arg.replace(/\s+/g, '').toLowerCase();
      if (arg === 'odd') return [2, 1];
      if (arg === 'even') return [2, 0];
      const m = /^([+-]?\d*)n([+-]\d+)?$/.exec(arg);
      if (m) return [m[1] === '' || m[1] === '+' ? 1 : m[1] === '-' ? -1 : +m[1], m[2] ? +m[2] : 0];
      if (/^[+-]?\d+$/.test(arg)) return [0, +arg];
      fail();
    };
    const fits = ([a, b], index) => a === 0 ? index === b : (index - b) / a >= 0 && (index - b) % a === 0;
    const elementSiblings = (e) => e._parent ? e._parent._children.filter((n) => n.nodeType === 1) : [e];
    function args() {
      if (s[i] !== '(') fail();
      let depth = 0, start = ++i;
      for (; i < s.length; i++) { if (s[i] === '(') depth++; else if (s[i] === ')') { if (depth-- === 0) break; } }
      if (i >= s.length) fail();
      return s.slice(start, i++);
    }
    function compound() {
      const tests = [];
      if (s[i] === '*') i++;
      else if (/[a-zA-Z_ -￿\\-]/.test(s[i] || '')) { const t = ident().toLowerCase(); tests.push((e) => e._tag === t); }
      for (;;) {
        const c = s[i];
        if (c === '#') { i++; const id = ident(); tests.push((e) => e._attrs.get('id') === id); }
        else if (c === '.') { i++; const cls = ident(); tests.push((e) => (e._attrs.get('class') || '').split(/\s+/).includes(cls)); }
        else if (c === '[') {
          i++; ws();
          const name = ident().toLowerCase(); ws();
          let op = null, value = null, insensitive = false;
          const m = /^([~|^$*]?=)/.exec(s.slice(i));
          if (m) {
            op = m[1]; i += op.length; ws();
            if (s[i] === '"' || s[i] === "'") { const q = s[i++]; const e = s.indexOf(q, i); if (e < 0) fail(); value = s.slice(i, e); i = e + 1; }
            else value = ident();
            ws();
            if (/[is]/i.test(s[i] || '') && /[\s\]]/.test(s[i + 1] || ']')) { insensitive = s[i].toLowerCase() === 'i'; i++; ws(); }
          }
          if (s[i++] !== ']') fail();
          tests.push((e) => {
            let v = e._attrs.get(name);
            if (v === undefined) return false;
            if (op === null) return true;
            let w = value;
            if (insensitive) { v = v.toLowerCase(); w = w.toLowerCase(); }
            switch (op) {
              case '=': return v === w;
              case '~=': return v.split(/\s+/).includes(w);
              case '|=': return v === w || v.startsWith(w + '-');
              case '^=': return w !== '' && v.startsWith(w);
              case '$=': return w !== '' && v.endsWith(w);
              default: return w !== '' && v.includes(w);
            }
          });
        }
        else if (c === ':') {
          i++;
          if (s[i] === ':') fail();
          const name = ident().toLowerCase();
          switch (name) {
            case 'first-child': tests.push((e) => elementSiblings(e)[0] === e); break;
            case 'last-child': tests.push((e) => { const x = elementSiblings(e); return x[x.length - 1] === e; }); break;
            case 'only-child': tests.push((e) => elementSiblings(e).length === 1); break;
            case 'first-of-type': tests.push((e) => elementSiblings(e).find((n) => n._tag === e._tag) === e); break;
            case 'last-of-type': tests.push((e) => { const x = elementSiblings(e).filter((n) => n._tag === e._tag); return x[x.length - 1] === e; }); break;
            case 'only-of-type': tests.push((e) => elementSiblings(e).filter((n) => n._tag === e._tag).length === 1); break;
            case 'nth-child': { const ab = nth(args()); tests.push((e) => fits(ab, elementSiblings(e).indexOf(e) + 1)); break; }
            case 'nth-last-child': { const ab = nth(args()); tests.push((e) => { const x = elementSiblings(e); return fits(ab, x.length - x.indexOf(e)); }); break; }
            case 'nth-of-type': { const ab = nth(args()); tests.push((e) => fits(ab, elementSiblings(e).filter((n) => n._tag === e._tag).indexOf(e) + 1)); break; }
            case 'not': { const inner = compile(args()); tests.push((e) => !inner(e)); break; }
            case 'is': case 'where': case 'matches': { const inner = compile(args()); tests.push((e) => inner(e)); break; }
            case 'has': { const inner = compile(args()); tests.push((e) => descendants(e).some(inner)); break; }
            case 'empty': tests.push((e) => e._children.every((n) => n.nodeType === 3 && n._data === '')); break;
            case 'root': tests.push((e) => e._parent === documentObject); break;
            case 'scope': tests.push((e) => e === scope); break;
            case 'checked': tests.push((e) => e.checked === true || e._tag === 'option' && e._attrs.has('selected')); break;
            case 'disabled': tests.push((e) => e._attrs.has('disabled')); break;
            case 'enabled': tests.push((e) => /^(input|button|select|textarea|option|fieldset)$/.test(e._tag) && !e._attrs.has('disabled')); break;
            case 'link': case 'any-link': tests.push((e) => (e._tag === 'a' || e._tag === 'area') && e._attrs.has('href')); break;
            case 'hover': case 'active': case 'focus': case 'focus-visible': case 'focus-within': case 'visited': case 'target': tests.push(() => false); break;
            default: fail();
          }
        }
        else break;
      }
      if (tests.length === 0 && s[i - 1] !== '*') fail();
      return (e) => tests.every((t) => t(e));
    }
    function complex() {
      ws();
      const parts = [compound()];
      const combinators = [];
      for (;;) {
        const before = i;
        ws();
        if (i >= s.length || s[i] === ',' || s[i] === ')') break;
        let comb = ' ';
        if ('>+~'.includes(s[i])) { comb = s[i++]; ws(); }
        else if (before === i) fail();
        combinators.push(comb);
        parts.push(compound());
      }
      return (e) => {
        const at = (k, el) => {
          if (!parts[k](el)) return false;
          if (k === 0) return true;
          const comb = combinators[k - 1];
          if (comb === '>') return !!el._parent && el._parent.nodeType === 1 && at(k - 1, el._parent);
          if (comb === ' ') { for (let p = el._parent; p && p.nodeType === 1; p = p._parent) if (at(k - 1, p)) return true; return false; }
          const sibs = elementSiblings(el), idx = sibs.indexOf(el);
          if (comb === '+') return idx > 0 && at(k - 1, sibs[idx - 1]);
          for (let j = idx - 1; j >= 0; j--) if (at(k - 1, sibs[j])) return true;
          return false;
        };
        return at(parts.length - 1, e);
      };
    }
    const alternatives = [complex()];
    ws();
    while (s[i] === ',') { i++; alternatives.push(complex()); ws(); }
    if (i < s.length) fail();
    fn = (e) => e && e.nodeType === 1 && alternatives.some((a) => a(e));
    cache.set(text, fn);
    return fn;
  }
  let scope = null;
  function descendants(root) {
    const out = [];
    const walk = (n) => { for (const c of n._children || []) { if (c.nodeType === 1 && visible(c)) { out.push(c); walk(c); } } };
    walk(root);
    return out;
  }
  function select(root, selector) {
    const test = compile(selector);
    const before = scope;
    scope = root;
    try { return descendants(root).filter(test); } finally { scope = before; }
  }

  // ---------------------------------------------------------------------------------------------------------- document

  const documentObject = Object.create(Node.prototype, {
    nodeType: { get: () => 9 },
    nodeName: { get: () => '#document' },
  });
  documentObject._children = [];
  documentObject._parent = null;
  register(documentObject, 0);
  for (const type of eventNames.concat(['readystatechange', 'DOMContentLoaded', 'visibilitychange']))
    Object.defineProperty(documentObject, 'on' + type, { get() { return handlers.get(this)?.get(type) || null; }, set(fn) { setHandler(this, type, fn); } });
  const findTag = (tag) => descendants(documentObject).find((e) => e._tag === tag) || null;
  Object.defineProperties(documentObject, {
    documentElement: { get: () => documentObject._children.find((n) => n.nodeType === 1) || null },
    head: { get: () => findTag('head') },
    body: { get: () => findTag('body') },
    title: {
      get: () => (findTag('title')?.textContent || '').trim().replace(/\s+/g, ' '),
      set: (v) => { const t = findTag('title'); if (t) t.textContent = v; },
    },
    readyState: { get: () => readyState },
    visibilityState: { get: () => 'visible' },
    hidden: { get: () => false },
    defaultView: { get: () => globalThis },
    location: { get: () => globalThis.location },
    URL: { get: () => location0 },
    documentURI: { get: () => location0 },
    baseURI: { get: () => location0 },
    characterSet: { get: () => 'UTF-8' },
    compatMode: { get: () => 'CSS1Compat' },
    cookie: { get: () => '', set: () => {} },
    activeElement: { get: () => byId.get(+call('active')) || documentObject.body },
    currentScript: { get: () => currentScript },
    textContent: { get: () => null, set: () => {} },
    children: { get: () => documentObject._children.filter((n) => n.nodeType === 1) },
    getElementById: { value: (id) => descendants(documentObject).find((e) => e._attrs.get('id') === String(id)) || null },
    querySelector: { value: (s) => select(documentObject, s)[0] || null },
    querySelectorAll: { value: (s) => select(documentObject, s) },
    getElementsByTagName: { value: (t) => select(documentObject, String(t)) },
    getElementsByClassName: { value: (n) => select(documentObject, String(n).trim().split(/\s+/).map((x) => '.' + CSS.escape(x)).join('')) },
    getElementsByName: { value: (n) => descendants(documentObject).filter((e) => e._attrs.get('name') === String(n)) },
    createElement: { value: (tag) => register(Object.assign(Object.create(HTMLElement.prototype), { _tag: String(tag).toLowerCase(), _attrs: new Map(), _children: [], _parent: null, _raw: '' })) },
    createElementNS: { value: (ns, tag) => documentObject.createElement(String(tag).replace(/^.*:/, '')) },
    createTextNode: { value: (text) => register(Object.assign(Object.create(Text.prototype), { _data: String(text), _parent: null })) },
    createComment: { value: () => documentObject.createTextNode('') },
    createDocumentFragment: { value: () => new DocumentFragment() },
    createEvent: { value: () => new Event('') },
    hasFocus: { value: () => true },
    contains: { value: (n) => attached(n) },
  });

  const CSS = { escape: (s) => String(s).replace(/[^a-zA-Z0-9_ -￿-]/g, (c) => '\\' + c), supports: () => false };

  // ---------------------------------------------------------------------------------------------------------- timers

  const timers = new Map();
  let nextTimer = 1;
  function addTimer(fn, delay, args, repeat) {
    if (typeof fn !== 'function') { const code = String(fn); fn = () => evalScript(code, 'timer'); }
    const id = nextTimer++;
    const ms = Math.max(0, +delay || 0);
    timers.set(id, { fn, args, due: clock + ms, interval: repeat ? Math.max(1, ms) : 0 });
    return id;
  }
  const clearTimer = (id) => { timers.delete(+id); };
  const nextDue = () => { let due = Infinity; for (const t of timers.values()) if (t.due < due) due = t.due; return due === Infinity ? '' : String(due); };

  // ---------------------------------------------------------------------------------------------------------- window

  const consoleObject = {};
  const formatArg = (a) => {
    if (typeof a === 'string') return a;
    if (a instanceof Error) return a.stack ? a.message + '\n' + a.stack : String(a);
    if (a instanceof Node) return a.nodeType === 1 ? serializeHtml(a).slice(0, 200) : String(a.textContent);
    try { return JSON.stringify(a) ?? String(a); } catch { return String(a); }
  };
  for (const level of ['log', 'info', 'warn', 'error', 'debug', 'trace'])
    consoleObject[level] = (...args) => call('console', [level, args.map(formatArg).join(' ')]);
  consoleObject.assert = (ok, ...args) => { if (!ok) consoleObject.error('Assertion failed:', ...args); };
  consoleObject.table = consoleObject.log;
  consoleObject.dir = consoleObject.log;
  consoleObject.group = consoleObject.groupCollapsed = consoleObject.groupEnd = consoleObject.time = consoleObject.timeEnd = () => {};

  const location = {
    get href() { return location0; },
    set href(v) { call('console', ['info', 'navigation is not done yet: ' + v]); },
    toString() { return location0; },
    get hash() { const i = location0.indexOf('#'); return i < 0 ? '' : location0.slice(i); },
    get pathname() { return location0.replace(/^[a-z]+:\/*[^/]*/i, '').split(/[?#]/)[0]; },
    get protocol() { const m = /^([a-z][a-z0-9+.-]*:)/i.exec(location0); return m ? m[1] : ''; },
    get search() { const m = /\?[^#]*/.exec(location0); return m ? m[0] : ''; },
    get host() { return ''; },
    get hostname() { return ''; },
    get origin() { return 'null'; },
    reload() {}, assign() {}, replace() {},
  };

  class Response {
    constructor(r) { this.status = r.status ?? 200; this.statusText = r.statusText ?? ''; this.ok = this.status >= 200 && this.status < 300; this._body = r.body ?? ''; this.headers = new Map(Object.entries(r.headers || {})); this.url = r.url || ''; }
    text() { return Promise.resolve(this._body); }
    json() { return Promise.resolve().then(() => JSON.parse(this._body)); }
  }
  function fetch(input, init) {
    init = init || {};
    const url = typeof input === 'string' ? input : input.url;
    return Promise.resolve().then(() => {
      const r = json('fetch', { url, method: init.method || 'GET', headers: init.headers || {}, body: init.body === undefined ? null : String(init.body) });
      if (!r) throw new TypeError('Failed to fetch');
      return new Response(Object.assign({ url }, r));
    });
  }

  const storage = () => {
    const data = new Map();
    return {
      getItem: (k) => data.has(String(k)) ? data.get(String(k)) : null,
      setItem: (k, v) => { data.set(String(k), String(v)); },
      removeItem: (k) => { data.delete(String(k)); },
      clear: () => data.clear(),
      key: (i) => [...data.keys()][i] ?? null,
      get length() { return data.size; },
    };
  };

  const performanceObject = { now: () => clock, timeOrigin: Date.now(), mark() {}, measure() {} };
  let currentScript = null;
  const globals = {
    window: globalThis, self: globalThis, globalThis, document: documentObject, top: globalThis, parent: globalThis,
    frames: globalThis, frameElement: null, console: consoleObject, location, history: { length: 1, state: null, pushState() {}, replaceState() {}, back() {}, forward() {}, go() {} },
    navigator: Object.freeze({ userAgent: 'Mozilla/5.0 LilyFrame (QuickJS)', language: 'fr', languages: ['fr'], platform: '', onLine: true, cookieEnabled: false, hardwareConcurrency: 1 }),
    screen: { get width() { return viewport[0]; }, get height() { return viewport[1]; }, availWidth: 0, availHeight: 0, colorDepth: 24 },
    Event, CustomEvent, UIEvent, MouseEvent, KeyboardEvent, InputEvent, FocusEvent, EventTarget, Node, Element, HTMLElement, Text, CharacterData,
    DocumentFragment, DOMTokenList, CSS, Response,
    HTMLDivElement: HTMLElement, HTMLSpanElement: HTMLElement, HTMLInputElement: HTMLElement, HTMLButtonElement: HTMLElement,
    HTMLAnchorElement: HTMLElement, HTMLImageElement: HTMLElement, HTMLCanvasElement: HTMLElement, HTMLFormElement: HTMLElement,
    HTMLDocument: Object, Document: Object, SVGElement: HTMLElement,
    setTimeout: (fn, delay, ...args) => addTimer(fn, delay, args, false),
    setInterval: (fn, delay, ...args) => addTimer(fn, delay, args, true),
    clearTimeout: clearTimer,
    clearInterval: clearTimer,
    requestAnimationFrame: (fn) => addTimer(() => fn(clock), 16, [], false),
    cancelAnimationFrame: clearTimer,
    requestIdleCallback: (fn) => addTimer(() => fn({ didTimeout: false, timeRemaining: () => 10 }), 1, [], false),
    cancelIdleCallback: clearTimer,
    queueMicrotask: (fn) => { Promise.resolve().then(fn); },
    alert: (m) => call('console', ['info', 'alert: ' + m]),
    confirm: () => false,
    prompt: () => null,
    getComputedStyle: (e) => styleOf(e),
    matchMedia: (q) => ({ matches: false, media: String(q), addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }),
    scrollTo() {}, scrollBy() {}, scroll() {},
    fetch,
    localStorage: storage(),
    sessionStorage: storage(),
    reportError,
    performance: performanceObject,
  };
  for (const [name, value] of Object.entries(globals))
    Object.defineProperty(globalThis, name, { value, writable: true, configurable: true, enumerable: false });
  for (const [name, index] of [['innerWidth', 0], ['innerHeight', 1], ['outerWidth', 0], ['outerHeight', 1], ['devicePixelRatio', 2]])
    Object.defineProperty(globalThis, name, { get: () => viewport[index], configurable: true });
  Object.defineProperty(globalThis, 'name', { get: () => frameName, set: (v) => { frameName = String(v); }, configurable: true });
  Object.defineProperty(globalThis, 'scrollX', { get: () => 0, configurable: true });
  Object.defineProperty(globalThis, 'scrollY', { get: () => 0, configurable: true });
  Object.defineProperty(globalThis, 'pageXOffset', { get: () => 0, configurable: true });
  Object.defineProperty(globalThis, 'pageYOffset', { get: () => 0, configurable: true });
  Object.setPrototypeOf(globalThis, Object.create(EventTarget.prototype));

  // ---------------------------------------------------------------------------------------------------------- the host's

  const hostFunctions = {
    __lily_load(text) {
      const m = JSON.parse(text);
      location0 = m.href || 'about:blank';
      frameName = m.name || '';
      if (m.viewport) viewport = m.viewport;
      for (const n of documentObject._children) n._parent = null;
      documentObject._children = [];
      const root = m.document;
      for (const c of root.t === '#document' || root.t === '#fragment' ? root.c || [] : [root]) {
        const child = build(c);
        child._parent = documentObject;
        documentObject._children.push(child);
      }
      mutations = [];
      readyState = 'loading';
      clock = 0;
    },
    __lily_run() {
      // Inline handlers are compiled when their attribute is read; register them now.
      for (const e of descendants(documentObject)) for (const [k, v] of e._attrs) if (k.startsWith('on')) setHandler(e, k.slice(2), compileHandler(v));
      const order = new Map();
      let index = 0;
      const walk = (n) => { for (const c of n._children) { order.set(c, index++); if (c.nodeType === 1) walk(c); } };
      walk(documentObject);
      const scripts = descendants(documentObject).filter((e) => e._tag === 'script' && kind(e));
      const later = [];
      for (const script of scripts) {
        const external = script._attrs.has('src');
        if (kind(script) === 'module' || external && (script._attrs.has('defer') || script._attrs.has('async'))) { later.push(script); continue; }
        parse = { order, limit: order.get(script) };
        runScript(script, false);
      }
      parse = null;
      readyState = 'interactive';
      for (const script of later) runScript(script, kind(script) === 'module');
      currentScript = null;
      dispatch(documentObject, new Event('readystatechange', {}));
      dispatch(documentObject, new Event('DOMContentLoaded', { bubbles: true }));
      readyState = 'complete';
      dispatch(documentObject, new Event('readystatechange', {}));
      dispatch(globalThis, new Event('load', {}));
    },
    __lily_event(text) {
      const m = JSON.parse(text);
      const target = m.target === 'window' ? globalThis : m.target === 'document' ? documentObject : byId.get(+m.target);
      if (!target) return '';
      const init = Object.assign({ bubbles: m.bubbles !== false, cancelable: m.cancelable !== false }, m.init || {});
      const event = m.class === 'mouse' ? new MouseEvent(m.type, init) : m.class === 'keyboard' ? new KeyboardEvent(m.type, init) : new Event(m.type, init);
      event.isTrusted = true;
      dispatch(target, event);
      if (!event.defaultPrevented && m.type === 'click' && target.nodeType === 1) {
        // A label clicks its control.
        const label = target.closest('label');
        if (label && label._attrs.has('for')) documentObject.getElementById(label._attrs.get('for'))?.click();
      }
      return event.defaultPrevented ? 'prevented' : '';
    },
    __lily_pump(text) {
      const now = +text;
      if (now > clock) clock = now;
      const last = nextTimer;
      for (;;) {
        let id = 0, due = Infinity;
        for (const [k, t] of timers) if (k < last && t.due <= clock && t.due < due) { id = k; due = t.due; }
        if (!id) break;
        const t = timers.get(id);
        if (t.interval) t.due = Math.max(clock, t.due) + t.interval; else timers.delete(id);
        try { t.fn(...t.args); } catch (e) { reportError(e); }
        if (t.interval && t.due <= clock) t.due = clock + 1;
      }
      return nextDue();
    },
    __lily_next() { return nextDue(); },
    __lily_mutations() {
      const out = JSON.stringify(mutations);
      mutations = [];
      return out;
    },
    __lily_viewport(text) { viewport = JSON.parse(text); },
  };
  function kind(script) {
    const type = (script._attrs.get('type') || '').trim().toLowerCase();
    if (type === '' || /^(text|application)\/(x-)?(javascript|ecmascript|jscript)$/.test(type)) return 'classic';
    return type === 'module' ? 'module' : null;
  }
  function runScript(script, module) {
    currentScript = script;
    let code, name;
    if (script._attrs.has('src')) {
      name = script._attrs.get('src');
      code = call('script.load', name);
      if (code === undefined) { call('console', ['error', `Failed to load the script ${name}.`]); return; }
    } else {
      name = location0 + ' (inline script)';
      code = script._raw;
    }
    try { evalScript(code, name, module); } catch (e) { reportError(e); }
  }
  for (const [name, fn] of Object.entries(hostFunctions))
    Object.defineProperty(globalThis, name, { value: fn, writable: false, configurable: false, enumerable: false });
})();

// The page as its Froglet logic sees it (std.dom, Froglet's Docs/froglet/dom.md): a copy of LilyFrame's page, whose changes go back
// to the engine as its own scripts' do (record.rs). None of it is the browser's DOM. What std.dom has and the HUD does not use is
// not here.

/** What the engine calls the scripts by. `ready(page)` runs the logic, given the names of a page's (document, window, Element…). */
export class World {
  constructor(ready) { Object.assign(this, { ready, records: [], nodes: new Map(), last: 0, pressed: null, target: null }) }

  call(name, arg) {
    if (name === '__lily_load') this.load(JSON.parse(arg))
    else if (name === '__lily_run') this.ready(this.page)
    else if (name === '__lily_event') this.event(JSON.parse(arg))
    else if (name === '__lily_viewport') { const [w, h] = JSON.parse(arg), { window } = this.page; if (w !== window.innerWidth || h !== window.innerHeight) { Object.assign(window, { innerWidth: w, innerHeight: h }); this.window.fire('resize') } }
    return ''
  }
  changed() { return this.records.length > 0 }
  changes() { const all = this.records; this.records = []; for (const r of all) if (r.style) { r.v = r.style.of.attrs.style; r.style.told = false; delete r.style } return all }

  load({ document: tree, viewport }) {
    const make = (n) => { this.last = Math.max(this.last, n.i ?? 0); const e = n.t === undefined ? new Text(this, n.x, n.i) : element(this, n.t, n.a, n.i); for (const c of n.c ?? []) { const child = make(c); child.parentNode = e; e.childNodes.push(child) } return e }
    this.root = make(tree); this.root.there = true; this.root.known(true); const html = this.root.tag === 'html' ? this.root : this.root.children.find((e) => e.tag === 'html'), listen = (to) => (type, f) => to.addEventListener(type, f)
    this.window = new Node(this)
    const document = { documentElement: html, get body() { return html.children.find((e) => e.tag === 'body') }, querySelector: (s) => html.querySelector(s), querySelectorAll: (s) => html.querySelectorAll(s), createElement: (tag) => element(this, tag), createTextNode: (text) => new Text(this, text), addEventListener: listen(html) }
    this.page = { document, window: { innerWidth: viewport[0], innerHeight: viewport[1], addEventListener: listen(this.window) }, Node, Element, HTMLTemplateElement, Event, Text, DocumentFragment }
    Node.prototype.ownerDocument = document
  }

  /** A press and a release: a click on what holds both. */
  event({ class: kind, type, target, init }) {
    if (kind !== 'pointer') return // (an animation's turn is told too, a key)
    this.target = this.nodes.get(target) ?? null; if (init.button || !(type === 'down' || type === 'up')) return
    if (type === 'down') { this.pressed = this.target; return }
    let e = this.target; while (e && this.pressed && !e.contains(this.pressed)) e = e.parentNode; this.pressed = null; e?.fire('click')
  }
}

class Event { constructor(type, target) { Object.assign(this, { type, target, currentTarget: target }) } }

class Node {
  constructor(world, id = ++world.last) { Object.assign(this, { world, id, parentNode: null, childNodes: [], heard: {} }) }
  get parentElement() { return this.parentNode instanceof Element ? this.parentNode : null }
  get isConnected() { let e = this; while (e) { if (e.there) return true; e = e.parentNode } return false }
  get children() { return this.childNodes.filter((n) => n instanceof Element) }
  get childElementCount() { return this.children.length }
  get firstElementChild() { return this.children[0] ?? null }
  contains(other) { for (let e = other; e; e = e.parentNode) if (e === this) return true; return false }
  tell(record) { if (this.isConnected) this.world.records.push(record) }

  /** Puts nodes before one of its children, or at the end: a fragment's own, a text for a String. */
  put(all, before = null) {
    for (const n of all.flatMap((n) => n instanceof DocumentFragment ? [...n.childNodes] : typeof n === 'string' ? new Text(this.world, n) : n)) {
      n.remove(); if (this.isConnected) n.known(true); this.childNodes.splice(before ? this.childNodes.indexOf(before) : this.childNodes.length, 0, n); n.parentNode = this
      this.tell({ o: 'insert', p: this.id, ...(before && { b: before.id }), n: n.json() })
    }
  }
  append(...all) { this.put(all) }
  prepend(...all) { this.put(all, this.childNodes[0]) }
  insertBefore(node, before) { this.put([node], before); return node }
  replaceWith(...all) { const { parentNode } = this; parentNode.put(all, this); this.remove() }
  replaceChildren(...all) { for (const n of [...this.childNodes]) n.remove(); this.put(all) }
  remove() { const { parentNode } = this; if (!parentNode) return; parentNode.tell({ o: 'remove', p: parentNode.id, i: this.id }); parentNode.childNodes.splice(parentNode.childNodes.indexOf(this), 1); this.parentNode = null; this.known(false) }
  /** (The table of nodes, for the engine's events, holds none that is out of the page.) */
  known(yes) { if (yes) this.world.nodes.set(this.id, this); else this.world.nodes.delete(this.id); for (const n of this.childNodes) n.known(yes) }
  copied(into, deep) { if (deep) for (const n of this.childNodes) { const c = n.cloneNode(true); c.parentNode = into; into.childNodes.push(c) } return into }

  get textContent() { return this.childNodes.map((n) => n.textContent).join('') }
  set textContent(v) {
    for (const n of this.childNodes) { n.parentNode = null; n.known(false) } const t = v === '' ? null : new Text(this.world, v); if (t) t.parentNode = this; this.childNodes = t ? [t] : []; if (this.isConnected) t?.known(true)
    this.tell({ o: 'text', i: this.id, x: v, ...(t && { t: t.id }) })
  }
  querySelectorAll(selector) { const steps = selector.trim().split(/\s+/), out = [], walk = (e) => { for (const c of e.children) { if (c.fits(steps)) out.push(c); walk(c) } }; walk(this); return out }
  querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null }

  addEventListener(type, f) { (this.heard[type] ??= []).push(f) }
  fire(type) { const event = new Event(type, this); for (let e = this; e; e = e.parentNode) for (const f of [...e.heard[type] ?? []]) { event.currentTarget = e; f(event) } }
}

class Text extends Node {
  constructor(world, data, id) { super(world, id); this.data = data }
  get nodeType() { return 3 } get nodeName() { return '#text' } get textContent() { return this.data }
  json() { return { i: this.id, x: this.data } }
  cloneNode() { return new Text(this.world, this.data) }
}
class DocumentFragment extends Node {
  get nodeType() { return 11 } get nodeName() { return '#document-fragment' }
  cloneNode(deep) { return this.copied(new DocumentFragment(this.world), deep) }
}

class Element extends Node {
  constructor(world, tag, attrs = {}, id) { super(world, id); this.tag = tag; this.attrs = { ...attrs } }
  get nodeType() { return 1 } get nodeName() { return this.tag }
  json() { return { i: this.id, t: this.tag, a: this.attrs, c: this.childNodes.map((n) => n.json()) } }
  cloneNode(deep) { return this.copied(element(this.world, this.tag, this.attrs), deep) }

  getAttribute(name) { return this.attrs[name] ?? null }
  setAttribute(name, value) { if (this.attrs[name] === (value = `${value}`)) return; this.attrs[name] = value; if (name === 'style') this.styles = null; this.tell({ o: 'attr', i: this.id, n: name, v: value }) }
  removeAttribute(name) { if (!(name in this.attrs)) return; delete this.attrs[name]; this.tell({ o: 'attr', i: this.id, n: name, v: null }) }
  toggleAttribute(name, on = !(name in this.attrs)) { if (on) this.setAttribute(name, ''); else this.removeAttribute(name); return on }
  get className() { return this.attrs.class ?? '' }
  set className(v) { this.setAttribute('class', v) }
  get hidden() { return 'hidden' in this.attrs }
  set hidden(on) { this.toggleAttribute('hidden', on) }
  get classList() {
    const all = this.className.split(/\s+/).filter(Boolean), toggle = (c, on = !all.includes(c)) => { if (on !== all.includes(c)) this.className = (on ? [...all, c] : all.filter((o) => o !== c)).join(' '); return on }
    return { contains: (c) => all.includes(c), add: (c) => { toggle(c, true) }, remove: (c) => { toggle(c, false) }, toggle }
  }
  get style() { return this.styles ??= new Style(this) }

  is(simple) {
    const not = /:not\((.*?)\)/.exec(simple); if (not) { if (this.is(not[1])) return false; simple = simple.replace(not[0], '') }
    for (const [, tag, id, name] of simple.matchAll(/([a-z][\w-]*)|#([\w-]+)|\.([\w-]+)/gy)) if (tag ? this.tag !== tag : id ? this.attrs.id !== id : !this.classList.contains(name)) return false
    return true
  }
  /** Whether a selector's parts, each inside the one before, end at this element. */
  fits(steps) { let i = steps.length - 1; if (!this.is(steps[i])) return false; for (let e = this.parentElement; i > 0 && e; e = e.parentElement) if (e.is(steps[i - 1])) i--; return i === 0 }
  closest(selector) { const steps = selector.trim().split(/\s+/); for (let e = this; e; e = e.parentElement) if (e.fits(steps)) return e; return null }
}
/** A template's content is copies of its children: the engine shows none of them. */
class HTMLTemplateElement extends Element { get content() { return this.inside ??= this.copied(new DocumentFragment(this.world), true) } }
const element = (world, tag, attrs, id) => new (tag === 'template' ? HTMLTemplateElement : Element)(world, tag, attrs, id)

class Style {
  constructor(of) { this.of = of; this.all = new Map(); for (const part of (of.attrs.style ?? '').split(';')) { const at = part.indexOf(':'); if (at > 0) this.all.set(part.slice(0, at).trim(), part.slice(at + 1).trim()) } }
  getPropertyValue(name) { return this.all.get(name) ?? '' }
  getPropertyPriority() { return '' }
  setProperty(name, value) {
    if (value === '') this.all.delete(name); else this.all.set(name, value); const { of } = this; of.attrs.style = [...this.all].map(([n, v]) => `${n}:${v}`).join(';')
    if (this.told || !of.isConnected) return; this.told = true; of.tell({ o: 'attr', i: of.id, n: 'style', style: this })
  }
}

// The page's DOM for its own scripts, kept here and not in the browser's document: what they change is told to the engine
// (records), what the engine hears (a press) is told to them. Only what the HUD's scripts use, for the trial: the real one is
// lilyframe-jsbridge's.
const camel = (n) => n.replace(/-(.)/g, (_, c) => c.toUpperCase()), kebab = (n) => n.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())

export class World {
  /** `parse(html, within)`: the engine's reader of HTML. `ready(window)`: runs the page's scripts. */
  constructor(ready) { Object.assign(this, { ready, records: [], nodes: new Map(), last: 0, heard: {}, pressed: null, target: null }) }

  // ---- what the engine asks
  call(name, arg) {
    if (name === '__lily_load') this.load(JSON.parse(arg))
    else if (name === '__lily_run') this.ready(this.window)
    else if (name === '__lily_event') this.event(JSON.parse(arg))
    return ''
  }
  changed() { return this.records.length > 0 }
  changes() { const all = this.records; this.records = []; for (const r of all) if (r.style) { r.v = r.style.text(); r.style.told = false; delete r.style } return all }

  load({ document: tree, viewport }) {
    const make = (n) => { this.last = Math.max(this.last, n.i ?? 0); const e = n.t === undefined ? new Text(this, n.x, n.i) : new Element(this, n.t, n.a, n.i); this.nodes.set(n.i, e); for (const c of n.c ?? []) { const child = make(c); child.parent = e; e.nodes.push(child) } return e }
    this.root = make(tree); const html = this.root.tag === 'html' ? this.root : this.root.children.find((e) => e.tag === 'html') ?? this.root; html.there = true; this.root.there = true
    const document = { documentElement: html, get body() { return html.children.find((e) => e.tag === 'body') }, querySelector: (s) => html.querySelector(s), querySelectorAll: (s) => html.querySelectorAll(s), createElement: (tag) => new Element(this, tag), addEventListener: (type, f) => html.addEventListener(type, f), styleSheets: [] }
    this.window = { document, innerWidth: viewport[0], innerHeight: viewport[1], matchMedia: (q) => ({ get matches() { return innerWidth <= +/max-width: (\d+)px/.exec(q)?.[1] }, addEventListener() {} }) }
  }

  event({ class: kind, type, target, init }) {
    if (kind !== 'pointer') return // (an animation's turn is told too, a key)
    this.target = this.nodes.get(target) ?? null; if (init.button || !(type === 'down' || type === 'up')) return
    if (type === 'down') { this.pressed = this.target; return }
    let e = this.target; while (e && this.pressed && !this.pressed.within(e)) e = e.parent; this.pressed = null; if (e) e.fire('click')
  }
  /** Whether what is under the pointer is the page's, not the game behind it. */
  get over() { return !!this.target && !['html', 'body', 'main'].includes(this.target.tag) }
  id(node) { this.nodes.set(++this.last, node); return this.last }
}

class Text {
  constructor(world, data, id) { Object.assign(this, { world, data, id: id ?? world.id(this) }) }
  json() { return { i: this.id, x: this.data } }
}

class Style {
  constructor(of) { this.of = of; this.all = new Map(); for (const part of (of.attrs.style ?? '').split(';')) { const at = part.indexOf(':'); if (at > 0) this.all.set(part.slice(0, at).trim(), part.slice(at + 1).trim()) } }
  text() { return [...this.all].map(([n, v]) => `${n}:${v}`).join(';') }
  setProperty(name, value) { value = `${value}`; if (this.all.get(name) === value) return; if (value === '') this.all.delete(name); else this.all.set(name, value); this.tell() }
  removeProperty(name) { if (this.all.delete(name)) this.tell() }
  // (Said once however many of its lines change, with the last of each.)
  tell() { const { of } = this; of.attrs.style = this.text(); if (!of.connected || this.told) return; this.told = true; of.world.records.push({ o: 'attr', i: of.id, n: 'style', style: this }) }
}

class Element {
  constructor(world, tag, attrs = {}, id) { Object.assign(this, { world, tag, attrs: { ...attrs }, nodes: [], parent: null, heard: {}, id: id ?? world.id(this) }) }
  json() { return { i: this.id, t: this.tag, a: this.attrs, c: this.nodes.map((n) => n.json()) } }
  get connected() { let e = this; while (e) { if (e.there) return true; e = e.parent } return false }
  get children() { return this.nodes.filter((n) => n instanceof Element) }
  within(other) { for (let e = this; e; e = e.parent) if (e === other) return true; return false }

  // ---- attributes
  setAttribute(name, value) { if (this.attrs[name] === (value = `${value}`)) return; this.attrs[name] = value; if (this.connected) this.world.records.push({ o: 'attr', i: this.id, n: name, v: value }) }
  removeAttribute(name) { if (!(name in this.attrs)) return; delete this.attrs[name]; if (this.connected) this.world.records.push({ o: 'attr', i: this.id, n: name, v: null }) }
  get className() { return this.attrs.class ?? '' }
  set className(v) { this.setAttribute('class', v) }
  get hidden() { return 'hidden' in this.attrs }
  set hidden(on) { if (on) this.setAttribute('hidden', ''); else this.removeAttribute('hidden') }
  get classList() {
    const of = this, all = () => of.className.split(/\s+/).filter(Boolean), set = (l) => { of.className = l.join(' ') }
    return { contains: (c) => all().includes(c), add: (c) => { if (!all().includes(c)) set([...all(), c]) }, remove: (c) => { if (all().includes(c)) set(all().filter((o) => o !== c)) }, toggle(c, on = !all().includes(c)) { this[on ? 'add' : 'remove'](c) } }
  }
  get dataset() { return this.data ??= new Proxy({}, { get: (_, n) => this.attrs['data-' + kebab(n)], set: (_, n, v) => { this.setAttribute('data-' + kebab(n), v); return true } }) }
  get style() { return this.styles ??= new Proxy(new Style(this), { get: (s, n) => n in s ? typeof s[n] === 'function' ? s[n].bind(s) : s[n] : s.all.get(kebab(n)) ?? '', set: (s, n, v) => { if (n === 'told') s.told = v; else s.setProperty(kebab(n), v); return true } }) }
  get offsetWidth() { return 0 }

  // ---- the tree
  put(node, before = null) { node.remove?.(); const at = before ? this.nodes.indexOf(before) : this.nodes.length; this.nodes.splice(at, 0, node); node.parent = this; if (this.connected) this.world.records.push({ o: 'insert', p: this.id, ...(before && { b: before.id }), n: node.json() }) }
  append(...all) { for (const n of all) this.put(n) }
  prepend(...all) { for (const n of all.reverse()) this.put(n, this.nodes[0]) }
  drop(node) { if (this.connected) this.world.records.push({ o: 'remove', p: this.id, i: node.id }); this.nodes.splice(this.nodes.indexOf(node), 1); node.parent = null; const gone = (n) => { this.world.nodes.delete(n.id); n.nodes?.forEach(gone) }; gone(node) }
  remove() { this.parent?.drop(this) }
  read(html) { const make = (n) => { if (typeof n === 'string') return new Text(this.world, n); const attrs = {}; for (let i = 0; i < n[1].length; i += 2) attrs[n[1][i]] = n[1][i + 1]; const e = new Element(this.world, n[0], attrs); for (const c of n[2]) { const child = make(c); child.parent = e; e.nodes.push(child) } return e }; return this.world.parse(html, this.tag).map(make) }
  set innerHTML(html) { for (const n of [...this.nodes]) this.drop(n); this.append(...this.read(html)) }
  insertAdjacentHTML(_, html) { this.append(...this.read(html)) }
  get textContent() { return this.nodes.map((n) => n.data ?? n.textContent).join('') }
  set textContent(v) {
    v = `${v}`; if (this.nodes.length === 1 && this.nodes[0].data === v) return
    for (const n of this.nodes) this.world.nodes.delete(n.id); const t = v === '' ? null : new Text(this.world, v); if (t) t.parent = this; this.nodes = t ? [t] : []
    if (this.connected) this.world.records.push({ o: 'text', i: this.id, x: v, ...(t && { t: t.id }) })
  }

  // ---- found
  is(simple) {
    const not = /:not\((.*?)\)/.exec(simple); if (not) { if (this.is(not[1])) return false; simple = simple.replace(not[0], '') }
    for (const [, tag, name, attr, value] of simple.matchAll(/([a-z][\w-]*)|\.([\w-]+)|\[([\w-]+)(?:="(.*?)")?\]/gy)) if (tag ? this.tag !== tag : name ? !this.classList.contains(name) : value === undefined ? !(attr in this.attrs) : this.attrs[attr] !== value) return false
    return true
  }
  matches(selector) { const parts = selector.trim().split(/\s+/); if (!this.is(parts.pop())) return false; let e = this.parent; while (parts.length) { while (e && !e.is(parts.at(-1))) e = e.parent; if (!e) return false; parts.pop(); e = e.parent } return true }
  querySelectorAll(selector) { const out = [], walk = (e) => { for (const c of e.children) { if (c.matches(selector)) out.push(c); walk(c) } }; walk(this); return out }
  querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null }
  closest(selector) { for (let e = this; e; e = e.parent) if (e.matches(selector)) return e; return null }

  // ---- heard
  addEventListener(type, f) { (this.heard[type] ??= []).push(f) }
  fire(type) { const event = { type, target: this }; for (let e = this; e; e = e.parent) for (const f of e.heard[type] ?? []) f.call(e, event) }
  click() { this.fire('click') }
}

/** Runs the page's script files, in order, with that window for theirs. */
export function run(window, sources) { for (const code of sources) new Function('window', 'document', 'matchMedia', 'innerWidth', `const program = window.program; let lilyframe = window.lilyframe;${code}`)(window, window.document, window.matchMedia, window.innerWidth) }
export { camel }

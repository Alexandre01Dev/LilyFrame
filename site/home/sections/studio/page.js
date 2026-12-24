// The page, drawn from the project's files at its own width: 1200 for the computer, 390 for the phone. It lives in a shadow
// root, so that the site's styles do not reach it and its own do not get out. The small pictures of the revisions are this same page.
import { drawn, css } from './project.js'

const BASE = `*{box-sizing:content-box}:host{all:initial;display:block;cursor:inherit;-webkit-font-smoothing:antialiased;-webkit-user-select:none;user-select:none}a{-webkit-user-drag:none}
[contenteditable]{outline:0;cursor:text;-webkit-user-select:text;user-select:text}::selection{background:#E2451A;color:#fff}`
const base = new CSSStyleSheet(); base.replaceSync(BASE)
const DRAWING = new Set(['svg', 'g', 'circle', 'path']), GLIDE = 'cubic-bezier(.3,.75,.2,1)'

export class Page {
  constructor(phone = false) {
    this.phone = phone; this.width = phone ? 390 : 1200; this.nodes = []; this.moving = []; this.editing = null
    this.host = Object.assign(document.createElement('div'), { className: 'page' }); this.host.style.width = `${this.width}px`
    this.root = this.host.attachShadow({ mode: 'open' }); this.sheet = new CSSStyleSheet(); this.root.adoptedStyleSheets = [base, this.sheet]
  }
  make(e) {
    const n = DRAWING.has(e.tag) ? document.createElementNS('http://www.w3.org/2000/svg', e.tag) : document.createElement(e.tag); this.nodes.push(n)
    if (e.style) n.setAttribute('class', e.style); for (const [k, v] of Object.entries(e.attrs)) if (k !== 'href') n.setAttribute(k, v) // no link leaves a page that is being edited
    n.append(...e.kids.map(k => typeof k === 'string' ? document.createTextNode(k) : this.make(k))); return n
  }
  /** Shows these files. With `ms`, what changes size takes that long to do it, and the rest of the page follows because it is really laid out. */
  show(files, ms = 0) {
    if (files === this.files && this.drawn) return false; this.files = files
    const now = drawn(files), style = css(files, this.phone), was = ms && this.nodes.length ? this.sizes() : null
    if (now === this.drawn && style === this.style) return false
    for (const a of this.moving) a.cancel(); this.moving = []
    if (style !== this.style) this.sheet.replaceSync(this.style = style)
    if (!this.nodes.length) { this.root.append(this.make(now.root)); this.place = new Map(now.list.map((e, i) => [e.key, i])) }
    else if (now !== this.drawn) now.list.forEach((e, i) => { const n = this.nodes[i]
      for (const k in e.attrs) if (k !== 'href' && n.getAttribute(k) !== e.attrs[k]) n.setAttribute(k, e.attrs[k])
      if (n !== this.editing) e.kids.forEach((k, j) => { if (typeof k === 'string' && n.childNodes[j]?.data !== k) n.childNodes[j] ? n.childNodes[j].data = k : n.append(k) })
    })
    this.drawn = now; if (was) this.glide(was, ms); return true
  }
  get scale() { return this.host.getBoundingClientRect().width / this.width || 1 }
  sizes() { return this.nodes.map(n => { const r = n.getBoundingClientRect(); return [r.width, r.height] }) }
  glide(was, ms) {
    const is = this.sizes(), k = this.scale, moved = (i, side) => was[i][side] && is[i][side] && Math.abs(was[i][side] - is[i][side]) > 1
    this.drawn.list.forEach((e, i) => { // only where the change begins: the text that lost a line, not the band around it
      const n = this.nodes[i]; if (DRAWING.has(e.tag) || n === this.editing) return
      const ground = e.kids.some(x => typeof x === 'string') && getComputedStyle(n).backgroundColor !== 'rgba(0, 0, 0, 0)'
      for (const [side, name] of [[1, 'height'], ...(ground ? [[0, 'width']] : [])]) {
        if (!moved(i, side) || e.kids.some(x => typeof x !== 'string' && moved(this.place.get(x.key), side))) continue
        const end = parseFloat(getComputedStyle(n)[name]), start = end + (was[i][side] - is[i][side]) / k
        this.moving.push(n.animate([{ [name]: `${start}px`, overflow: 'clip', whiteSpace: side ? 'normal' : 'nowrap' }, { [name]: `${end}px`, overflow: 'clip', whiteSpace: side ? 'normal' : 'nowrap' }], { duration: ms, easing: GLIDE }))
      }
    })
  }
  node(key) { return this.nodes[this.place.get(key)] }
  /** Where an element is, in pixels of the screen, from the corner of the page. One that is not shown gives the line where it was. */
  box(key) {
    const o = this.host.getBoundingClientRect(), n = this.node(key), r = n.getBoundingClientRect()
    if (r.width || r.height) return { x: r.left - o.left, y: r.top - o.top, w: r.width, h: r.height }
    let p = n; while (p.previousElementSibling && !p.getBoundingClientRect().height) p = p.previousElementSibling
    const a = p.getBoundingClientRect(), u = n.parentElement.getBoundingClientRect(), first = !a.height
    return { x: (first ? u.left : a.left) - o.left, y: (first ? u.top : a.bottom) - o.top + 8, w: first ? u.width : u.width - 2 * (a.left - u.left), h: 0 }
  }
  /** The boxes of a part of an element's words, for a selection or a caret. */
  words(key, from, to) {
    const o = this.host.getBoundingClientRect(), text = [...this.node(key).childNodes].find(n => n.nodeType === 3), r = document.createRange(); if (!text) return []
    r.setStart(text, Math.min(from, text.length)); r.setEnd(text, Math.min(to, text.length)); return [...r.getClientRects()].map(b => ({ x: b.left - o.left, y: b.top - o.top, w: b.width, h: b.height }))
  }
}

/** Keeps the children of a box equal to a list: what is new is made, what is gone is taken away, the rest is brought up to date. */
export function keyed(parent, make, update) {
  const kept = new Map()
  return list => {
    const now = new Set(list.map(x => x.key)); for (const [k, el] of kept) if (!now.has(k)) { el.remove(); kept.delete(k) }
    let last = null
    for (const x of list) {
      let el = kept.get(x.key); if (!el) kept.set(x.key, el = make(x)); update(el, x)
      const next = last ? last.nextSibling : parent.firstChild; if (next !== el) parent.insertBefore(el, next); last = el
    }
    return kept
  }
}

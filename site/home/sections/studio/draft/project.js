// The project being edited: the text of its files, and nothing else. The page is drawn from that text, and a change is a list
// of operations on it, so that keeping, refusing, undoing and going back to a revision are exact to the letter.
// The operations, and the way they write, are those of LilyFrame Studio's editor: a value alone is replaced, a new line goes
// after the ones already there, nothing else moves. No page here: this file also runs under Node.

const { max } = Math

// ---- Files. A line keeps its `id` through its changes. `was` is its text when the project was opened, `by` the change that wrote it.
export const openFile = (name, text) => text.split('\n').map((t, i) => ({ id: `${name}:${i + 1}`, t, was: t, by: null }))
export const textOf = lines => lines.map(l => l.t).join('\n')
export const sameText = (a, b) => a === b || Object.keys(a).every(f => a[f] === b[f] || textOf(a[f]) === textOf(b[f]))
const once = f => { const kept = new WeakMap(); return key => { if (!kept.has(key)) kept.set(key, f(key)); return kept.get(key) } } // read again only what has changed

// ---- site.moss: its blocks, what each sets, and under which condition (`@mobile`, `:hover`).
const SHEET = 'site.moss', HEAD = /^(?:(tokens|page)|style ([\w-]+)) \{$/
const pairs = text => new Map(text.split(';').map(x => x.trim()).filter(Boolean).map(x => { const i = x.indexOf(':'); return [x.slice(0, i).trim(), x.slice(i + 1).trim()] }))
const sheet = once(lines => {
  const blocks = new Map(); let b = null
  lines.forEach(({ t }, i) => {
    const m = HEAD.exec(t), x = t.trim()
    if (m) blocks.set(m[1] === 'page' ? 'page { }' : m[1] ?? m[2], b = { head: i, end: i, own: new Map(), inner: new Map() })
    else if (t === '}') { if (b) b.end = i; b = null }
    else if (b && x) { const c = /^(.+?) \{(.*)\}$/.exec(x); if (c) b.inner.set(c[1], { i, own: pairs(c[2]) }); else { const k = x.indexOf(':'); b.own.set(x.slice(0, k), { i, value: x.slice(k + 1).trim() }) } }
  })
  return blocks
})
/** What a style sets, as the phone or the computer sees it; `at` names one condition alone. */
export function setting(files, style, name, phone = false, at) {
  const b = sheet(files[SHEET]).get(style); if (!b) return undefined
  if (at !== undefined) return at ? b.inner.get(at)?.own.get(name) : b.own.get(name)?.value
  return b.inner.get(phone ? '@mobile' : '@desktop')?.own.get(name) ?? b.own.get(name)?.value
}
export const tokens = files => Object.fromEntries([...sheet(files[SHEET]).get('tokens').own].map(([k, v]) => [k, v.value]))
export const styles = files => [...sheet(files[SHEET]).keys()].filter(s => s !== 'tokens' && s !== 'page { }')

// ---- Operations: { kind: 'style', style, at, name, value }, { kind: 'text', line, value }, { kind: 'attribute', line, name, value }.
const rewrite = (l, t, by) => t === l.t ? l : { ...l, t, by: t === l.was ? null : by }
const change = (lines, i, t, by) => { const l = rewrite(lines[i], t, by); return l === lines[i] ? lines : lines.with ? lines.with(i, l) : lines.map((x, k) => k === i ? l : x) }
const insert = (lines, i, id, t, by) => [...lines.slice(0, i), { id, t, was: null, by }, ...lines.slice(i)]
function setStyle(lines, { style, at = '', name, value }, by) {
  const b = sheet(lines).get(style), inner = at && b.inner.get(at)
  if (!at) {
    const d = b.own.get(name); if (d) return value == null ? lines.filter((_, i) => i !== d.i) : change(lines, d.i, lines[d.i].t.replace(/^(\s*[\w-]+:\s*).*$/, (_, k) => k + value), by)
    return value == null ? lines : insert(lines, max(b.head, ...[...b.own.values()].map(d => d.i)) + 1, `${SHEET}:${style}/${name}`, `    ${name}: ${value}`, by)
  }
  if (!inner) return value == null ? lines : insert(lines, b.end, `${SHEET}:${style} ${at}`, `    ${at} { ${name}: ${value} }`, by)
  const t = lines[inner.i].t, place = new RegExp(`([{;]\\s*${name}:\\s*)([^;}]*?)(\\s*[;}])`)
  if (value != null) return change(lines, inner.i, place.test(t) ? t.replace(place, (_, a, v, z) => a + value + z) : t.replace(/\s*\}$/, `; ${name}: ${value} }`), by)
  if (!inner.own.has(name)) return lines
  return inner.own.size === 1 ? lines.filter((_, i) => i !== inner.i) : change(lines, inner.i, t.replace(new RegExp(`;?\\s*${name}:[^;}]*?(?=\\s*[;}])`), '').replace(/\{;/, '{'), by)
}
const WORDS = /^(.*?<[^>]*>)([^<]*)(<\/.*)$/
/** Words as the source writes them, and back: `<`, `>` and `&` are named, a brace is a text in a hole. */
export const written = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/[{}]/g, c => `{"${c}"}`)
export const spoken = s => s.replace(/\{"([{}])"\}/g, '$1').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&')
/** Does one operation on the files; what it does not touch stays the very same object. */
export function perform(files, op, by = null) {
  const file = op.kind === 'style' ? SHEET : op.line.split(':')[0], lines = files[file]; let next
  if (op.kind === 'style') next = setStyle(lines, op, by)
  else { const i = lines.findIndex(l => l.id === op.line), t = lines[i].t; next = change(lines, i, op.kind === 'text' ? t.replace(WORDS, (_, a, w, z) => a + written(op.value) + z) : t.replace(new RegExp(`( ${op.name}=)"[^"]*"`), (_, a) => `${a}"${op.value}"`), by) }
  return next === lines ? files : { ...files, [file]: next }
}
export const performAll = (files, ops, by) => ops.reduce((f, op) => perform(f, op, by), files)

// ---- home.fletx and shared.fletx: the markup of the page, with the loop over the breads. Each element knows the line it comes from.
const MARKUP = ['home.fletx', 'shared.fletx'], reading = once(() => new WeakMap())
const page = files => { const [a, b] = MARKUP.map(f => files[f]), kept = reading(a); if (!kept.has(b)) kept.set(b, readPage([a, b])); return kept.get(b) }
function readPage(sources) {
  const parts = new Map(), values = new Map()
  for (const lines of sources) {
    const text = textOf(lines), starts = []; let at = 0; for (const l of lines) { starts.push(at); at += l.t.length + 1 }
    const lineAt = p => { let a = 0, b = starts.length - 1; while (a < b) { const m = (a + b + 1) >> 1; if (starts[m] <= p) a = m; else b = m - 1 } return lines[a].id }
    for (const m of text.matchAll(/fun (\w+)\(\): Node \{\s*return /g)) parts.set(m[1], markup(text, m.index + m[0].length, lineAt))
    for (const m of text.matchAll(/fun (\w+)\(\): List<\w+> \{\s*return \[([\s\S]*?)\];/g)) values.set(m[1], [...m[2].matchAll(/\w+\((\w+: ".*)\)/g)].map(r => Object.fromEntries([...r[1].matchAll(/(\w+): "([^"]*)"/g)].map(x => [x[1], x[2]]))))
  }
  const list = [] // every element, the outer ones first
  const draw = (n, scope, up, turn) => {
    if (parts.has(n.tag)) return draw(parts.get(n.tag), {}, up, '')
    const e = { tag: n.tag, attrs: n.attrs, style: n.style, line: n.line, key: n.line + turn, up, kids: [], fixed: false }; list.push(e)
    for (const k of n.kids) {
      if (k.words !== undefined) { e.kids.push(k.words); e.fixed = true }
      else if (k.value) e.kids.push(String(scope[k.value[0]]?.[k.value[1]] ?? ''))
      else if (k.each) values.get(k.over).forEach((v, i) => e.kids.push(draw(k.body, { ...scope, [k.each]: v }, e, `#${i}`)))
      else e.kids.push(draw(k, scope, e, turn))
    }
    return e
  }
  return { root: draw(parts.get('App'), {}, null, ''), list }
}
function markup(text, at, lineAt) {
  let p = at; const blank = () => { while (/\s/.test(text[p])) p++ }, word = r => { r.lastIndex = p; const m = r.exec(text); p += m[0].length; return m }
  const element = () => {
    const n = { line: lineAt(p), tag: word(/<([\w-]+)/y)[1], attrs: {}, style: null, kids: [] }
    for (blank(); !/[/>]/.test(text[p]); blank()) { const m = word(/([\w-]+)=(?:"([^"]*)"|\{([^}]*)\})/y); if (m[1] === 'class') n.style = m[3].split('.')[1]; else n.attrs[m[1]] = m[2] ?? m[3] }
    if (text[p] === '/') { p += 2; return n } p++
    for (;;) {
      if (text.startsWith('</', p)) { p = text.indexOf('>', p) + 1; return n }
      if (text[p] === '<') n.kids.push(element())
      else if (text.startsWith('{for ', p)) { const m = word(/\{for \((\w+) in (\w+)\(\)\) key\([^)]*\) /y); n.kids.push({ each: m[1], over: m[2], body: element() }); p++ }
      else if (/^\{\w+\.\w+\}/.test(text.slice(p, p + 40))) n.kids.push({ value: word(/\{(\w+\.\w+)\}/y)[1].split('.') })
      else { const m = word(/(?:[^<{]|\{"[{}]"\})+/y), s = m[0]; if (s.trim()) n.kids.push({ words: spoken(s.trim()) }) }
    }
  }
  return element()
}
export const drawn = files => page(files)
/** The element of a style (the first one, when it is used several times). */
export const elementOf = (files, style) => page(files).list.find(e => e.style === style)
export const elementsOf = (files, style) => page(files).list.filter(e => e.style === style)
/** Does a change concern the phone alone? */
export const phoneOnly = ops => ops.every(o => o.at === '@mobile')
export const wordsOf = (files, style) => elementOf(files, style)?.kids.find(k => typeof k === 'string') ?? ''
/** Every element that holds words, with a style of its own or not. */
export const textsOf = files => page(files).list.filter(e => e.kids.some(k => typeof k === 'string'))

// ---- MOSS to CSS, for what this sheet uses.
const CSS = { direction: 'flex-direction', wrap: 'flex-wrap', justify: 'justify-content', align: 'align-items', grid: 'grid-template-columns', shrink: 'flex-shrink', grow: 'flex-grow', radius: 'border-radius', shadow: 'box-shadow' }
export function css(files, phone) {
  const T = tokens(files), value = (k, v) => { v = v.replace(/(?<![\w.#-])[a-z][\w-]*(?![\w.(-])/g, w => T[w] ?? w); return k === 'font' ? v.replace(/^(\S+) ([\d.]+) /, '$1/$2 ') : v }
  const rule = own => [...own].map(([k, v]) => `${CSS[k] ?? k}:${value(k, v.value ?? v)}`).join(';'); let out = ''
  for (const [name, b] of sheet(files[SHEET])) {
    if (name === 'tokens') continue
    if (name === 'page { }') { for (const [who, x] of b.inner) out += `${who === 'body' ? ':host' : who}{${rule(x.own)}}`; continue }
    const over = b.inner.get(phone ? '@mobile' : '@desktop'); out += `.${name}{${rule(b.own)}}${over ? `.${name}{${rule(over.own)}}` : ''}`
  }
  return out
}

// ---- Contrast, measured on what the files say: the text of an element, or of a style, on the nearest ground behind it.
const light = hex => { const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255).map(v => v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4); return .2126 * r + .7152 * g + .0722 * b }
export const ratio = (a, b) => { const x = light(a), y = light(b); return (max(x, y) + .05) / (Math.min(x, y) + .05) }
export function colours(files, of, phone = false) {
  const T = tokens(files), first = typeof of === 'string' ? elementOf(files, of) : of
  const find = name => { for (let e = first; e; e = e.up) { const v = e.style && setting(files, e.style, name, phone); if (v) return T[v] ?? v } return name === 'color' ? T.ink : T.paper }
  return { text: find('color'), ground: find('background') }
}
export const contrast = (files, of, phone) => { const c = colours(files, of, phone); return ratio(c.text, c.ground) }
/** On which devices an element can be seen: [false] is the computer, [true] the phone. */
export const devicesOf = (files, e) => [false, true].filter(phone => { for (let x = e; x; x = x.up) if (x.style && setting(files, x.style, 'display', phone) === 'none') return false; return true })
/** The lowest contrast of a text, on the devices that show it. */
export const lowest = (files, e) => Math.min(...devicesOf(files, e).map(phone => contrast(files, e, phone)))

// ---- What differs between two states of a file. Lines are matched by who they are, never guessed from their text.
export function compare(a, b) {
  const kept = new Set(b.map(l => l.id)), rows = []; let i = 0, j = 0
  while (i < a.length || j < b.length) {
    const x = a[i], y = b[j]
    if (x && y && x.id === y.id) { // the same line: as it is, or before and after, one under the other
      if (x.t === y.t) rows.push({ is: 'same', line: y, n: j + 1 }); else rows.push({ is: 'out', line: x, n: i + 1, pair: y }, { is: 'in', line: y, n: j + 1, pair: x })
      i++; j++
    } else if (x && !kept.has(x.id)) rows.push({ is: 'out', line: x, n: ++i, pair: null })
    else rows.push({ is: 'in', line: y, n: ++j, pair: null })
  }
  return rows
}
/** The part of a line that changed: whole words and whole values, [from, to] in `text`. */
export function part(text, other) {
  if (!other) return [text.length - text.trimStart().length, text.length]
  const w = /[\w.#-]/; let i = 0, a = text.length, b = other.length; while (i < a && i < b && text[i] === other[i]) i++
  while (a > i && b > i && text[a - 1] === other[b - 1]) { a--; b-- }
  while (i > 0 && w.test(text[i - 1]) && (w.test(text[i] ?? '') || w.test(other[i] ?? ''))) i--
  while (a < text.length && w.test(text[a]) && (w.test(text[a - 1] ?? '') || w.test(other[b - 1] ?? ''))) { a++; b++ }
  return [i, max(i, a)]
}

// ---- Revisions. Each one keeps its files whole; it knows which one it was made from, so nothing is ever lost.
export class History {
  constructor(files) { this.list = [{ n: 1, files, from: null, changes: [] }]; this.now = this.list[0] }
  add(files, changes) { const r = { n: this.list.length + 1, files, from: this.now, changes }; this.list.push(r); this.go(r); return r }
  /** The same gesture goes on: the revision it made is written again, instead of one more beside it. */
  again(files, changes) { const r = { ...this.now, files, changes }; this.list[r.n - 1] = r; this.go(r) }
  get last() { return !this.list.some(r => r.from === this.now) }
  go(r) { this.now = r; for (let x = r; x.from; x = x.from) x.from.next = x }
  undo() { if (this.now.from) this.go(this.now.from) }
  redo() { if (this.now.next) this.go(this.now.next) }
  get first() { return this.list[0] }
}

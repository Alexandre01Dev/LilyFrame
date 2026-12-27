// The assistants' cursors, and the one clock that moves them. A hand does each kind of change the way a person would: words are
// selected then typed, a corner is pulled, a colour is turned. What a hand writes, it writes in the files, letter by letter.
import { setting, tokens, contrast, colours, wordsOf, elementOf, drawn } from './project.js'

const { min, max, round, hypot, sin, PI } = Math

// ---- The clock. It runs only while something moves and while it can be seen. `hurry` takes everything to its end at once.
export class Clock {
  constructor(after) { this.after = after; this.jobs = new Set(); this.awake = true; this.hurry = false; this.id = 0 }
  run(ms, step = () => {}) {
    return new Promise(done => {
      if (this.hurry) { step(1); done(); return }
      step(0); this.jobs.add({ age: 0, ms, step, done }); this.start()
    })
  }
  start() { if (!this.id && this.awake && this.jobs.size) { this.last = performance.now(); this.id = requestAnimationFrame(t => this.tick(t)) } }
  tick(t) {
    const dt = min(120, max(0, t - this.last)); this.last = t; this.id = 0
    for (const j of [...this.jobs]) if (this.jobs.has(j)) { j.age += dt; j.step(min(1, j.age / j.ms)); if (j.age >= j.ms) { this.jobs.delete(j); j.done() } }
    this.after(); if (!this.id && this.jobs.size && this.awake) this.id = requestAnimationFrame(t => this.tick(t))
  }
  finish() { this.hurry = true; for (const j of [...this.jobs]) { this.jobs.delete(j); j.step(1); j.done() } this.after() }
  drop() { this.jobs.clear() } // what was waiting is never told: the scripts stop where they are
  pause() { this.awake = false; cancelAnimationFrame(this.id); this.id = 0 }
  resume() { this.awake = true; this.start() }
}

// ---- A cursor: an arrow, what it does, and that it is AI. `hold` is the place it stays on, even when the page moves under it.
export const ARROW = 'M1.2 1.2L6.6 16.4L9.4 9.6L16.2 6.8Z'
export class Cursor {
  constructor(who, name, ai) {
    this.who = who; this.x = this.y = 0; this.hold = this.seat = this.at = this.look = null; this.awake = false; this.el = document.createElement('div'); this.el.className = 'agent'
    this.el.innerHTML = `<svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><path d="${ARROW}"/></svg><span><b>${name}</b><i>${ai}</i></span><em></em>`; this.value = this.el.lastChild
  }
  wake(yes) { this.awake = yes; this.wide = 0; this.el.classList.toggle('awake', yes) }
  say(text = '', bad = false) { if (this.value.textContent !== text) { this.value.textContent = text; this.wide = 0 } this.value.classList.toggle('bad', bad) }
  /** Its label never goes beyond `edge`: it slides back under the arrow. */
  draw(edge) {
    if (this.hold) ({ x: this.x, y: this.y } = this.hold()); this.wide ||= max(...[this.el.children[1], this.value].map(n => n.offsetLeft + n.offsetWidth)) // measured again when what it says changes
    this.el.style.transform = `translate(${this.x.toFixed(1)}px,${this.y.toFixed(1)}px)`; this.el.style.setProperty('--back', `${min(0, edge - this.x - this.wide).toFixed(1)}px`)
  }
  /** Goes to a place the way a hand does: off quickly, along a slight curve, a little too far, then exactly there. A later trip replaces this one; true when it arrived. */
  async go(clock, place, slow = 1) {
    const a = { x: this.x, y: this.y }, b = place(), d = hypot(b.x - a.x, b.y - a.y), side = b.x > a.x ? 1 : -1, trip = this.trip = (this.trip ?? 0) + 1; this.hold = null
    await clock.run((240 + 34 * d ** .5) * slow, t => {
      if (trip !== this.trip) return; const b = place(), u = 1 + 1.32 * (t - 1) ** 3 + .32 * (t - 1) ** 2, bow = sin(PI * min(1, u)) * .09 * side
      this.x = a.x + (b.x - a.x) * u + (b.y - a.y) * bow; this.y = a.y + (b.y - a.y) * u - (b.x - a.x) * bow
    })
    if (trip !== this.trip) return false; this.hold = place; return true
  }
}

// ---- Values on their way from one to another: numbers count, colours turn, words change at once.
const HEX = /^#[0-9a-f]{6}$/i, mix = (a, b, t) => '#' + [1, 3, 5].map(i => round(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b.slice(i, i + 2), 16) * t).toString(16).padStart(2, '0')).join('')
export function between(a, b, t, T) {
  if (t >= 1 || a === b) return b; const A = T[a] ?? a, B = T[b] ?? b
  if (HEX.test(A) && HEX.test(B)) return mix(A, B, t)
  const p = String(A).split(' '), q = String(B).split(' '), size = /^(-?[\d.]+)(px)?$/
  return p.length === q.length && p.every((x, i) => size.test(x) && size.test(q[i])) ? p.map((x, i) => { const v = round(parseFloat(x) + (parseFloat(q[i]) - parseFloat(x)) * t); return v ? `${v}px` : '0' }).join(' ') : a ?? undefined
}
/** What a setting is before a change: what the files say, or what the page does when they say nothing. */
const before = (files, op) => op.kind === 'attribute' ? drawn(files).list.find(e => e.line === op.line).attrs[op.name] : setting(files, op.style, op.name, op.at === '@mobile') ?? { radius: '0px', color: colours(files, op.style, op.at === '@mobile').text, background: colours(files, op.style).ground }[op.name]

/** The part of a text that is replaced, in whole words: [from, to] in `a`, and the words that take its place. */
export function cut(a, b) {
  const L = /[\p{L}\d]/u; let i = 0, m = a.length, n = b.length; while (i < min(m, n) && a[i] === b[i]) i++
  while (m > i && n > i && a[m - 1] === b[n - 1]) { m--; n-- }
  while (i > 0 && L.test(a[i - 1]) && (L.test(a[i] ?? '') || L.test(b[i] ?? ''))) i--
  while (m < a.length && L.test(a[m]) && (L.test(a[m - 1] ?? '') || L.test(b[n - 1] ?? ''))) { m++; n++ }
  return { from: i, to: max(i, m), words: b.slice(i, max(i, n)) }
}

// ---- The hands. Each one takes a piece from what the files say to what it proposes; `write(ops)` puts it on the page and in the files.
export async function doPiece({ cursor, piece, files, clock, place, write, words, number }) {
  const text = piece.ops.find(o => o.kind === 'text'), T = tokens(files)
  if (text) {
    const a = wordsOf(files, piece.style), c = cut(a, text.value), key = elementOf(files, piece.style).key
    cursor.at = { key, from: c.from, to: c.from }; await cursor.go(clock, place('word', c.from)); await clock.run(140)
    await clock.run(300, t => cursor.at = { key, from: c.from, to: round(c.from + (c.to - c.from) * t) }); await clock.run(320)
    let n = 0; cursor.hold = place('caret')
    for (const letter of c.words) { n++; const at = c.from + n; write([{ ...text, value: a.slice(0, c.from) + c.words.slice(0, n) + a.slice(c.to) }]); cursor.at = { key, from: at, to: at }; await clock.run(letter === ' ' ? 120 : 58 + (n * 37) % 50) }
    write(piece.ops); await clock.run(240); cursor.hold = place('word', c.from + c.words.length); cursor.at = null; return
  }
  const from = piece.ops.map(o => o.style === 'tokens' ? T[o.name] : before(files, o)), theme = piece.ops[0].style === 'tokens', radius = piece.ops[0].name === 'radius', gone = piece.ops[0].name === 'display'
  const read = piece.reads && (f => contrast(f, piece.reads, piece.ops[0].at === '@mobile')), low = f => { const r = read(f); cursor.say(r < 4.5 ? words.low.replace('{0}', number(r)) : words.contrast.replace('{0}', number(r)), r < 4.5) }
  await cursor.go(clock, place(radius ? 'corner' : theme ? 'ground' : gone ? 'middle' : 'edge')); if (read) { low(files); await clock.run(900) } else await clock.run(200)
  const longest = theme ? 1700 : gone ? 260 : 760, shown = piece.ops[0]
  await clock.run(longest, t => {
    const u = t < .5 ? 2 * t * t : 1 - 2 * (1 - t) ** 2, ops = piece.ops.map((o, i) => ({ ...o, value: gone ? (t < 1 ? from[i] : o.value) : between(from[i], o.value, theme ? min(1, max(0, u * 1.8 - i * .2)) : u, T) })).filter(o => o.value !== undefined)
    const f = write(ops); if (read) low(f); else if (!theme && !gone) cursor.say(`${shown.name} ${ops[0]?.value ?? ''}`)
  })
  write(piece.ops); await clock.run(read ? 700 : 260)
}

// pizza.js: the page that is shown, as things with a thickness. Its middle is 0,0; its unit is one pixel of the page; y goes up.
// Each thing says at which level it lies (`on`), how far it leaves it when the page is spread (`far`), and when it comes (`when`, in seconds).
import { PIZZA, PLACES, OUTLINES } from './shapes.js'

export const PAGE = { w: 640, h: 600, t: 15 }
const { PI, cos, sin } = Math, ART = 2048, INK = '#43190F'

// ---- outlines, all counterclockwise
const right = points => points.reduce((sum, [x, y], i) => { const [a, b] = points[(i + 1) % points.length]; return sum + x * b - a * y }, 0) > 0 ? points : points.reverse()
const board = (w, h, r, n = 7) => [[1, 1, 0], [-1, 1, 1], [-1, -1, 2], [1, -1, 3]].flatMap(([sx, sy, q]) => Array.from({ length: n + 1 }, (_, i) => { const a = (q + i / n) * PI / 2; return [sx * (w / 2 - r) + r * cos(a), sy * (h / 2 - r) + r * sin(a)] }))
const disc = (r, n = 44) => Array.from({ length: n }, (_, i) => [r * cos(i / n * 2 * PI), r * sin(i / n * 2 * PI)])
const drawn = (d, cx, cy, k, n) => { const p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); p.setAttribute('d', d); const long = p.getTotalLength(); return right(Array.from({ length: n }, (_, i) => { const { x, y } = p.getPointAtLength(long * i / n); return [(x - cx) * k, (cy - y) * k] })) }

/** The text of the page as it is written, for its back: what one sees on turning a page round is its source. */
const source = ({ title, when, bowls, oven }) => [
  ['<header>'], ['  <h1>', title, '</h1>'], ['  <p>', when, '</p>'], ['</header>'], [],
  ['<div class="dough">'], ['  <div class="sauce">'], ['    <div class="cheese">'], ['      <i class="basil"></i>'], ['      <i class="olive"></i>'], ['    </div>'], ['  </div>'], ['</div>'], [],
  ['<footer>'], ...bowls.slice(0, 2).map(name => ['  <button>', name, '</button>']), ['  <button class="oven">', oven, '</button>'], ['</footer>'],
]

export function pizza(words) {
  const canvas = document.createElement('canvas'); canvas.width = canvas.height = ART; const c = canvas.getContext('2d'), things = [], names = {}
  // ---- the drawings that lie on the things, side by side in one picture
  let px = 4, py = 4, tall = 0
  const art = (w, h, fine, paint) => {
    const pw = Math.ceil(w * fine), ph = Math.ceil(h * fine); if (px + pw + 8 > ART) { px = 4; py += tall + 8; tall = 0 }
    c.save(); c.beginPath(); c.rect(px - 3, py - 3, pw + 6, ph + 6); c.clip(); c.translate(px, py); c.scale(fine, fine); paint(c, w, h); c.restore()
    const place = [px / ART, py / ART, (px + pw) / ART, (py + ph) / ART, w, h]; px += pw + 8; tall = Math.max(tall, ph); return place
  }
  const ground = colour => (c, w, h) => { c.fillStyle = colour; c.fillRect(-9, -9, w + 18, h + 18) }
  const text = (string, font, fine = 2.6) => { c.font = font; const size = +font.match(/(\d+)px/)[1], w = c.measureText(string).width + 6, h = size * 1.4; return art(w, h, fine, c => { c.font = font; c.fillStyle = '#000'; c.textBaseline = 'alphabetic'; c.fillText(string, 3, size * 1.02) }) }
  const put = (name, thing) => { things.push(thing); (names[name] ??= []).push(things.length - 1); return thing }

  // ---- the sheet, its source on its back
  const { w, h, t } = PAGE, back = art(w, h, 1.6, (c, w, h) => {
    ground('#F6E3C3')(c, w, h); const lines = source(words), step = 26.5; c.font = '400 20px JB'; c.textBaseline = 'alphabetic'; const one = c.measureText('0').width
    lines.forEach((parts, i) => { let x = 46; const y = (h - lines.length * step) / 2 + (i + .74) * step
      parts.forEach((part, k) => { for (const [, tag, string, name, rest] of (k === 1 ? [[, , , , part]] : part.matchAll(/(<\/?\w+|\/?>)|("[^"]*")|(\w+=)|( +|[^<>"= ]+)/g))) { const s = tag ?? string ?? name ?? rest; c.fillStyle = tag ? '#B23A20' : string ? '#2C7A48' : name ? '#2F63A8' : INK; c.fillText(s, x, y); x += one * s.length } }) })
  })
  put('page', { outline: board(w, h, 22), t, round: 4, colour: '#FCEFD9', side: '#E3C596', back: [back[2], back[1], back[0], back[3], w, h], at: [0, 0], on: 0, far: 0 })

  // ---- its words
  const title = text(words.title, '500 43px News'), when = text(words.when, '500 17px Inter', 3)
  put('title', { letters: title, t: 4, colour: INK, side: '#8A4B36', at: [-290 + title[4] / 2, 244], on: t, far: 74, when: .5 })
  put('when', { letters: when, t: 0, colour: '#96583F', side: '#B98468', at: [290 - when[4] / 2, 240], on: t + .8, far: 74, when: .75 })

  // ---- the pizza, level over level
  const R = 176, k = R / 200, [mx, my] = [0, 24], at = (x, y) => [mx + (x - 200) * k, my + (200 - y) * k]
  const layer = (name, [colour, d], more, n = 96) => put(name, { outline: drawn(d, 200, 200, k, n), colour, at: [mx, my], cast: [0, 0, 0, 0], ...more })
  layer('dough', PIZZA.dough, { t: 17, round: 9, side: '#D7A25C', gloss: .12, on: t, far: 66, when: 1.1, cast: [R * .97, R * .97, R * .97, .82] })
  layer('dough', PIZZA.crumb, { t: 1.2, round: .8, on: t + 16.4, far: 66, when: 1.1 })
  layer('sauce', PIZZA.sauce, { t: 6, round: 4, side: '#A8301A', gloss: .5, on: t + 17, far: 134, when: 1.9, cast: [R * .82, R * .82, R * .82, .8] })
  layer('sauce', PIZZA.pulp, { t: 1.4, round: 1.2, gloss: .5, on: t + 22.4, far: 134, when: 1.9 })
  PIZZA.cheese.forEach(([colour, d], i) => { const p = drawn(d, 200, 200, k, 40), [x, y] = p.reduce(([a, b], [x, y]) => [a + x / 40, b + y / 40], [0, 0]), r = p.reduce((a, [px, py]) => a + Math.hypot(px - x, py - y) / 40, 0)
    put('cheese', { outline: p.map(([a, b]) => [a - x, b - y]), t: 9, round: 6.5, colour, side: '#EAD3A6', gloss: .55, at: [mx + x, my + y], on: t + 23, far: 204, when: 2.7 + i * .075, cast: [r, r, r, .75] }) })
  const veins = art(44, 56, 4.4, (c, w, h) => { ground('#2E8B4F')(c, w, h); c.fillStyle = '#26784A'; c.fillRect(22, -9, 40, 80); c.strokeStyle = '#8CCB84'; c.lineWidth = 1.9; c.lineCap = 'round'; c.stroke(new Path2D('M22 9V50M22 21l8-6M22 21l-8-6M22 32l10-7M22 32l-10-7M22 42l8-6M22 42l-8-6')) })
  const cap = art(52, 46, 4, (c, w, h) => { ground('#F4E4CB')(c, w, h); c.strokeStyle = '#B4875A'; c.lineWidth = 2.6; c.lineCap = 'round'; c.stroke(new Path2D('M9 22c3-6 9-9 17-9s14 3 17 9M18 27.5V41M34 27.5V41')) })
  const slice = art(50, 38, 4, (c, w, h) => { ground('#FFD93F')(c, w, h); c.fillStyle = '#F2B829'; c.fill(new Path2D('M3 9C15 1 35 1 47 9l-1.500 5C34 6 16 6 4.500 14Z')); c.strokeStyle = '#E3A21F'; c.lineWidth = 2; c.lineCap = 'round'; c.stroke(new Path2D('M16 13l4 19M25 11.500v22M34 13l-4 19')) })
  const kinds = {
    basil: g => ({ outline: drawn(OUTLINES.basil, 22, 28, g, 52), art: [...veins.slice(0, 4), 44 * g, 56 * g], t: 4.5, round: 1.7, colour: '#2E8B4F', side: '#1D663A', gloss: .3, cast: [13 * g, 21 * g, 13 * g, .7] }),
    olive: g => ({ outline: disc(16 * g, 36), hole: disc(6.5 * g, 36).reverse().reverse(), t: 9, round: 4, colour: '#3A2C49', side: '#1C1328', gloss: 1, cast: [15 * g, 15 * g, 15 * g, .7] }),
    mushroom: g => ({ outline: drawn(OUTLINES.mushroom, 26, 23, g, 60), art: [...cap.slice(0, 4), 52 * g, 46 * g], t: 6, round: 2, colour: '#F4E4CB', side: '#C9A077', gloss: .1, cast: [20 * g, 15 * g, 9 * g, .7] }),
    pineapple: g => ({ outline: drawn(OUTLINES.pineapple, 25, 19, g, 48), art: [...slice.slice(0, 4), 50 * g, 38 * g], t: 7, round: 2.2, colour: '#FFD93F', side: '#D79A1C', gloss: .5, cast: [19 * g, 14 * g, 7 * g, .7] }),
  }
  const size = { basil: .115 / 44, olive: .086 / 34, mushroom: .13 / 52, pineapple: .13 / 50 }
  let n = 0; for (const [kind, x, y, a] of PLACES) if (kind === 'basil' || kind === 'olive') put(kind, { ...kinds[kind](size[kind] * R * 2), at: at(x * 4, y * 4), turn: -a * PI / 180, on: t + 32, far: 276, when: 3.65 + n++ * .06 })

  // ---- the bowls, two of them already on the pizza, and the oven
  const ring = art(76, 76, 3.2, (c, w, h) => { ground('#FFFDF8')(c, w, h); c.strokeStyle = '#3B79B7'; c.lineWidth = 5.5; c.beginPath(); c.arc(38, 38, 34.2, 0, 7); c.stroke() })
  words.bowls.forEach((name, i) => {
    const x = -254 + i * 92, when = 4.7 + i * .1, label = text(name, '500 15px Inter', 3)
    put('bowl', { outline: disc(37, 52), art: [...ring.slice(0, 4), 76, 76], t: 11, round: 3.5, colour: '#3B79B7', side: '#2A5C90', gloss: .7, at: [x, -219], on: t, far: 84, when, cast: [36, 36, 36, .75] })
    put('label', { letters: label, t: 0, colour: INK, at: [x, -276], on: t + .8, far: 84, when })
    if (i > 1) for (const [dx, dy, a] of [[-9, 8, 24], [9, 4, -38], [-3, -10, -104]]) { const kind = i === 2 ? 'mushroom' : 'pineapple'; put('filling', { ...kinds[kind](.52), at: [x + dx, -219 + dy], turn: a * PI / 180, on: t + 11.5 + (a < -90 ? 3 : a < 0 ? 1.5 : 0), far: 128, when: when + .45 }) }
  })
  const oven = art(150, 62, 3, (c, w, h) => { ground('#CF3F26')(c, w, h); c.font = '500 18px Inter'; c.textAlign = 'center'; c.fillStyle = '#FFF6E6'; c.fillText(words.oven, w / 2, h / 2 + 6.4) })
  put('oven', { outline: board(150, 62, 15), art: oven, t: 14, round: 4.5, colour: '#CF3F26', side: '#8E2413', gloss: .45, at: [215, -224], on: t, far: 108, when: 5.35, cast: [75, 31, 15, .8] })
  return { things, names, art: canvas }
}

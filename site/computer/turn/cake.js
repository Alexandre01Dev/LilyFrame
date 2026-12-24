// cake.js: the page that is shown, as things with a thickness. Its middle is 0,0; its unit is one pixel of the page; y goes up.
// Each thing says at which level it lies (`on`), how far it leaves it when the page is spread (`far`), when it comes (`when`, in seconds) and, for the cake, its `layer`.
import { face, pad, paint } from '../frogs/frogs.js'

import { said } from './last.js'
export const PAGE = { w: 640, h: 600, t: 15 }
/** The layers of the cake, from the plate up. */
export const LAYERS = ['sponge', 'cream', 'filling', 'icing', 'flower']
const { PI, cos, sin } = Math, TAU = 2 * PI, ART = 2048, INK = '#173D2B'

// ---- outlines, all counterclockwise
const right = points => points.reduce((sum, [x, y], i) => { const [a, b] = points[(i + 1) % points.length]; return sum + x * b - a * y }, 0) > 0 ? points : points.reverse()
const board = (w, h, r, n = 7) => [[1, 1, 0], [-1, 1, 1], [-1, -1, 2], [1, -1, 3]].flatMap(([sx, sy, q]) => Array.from({ length: n + 1 }, (_, i) => { const a = (q + i / n) * PI / 2; return [sx * (w / 2 - r) + r * cos(a), sy * (h / 2 - r) + r * sin(a)] }))
const disc = (r, n = 44) => Array.from({ length: n }, (_, i) => [r * cos(i / n * TAU), r * sin(i / n * TAU)])
/** A disc spread with a spatula: its edge goes in and out. */
const spread = (r, deep, waves, n = 96, late = 0) => Array.from({ length: n }, (_, i) => { const a = i / n * TAU, q = r + deep * (sin(a * waves + late) * .7 + sin(a * (waves * .43 | 0) + late * 2) * .5); return [q * cos(a), q * sin(a)] })
/** A petal from its foot, at 0,0, to its point. */
const petal = (l, w, n = 13) => right([...Array.from({ length: n }, (_, i) => { const k = i / (n - 1); return [l * k, w * sin(PI * k ** .8) ** .8] }), ...Array.from({ length: n - 2 }, (_, i) => { const k = 1 - (i + 1) / (n - 1); return [l * k, -w * sin(PI * k ** .8) ** .8] })])

/** The text of the page as it is written, for its back: what one sees on turning a page round is its source. */
const source = ({ title, when, shares, serve }) => [
  ['<header>'], ['  <h1>', title, '</h1>'], ['  <p>', when, '</p>'], ['</header>'], [],
  ['<div class="sponge">'], ['  <div class="cream">'], ['    <div class="filling">'], ['      <div class="icing">'], ['        <i class="flower"></i>'], ['      </div>'], ['    </div>'], ['  </div>'], ['</div>'], [],
  ['<footer>'], ...[shares[0], shares[3]].map(name => ['  <button>', name, '</button>']), ['  <button class="serve">', serve, '</button>'], ['</footer>'],
]

export function cake(words) {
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

  // ---- the sheet, and its source on its back
  const { w, h, t } = PAGE
  put('page', { outline: board(w, h, 22), t, round: 4, colour: '#D6F1E8', side: '#96CBBB', back: true, rear: '#C6E8DC', at: [0, 0], on: 0, far: 0 })
  const code = art(w, h, 1.6, (c, w, h) => {
    const lines = source(words), step = 26.5; c.font = '400 20px JB'; c.textBaseline = 'alphabetic'; const one = c.measureText('0').width
    lines.forEach((parts, i) => { let x = 46; const y = (h - lines.length * step) / 2 + (i + .74) * step
      parts.forEach((part, k) => { for (const [, tag, string, name, rest] of (k === 1 ? [[, , , , part]] : part.matchAll(/(<\/?\w+|\/?>)|("[^"]*")|(\w+=)|( +|[^<>"= ]+)/g))) { const s = tag ?? string ?? name ?? rest; c.fillStyle = tag ? '#0B5F53' : string ? '#A8324F' : name ? '#2B5A94' : INK; c.fillText(s, x, y); x += one * s.length } }) })
  })
  put('code', { letters: code, behind: true, own: true, colour: INK, at: [0, 0], on: 0, far: 0 })

  // ---- its words
  const title = text(words.title, '500 38px Fira'), when = text(words.when, '500 17px Fira', 3)
  put('title', { letters: title, t: 4, colour: INK, side: '#6FA897', at: [-290 + title[4] / 2, 246], on: t, far: 74, when: .5 })
  put('when', { letters: when, t: 0, colour: '#1E5A4B', side: '#1E5A4B', at: [290 - when[4] / 2, 242], on: t + .8, far: 74, when: .75 })

  // ---- the cake, layer over layer, on its plate
  const at = [0, 22], R = 160, round = (r, k = .8) => [r, r, r, k], top = t + 8
  put('plate', { outline: disc(196, 96), t: 8, round: 5, colour: '#FFFFFF', side: '#BCD9CF', gloss: .6, at, on: t, far: 12, when: 1, cast: round(196, .7) })
  put('plate', { outline: disc(168, 88), t: .8, round: .6, colour: '#EDF7F3', side: '#D5E8E1', gloss: .4, at, on: t + 7.6, far: 12, when: 1 })
  const layer = (name, thing) => put(name, { layer: LAYERS.indexOf(name), at, ...thing })
  const crumb = art(320, 320, 1.1, (c, w, h) => { ground('#F3C67C')(c, w, h); const luck = n => { const s = sin(n * 91.7 + 4.1) * 43758.5453; return s - Math.floor(s) }; for (let i = 0; i < 190; i++) { const a = luck(i) * TAU, r = 156 * Math.sqrt(luck(i + 300)); c.fillStyle = i % 3 ? '#E2AC5C' : '#FBDCA2'; c.beginPath(); c.ellipse(160 + r * cos(a), 160 + r * sin(a), 2 + 3.5 * luck(i + 500), 1.6 + 2 * luck(i + 700), a, 0, 7); c.fill() } })
  layer('sponge', { outline: disc(R - 1, 96), t: 7, round: 2.5, colour: '#B9762F', side: '#A56425', on: top, far: 40, when: 1.5, cast: round(R) })
  layer('sponge', { outline: spread(R, .7, 31), t: 34, round: 3, colour: '#F3C67C', side: '#E9B566', on: top + 6, far: 40, when: 1.5 })
  layer('sponge', { outline: disc(R - .5, 96), art: crumb, t: 7, round: 3, colour: '#F3C67C', side: '#C88A40', on: top + 39, far: 40, when: 1.5, cast: round(R) })
  layer('cream', { outline: spread(R - 1, 3, 17), t: 18, round: 8, colour: '#FFF8E9', side: '#F0E2C6', gloss: .5, on: top + 46, far: 100, when: 2.15, cast: round(R) })
  layer('filling', { outline: spread(R - 9, 3, 13, 96, 1), t: 12, round: 5, colour: '#DB3F66', side: '#AE264B', gloss: 1, on: top + 64, far: 150, when: 2.75, cast: round(R - 9) })
  for (let i = 0; i < 9; i++) { const a = (i + .3) / 9 * TAU; layer('filling', { outline: disc(14, 24), t: 14, round: 6, colour: '#E85A80', side: '#B62C52', gloss: 1, at: [at[0] + 143 * cos(a), at[1] + 143 * sin(a)], on: top + 62.500, far: 150, when: 2.8 + i * .02 }) }
  layer('icing', { outline: spread(R + 3, 5, 14, 112, 2), t: 26, round: 11, colour: '#FBAFC8', side: '#EE86AA', gloss: .8, on: top + 76, far: 205, when: 3.4, cast: round(R + 2) })
  for (let i = 0; i < 12; i++) { const a = i / 12 * TAU; layer('icing', { outline: disc(15, 26), t: 15, round: 8, colour: '#FFF8E9', side: '#F0E2C6', gloss: .5, at: [at[0] + 132 * cos(a), at[1] + 132 * sin(a)], on: top + 101, far: 205, when: 3.75 + i * .035, cast: round(15, .6) }) }
  // on top, a small lily pad and its flower
  const r = 88, NOTCH = [.39, .85], leaf = right([[0, 0], ...Array.from({ length: 64 }, (_, i) => { const a = -(NOTCH[1] + (TAU - NOTCH[1] + NOTCH[0]) * i / 63); return [r * cos(a), r * sin(a)] })]), veins = art(2 * r, 2 * r, 3, (c, w, h) => { ground('#138A7A')(c, w, h); c.translate(r, r); paint(c, pad({ r, tilt: 1, thick: 0, notch: { at: .62, wide: .46 }, seed: 4 }).map(one => one)) })
  layer('flower', { outline: leaf, art: veins, t: 7, round: 2.5, colour: '#138A7A', side: '#0B5148', gloss: .3, on: top + 102, far: 275, when: 4.2, cast: round(r * .96, .5) })
  const bloom = [at[0] - 8, at[1] + 6], ring = (many, l, wide, z, colour, side, off, first) => { for (let i = 0; i < many; i++) layer('flower', { outline: petal(l, wide), t: 4, round: 1.8, colour, side, gloss: .15, at: bloom, turn: (i + off) / many * TAU, on: z + (i % 2) * 1.6, far: 275, when: first + i * .035, cast: i % 2 ? [0, 0, 0, 0] : [l * .5, l * .5, l * .5, .22] }) }
  ring(8, 58, 15, top + 109, '#F78BB6', '#DD5F92', 0, 4.45); ring(6, 39, 14, top + 116, '#FFC9DC', '#F78BB6', .5, 4.7)
  layer('flower', { outline: disc(11, 26), t: 12, round: 6, colour: '#FFD25A', side: '#E3A72C', gloss: .3, at: bloom, on: top + 120, far: 275, when: 5.05 })
  // what stays on the plate when it is empty
  for (const [x, y, q, a] of [[-52, 34, 9, .4], [38, -46, 7, 2], [71, 28, 5, 1], [-14, -72, 6, 3], [12, 12, 5, 5]]) put('crumbs', { outline: spread(q, q * .2, 3, 12, a), t: q * .7, round: q * .3, colour: '#E9B566', side: '#B9762F', at: [at[0] + x, at[1] + y], on: top + .6, far: 12, crumb: true })

  // ---- a small plate for each, and the button
  words.shares.forEach((name, i) => {
    const x = -254 + i * 92, when = 5 + i * .1, label = text(name, '500 15px Fira', 3), who = [{ coat: 'lily', wears: ['flower'] }, { coat: 'mint' }, { coat: 'courier', wears: ['cap'] }, null][i]
    const plate = art(76, 76, 3.2, (c, w, h) => { ground('#FFFFFF')(c, w, h); c.strokeStyle = '#8FD3C2'; c.lineWidth = 5; c.beginPath(); c.arc(38, 38, 33.5, 0, 7); c.stroke(); if (who) { c.translate(20, 51); c.scale(.56, .56); paint(c, face(who)) } })
    put('small', { outline: disc(37, 52), art: plate, t: 11, round: 3.5, colour: '#FFFFFF', side: '#BCD9CF', gloss: .5, at: [x, -219], on: t, far: 84, when, cast: [36, 36, 36, .75] })
    put('small', { letters: label, t: 0, colour: INK, at: [x, -276], on: t + .8, far: 84, when })
  })
  const serve = art(150, 62, 3, (c, w, h) => { ground('#C93F2E')(c, w, h); c.font = '500 19px Fira'; c.textAlign = 'center'; c.fillStyle = '#FFFFFF'; c.fillText(words.serve, w / 2, h / 2 + 6.4) })
  put('serve', { outline: board(150, 62, 15), art: serve, t: 14, round: 4.5, colour: '#C93F2E', side: '#8A2217', gloss: .45, at: [215, -224], on: t, far: 108, when: 5.5, cast: [75, 31, 15, .8] })
  // (one line more, for its back: hands.js says when)
  put('last', { letters: text(said, '500 27px Fira', 3), behind: true, colour: INK, at: [0, 0], on: -.4, far: 0 })
  return { things, names, said, art: canvas }
}

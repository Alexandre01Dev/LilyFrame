// Draws the order page of the demonstration, once: its pictures (from ../../../frogs/frogs.js, small SVG files) and the page itself in both
// languages. Nothing of this is published.  node order.mjs
import { writeFileSync } from 'node:fs'
import { frog, face, pad, flower, shares, svg } from '../../../frogs/frogs.js'
const out = new URL('../order/', import.meta.url), write = (name, text) => writeFileSync(new URL(name, out), text), picture = (name, shapes, view) => write(name + '.svg', svg(shapes, view, 'width="' + view[2] * 2 + '" height="' + view[3] * 2 + '"') + '\n')
const { PI, sin, cos } = Math, TAU = 2 * PI, R = 150, TILT = .46, FRAME = [-200, -170, 400, 260], WATER = '#B5E6D9'   // every layer has the same frame: the middle of the pad is 0, 0
const at = (x, y, shapes, side = 1, k = 1) => ({ m: [k * side, 0, 0, k, x, y], kids: shapes }), oval = (x, y, rx, ry) => `M${x - rx} ${y}A${rx} ${ry} 0 1 0 ${x + rx} ${y}A${rx} ${ry} 0 1 0 ${x - rx} ${y}Z`
const lens = (x, y, w, h, fill) => ({ d: `M${x - w / 2} ${y}a${h / 2} ${h / 2} 0 0 1 ${h / 2} ${-h / 2}h${w - h}a${h / 2} ${h / 2} 0 0 1 0 ${h}h${h - w}a${h / 2} ${h / 2} 0 0 1 ${-h / 2} ${-h / 2}Z`, fill })

// ---- the pad: with its notch, the piece that fills it, and the lines of the cut
const FRONT = { at: PI / 2, wide: .46 }, shape = { r: R, tilt: TILT, seed: 4 }
const SUNK = { top: '#86CCBC', under: '#7CC2B2', vein: '#9AD8CA', deep: '#7CC2B2', rim: '#9AD8CA' }   // (seen through the water)
picture('leaf', pad({ ...shape, notch: FRONT }), FRAME); picture('leaf-sunk', pad({ ...shape, notch: FRONT, colours: SUNK }), FRAME)
const edge = (deep, from = PI / 2 - .34, to = PI / 2 + .34) => Array.from({ length: 25 }, (_, i) => { const a = from + (to - from) * i / 24; return `${(cos(a) * R).toFixed(1)} ${(sin(a) * R * TILT + deep).toFixed(1)}` })
for (const [name, under, top] of [['slice', '#0B5148', '#138A7A'], ['slice-sunk', SUNK.under, SUNK.top]]) picture(name, [{ d: `M${edge(7.300).join('L')}L${edge(0).reverse().join('L')}Z`, fill: under }, { d: `M0 0L${edge(0).join('L')}Z`, fill: top }], FRAME)
for (const [name, many] of [['cut', 2], ['cut-four', 4]]) picture(name, shares(many, { at: PI / 2, wide: 0 }).map(([a]) => ({ d: `M0 0L${(cos(a) * R * 1.02).toFixed(1)} ${(sin(a) * R * TILT * 1.02).toFixed(1)}`, stroke: WATER, w: 5 })), FRAME)
picture('flower', [{ d: oval(0, 9, 34, 15), fill: '#0F6B5F' }, at(0, 10, flower({ r: 58, tilt: TILT }))], FRAME)
picture('dew', [{ d: oval(0, 0, 10, 8), fill: '#BFEDE3' }], [-10, -8, 20, 16])

// ---- the frogs: they wait behind it, they are on it, or in the water
const WHO = [['lily', -116, 1, { wears: ['flower'] }], ['mint', 116, -1, {}], ['guest', -46, 1, { wears: ['napkin'] }], ['courier', 46, -1, { wears: ['cap'] }]]
const SEAT = { lily: [-80, 30, 1.02], mint: [80, 30, 1.02], guest: [-24, -34, .88], courier: [24, -34, .88] }, SWIM = { lily: [-112, 24, 1.02], mint: [112, 24, 1.02], guest: [-70, -34, .9], courier: [70, -34, .9] }
for (const [name, x, side, more] of WHO) {
  const [sx, sy, k] = SEAT[name], [wx, wy, wk] = SWIM[name], turned = k < 1 ? -side : side   // (the two behind turn their backs to each other)
  picture(name + '-waits', [at(x, -36, frog({ coat: name, pose: name === 'courier' ? 'cheer' : 'stand', look: [.3, .9], head: 5, two: false, ...more }), side, 1.02)], FRAME)
  picture(name + '-sits', [{ d: oval(sx + turned * 6, sy, 30 * k, 7 * k), fill: '#0F6B5F' }, at(sx, sy, frog({ coat: name, pose: 'sit', holds: name === 'courier' ? null : 'mug', two: false, ...more }), turned, k)], FRAME)
  const deep = 60, ring = [[52, 15, '#8FD3C2'], [38, 10, '#D8F5EC']].map(([a, b, fill]) => ({ d: oval(wx, wy + 2, a * wk, b * wk), fill }))
  picture(name + '-swims', [...ring, at(wx, wy + deep * wk, frog({ coat: name, pose: 'stand', water: deep, look: [.2, .8], head: name === 'mint' ? -4 : 3, two: false, ...more }), side, wk)], FRAME)
}

// ---- the water of the page: flat, a few long lights
const luck = n => { const s = sin(n * 91.7 + 4.1) * 43758.5453; return s - Math.floor(s) }
picture('water', Array.from({ length: 30 }, (_, i) => { const d = luck(i) ** .8; return lens(luck(i + 60) * 620, 90 + d * 470, 40 + 130 * d * luck(i + 90), 3 + 5 * d, luck(i + 30) > .5 ? '#CBF0E6' : '#A0DACB') }), [0, 0, 620, 560])

// ---- the five little pictures of the form
const small = pad({ r: 15, tilt: .8, notch: { at: .7, wide: .6 }, veins: 0 }), ink = '#138A7A'
picture('pick-large', [{ d: oval(0, 0, 25, 20), stroke: '#8FD3C2', w: 2.6 }, ...pad({ r: 16, tilt: .8, notch: { at: .7, wide: .6 }, veins: 0 })], [-28, -28, 56, 56])
picture('pick-flower', [at(0, 15, flower({ r: 31, tilt: TILT }))], [-28, -28, 56, 56])
picture('pick-dew', [[-10, 5, 1], [10, -5, .8], [11, 14, .55]].map(([x, y, k]) => ({ d: `M${x} ${y - 19 * k}C${x + 6 * k} ${y - 9 * k} ${x + 11 * k} ${y - 4 * k} ${x + 11 * k} ${y + 3 * k}A${11 * k} ${11 * k} 0 0 1 ${x - 11 * k} ${y + 3 * k}C${x - 11 * k} ${y - 4 * k} ${x - 6 * k} ${y - 9 * k} ${x} ${y - 19 * k}Z`, fill: '#4FC6B4' })), [-28, -28, 56, 56])
picture('pick-notch', pad({ r: 23, tilt: .8, notch: { at: .7, wide: 1.1 }, veins: 0 }), [-28, -28, 56, 56])
picture('pick-four', [...[[-13, -9], [12, -9], [-13, 13], [12, 13]].flatMap(([x, y], i) => [{ d: oval(x, y, 10.500, 10.500), fill: i % 3 ? '#35C2AE' : '#86C440' }, { d: oval(x, y, 7.400, 7.400), fill: '#FFD25A' }, { d: `M${x - 1} ${y - 3}h6v6h-6z`, fill: '#173D2B' }])], [-28, -28, 56, 56])

// ---- the page
const DROPS = [[-112, -10], [-60, 40], [-24, -44], [38, 38], [96, 22], [116, -14], [-86, 16], [26, -52], [64, -34], [-44, -20]]
const T = {
  en: { title: 'A lily pad to share', when: 'Delivered by water', order: 'Order', names: ['Large', 'Flower', 'Dew', 'Notch', 'For four'] },
  fr: { title: 'Un nénuphar à partager', when: 'Livré par l’eau', order: 'Commander', names: ['Grand', 'Fleur', 'Rosée', 'Encoche', 'Pour quatre'] },
}
const crowd = how => WHO.map(([name], i) => `<i class="${how} ${name}${i > 1 ? ' more' : ''}"></i>`).join('')
for (const [lang, t] of Object.entries(T)) write(`order.${lang}.html`, `<!doctype html>
<html lang="${lang}">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>${t.title}</title>
<link rel="stylesheet" href="order.css">

<header>
  <h1>${t.title}</h1>
  <p>${t.when}</p>
</header>

<div class="pond">
  <div class="pad">
    ${crowd('waits')}
    <i class="leaf"></i><i class="slice"></i><i class="cut"></i><i class="cut more"></i>
    ${DROPS.map(([x, y], i) => `<i class="dew" style="--x:${(50 + x / 3).toFixed(1)}%;--y:${(50 + y / 1.38).toFixed(1)}%;--n:${i}"></i>`).join('')}
    ${crowd('swims')}
    <i class="flower"></i>
    ${crowd('sits')}
  </div>
</div>

<footer>
${['large', 'flower', 'dew', 'notch', 'four'].map((value, i) => `  <button class="pick" value="${value}"><b class="${value}"></b>${t.names[i]}</button>`).join('\n')}
  <button class="order">${t.order}</button>
</footer>
`)
write('pond.json', '{ "minutes": 12 }\n')

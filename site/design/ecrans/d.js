// D: the pond as it is (A), and one app that goes through all its windows (C). At rest the six windows hold the six apps of the site. Then one app wins them all, from its own
// window outwards, and each window takes the shape of a screen: the whole water changes colour. The water, the lilies and the six apps are the site's own code (home/pond).
import { pond as water } from '../../home/pond/water.js'
import { print, mirror } from '../../home/pond/print.js'
import { flower, leaf } from '../../home/flora.js'
import { strings } from '../../home/pond/pond.js'
import { choice } from '../choice/choice.js'
import { nav } from '../../nav/nav.js'
nav({ lang: 'fr', here: 'home', root: '../../' })
const { min, max, abs, exp, log } = Math, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, params = new URLSearchParams(location.search), t = strings.fr
const IDS = ['notebook', 'heat', 'talk', 'run', 'drive', 'charge'], OWN = ['#FFE6AE', '#FFB534', '#17B26A', '#FF8C6B', '#16C1C6', '#22154B']
/** The shape an app has on its own device, beside the one it has in the row: whichever is nearer to the window is shown. */
const LARGE = { notebook: [760, 475], talk: [300, 620] }
const from = n => new URL(`../../home/pond/apps/${n}`, import.meta.url).href, sheet = href => new Promise(ok => { const l = Object.assign(document.createElement('link'), { rel: 'stylesheet', href, onload: ok, onerror: ok }); document.head.append(l) })
const APPS = await Promise.all(IDS.map(async id => { const p = from((['notebook', 'heat', 'drive', 'charge'].includes(id) ? 'next/' : '') + id), [m] = await Promise.all([import(p + '.js'), sheet(p + '.css')]); return m.default }))
// the windows at rest, then as screens: width, height, how near one stands, the corners, the edge of the device, the bar of a browser
const REST = [[200, 290, 1, 9], [160, 256, 0, 40], [252, 252, 1, 26], [212, 228, 0, 26], [268, 226, 1, 26], [262, 228, 0, 22]].map(v => [...v, 0, 0])
const SCREENS = [[212, 284, 1, 20, 7, 0], [140, 276, 0, 26, 6, 0], [384, 246, 1, 12, 7, 0], [150, 178, 0, 44, 7, 0], [330, 250, 1, 12, 0, 30], [138, 268, 0, 24, 6, 0]]
/** The apps that make sense on a watch as on a computer: a car's dashboard and a charging post stay in their own window. */
const GOES = ['notebook', 'heat', 'talk', 'run']

const root = document.querySelector('#pond'); root.className = 'pond'
root.innerHTML = `<canvas class="water" aria-hidden="true"></canvas><div class="picker"><div class="choice" role="radiogroup" aria-label="L’app dans les fenêtres"><button type="button" role="radio" data-v="" aria-checked="true">Les six</button>${APPS.filter(a => GOES.includes(a.id)).map(a => `<button type="button" role="radio" data-v="${a.id}" aria-checked="false">${a.name.fr}</button>`).join('')}</div></div>
<div class="row" aria-hidden="true"></div><div class="pond-flora" aria-hidden="true">${leaf(150, 0, 'p1')}${leaf(96, 1, 'p2')}${leaf(120, 2, 'p3')}${leaf(74, 3, 'p4')}${flower(92, 'pf')}</div>
<div class="pond-words"><h1>${t.title}</h1><div><p>${t.text}</p><p class="pond-links"><a class="first" href="../../home/?lang=fr#start">${t.learn}</a><a href="../../compare/?lang=fr">${t.weigh}</a></p></div></div>`
const $ = s => root.querySelector(s), row = $('.row'), words = $('.pond-words'), plants = [...$('.pond-flora').children]

/** An app in a window: the one of its two shapes that is nearer to the window's, as large as it can be; its colour does the rest. The run has any shape. */
const put = (w, app, own) => {
  const e = document.createElement('div'), s = document.createElement('section'), large = LARGE[app.id], [W, H] = w.to, near = (a, b) => abs(log(a[0] / a[1] / (b[0] / b[1]))), wide = !own && large && near(large, [W, H]) < near(app.small, [W, H]), free = !own && app.id === 'run', size = wide ? large : free ? [W, H] : app.small
  e.className = 'pane'; e.style.background = OWN[IDS.indexOf(app.id)]; s.className = `app six ${app.id} ${wide || free ? 'device' : 'small'}`; s.innerHTML = app.html(app.words.fr, app.name.fr); Object.assign(s.style, { width: size[0] + 'px', height: size[1] + 'px' }); s.style.setProperty('--h', size[1]); s.inert = true; e.append(s); w.hold.append(e)
  const handle = app.mount(s, () => {}, app.words.fr, 'fr') ?? {}; handle.shape?.(wide || free ? 'device' : 'small'); if (wide || free) handle.grow?.(1, ...size)
  setTimeout(() => app.id !== 'run' && app.id !== 'drive' && handle.pause?.(), 400)
  return { app, e, s, size, free, handle, up: calm ? 1 : 0 }
}
const wins = REST.map((r, i) => { const e = document.createElement('div'); e.className = 'win'; e.innerHTML = '<p class="address"><i></i><i></i><i></i><span>votre-site.fr</span></p><div class="hold"></div>'; row.append(e); return { i, e, hold: e.querySelector('.hold'), at: [...r], from: [...r], to: r, wait: 0, k: 1, old: null, pane: null, picture: document.createElement('canvas') } })
for (const w of wins) { w.pane = put(w, APPS[w.i], true); w.pane.up = 1 }

// ---- one app takes the six windows, from its own window outwards; '' gives each its own again
let shown = '', busy = true, clock = 0
const spread = id => {
  if (id === shown) return; const first = IDS.indexOf(id || shown); shown = id; busy = true
  for (const w of wins) { const app = id ? APPS[first] : APPS[w.i]; w.from = [...w.at]; w.to = (id ? SCREENS : REST)[w.i]; w.wait = calm ? 0 : abs(w.i - first) * .11; w.k = calm ? 1 : 0; w.old?.e.remove(); w.old?.handle.pause?.(); w.old = w.pane; w.pane = put(w, app, !id); if (calm) { w.at = [...w.to]; w.old.handle.pause?.(); w.old.e.remove(); w.old = null } }
  if (calm) requestAnimationFrame(() => { place(); draw(0) })
}
const PLAY = ['run', 'heat', 'notebook', 'talk', ''], next = n => { clock = setTimeout(() => { if (document.hidden || !seen) return next(n); const id = PLAY[n % PLAY.length]; spread(id); choice($('.choice'), undefined, id); next(n + 1) }, n % PLAY.length ? 5200 : 3200) }
choice($('.choice'), v => { clearTimeout(clock); spread(v) }, params.get('app') ?? '')

// ---- the place: the row of the pond, its lilies and its water
let P = {}; const canvas = $('.water'), view = await water(canvas), dots = min(2, devicePixelRatio)
const place = () => {
  const W = root.clientWidth, H = root.clientHeight, two = W < 860; root.classList.toggle('narrow', two); const bar = $('.picker').offsetTop + $('.picker').offsetHeight + (two ? 4 : 0), low = words.offsetTop, room = low - bar, lines = two ? [[1, 3, 4], [0, 2, 5]].map(l => l.map(i => wins[i])) : [wins], wide = l => l.reduce((a, w) => a + w.at[0], 0) + 9 * (l.length - 1)
  const S = min((W - (two ? 24 : 2 * max(20, W * .0405))) / (two ? 720 : 1399), (room - 26) / ((two ? 290 + 262 + 42 : 290 + 31) + 128), 1.55), Y0 = bar + max(0, room - 26 - ((two ? 594 : 321) + 128) * S) * .3; let y = Y0, foot = 0, Y = 0
  for (const [n, l] of lines.entries()) { y += (two && !n ? 262 : 290) * S; const s = min(S, (W - 20) / wide(l)); let x = (W - wide(l) * s) / 2; for (const w of l) { const [a, b, near] = w.at; w.foot = y + near * (two ? 8 : 31) * S; w.now = { left: x, foot: w.foot, width: a * s, height: b * s, sink: 5 * s }; w.s = s; x += (a + 9) * s; foot = max(foot, w.foot) } if (!n) Y = y - 15 * S; y += 34 * S }
  for (const w of wins) { const [a, b, , r, edge, top] = w.at, e = w.e.style; e.width = a + 'px'; e.height = b + 'px'; e.setProperty('--edge', edge + 'px'); e.setProperty('--top', top + 'px'); e.borderRadius = `${r}px ${r}px ${min(r, 8)}px ${min(r, 8)}px`; w.hold.style.borderRadius = top ? '0' : `${max(0, r - edge)}px ${max(0, r - edge)}px 0 0`; e.transform = `translate(${w.now.left.toFixed(2)}px,${(w.now.foot + w.now.sink - w.now.height).toFixed(2)}px) scale(${w.s.toFixed(4)})`
    const hw = a - 2 * edge, hh = b - edge - top; for (const p of [w.old, w.pane]) if (p) { if (p.free) { const k = min(1, hw / 165), v = hw / k, h = hh / k; p.s.style.width = v + 'px'; p.s.style.height = h + 'px'; p.s.style.setProperty('--h', h); p.s.style.transform = `scale(${k.toFixed(4)})`; p.handle.grow(1, v, h) } else { const k = min(hw / p.size[0], hh / p.size[1]) * (hw / hh > 1.35 && p.size[1] > p.size[0] ? .94 : 1); p.s.style.transform = `translate(${((hw - p.size[0] * k) / 2).toFixed(2)}px,${(p.app.id !== 'notebook' && p.size[1] * k < hh - 1 ? (hh - p.size[1] * k) / 2 : 0).toFixed(2)}px) scale(${k.toFixed(4)})` } p.e.style.transform = p === w.pane && p.up < 1 ? `translateY(${((1 - p.up) * 100).toFixed(2)}%)` : '' } }
  const space = low - foot, side = min(32, W * .024), gap = min(26, W * .03), unit = min(clamp(S, .62, 1.25) * (two ? .72 : 1), (W - side * 2 - gap * 3) / 933, max(.12, (space - 28) / 146)), edge = r => r * unit * 1.06, front = min(foot + 12 + 96 * unit, low - 14 - 68 * unit), back = foot + 10 + 46 * unit, right = W - side - edge(96), left = side + edge(120)
  const spots = [[right - edge(246) - gap, front], [right, back], [left, front - 10 * unit], [left + edge(194) + gap, back]]; spots.push([spots[0][0], front - 6 * unit]); plants.forEach((p, i) => Object.assign(p.style, { left: spots[i][0].toFixed(1) + 'px', top: spots[i][1].toFixed(1) + 'px', scale: unit.toFixed(4) }))
  P = { W, H, S, Y, low, near: two ? foot - Y - 40 * S : 0 }
}
const size = () => { const W = root.clientWidth, H = root.clientHeight; view?.size(W, H, dots); place(); if (view) { count = 0; draw(0) } }

const LAMPS = [[.045, 9, .9, .9], [.118, 15, .75, .5], [.332, 7, 1, .75], [.655, 11, .2, .55], [.742, 8, .95, 1], [.872, 13, .85, .6], [.958, 7, .1, .5]], light = c => /^#/.test(c) ? [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255) : [1, .55, .42], CUT = { x: 0, y: 0, x2: 0, y2: 0 }
let time = 40, count = 0, seen = true; const glow = p => light(p.handle.glow ?? p.app.glow)
const draw = s => {
  const { W, H, S, Y, low, near } = P, m = view.map, q = view.q; time += s; m.setTransform(1, 0, 0, 1, 0, 0); m.clearRect(0, 0, m.canvas.width, m.canvas.height)
  for (const w of [...wins].sort((a, b) => a.at[2] - b.at[2])) { if (count % (busy ? 3 : 18) === (busy ? w.i % 3 : w.i * 3) || w.picture.width === 300) print(w.e, w.picture, clamp(w.s * q * 1.25, .3, .9)); mirror(m, q, w.picture, w.now, CUT, 1) } count++
  view.draw({ time, horizon: Y, scale: S, end: H + 2, near, words: max(.42, (low - Y - near) / 430 * 1.22), front: [0, 0, 0, 0], win: wins.flatMap(({ now }) => [now.left + now.width / 2, now.foot - now.height / 2, now.width / 2, now.height / 2]), glow: wins.flatMap(w => { const a = glow(w.pane), b = w.old ? glow(w.old) : a; return [...a.map((v, i) => mix(b[i], v, w.pane.up)), 1] }), lamp: LAMPS.flatMap(([X, y, warm, k]) => [X * W, y * S, warm, k]) })
}
/** The windows on their way: one after the other, quick then slow. */
const step = s => {
  busy = false; for (const w of wins) { if (w.k >= 1) continue; busy = true; if ((w.wait -= s) > 0) continue; w.k = min(1, w.k + s / .72); const k = 1 - (1 - w.k) ** 4; w.at = w.from.map((v, i) => mix(v, w.to[i], k)); w.pane.up = k; if (w.k >= 1) { w.old?.handle.pause?.(); w.old?.e.remove(); w.old = null } }
  if (busy) place()
}
size(); new ResizeObserver(size).observe(root); document.fonts.ready.then(size); new IntersectionObserver(l => { seen = l.at(-1).isIntersecting }).observe(root)
let last = 0; const loop = now => { if (seen && now - last > (busy ? 10 : 30)) { const s = last ? min(.05, (now - last) / 1000) : 0; last = now; step(s); draw(s) } requestAnimationFrame(loop) }
if (view && !calm) requestAnimationFrame(loop)
const asked = params.get('app'); if (asked) spread(asked); else if (!calm && !params.has('rest')) next(0)
window.spread = spread; window.done = true

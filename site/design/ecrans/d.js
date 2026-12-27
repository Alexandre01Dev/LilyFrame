// D: the pond as it is (A), and one app that goes through all its windows (C). Nobody presses anything: it is a scene that plays by itself.
//   wide     six windows, the six apps of the site. Then one of them dives, and a wave goes out from it: each window goes down into the water and comes back up as another
//            screen (tablet, phone, computer, watch, browser) that holds the same app. The water rings where they go through it, and takes the app's colour.
//   narrow   one row, larger, that glides slowly past, without an end: the same app on one screen after another, then the next app. A finger can push it.
// The water, its rings, the lilies and the six apps are the site's own code (home/pond).
import { pond as water } from '../../home/pond/water.js'
import { print, mirror } from '../../home/pond/print.js'
import { flower, leaf } from '../../home/flora.js'
import { strings } from '../../home/pond/pond.js'
import { nav } from '../../nav/nav.js'
nav({ lang: 'fr', here: 'home', root: '../../' })
const { min, max, abs, log, sin } = Math, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, params = new URLSearchParams(location.search), t = strings.fr
const IDS = ['notebook', 'heat', 'talk', 'run', 'drive', 'charge'], OWN = ['#FFE6AE', '#FFB534', '#17B26A', '#FF8C6B', '#16C1C6', '#22154B']
/** The shape an app has on its own device, beside the one it has in the row: whichever is nearer to the window is shown. */
const LARGE = { notebook: [760, 475], talk: [300, 620] }
const from = n => new URL(`../../home/pond/apps/${n}`, import.meta.url).href, sheet = href => new Promise(ok => { const l = Object.assign(document.createElement('link'), { rel: 'stylesheet', href, onload: ok, onerror: ok }); document.head.append(l) })
const APPS = await Promise.all(IDS.map(async id => { const p = from((['notebook', 'heat', 'drive', 'charge'].includes(id) ? 'next/' : '') + id), [m] = await Promise.all([import(p + '.js'), sheet(p + '.css')]); return m.default }))

// ---- the windows: width, height, how near one stands, the corners, the edge of the device, the height of its bar, and what it is
const REST = [[200, 290, 1, 9], [160, 256, 0, 40], [252, 252, 1, 26], [212, 228, 0, 26], [268, 226, 1, 26], [262, 228, 0, 22]].map(v => [...v, 0, 0, ''])
const tablet = [212, 284, 1, 20, 7, 0, 'tablet'], android = [140, 276, 0, 23, 5, 0, 'android'], iphone = [138, 268, 0, 28, 6, 0, 'iphone'], watch = [150, 178, 0, 44, 7, 0, 'watch'], mac = [384, 246, 1, 11, 0, 26, 'mac'], windows = [384, 246, 1, 8, 0, 26, 'windows'], web = [330, 250, 1, 11, 0, 30, 'web']
const SCREENS = { run: [tablet, android, mac, watch, web, iphone], heat: [iphone, web, watch, tablet, android, windows], notebook: [mac, iphone, tablet, web, watch, android], talk: [web, watch, android, windows, iphone, tablet] }
/** What plays, in order; '' is the six apps. On a phone, the same without it. */
const PLAY = ['run', 'heat', 'talk', 'notebook', ''], LINE = PLAY.slice(0, 4)
const BARS = { mac: n => `<i></i><i></i><i></i><b>${n}</b>`, windows: n => `<b>${n}</b><svg viewBox="0 0 66 12" width="66" height="12" fill="none" stroke="currentColor" stroke-width="1.2"><path d="M1 6.5h10M28 1.500h9v9h-9zM55 1l10 10M65 1L55 11"/></svg>`, web: () => '<i></i><i></i><i></i><span>votre-site.fr</span>' }

const root = document.querySelector('#pond'); root.className = 'pond'
root.innerHTML = `<canvas class="water" aria-hidden="true"></canvas><button type="button" class="hush">Arrêter l’animation</button><div class="row" aria-hidden="true"></div><div class="pond-flora" aria-hidden="true">${leaf(150, 0, 'p1')}${leaf(96, 1, 'p2')}${leaf(120, 2, 'p3')}${leaf(74, 3, 'p4')}${flower(92, 'pf')}</div>
<div class="pond-words"><h1>${t.title}</h1><div><p>${t.text}</p><p class="pond-links"><a class="first" href="../../home/?lang=fr#start">${t.learn}</a><a href="../../compare/?lang=fr">${t.weigh}</a></p></div></div>`
const $ = s => root.querySelector(s), row = $('.row'), words = $('.pond-words'), plants = [...$('.pond-flora').children]

/** The thermostat, set half a degree at a time from its 21.5: the same on every screen. */
let degrees = 0; const twist = (s, way) => { const key = way < 0 ? 'ArrowDown' : 'ArrowUp'; s.querySelector('.dial').dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true })) }
/** Puts an app in a window: the one of its two shapes that is nearer to the window's, as large as it can be; its colour does the rest. The run has any shape. */
const put = (w, id, shape) => {
  w.pane?.handle.pause?.(); w.pane?.e.remove()
  const own = !shape[6], app = APPS[IDS.indexOf(id)], e = document.createElement('div'), s = document.createElement('section'), [a, b, , r, edge, top, kind] = w.shape = shape, notch = /phone|android/.test(kind) && id === 'notebook' ? 22 : 0, hw = a - 2 * edge, hh = b - edge - top - notch, large = LARGE[id], near = (p, q) => abs(log(p[0] / p[1] / (q[0] / q[1]))), wide = !own && large && near(large, [hw, hh]) < near(app.small, [hw, hh]), free = !own && id === 'run', k = free ? min(1, hw / 165) : 1, size = wide ? large : free ? [hw / k, hh / k] : app.small, how = wide || free ? 'device' : 'small'
  w.e.className = `win ${kind}${wide && id === 'talk' ? ' own' : ''}`; w.bar.innerHTML = BARS[kind]?.(app.name.fr) ?? ''; Object.assign(w.e.style, { width: a + 'px', height: b + 'px', borderRadius: `${r}px ${r}px ${min(r, 8)}px ${min(r, 8)}px` }); w.e.style.setProperty('--edge', edge + 'px'); w.e.style.setProperty('--top', top + 'px'); w.hold.style.borderRadius = top ? '0' : `${max(0, r - edge)}px ${max(0, r - edge)}px 0 0`
  e.className = 'pane'; e.style.background = OWN[IDS.indexOf(id)]; s.className = `app six ${id} ${how}`; s.innerHTML = app.html(app.words.fr, app.name.fr); Object.assign(s.style, { width: size[0] + 'px', height: size[1] + 'px' }); s.style.setProperty('--h', size[1]); s.inert = true; e.append(s); w.hold.append(e)
  const dial = id === 'heat' && !own, fit = free ? k : dial ? min(hw / 150, hh / 214) : min(hw / size[0], hh / size[1]) * (hw / hh > 1.35 && size[1] > size[0] ? .94 : 1) // (the thermostat has air above and below: as a screen it takes less of it)
  s.style.transform = free ? `scale(${k})` : `translate(${((hw - size[0] * fit) / 2).toFixed(2)}px,${((dial ? hh / 2 - 5 - 108 * fit : id !== 'notebook' && size[1] * fit < hh - 1 ? (hh - size[1] * fit) / 2 : 0) + notch).toFixed(2)}px) scale(${fit.toFixed(4)})`
  const handle = app.mount(s, () => {}, app.words.fr, 'fr') ?? {}; handle.shape?.(how); if (how === 'device') handle.grow?.(1, ...size)
  w.pane = { app, id, e, s, handle }; w.fresh = 2; if (dial) { handle.grow(1); for (let i = 0; i < abs(degrees); i++) twist(s, degrees) } if (['run', 'drive'].includes(id) || dial) handle.resume?.(); else setTimeout(() => handle.pause?.(), 400)
}
const wins = REST.map((shape, i) => { const e = document.createElement('div'); e.innerHTML = '<p class="bar"></p><div class="hold"></div>'; row.append(e); const w = { i, e, bar: e.firstChild, hold: e.lastChild, picture: document.createElement('canvas'), dip: calm ? 0 : 1, wait: 0, clock: -1, next: null, x: 0, foot: 0, s: 1, n: i }; return w })

// ---- the place: the row of the pond, its lilies and its water
let P = {}, narrow = null, shown = ''; const canvas = $('.water'), view = await water(canvas), dots = min(2, devicePixelRatio)
/** Where each window stands in the row that has these six shapes. */
const stand = shapes => { const { W, S, Y0 } = P, wide = shapes.reduce((a, v) => a + v[0], 0) + 45, s = min(S, (W - 20) / wide), y = Y0 + 290 * S; let x = (W - wide * s) / 2; return shapes.map(([a, , near]) => { const at = { x, foot: y + near * 31 * S, s }; x += (a + 9) * s; return at }) }
const shapes = id => id ? SCREENS[id] : REST, content = n => { const k = (n % 24 + 24) % 24, id = LINE[Math.floor(k / 3) % 4]; return [id, SCREENS.run[k % 6]] } // (narrow: three screens for an app, then the next one)
const place = () => {
  const W = root.clientWidth, H = root.clientHeight, one = W < 860; root.classList.toggle('narrow', one); const low = words.offsetTop, bar = one ? 66 : 84, room = low - bar, tall = one ? 306 : 321
  const S = min(one ? 9 : (W - 2 * max(20, W * .0405)) / 1399, (room - 26) / (tall + 128), 1.55), Y0 = bar + max(0, room - 26 - (tall + 128) * S) * .3, Y = Y0 + 275 * S, foot = Y0 + tall * S; P = { W, H, S, Y, Y0, low, foot }
  if (one !== narrow) { narrow = one; wins.forEach((w, i) => { w.next = null; w.n = i; if (one) put(w, ...content(i)); else put(w, shown || IDS[i], shapes(shown)[i]) }) }
  if (one) { let x = min(...wins.map(w => w.x), 14); if (!wins[0].lined || x > 14) x = 14; for (const w of [...wins].sort((a, b) => a.n - b.n)) { w.lined = true; w.s = S; w.x = x; w.foot = Y0 + (290 + w.shape[2] * 14) * S; x += (w.shape[0] + 13) * S } } else { const at = stand(wins.map(w => w.shape)); wins.forEach((w, i) => Object.assign(w, at[i])) }
  const space = low - foot, side = min(32, W * .024), gap = min(26, W * .03), unit = min(clamp(S, .62, 1.25) * (one ? .72 : 1), (W - side * 2 - gap * 3) / 933, max(.12, (space - 28) / 146)), edge = r => r * unit * 1.06, front = min(foot + 12 + 96 * unit, low - 14 - 68 * unit), back = foot + 10 + 46 * unit, right = W - side - edge(96), left = side + edge(120)
  const spots = [[right - edge(246) - gap, front], [right, back], [left, front - 10 * unit], [left + edge(194) + gap, back]]; spots.push([spots[0][0], front - 6 * unit]); plants.forEach((p, i) => Object.assign(p.style, { left: spots[i][0].toFixed(1) + 'px', top: spots[i][1].toFixed(1) + 'px', scale: unit.toFixed(4) }))
}
const size = () => { view?.size(root.clientWidth, root.clientHeight, dots); place(); draw(0) }

// ---- the scene. One app takes the six windows, from its own window outwards; '' gives each its own again
const DOWN = .55, UP = 1.35, STEP = .2; let act = 0, rest = 0, moving = false
const spread = id => { if (id === shown) return; const first = IDS.indexOf(id || shown), at = stand(shapes(id)); shown = id; moving = true; if (id === 'heat') { degrees = 0; way = -1 } wins.forEach((w, i) => { w.next = { id: id || IDS[i], shape: shapes(id)[i], at: at[i] }; w.wait = abs(i - first) * STEP; w.clock = 0 }) }
const change = w => { const { id, shape, at } = w.next; w.next = null; put(w, id, shape); Object.assign(w, at) }
const splash = (w, force) => { for (const k of [.16, .84]) view?.ring(w.x + w.shape[0] * w.s * k, w.foot + 4, time, force) }
const go = s => {
  if (narrow) return glide(s); moving = false
  for (const w of wins) {
    if (w.clock < 0) continue; moving = true; const was = w.clock; w.clock += s; const c = w.clock - w.wait; if (c < 0) continue
    if (was <= w.wait && w.next) splash(w, .5)
    if (c < DOWN && w.next) { w.dip = (c / DOWN) ** 2.3; continue }
    if (w.next) { change(w); splash(w, .9); w.clock = w.wait + DOWN }
    const k = min(1, (w.clock - w.wait - DOWN) / UP); w.dip = (1 - k) ** 4; if (k >= 1) { w.clock = -1; w.dip = 0 }
  }
  if (!moving && !hushed && (rest += s) > ({ heat: 5, '': 2.4 }[shown] ?? 3.4)) { rest = 0; spread(PLAY[act++ % PLAY.length]) }
}
/** Narrow: the row goes by. What leaves on one side comes back on the other as the next screen. */
let hand = null, push = 0; const PACE = 30
const glide = s => {
  for (const w of wins) if (w.dip) w.dip = w.dip < .002 ? 0 : w.dip * Math.exp(-s * 4.2)
  push *= Math.exp(-s * 2.6); const d = hand ? hand.d : (hushed || calm ? 0 : PACE * s) + push * s; if (hand) hand.d = 0; if (!d) return
  for (const w of wins) w.x -= d; const line = [...wins].sort((a, b) => a.n - b.n), gap = 13 * P.S, turn = (w, n) => { w.n = n; put(w, ...content(n)); w.foot = P.Y0 + (290 + w.shape[2] * 14) * P.S }
  if (d > 0) { const w = line[0], z = line[5]; if (w.x + w.shape[0] * w.s < -40) { turn(w, z.n + 1); w.x = z.x + z.shape[0] * z.s + gap } } else { const w = line[5], a = line[0]; if (a.x > -40) { turn(w, a.n - 1); w.x = a.x - gap - w.shape[0] * w.s } }
}
row.addEventListener('pointerdown', e => { const r = root.getBoundingClientRect(), y = e.clientY - r.top; if (narrow) { hand = { x: e.clientX, at: e.timeStamp, d: 0, v: 0 }; row.setPointerCapture(e.pointerId) } if (y > P.foot) { view?.ring(e.clientX - r.left, y, time, 1) } })
row.addEventListener('pointermove', e => { if (!hand) return; const d = hand.x - e.clientX, s = max(1, e.timeStamp - hand.at) / 1000; hand.v = mix(hand.v, d / s, .4); hand.d += d; hand.x = e.clientX; hand.at = e.timeStamp; if (calm) { glide(0); draw(0) } })
for (const n of ['pointerup', 'pointercancel']) row.addEventListener(n, e => { if (!hand) return; push = e.timeStamp - hand.at < 80 ? clamp(hand.v, -1400, 1400) : 0; hand = null })
// (For the keyboard: what moves by itself can be stopped.)
let hushed = false; $('.hush').addEventListener('click', e => { hushed = !hushed; e.target.textContent = hushed ? 'Relancer l’animation' : 'Arrêter l’animation' })

/** The thermostat turns by itself, on all its screens at once: the water cools and warms with it. */
let warm = 0, way = -1; const live = s => {
  const all = wins.filter(w => w.pane.id === 'heat' && w.shape[6]); for (const w of all) { const c = w.pane.handle.glow; if (c !== w.hue) { w.pane.e.style.background = w.hue = c; w.fresh = 1 } }
  if (!all.length || hushed || moving || (warm += s) < (narrow ? .3 : .17)) return; warm = 0; degrees += way; if (degrees <= -8) way = 1; else if (degrees >= 7) way = -1; for (const w of all) twist(w.pane.s, way)
}

// ---- the picture
const LAMPS = [[.045, 9, .9, .9], [.118, 15, .75, .5], [.332, 7, 1, .75], [.655, 11, .2, .55], [.742, 8, .95, 1], [.872, 13, .85, .6], [.958, 7, .1, .5]], light = c => /^#/.test(c) ? [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255) : [1, .55, .42], CUT = { x: 0, y: 0, x2: 0, y2: 0 }
let time = 40, count = 0, seen = true
const draw = s => {
  const { W, H, S, Y, low } = P; time += s
  for (const w of wins) { const { s: k, x, foot, dip, shape: [a, b] } = w, under = (calm ? 5 : 5 + 1.5 * sin(time * 1.15 + w.i * 1.9)) * k + dip * b * k; w.now = { left: x, foot, width: a * k, height: b * k, sink: under }; w.out = max(0, 1 - under / (b * k)); w.e.style.transform = `translate(${x.toFixed(2)}px,${(foot + under - b * k).toFixed(2)}px) scale(${k.toFixed(4)})`; w.e.style.clipPath = `inset(0 0 ${(under / k).toFixed(2)}px)`; w.e.style.visibility = w.out < .01 || x > W || x + a * k < 0 ? 'hidden' : '' }
  if (!view) return; const m = view.map, q = view.q; m.setTransform(1, 0, 0, 1, 0, 0); m.clearRect(0, 0, m.canvas.width, m.canvas.height)
  for (const w of [...wins].sort((a, b) => a.shape[2] - b.shape[2])) { if (w.e.style.visibility) continue; if (w.fresh || count % 18 === w.i * 3) { print(w.e, w.picture, clamp(w.s * q * 1.25, .3, .9)); if (w.fresh) w.fresh-- } mirror(m, q, w.picture, w.now, CUT, 1) } count++
  view.draw({ time, horizon: Y, scale: S, end: H + 2, near: 0, words: max(.42, (low - Y) / 430 * 1.22), front: [0, 0, 0, 0], win: wins.flatMap(({ now: n, out }) => [n.left + n.width / 2, n.foot - n.height * out / 2, n.width / 2, n.height * out / 2]), glow: wins.flatMap(w => [...light(w.pane.handle.glow ?? w.pane.app.glow), min(1, w.out * 1.5)]), lamp: LAMPS.flatMap(([X, y, warm, k]) => [X * W, y * S, warm, k]) })
}
const asked = params.get('app'); if (asked) { shown = asked; hushed = true } if (params.has('rest')) hushed = true
size(); new ResizeObserver(size).observe(root); document.fonts.ready.then(size); new IntersectionObserver(l => { seen = l.at(-1).isIntersecting }).observe(root)
if (!calm && !narrow) [2, 1, 3, 0, 4, 5].forEach((i, n) => { wins[i].clock = -0; wins[i].wait = .25 + n * STEP - DOWN }) // it begins: they come up out of the water, one after the other
let last = 0; const loop = now => { const gap = now - last; if (seen && !document.hidden && gap > 14) { const s = last ? min(.05, gap / 1000) : 0; last = now; go(s); live(s); draw(s) } requestAnimationFrame(loop) }
if (!calm) requestAnimationFrame(loop)
window.scene = { wins, spread, get P() { return P } }; window.done = true

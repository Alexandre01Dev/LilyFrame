// D: the pond as it is (A), and one app that goes through all its windows (C). Nobody presses anything: it is a scene that plays by itself.
//   wide     the six apps of the site, each on a platform of its own. Then one of them dives, and a wave goes out from it: each window goes down into the water and comes back
//            up as another screen (tablet, phone, computer, watch, browser) that holds the same app. The water rings where they go through it, and takes the app's colour.
//   to       from one scene to another, by itself or by the dots under the scene: they say where one is, and take one anywhere, at once and in either direction.
//   alone    then all of them go under, and large things come by from the right, one after the other, each the whole object: a car, a thermostat to touch, a watch. The title changes with them.
//   narrow   one row, larger, that glides slowly past, without an end: the same app on one screen after another, then the next app. A finger can push it.
//   the hand   a window under the mouse holds everything still. Pressed, it comes forward as its device, in 3D, while the others go back under the water; one turns it by
//              hand, and its page comes off the screen in layers (gadgets.js). Escape, « Fermer » or the water: it goes back.
//   the depth  shadow, submerged foot, waves and drops: wet.js. The nearer windows move more than the others when the eye moves.
// The water, its rings, the lilies and the six apps are the site's own code (home/pond).
import { pond as water } from '../../home/pond/water.js'
import { print, mirror } from '../../home/pond/print.js'
import { flower, leaf } from '../../home/flora.js'
import { strings } from '../../home/pond/pond.js'
import { nav } from '../../nav/nav.js'
import { bench } from '../../home/pond/solid.js'
import { stand as inSpace, ease } from '../../home/pond/stand.js'
import { morph, look } from '../../home/pond/morph.js'
import { wet } from './wet.js'
import { gadget, own as ownDevice, layers } from './gadgets.js'
import { THINGS } from './things.js'
nav({ lang: 'fr', here: 'home', root: '../../' })
const { min, max, abs, log, sin, cos, round, sqrt, PI } = Math, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, params = new URLSearchParams(location.search), t = strings.fr
const IDS = ['notebook', 'heat', 'talk', 'run', 'drive', 'charge'], OWN = ['#FFE6AE', '#FFB534', '#17B26A', '#FF8C6B', '#16C1C6', '#22154B']
/** The shape an app has on its own device, beside the one it has in the row: whichever is nearer to the window is shown. */
const spring = (v, stiff = 46, slow = 2 * sqrt(stiff)) => ({ v, to: v, d: 0, step(h) { this.d += ((this.to - this.v) * stiff - this.d * slow) * h; this.v += this.d * h }, set(x) { this.v = this.to = x; this.d = 0 } })
const LARGE = { notebook: [760, 475], talk: [300, 620] }, FREE = { run: 165, drive: 200 } // (these two have any shape: this is how wide they are at least)
const from = n => new URL(`../../home/pond/apps/${n}`, import.meta.url).href, sheet = href => new Promise(ok => { const l = Object.assign(document.createElement('link'), { rel: 'stylesheet', href, onload: ok, onerror: ok }); document.head.append(l) })
const APPS = await Promise.all(IDS.map(async id => { const p = from((['notebook', 'heat', 'drive', 'charge'].includes(id) ? 'next/' : '') + id), [m] = await Promise.all([import(p + '.js'), sheet(p + '.css')]); return m.default })); await Promise.all(['cockpit', 'dial'].map(n => sheet(new URL(n + '.css', import.meta.url).href)))

// ---- the windows: width, height, how near one stands, the corners, the edge of the device, the height of its bar, and what it is
const REST = [[200, 290, 1, 9], [160, 256, 0, 40], [252, 252, 1, 26], [212, 228, 0, 26], [268, 226, 1, 26], [262, 228, 0, 22]].map(v => [...v, 0, 0, ''])
const tablet = [212, 284, 1, 20, 7, 0, 'tablet'], android = [140, 276, 0, 23, 5, 0, 'android'], iphone = [138, 268, 0, 28, 6, 0, 'iphone'], watch = [150, 178, 0, 44, 7, 0, 'watch'], mac = [384, 246, 1, 11, 0, 26, 'mac'], windows = [384, 246, 1, 8, 0, 26, 'windows'], web = [330, 250, 1, 11, 0, 30, 'web']
/** The six apps, each where one would really use it: a computer, two phones, a watch, a PC and the web. */
const MIX = [[352, 238, 1, 11, 0, 26, 'mac'], android, iphone, watch, [330, 226, 1, 8, 0, 26, 'windows'], [292, 240, 0, 11, 0, 30, 'web']]
const SCREENS = { '': MIX, drive: [[286, 226, 1, 11, 0, 30, 'web'], [248, 184, 0, 18, 7, 0, 'tablet'], [326, 226, 1, 8, 0, 26, 'windows'], iphone, android, [326, 226, 1, 11, 0, 26, 'mac']], charge: [iphone, tablet, web, android, windows, watch], run: [tablet, android, mac, watch, web, iphone], heat: [iphone, web, watch, tablet, android, windows], notebook: [mac, iphone, tablet, web, watch, android], talk: [web, watch, android, windows, iphone, tablet] }
/** What plays, in order: '' is the six apps, a name is one app on six screens, and '!' a whole object that stands alone. On a phone the apps go by in one line (LINE). */
const SCORE = ['', 'run', 'talk', '!drive', '!heat', '!run', 'notebook', 'heat', 'drive', 'charge'], LINE = ['run', 'talk', 'notebook', 'heat', 'drive', 'charge'], THING = { '!drive': 'Le tableau de bord d’une voiture', '!heat': 'Un thermostat', '!run': 'Une montre' }
const BARS = { mac: n => `<i></i><i></i><i></i><b>${n}</b>`, windows: n => `<b>${n}</b><svg viewBox="0 0 66 12" width="66" height="12" fill="none" stroke="currentColor" stroke-width="1.2"><path d="M1 6.5h10M28 1.500h9v9h-9zM55 1l10 10M65 1L55 11"/></svg>`, web: () => '<i></i><i></i><i></i><span>votre-site.fr</span>' }

const root = document.querySelector('#pond'); root.className = 'pond'
root.innerHTML = `<canvas class="water" aria-hidden="true"></canvas><canvas class="wet" aria-hidden="true"></canvas><button type="button" class="hush">Arrêter l’animation</button><div class="screens" role="group" aria-label="Six écrans, à ouvrir"></div><canvas class="wet fore" aria-hidden="true"></canvas><canvas class="solid" aria-hidden="true"></canvas><div class="pond-flora" aria-hidden="true">${leaf(150, 0, 'p1')}${leaf(96, 1, 'p2')}${leaf(120, 2, 'p3')}${leaf(74, 3, 'p4')}${flower(92, 'pf')}</div>
<div class="pond-words"><h1><span class="said">${t.title}</span><span class="then" aria-hidden="true">Possibilités <br>illimitées.</span></h1><div><p><span class="said">${t.text}</span><span class="then" aria-hidden="true">Un tableau de bord, un thermostat, une montre : c’est toujours votre HTML et votre CSS, dessinés par le même moteur.</span></p><p class="pond-links"><a class="first" href="../../home/?lang=fr#start">${t.learn}</a><a href="../../compare/?lang=fr">${t.weigh}</a></p></div></div><div class="scenes" role="group" aria-label="Les scènes"><button type="button" class="step" aria-label="Scène précédente"><svg viewBox="0 0 12 20"><path d="M10 2L2 10l8 8"/></svg></button><div class="dots" role="radiogroup" aria-label="Choisir une scène">${SCORE.map(k => `<button type="button" role="radio" data-k="${k}" aria-label="${THING[k] ?? (k ? APPS[IDS.indexOf(k)].name.fr + ', sur six écrans' : 'Six apps, six plateformes')}"></button>`).join('')}</div><button type="button" class="step" aria-label="Scène suivante"><svg viewBox="0 0 12 20"><path d="M2 2l8 8-8 8"/></svg></button></div><button type="button" class="shut" hidden>Fermer</button>`
const $ = s => root.querySelector(s), row = $('.screens'), scenes = $('.scenes'), dotsOf = [...scenes.querySelectorAll('[data-k]')], words = $('.pond-words'), plants = [...$('.pond-flora').children]

/** The thermostat, set half a degree at a time from its 21.5: the same on every screen. */
let degrees = 0; const twist = (s, way) => { const key = way < 0 ? 'ArrowDown' : 'ArrowUp'; s.querySelector('.dial').dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true })) }
/** Puts an app in a window: the one of its two shapes that is nearer to the window's, as large as it can be; its colour does the rest. The run has any shape. */
const put = (w, id, shape) => {
  w.pane?.handle.pause?.(); w.pane?.e.remove()
  const own = !shape[6], app = APPS[IDS.indexOf(id)], e = document.createElement('div'), s = document.createElement('section'), [a, b, , r, edge, top, kind] = w.shape = shape, notch = /phone|android/.test(kind) && ['notebook', 'drive'].includes(id) ? 22 : 0, hw = a - 2 * edge, hh = b - edge - top - notch, large = LARGE[id], near = (p, q) => abs(log(p[0] / p[1] / (q[0] / q[1]))), wide = !own && large && near(large, [hw, hh]) < near(app.small, [hw, hh]), free = !own && !!FREE[id], k = free ? min(1, hw / FREE[id]) : 1, size = wide ? large : free ? [hw / k, hh / k] : app.small, how = wide || (free && id === 'run') ? 'device' : 'small'
  w.e.className = `win ${kind}${wide && id === 'talk' ? ' own' : ''}`; w.bar.innerHTML = BARS[kind]?.(app.name.fr) ?? ''; Object.assign(w.e.style, { width: a + 'px', height: b + 'px', borderRadius: `${r}px ${r}px ${min(r, 8)}px ${min(r, 8)}px` }); w.e.style.setProperty('--edge', edge + 'px'); w.e.style.setProperty('--top', top + 'px'); w.hold.style.borderRadius = top ? '0' : `${max(0, r - edge)}px ${max(0, r - edge)}px 0 0`
  e.className = 'pane'; e.style.background = OWN[IDS.indexOf(id)]; s.className = `app six ${id} ${how}`; s.innerHTML = app.html(app.words.fr, app.name.fr); Object.assign(s.style, { width: size[0] + 'px', height: size[1] + 'px' }); s.style.setProperty('--h', size[1]); s.inert = true; e.append(s); w.hold.append(e)
  const dial = id === 'heat' && !own, fit = free ? k : dial ? min(hw / 150, hh / 214) : min(hw / size[0], hh / size[1]) * (hw / hh > 1.35 && size[1] > size[0] ? .94 : 1) // (the thermostat has air above and below: as a screen it takes less of it)
  s.style.transform = free ? `translateY(${notch}px) scale(${k})` : `translate(${((hw - size[0] * fit) / 2).toFixed(2)}px,${((dial ? hh / 2 - 5 - 108 * fit : id !== 'notebook' && size[1] * fit < hh - 1 ? (hh - size[1] * fit) / 2 : 0) + notch).toFixed(2)}px) scale(${fit.toFixed(4)})`
  const handle = app.mount(s, () => {}, app.words.fr, 'fr') ?? {}; handle.shape?.(how); if (how === 'device') handle.grow?.(1, ...size)
  w.pane = { app, id, e, s, handle, own, scale: fit }; w.fresh = 2; w.dev = null; w.b.setAttribute('aria-label', `Ouvrir ${app.name.fr}${{ tablet: ' sur tablette', android: ' sur Android', iphone: ' sur iPhone', watch: ' sur montre', mac: ' sur Mac', windows: ' sous Windows', web: ' dans un navigateur' }[kind] ?? ''}`); if (dial) { handle.grow(1); for (let i = 0; i < abs(degrees); i++) twist(s, degrees) } if (['run', 'drive'].includes(id) || dial) handle.resume?.(); else setTimeout(() => handle.pause?.(), 400)
}
const wins = REST.map((shape, i) => { const e = document.createElement('div'); e.innerHTML = '<p class="bar"></p><div class="hold"></div><i class="sheen"></i><button type="button" class="pond-open"><span>Ouvrir</span></button>'; row.append(e); const w = { i, e, bar: e.firstChild, hold: e.children[1], b: e.lastChild, o: spring(0, 23), hide: spring(0, 9), duck: spring(0, 60), rise: spring(0, 60, 13), late: 0, omen: 0, drip: 0, was: 0, wet: 0, picture: document.createElement('canvas'), dip: calm ? 0 : 1, wait: 0, clock: -1, next: null, x: 0, foot: 0, s: 1, n: i }; return w })

/** The page of a whole object, the size of its screen. */
const wear = ({ app, device }) => { const s = document.createElement('section'), one = narrow && app.id === 'cockpit'; s.className = `app six ${app.id} device${one ? ' tall' : ''}`; s.innerHTML = app.html(app.words.fr); s.inert = true; const handle = {}, dev = device(handle, one); Object.assign(s.style, { width: dev.page[0] + 'px', height: dev.page[1] + 'px' }); return { s, dev, app, id: app.id, handle, born() { const h = app.mount(s, () => {}, app.words.fr, 'fr'); Object.defineProperties(handle, Object.fromEntries(Object.keys(h).map(k => [k, { get: () => h[k] }]))); return this } } }

// ---- the place: the row of the pond, its lilies and its water
let P = {}, narrow = null, shown = '', open = null, over = null; const canvas = $('.water'), view = await water(canvas), dots = min(2, devicePixelRatio), sea = wet($('.wet'), $('.fore')), solid = $('.solid'), beds = [[0, 1, 4], [2, 3]]
for (const p of plants) p.away = spring(0, 16)
/** Where each window stands in the row that has these six shapes: the near ones come lower, and a little larger. */
const NEAR = 40, FAR = .95
const stand = shapes => { const { W, S, Y0 } = P, large = v => v[2] ? 1 : FAR, wide = shapes.reduce((a, v) => a + v[0] * large(v), 0) + 45, s = min(S, (W - 2 * max(16, W * .034)) / wide), y = Y0 + 281 * S; let x = (W - wide * s) / 2; return shapes.map(v => { const at = { x, foot: y + v[2] * NEAR * S, s: s * large(v) }; x += (v[0] * large(v) + 9) * s; return at }) }
const shapes = id => SCREENS[id], keyOf = n => { const k = (n % 24 + 24) % 24; return k < 6 ? '' : LINE[Math.floor(k / 3) - 2] }, content = n => { const k = (n % 24 + 24) % 24, id = keyOf(n); return id ? [id, SCREENS.run[k % 6]] : [IDS[k], MIX[k]] } // (narrow: the six apps, then three screens for each, one after the other)
const footOf = w => P.Y0 + (286 + w.shape[2] * 20) * P.S
const place = () => {
  const W = root.clientWidth, H = root.clientHeight, one = W < 860; root.classList.toggle('narrow', one); const low = words.offsetTop, bar = one ? 66 : 84, room = low - bar, tall = one ? 306 : 321
  const S = min(one ? 9 : (W - 2 * max(20, W * .0405)) / 1399, (room - 26) / (tall + 128), 1.55), Y0 = bar + max(0, room - 26 - (tall + 128) * S) * .3, Y = Y0 + 268 * S, foot = Y0 + tall * S; P = { W, H, S, Y, Y0, low, foot }; sea.set(Y, S)
  if (one !== narrow) { if (open) shut(true); narrow = one; wins.forEach((w, i) => { w.next = null; w.n = i; if (one) put(w, ...content(i)); else put(w, shown || IDS[i], shapes(shown)[i]) }) }
  if (one) { let x = min(...wins.map(w => w.x), 14); if (!wins[0].lined || x > 14) x = 14; for (const w of [...wins].sort((a, b) => a.n - b.n)) { w.lined = true; w.s = S; w.x = x; w.foot = footOf(w); x += (w.shape[0] + 13) * S } } else { const at = stand(wins.map(w => w.shape)); wins.forEach((w, i) => Object.assign(w, at[i])) }
  const space = low - foot, side = min(32, W * .024), gap = min(26, W * .03), unit = min(clamp(S, .62, 1.25) * (one ? .72 : 1), (W - side * 2 - gap * 3) / 933, max(.12, (space - 28) / 146)), edge = r => r * unit * 1.06, front = min(foot + 14 + 96 * unit, low - 14 - 68 * unit), back = foot + 14 + 46 * unit, right = W - side - edge(96), left = side + edge(120)
  scenes.style.top = (low - (one ? 40 : 46)) + 'px'
  const spots = [[right - edge(246) - gap, front], [right, back], [left, front - 10 * unit], [left + edge(194) + gap, back]]; spots.push([spots[0][0], front - 6 * unit]); plants.forEach((p, i) => { p.at = [...spots[i], unit]; p.wide = [150, 96, 120, 74, 92][i]; Object.assign(p.style, { left: spots[i][0].toFixed(1) + 'px', top: spots[i][1].toFixed(1) + 'px', scale: unit.toFixed(4) }) })
  if (open) aim(open)
}
const size = () => { const { clientWidth: W, clientHeight: H } = root; view?.size(W, H, dots); sea.size(W, H, min(1.5, dots)); area = null; place(); draw(0) }

// ---- the scene. One app takes the six windows, from its own window outwards; '' gives each its own again
const DOWN = 1.55, UNDER = .3, UP = 2.1, STEP = .17, sink = t => t * t * t * (t * (6 * t - 15) + 10), unsink = d => { let a = 0, b = 1; for (let i = 0; i < 14; i++) { const m = (a + b) / 2; if (sink(m) < d) a = m; else b = m } return a }
let scene = '', wish = null, quick = 1, rest = 0, moving = false
/** To a scene. `asked`: someone chose it, so it comes sooner, and stays longer. */
const nextOf = k => narrow ? k === '!run' ? ['', ...LINE][(LINE.indexOf(last_) + 2) % 7] : THING[k] ? SCORE[SCORE.indexOf(k) + 1] : '!drive' : SCORE[(SCORE.indexOf(k) + 1) % SCORE.length]; let last_ = ''
const to = (k, asked) => {
  if (asked) { quick = 1.9; rest = -7 } if (open && !alone) { wish = k; mark(k); return shut() } if (k === scene) return; const back = SCORE.indexOf(k) < SCORE.indexOf(scene); scene = k; mark(k); if (!THING[k]) last_ = k
  if (calm) return at_once(k); if (alone) { alone.next = k; alone.way = asked && back ? -1 : 1; if (alone.w) leave(); return } THING[k] || narrow ? begin(k, asked && back) : spread(k)
}
const mark = k => { for (const b of dotsOf) { const on = b.dataset.k === k; b.setAttribute('aria-checked', on); b.tabIndex = on ? 0 : -1 } }
const spread = id => { if (id === shown) return; const first = IDS.indexOf(id || shown), at = stand(shapes(id)); shown = id; moving = true; if (id === 'heat') { degrees = 0; way = -1 } wins.forEach((w, i) => { w.next = { id: id || IDS[i], shape: shapes(id)[i], at: at[i] }; const wet = w.dip > .001; w.wait = wet ? 0 : abs(i - first) * STEP; w.clock = wet ? unsink(w.dip) * DOWN : 0 }) } // (a window that is on its way goes back under from where it is)
const change = w => { const { id, shape, at } = w.next; w.next = null; put(w, id, shape); Object.assign(w, at); w.changed?.(); w.changed = null }
/** The pond's own rings, faint: one where a window goes under or comes out. (The water keeps twelve of them, no more.) */
const splash = (w, force) => view?.ring(w.x + w.shape[0] * w.s / 2, w.foot + 4, time, force)
const go = s => {
  if (wish !== null && !open && wins.every(w => !w.dev)) { const k = wish; wish = null; return to(k, true) }
  if (alone) return parade(s); if (narrow) { if (!hushed && !calm && !open && !over && !hand && (rest += s) > 12) { rest = 0; return to(nextOf(scene)) } return glide(s) } moving = false
  for (const w of wins) {
    if (w.clock < 0) continue; moving = true; w.clock += s * quick; const c = w.clock - w.wait; if (c < 0) continue
    if (c < DOWN && w.next) { w.dip = sink(c / DOWN); continue }
    if (w.next) { change(w); w.dip = 1; w.clock = w.wait + DOWN }
    const k = clamp((w.clock - w.wait - DOWN - UNDER) / UP, 0, 1); w.dip = 1 - sink(k ** .8); if (k >= 1) { w.clock = -1; w.dip = 0 } // (slowly, as something heavy that is let down into still water, and drawn up again)
  }
  if (!moving) quick = 1; if (!moving && !hushed && !open && !over && (rest += s) > ({ heat: 5, '': 3.4 }[shown] ?? 3)) { rest = 0; to(nextOf(scene)) }
}
/** Narrow: the row goes by. What leaves on one side comes back on the other as the next screen. */
let hand = null, push = 0; const PACE = 30; let looked = 0
const glide = s => {
  for (const w of wins) if (w.dip) w.dip = w.dip < .002 ? 0 : w.dip * Math.exp(-s * 4.2)
  push *= Math.exp(-s * 2.6); const d = hand ? hand.d : (hushed || calm || open || over ? 0 : PACE * s) + push * s; if (hand) hand.d = 0; if (!d || open) return
  if (++looked % 20 === 0) { const mid = wins.reduce((a, w) => abs(w.x + w.shape[0] * w.s / 2 - P.W / 2) < abs(a.x + a.shape[0] * a.s / 2 - P.W / 2) ? w : a), key = keyOf(mid.n); if (key !== scene) { scene = last_ = key; mark(key) } }
  for (const w of wins) w.x -= d; const line = [...wins].sort((a, b) => a.n - b.n), gap = 13 * P.S, turn = (w, n) => { w.n = n; put(w, ...content(n)); w.foot = footOf(w) }
  if (d > 0) { const w = line[0], z = line[5]; if (w.x + w.shape[0] * w.s < -40) { turn(w, z.n + 1); w.x = z.x + z.shape[0] * z.s + gap } } else { const w = line[5], a = line[0]; if (a.x > -40) { turn(w, a.n - 1); w.x = a.x - gap - w.shape[0] * w.s } }
}

// ---- alone: when every window is under the water, whole objects come by over it, from the right to the left, one after the other
const COME = 2.2, STAY = 4.6, LEAVE = 1.5; let alone = null
const begin = (next, back) => { alone = { next, way: back ? -1 : 1, t: 0, w: null }; hover(null); for (const w of wins) { w.late = abs(w.i - 2.5) * .13; w.goal = 1 } }
const parade = s => {
  const { w } = alone; if (!w) { if (wins.every(w => w.hide.v > .985)) star(); return }
  if (alone.leaves || alone.t < COME || !(hushed || press || alone.touched)) alone.t += s * (alone.leaves ? quick : 1); const { t: T } = alone, was = w.slide
  if (!alone.leaves) { w.slide = alone.from * (1 - clamp(T / COME, 0, 1)) ** 3; if (T > COME + (w.dev.stay ?? STAY) - min(0, rest)) { rest = 0; to(nextOf(scene)) } } else { w.slide = mix(alone.left, -alone.way, clamp(T / LEAVE, 0, 1) ** 2.4); if (T >= LEAVE) { drop(); star(); return } }
  if (abs(was - w.slide) > s * .12 && (alone.wake = (alone.wake ?? 0) + s) > .32) { alone.wake = 0; view?.ring(w.ox + w.slide * P.W * .7, w.oy, time, .3) } // (what it leaves on the water)
}
const star = () => {
  const k = alone.next, id = k.slice(1); if (!THING[k]) return again(k); quick = 1; const w = wins[IDS.indexOf(id)]; put(w, id, REST[w.i]); Object.assign(alone, { w, t: 0, leaves: false, touched: false, from: alone.way }); open = w
  if (THINGS[id]) { const g = wear(THINGS[id]), { e } = w.pane; w.pane.handle.pause?.(); e.replaceChildren(g.s); g.born(); e.style.background = 'none'; w.pane = { ...g, e, own: true, scale: 1, whole: true }; w.dev = g.dev; w.e.classList.add('whole') } else w.dev = ownDevice(w.pane.app); if (tools()) tool.warm([...w.dev.body, ...w.dev.around]); aim(w)
  w.m = { linked: false, end() {} }; dress(w, w.dev.page, 'device'); w.pane.handle.shape?.('device'); w.hide.set(0); w.goal = 0; w.dip = 0; w.slide = alone.way; w.o.set(1); w.b.hidden = true; w.e.classList.add('front'); w.e.classList.toggle('through', !w.pane.whole && !['car', 'wall'].includes(w.pane.app.device)); root.classList.add('opened'); close.hidden = false; turn.set(-.7); arrived(w); root.classList.add('free')
}
const leave = () => { if (!alone.leaves && alone.w) Object.assign(alone, { leaves: true, t: 0, left: alone.w.slide }) }
const drop = () => { const { w } = alone; alone.w = null; w.pop?.end(); w.pop = null; w.e.classList.remove('out'); open = null; close.hidden = true; root.classList.remove('opened', 'turning'); w.o.set(0); w.slide = undefined; landed(w); w.hide.set(1); w.goal = 1 }
/** The windows come back, with the next app. */
const again = id => {
  alone = null; rest = min(0, rest); root.classList.remove('free'); if (narrow) { let n = Math.ceil(min(...wins.map(w => w.n)) / 3) * 3, x = 14; for (let i = 0; i < 9 && (keyOf(n) !== id || (!id && n % 24)); i++) n += 3; for (const w of [...wins].sort((a, b) => a.n - b.n)) { w.n = n++; put(w, ...content(w.n)); w.foot = footOf(w); w.x = x; x += w.shape[0] * w.s + 13 * P.S } } else { const all = shapes(id), at = stand(all); shown = id; if (id === 'heat') { degrees = 0; way = -1 } wins.forEach((w, i) => { put(w, id || IDS[i], all[i]); Object.assign(w, at[i]) }) }
  for (const w of wins) { w.hide.set(1); w.late = .1 + abs(w.i - 2.5) * .14; w.goal = 0 }
}
/** Without movement, the scene is simply another one. */
const at_once = k => {
  if (alone?.w) drop(); if (THING[k]) { alone = { next: k, way: 1, t: COME, w: null }; for (const w of wins) { w.late = 0; w.goal = 1; w.hide.set(1) } star(); alone.w.slide = 0; turn.set(.12) } else { alone = null; again(k); for (const w of wins) { w.late = 0; w.dip = 0; w.hide.set(0) } }
  draw(0); draw(0)
}

// ---- a window becomes a device. The way there and back is the pond's (live.js); here every screen has its solid, and one turns it by hand
let tool, area = null, held = 0, pin = null, queued = null; const lean = spring(0, 40),
  // It turns a little, and less and less: the further one pulls, the more it holds back. Let go, it swings back by itself.
  turn = spring(0, 30, 5.2), MOST = .78, given = v => MOST * Math.tanh(v / MOST), tools = () => tool ??= bench(solid) ?? false
const flatly = (w, read) => { const { transform, clipPath } = w.e.style; w.e.style.transform = w.e.style.clipPath = 'none'; try { return read() } finally { w.e.style.transform = transform; w.e.style.clipPath = clipPath } }
const dress = (w, [a, b], how) => { const { s } = w.pane; s.classList.toggle('small', how === 'small'); s.classList.toggle('device', how === 'device'); for (const e of [w.e, s]) { e.style.width = a + 'px'; e.style.height = b + 'px' } }
/** Where it stands when it is open: in the middle, large, nearer to us than anything else. */
const aim = w => { const { W, H } = P, d = w.dev, top = narrow ? 76 : 86, low = P.low - (narrow ? 34 : 26) - (alone ? narrow ? 14 : 34 : 0); w.c = min(d.most, (low - top) / d.tall, W * (d.fill ?? (narrow ? .84 : .62)) / d.wide); w.ox = W / 2; w.oy = low - max(0, low - top - d.tall * w.c) * .3; w.K = w.c * d.screen.w / d.page[0]; w.k0 = w.pane.own && !w.big ? max(w.K, w.shape[0] * w.s / d.page[0], w.shape[1] * w.s / d.page[1]) : w.s }
/** How far the others go down while one is open: enough to leave it alone, not so far that one could not choose them. */
const LOW = .56, swap = w => { if (w === open || w.out < .2) return; queued = w; shut() }
const choose = w => {
  if (!w || open || alone || w.dev || w.out < .2) return; const { pane, shape } = w; const thing = pane.own && THINGS[pane.id]; if (thing) { w.big = wear(thing); pane.e.append(w.big.s); w.big.born().handle.resume(); w.big.was = pane.s.style.transform } w.dev = w.big?.dev ?? (pane.own ? ownDevice(pane.app) : gadget(shape[6], shape)); open = w; over = null; turn.set(0); aim(w); if (tools()) tool.warm([...w.dev.body, ...w.dev.around])
  if (w.clock >= 0) { if (w.next) w.later = w.next; w.next = null; w.clock = -1; w.hide.set(w.dip); w.hide.to = w.goal = 0; w.dip = 0 } w.hide.to = w.goal = 0; close.hidden = false // (the wave had not come to it yet: it changes when it is back)
  if (w.big) { w.m = { linked: false, end() {} }; w.e.style.width = w.dev.page[0] + 'px'; w.e.style.height = w.dev.page[1] + 'px' } else if (pane.own) { w.m = morph(pane.s); flatly(w, () => { const a = look(pane.s); dress(w, w.dev.page, 'device'); pane.handle.shape?.('device'); w.m.link(a, look(pane.s), w.s / w.k0) }) } else { const [, , , r, edge] = shape; w.e.style.borderRadius = r + 'px'; w.hold.style.bottom = edge + 'px'; const c = max(0, r - edge), z = c / (pane.scale || 1); w.hold.style.borderRadius = shape[5] ? `0 0 ${c}px ${c}px` : c + 'px'; pane.s.style.setProperty('--corner', shape[5] ? `0 0 ${z}px ${z}px` : z + 'px') }
  w.b.hidden = true; w.e.classList.add('front'); w.e.classList.toggle('through', !w.big && !['car', 'wall'].includes(pane.own ? pane.app.device : '')); w.o.to = 1; for (const o of wins) o.duck.to = o.rise.to = 0; splash(w, .4); root.classList.add('opened')
  for (const o of wins) if (o !== w) { o.late = .05 + abs(o.x - w.x) / P.W * .5; o.goal = LOW }
  if (calm) still()
}
const shut = now => {
  const w = open; if (!w) return; if (alone) { lean.to = 0; const row = SCORE.slice(SCORE.indexOf(scene)).find(k => !THING[k]); if (now) { drop(); scene = last_ = row; mark(row); alone.next = row; star() } else to(row, true); return } open = null; lean.to = 0; w.pop?.end(); w.pop = null; w.e.classList.remove('out'); w.had = w.keyed || w.e.contains(document.activeElement) || document.activeElement === close; close.hidden = true; w.o.to = 0; w.pane.s.inert = true; root.classList.remove('opened', 'turning')
  if (w.pane.own && !w.big) flatly(w, () => { if (w.m.linked) return; const { s } = w.pane, page = w.dev.page, b = look(s); dress(w, w.shape, 'small'); const a = look(s); dress(w, page, 'device'); w.m.link(a, b, w.s / w.k0) })
  const back = () => { for (const o of wins) if (o !== w) { o.late = .15 + abs(o.x - w.x) / P.W * .7; o.goal = 0 } }; if (queued) ; else if (w.later) w.changed = back; else back()
  if (now || calm) { w.o.set(0); landed(w); if (w.later) { w.next = w.later; w.later = null; change(w) } still() }
}
/** Back in the row. */
const landed = w => { const { pane, shape, dev } = w; if (!dev) return; if (w.big) { w.big.handle.pause(); w.big.s.remove(); pane.s.style.transform = w.big.was; pane.s.style.visibility = ''; pane.e.style.background = OWN[IDS.indexOf(pane.id)]; w.big = null } if (pane.own) { w.m.end(); dress(w, shape, 'small'); pane.handle.shape?.('small'); if (!['run', 'drive'].includes(pane.id)) pane.handle.pause?.() } else { const [, , , r] = shape; w.e.style.borderRadius = `${r}px ${r}px ${min(r, 8)}px ${min(r, 8)}px`; w.hold.style.bottom = ''; w.hold.style.borderRadius = shape[5] ? '0' : `${max(0, r - shape[4])}px ${max(0, r - shape[4])}px 0 0` } w.dev = w.p = w.m = null; turn.set(0); w.b.hidden = false; w.e.classList.remove('front', 'through', 'whole'); w.e.style.visibility = ''; w.fresh = 2; w.pane.e.style.borderRadius = ''; if (w.had && !queued) w.b.focus({ preventScroll: true }); w.had = w.keyed = false; if (w.later) { w.next = w.later; w.later = null; w.clock = 0; w.wait = 0 } if (queued) { const q = queued; queued = null; choose(q) } }
const arrived = w => { if (w.pane.own) { w.m.end(); w.pane.handle.grow?.(1, ...w.dev.page) } w.pane.handle.resume?.(); /* (the app shows itself, it is not for use here: the whole device is what one holds) */ const face = w.big ?? w.pane; w.pop = layers(face.s, face.id, face.s.offsetWidth, face.s.offsetHeight); if (w.keyed) { w.e.tabIndex = -1; w.e.focus({ preventScroll: true }) } }
/** Without movement: everything is at once where it goes. */
const still = () => { for (const w of wins) { w.late = 0; w.hide.set(w.goal ?? 0); w.o.set(w.o.to) } if (open) { arrived(open); turn.set(.34) } draw(0) }

// ---- the hand: over a window everything waits; a press opens it; open, it is turned from anywhere but its own controls
const at = e => { const r = root.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] }, winOf = e => { const n = e.target.closest?.('.win'); return n && wins.find(w => w.e === n) }
const onBody = e => { if (!open?.p || !tool || !area) return false; const [x, y] = at(e); solids(open); return x > area.x && y > area.y && x < area.x + area.w && y < area.y + area.h && tool.solid(round((x - area.x) * area.k), round((y - area.y) * area.k)) }
let press = null, eye = null
root.addEventListener('pointerdown', e => {
  if (e.button || e.target.closest('a,.hush,.shut,.scenes')) return; const [x, y] = at(e), w = winOf(e); press = { x, y, X: x, t: e.timeStamp, w, id: e.pointerId, moved: false, turns: !!open && (w === open || (!w && onBody(e))) }
  if (!open && narrow) hand = { x: e.clientX, at: e.timeStamp, d: 0, v: 0 }; if (!w && !press.turns && y > P.Y + 12) view?.ring(x, y, time, 1)
})
root.addEventListener('pointermove', e => {
  const [x, y] = at(e); if (e.pointerType === 'mouse') eye = x
  if (press) {
    if (!press.moved && Math.hypot(x - press.x, y - press.y) > 6) { press.moved = true; if (press.turns || hand) root.setPointerCapture(press.id); if (press.turns) root.classList.add('turning') } if (!press.moved) return
    if (press.turns && open) { const d = (x - press.X) * (narrow ? .0095 : .0062), h = max(8, e.timeStamp - press.t) / 1000; turn.v = clamp(turn.v + d, -2.4, 2.4); turn.d = clamp(mix(turn.d, d / h, .5), -5, 5); if (e.pointerType === 'mouse') lean.to = .2 * Math.tanh((y - press.y) / P.H * 3); if (calm) draw(0) }
    press.X = x; press.t = e.timeStamp
    if (hand) { const d = hand.x - e.clientX, s = max(1, e.timeStamp - hand.at) / 1000; hand.v = mix(hand.v, d / s, .4); hand.d += d; hand.x = e.clientX; hand.at = e.timeStamp; if (calm) { glide(0); draw(0) } } return
  }
  if (e.pointerType !== 'mouse') return; const w = winOf(e); if (alone) alone.touched = !!w && w === open; if (open) { for (const o of wins) o.rise.to = o === w && o !== open ? 1 : 0 } else if (w !== over) hover(w && w.out > .5 ? w : null)
})
const hover = w => { over = w ?? null; for (const o of wins) { o.duck.to = over && o !== over ? 1 : 0; o.rise.to = o === over ? 1 : 0 } if (over) { rest = min(rest, 1.6); if (!calm) for (const k of [.1, .9]) view?.ring(over.x + over.shape[0] * over.s * k, over.foot + 4, time, .45) } if (calm) draw(0) }
const lift = e => { if (!press) return; const p = press; press = null; root.classList.remove('turning'); lean.to = 0; if (hand) { push = p.moved && e.timeStamp - hand.at < 80 ? clamp(hand.v, -1400, 1400) : 0; hand = null } if (p.moved) { if (e.timeStamp - p.t > 90) turn.d = 0; return } if (e.type === 'pointercancel') return; if (!open) { if (p.w) choose(p.w) } else if (p.w && p.w !== open) swap(p.w); else if (!p.w && !p.turns) shut() }
for (const n of ['pointerup', 'pointercancel']) root.addEventListener(n, lift); root.addEventListener('pointerleave', () => { eye = null; if (alone) alone.touched = false; if (!press && !open) hover(null) })
for (const w of wins) { w.b.addEventListener('click', e => { if (e.detail) return; w.keyed = true; open ? swap(w) : choose(w) }); w.b.addEventListener('focus', () => { if (!open && w.b.matches(':focus-visible')) hover(w) }); w.b.addEventListener('blur', () => { if (!open) hover(null) }) }
const close = $('.shut'); close.addEventListener('click', () => shut())
document.addEventListener('keydown', e => { if (!open || e.defaultPrevented) return; if (e.key === 'Escape') return shut(); const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (d && open.e.contains(document.activeElement)) { if (calm) { turn.set(clamp(turn.v + d * .3, -1, 1)); draw(0) } else turn.d = clamp(turn.d + d * 4.2, -6, 6); e.preventDefault() } })
// ---- the scenes, under the scene: a dot for each, and one step before or after
const step = d => { const n = SCORE.length, k = wish ?? scene; to(SCORE[(SCORE.indexOf(k) + d + n) % n], true) }
scenes.addEventListener('click', e => { const b = e.target.closest('button'); if (!b) return; b.dataset.k !== undefined ? to(b.dataset.k, true) : step(b === scenes.firstElementChild ? -1 : 1) })
scenes.addEventListener('keydown', e => { const d = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key]; if (!d || !e.target.closest('.dots')) return; e.preventDefault(); step(d); dotsOf.find(b => b.tabIndex === 0)?.focus() })
// (For the keyboard: what moves by itself can be stopped.)
let hushed = false; $('.hush').addEventListener('click', e => { hushed = !hushed; e.target.textContent = hushed ? 'Relancer l’animation' : 'Arrêter l’animation' })

/** The thermostat turns by itself, on all its screens at once: the water cools and warms with it. */
let warm = 0, way = 1; const live = s => {
  const all = wins.filter(w => w.pane.id === 'heat' && w.shape[6]); for (const w of all) { const c = w.pane.handle.glow; if (c !== w.hue) { w.pane.e.style.background = w.hue = c; w.fresh = 1 } }
  if (!all.length || hushed || moving || open || over || (warm += s) < (narrow ? .3 : .17)) return; warm = 0; degrees += way; if (degrees <= -8) way = 1; else if (degrees >= 7) way = -1; for (const w of all) twist(w.pane.s, way)
}

// ---- the picture
const LAMPS = [[.045, 9, .9, .9], [.118, 15, .75, .5], [.332, 7, 1, .75], [.655, 11, .2, .55], [.742, 8, .95, 1], [.872, 13, .85, .6], [.958, 7, .1, .5]], light = c => /^#/.test(c) ? [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255) : [1, .55, .42], glowOf = w => { const f = w.big ?? w.pane; return light(f.handle.glow ?? f.app.glow) }, CUT = { x: 0, y: 0, x2: 0, y2: 0 }
const cam = spring(0, 7), quiet = spring(1, 14); let time = 40, count = 0, seen = true, printed = 0
const shape4 = w => { const r = w.shape[3]; return [r, r, min(r, 8), min(r, 8)] }
/** The part of the picture where the device is: its canvas is no larger. */
const frame = w => { const { W, H } = P, r = w.p.box, all = w.slide !== undefined, x = all ? 0 : max(0, r.x), y = max(0, r.y), R = { x, y, w: (all ? W : min(W, r.x + r.w)) - x, h: min(H, r.y + r.h) - y }; if (!area || R.x < area.x || R.y < area.y || R.x + R.w > area.x + area.w || R.y + R.h > area.y + area.h) { const k = min(2, devicePixelRatio || 1), g = 40, X = max(0, Math.floor(R.x - g)), y0 = max(0, Math.floor(R.y - g)); area = { x: X, y: y0, w: min(W, Math.ceil(R.x + R.w + g)) - X, h: min(H, Math.ceil(R.y + R.h + g)) - y0, k }; solid.style.cssText = `display:block;left:${area.x}px;top:${area.y}px;width:${area.w}px;height:${area.h}px`; solid.width = round(area.w * k); solid.height = round(area.h * k) } return area }
const bright = w => glowOf(w).map(v => v ** 2.2), solids = w => { if (!tools()) return; const R = frame(w); tool.draw(w.p.parts, { ...w.p.view(R), glow: bright(w) }, [0, 0, solid.width, solid.height]) }
const below = (w, x, q) => { if (!tools()) return; const R = frame(w), top = w.now.foot - 60, tall = min(P.H - top, R.h), a = round(R.w * q), b = round(tall * q); if (b < 2) return; tool.page(w.i, w.picture, printed); tool.draw(w.p.parts, { ...w.p.view({ x: R.x, y: top, w: R.w, h: tall }, true), glow: bright(w), dim: .84 }, [0, 0, a, b]); x.setTransform(1, 0, 0, 1, 0, 0); x.drawImage(solid, 0, solid.height - b, a, b, R.x * q, top * q, a, b) }
const draw = s => {
  const { W, H, S, Y, low } = P, busy = wins.find(w => w.p || w.o.v > 0 || w.o.to), f = open ? 1 : 0; time += s
  cam.to = open || over ? cam.to : eye !== null ? -(eye / W - .5) * 30 * S : narrow || calm ? 0 : sin(time * .36) * 11 * S; cam.step(s); quiet.to = over || open ? 0 : 1; quiet.step(s); lean.step(s)
  if (pin !== null) turn.set(pin); else if (!(press?.moved && press.turns)) { if (!calm) turn.to = open ? sin((time - held) * .75) * .4 : 0; if (!calm || !open) turn.step(s) }
  for (const w of wins) {
    if (w.goal !== undefined && w.hide.to !== w.goal && (w.late -= s) <= 0) w.hide.to = w.goal; w.hide.step(s * quick); w.duck.step(s); w.rise.step(s); w.o.step(queued ? s * 1.5 : s)
    const { s: k, foot, shape: [a, b, near] } = w, o = clamp(w.o.v, 0, 1), sunk = 1 - (1 - w.dip) * (1 - clamp(w.hide.v, 0, 1)) * (1 - .055 * clamp(w.duck.v, 0, 1)), under = (calm ? 5 : 5 + 1.5 * sin(time * 1.15 + w.i * 1.9) * quiet.v - (3.2 + 34 * min(1, w.hide.v * 2)) * w.rise.v) * k + sunk * b * k, x = w.x + (narrow ? 0 : cam.v * (near ? 1 : .34)) * (1 - o)
    w.under = under; const was = w.out ?? 0; w.out = max(0, 1 - under / (b * k)); w.at = x
    if (!w.dev) {
      w.now = { left: x, foot, width: a * k, height: b * k, sink: under }; w.e.style.transform = `translate(${x.toFixed(2)}px,${(foot + under - b * k).toFixed(2)}px) scale(${k.toFixed(4)})`; w.e.style.clipPath = `inset(0 0 ${(under / k).toFixed(2)}px)`; w.e.style.visibility = w.out < .01 || x > W || x + a * k < 0 ? 'hidden' : ''
      if (s && x < W && x + a * k > 0) { if (was < .02 && w.out >= .02) { splash(w, .26); w.drip = 1 } else if (was > .02 && w.out <= .02) splash(w, .34) } if (w.out > .3) w.drip = max(0, w.drip - s / 1.7); w.omen = mix(w.omen, (1 - w.out) ** 1.4 * mix(.9, .5, clamp(w.hide.v, 0, 1)), 1 - Math.exp(-s * 6)); const c = glowOf(w); w.tint = w.tint?.map((v, n) => mix(v, c[n], 1 - Math.exp(-s * 4))) ?? c; continue
    }
    if (w.o.to && w.o.v > .9985 && !w.pop) { w.o.set(1); arrived(w) } if (!w.o.to && w.o.v < .006) { w.o.set(0); landed(w); w.now = { left: x, foot, width: a * k, height: b * k, sink: under }; continue }
    const d = w.dev, base = mix(foot, w.oy, o), yaw = d.yaw * ease(0, 1, o) * (1 - ease(.86, 1, o)) + d.swing * sin(PI * o ** .8) * 1.15 + given(turn.v) * ease(.5, 1, o); if (o < .9) held = time; w.dev.pitch0 ??= d.pitch ?? 0; d.pitch = w.dev.pitch0 + lean.v; w.yaw = yaw
    const mid = w.ox + (w.slide ?? 0) * (W / 2 + d.wide * w.c * .8); if (w.slide !== undefined) w.out = 1
    const p = w.p = inSpace(d, { o, x: mix(x + a * k / 2, mid, o), foot: base, eye: base - Y, sink: under * (1 - o), a: a * k, b: b * k, k0: w.k0, K: w.K, c: w.c, yaw }), [pw, ph] = d.page, m = w.pane.own && w.m.linked ? w.m.at(o, p.w, p.h) : null; if (m) w.pane.handle.grow?.(o, p.w, p.h)
    const out = w.pop ? w.pop.set(yaw, lean.v, o) : 0, R = d.screen.r * w.c / w.K, r4 = v => m ? m[v] + R * o : w.big ? mix(shape4(w)[v], R, o) : R, foot4 = p.under > .5 ? 0 : mix(0, R, ease(.3, 1, o)); w.e.classList.toggle('out', out > .004)
    w.e.style.transform = p.css; w.e.style.visibility = cos(yaw) > .03 ? '' : 'hidden'; if (w.pane.own) w.pane.e.style.borderRadius = out > .004 ? R + 'px' : ''; w.e.style.clipPath = out > .004 ? 'none' : `inset(0 ${(pw - p.w).toFixed(2)}px ${(ph - p.h + p.under).toFixed(2)}px 0 round ${[r4(0), r4(1), foot4, foot4].map(v => v.toFixed(1) + 'px').join(' ')})`; w.e.style.setProperty('--turn', sin(yaw).toFixed(3))
    if (w.big) { const cover = (s, x, y) => { const z = max(p.w / x, p.h / y); s.style.transform = `translate(${((p.w - x * z) / 2).toFixed(2)}px,${((p.h - y * z) / 2).toFixed(2)}px) scale(${z.toFixed(4)})` }; cover(w.big.s, pw, ph); cover(w.pane.s, a, b); w.big.s.style.opacity = ease(.16, .62, o).toFixed(3); w.pane.s.style.visibility = o > .62 ? 'hidden' : ''; w.pane.e.style.background = o > .62 ? 'none' : OWN[IDS.indexOf(w.pane.id)]; w.e.classList.toggle('whole', o > .62) } // (its window turns into the whole object)
    const half = max(a * k / 2 * (1 - o), d.wide * w.c / 2 * o); w.now = { left: mix(x, mid - d.wide * w.c / 2, o), foot: base, width: mix(a * k, d.wide * w.c, o), height: p.H, sink: 0, middle: p.middle, tall: p.H, W: p.W * mix(1, max(.12, abs(cos(yaw))), o), half }
  }
  const o = busy ? clamp(busy.o.v, 0, 1) : 0; for (const bed of beds) { let away = 0; if (open) { const half = open.dev.wide * open.c / 2; for (const i of bed) { const p = plants[i], [x, , k] = p.at; away = max(away, half + p.wide * k * 1.06 + 12 + (bed[0] ? x - open.ox : open.ox - x)) } } for (const i of bed) plants[i].away.to = bed[0] ? -away : away }
  plants.forEach((p, i) => { p.away.step(s); if (calm) p.away.set(p.away.to); p.style.translate = `${(p.away.v + (narrow ? 0 : cam.v * 1.7)).toFixed(2)}px ${calm ? 0 : (sin(time * .7 + (i === 4 ? 0 : i) * 2.1) * 1.4 * p.at[2]).toFixed(2)}px` })
  if (!view) return; const m = view.map, q = view.q; m.setTransform(1, 0, 0, 1, 0, 0); m.clearRect(0, 0, m.canvas.width, m.canvas.height)
  const list = [...wins].sort((a, b) => a.shape[2] - b.shape[2]), deep = wins.find(w => w.dev && w.p), here = list.filter(w => w.now.left < W && w.now.left + w.now.width > 0).map(w => { const n = w.now, thin = w === deep; return { left: n.left, width: n.width, height: n.height, foot: n.foot, out: thin ? 1 : w.out, glow: w.tint ?? glowOf(w), omen: thin ? 0 : w.omen, seed: w.i * 1.7 + 1, drip: thin ? 0 : w.drip, round: w.shape[3] * w.s, thin } })
  sea.lights(m, q, here); for (const w of list) { if (w === deep) { if (w.fresh || count % 9 === 0 || w.m?.linked) { print(w.e, w.picture, clamp(w.K * q * 1.25, .3, .9)); printed++; w.fresh = 0 } continue } if (w.e.style.visibility) continue; if (w.fresh || count % 18 === w.i * 3) { print(w.e, w.picture, clamp(w.s * q * 1.25, .3, .9)); if (w.fresh) w.fresh-- } mirror(m, q, w.picture, w.now, CUT, 1) } count++
  if (deep) { below(deep, m, q); solids(deep) } else if (area) { area = null; solid.style.display = 'none'; solid.width = solid.height = 1 }
  sea.draw(time, here)
  view.draw({ time, horizon: Y, scale: S, end: H + 2, near: 0, words: mix(max(.42, (low - Y) / 430 * 1.22), (low - Y) / 430 + .1, o), front: deep ? [deep.now.left, deep.now.left + deep.now.width, deep.now.foot - Y, o] : [0, 0, 0, 0], win: wins.flatMap(w => { const n = w.now; return w === deep ? [n.left + n.width / 2, n.middle, n.W / 2, n.tall / 2] : [n.left + n.width / 2, n.foot - n.height * w.out / 2, n.width / 2, n.height * w.out / 2] }), glow: wins.flatMap(w => [...glowOf(w), min(1, w.out * 1.5)]), lamp: LAMPS.flatMap(([X, y, warm, k]) => [X * W + cam.v * .15, y * S, warm, k]) })
}
const asked = params.get('app'); if (asked) { shown = scene = asked; hushed = true } if (params.has('rest')) hushed = true
size(); new ResizeObserver(size).observe(root); document.fonts.ready.then(size); new IntersectionObserver(l => { seen = l.at(-1).isIntersecting }).observe(root)
if (!calm && !narrow) [2, 1, 3, 0, 4, 5].forEach((i, n) => { wins[i].clock = -0; wins[i].wait = .35 + n * STEP - DOWN }) // it begins: they come up out of the water, one after the other
let last = 0; const loop = now => { const gap = now - last; if (seen && !document.hidden && gap > 14) { const s = last ? min(.05, gap / 1000) : 0; last = now; go(s); live(s); draw(s) } requestAnimationFrame(loop) }
if (!calm) requestAnimationFrame(loop)
mark(scene)
window.scene = { to, get key() { return scene }, begin, get alone() { return alone }, wins, spread, choose, swap, shut, hover, turn(v) { pin = v }, get P() { return P }, get open() { return open } }; window.done = true

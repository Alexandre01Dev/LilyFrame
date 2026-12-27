// Games and real time. One world, drawn once, stays behind the first three views; the camera goes from one to the next and never cuts:
//   top      four flights, four interfaces, one after the other, by themselves
//   in       one page over the picture, then on a computer's glass in the scene
//   value    the same world, and the lines of code that change its interface
//   over     the picture comes apart: the game, its interface, and the overlay that lies over both
// Below, on the plain ground: the engines, the two clocks, and how to write to us.
import { nav } from '../../nav/nav.js'
import { MAIL, mail } from '../../enterprise/words.js'
import { marsh, LAMPS } from './world.js'
import { FLIGHTS, clamp, mix, soft, swing } from './flights.js'
import { huds } from './huds.js'
import { inside } from './inside.js'
import { words } from './words.js'
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', t = words[lang], calm = matchMedia('(prefers-reduced-motion: reduce)').matches, main = document.querySelector('main'), { sin, min, max, PI, abs, exp } = Math
const ART = '../../home/sections/game/pc/trial-all/hud/art/', art = n => `<img src="${ART}${n}.svg" alt="">`, esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
document.title = t.page; document.querySelector('meta[name=description]').content = t.about; nav({ lang, here: 'games', root: '../../' })
/** A line of code, and the places in it where a value stands. */
const code = s => esc(s).replace(/"([^"]*)"/g, '<q>"$1"</q>').replace(/(&lt;\/?)(\w+)/g, '$1<b>$2</b>').replace(/\{(\w+)\}/g, '<var data-v="$1"></var>')

main.innerHTML = `<div class="show"><div class="stage" aria-hidden="true"><div class="rig"><div class="pane world"><canvas></canvas></div><div class="pane page"></div><div class="pane over">
  <div class="note"><div>${art('ines')}<p><b>${t.from}</b><span>${t.says}</span></p></div><ul><li class="yes">${t.reply}</li><li>${t.later}</li></ul></div>
  <div class="timer"><p>${t.timer}</p><b>04:12</b></div><dl class="stats"><dt>${t.stats}</dt>${t.rows.map(([a, b]) => `<div><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl></div>
  ${[0, 1, 2].map(i => `<i class="drop d${i}"></i>`).join('')}<svg class="arrow" viewBox="0 0 24 28"><path d="M3 2v20l5.200-4.600 3.500 8 3.900-1.700-3.500-7.800 7-.6z"/></svg>${t.layers.map((n, i) => `<b class="tag t${i}">${n}</b>`).join('')}</div><i class="shade"></i></div>
<div class="acts">
<section class="top" data-view="top"><div><h1>${t.title.join('<br>')}</h1><p>${t.lead.map(w => typeof w === 'string' ? w : `<em data-flight="${w[0]}">${w[1]}</em>`).join('')}</p><p class="ways"><a class="button main" href="${mail(t.end.subject)}">${t.talk}</a><a class="button" href="../../home/?lang=${lang}#game">${t.play}</a></p></div></section>
<section class="inside" data-view="in"><div><h2>${t.inside.title}</h2><p>${t.inside.lead}</p><ol class="lines">${t.inside.ways.map(([name, says, c]) => `<li><h3>${name}</h3><p>${says}</p><code>${code(c)}</code></li>`).join('')}</ol></div></section>
<section class="value" data-view="value"><div><h2>${t.value.title}</h2><p>${t.value.lead}</p><ol class="lines">${t.steps.map(([name, a, b]) => `<li><h3>${name}</h3><code>${code(a)}</code><code class="page">${code(b)}</code></li>`).join('')}</ol></div></section>
<section class="overlay" data-view="over"><div><h2>${t.over.title}</h2><p class="soon">${t.over.soon}</p><p>${t.over.lead}</p><p class="today">${t.over.today}</p></div></section></div></div>
<section class="engines"><div><h2>${t.engines.title}</h2><p>${t.engines.lead}</p></div><div class="five"><ol>${t.engines.rows.map(([n, k, c, s]) => `<li${s === t.over.soon ? ' class="later"' : ''}><h3>${n}<small>${k}</small></h3><code>${code(c)}</code><span>${s}</span></li>`).join('')}</ol><figure aria-hidden="true"><img src="../../home/sections/game/pc/trial-all/still.jpg" alt=""><div class="life"><div>${art('lotus')}<b>73</b></div><span><i></i></span></div></figure></div></section>
<section class="wait"><div><h2>${t.wait.title}</h2><p>${t.wait.lead}</p><p>${t.wait.less}</p></div><div class="clocks" aria-hidden="true"><canvas></canvas><b>${t.wait.game}</b><b>${t.wait.sheet}</b></div></section>
<section class="end"><h2>${t.end.title}</h2><p>${t.end.lead}</p><p class="ways"><a class="button main" href="${mail(t.end.subject)}">${t.end.write}</a><a class="link" href="${mail(t.end.subject)}">${MAIL}</a></p></section>`
const $ = s => main.querySelector(s), all = s => [...main.querySelectorAll(s)], stage = $('.stage'), rig = $('.rig'), panes = all('.pane'), page = $('.pane.page'), view = { is: 'top' }

// ---- the world and its camera
const world = await marsh($('.world canvas'), lang), made = Object.fromEntries(Object.entries(huds).map(([k, f]) => { const h = f(t); page.append(h.e); return [k, h] })), ORDER = ['adventure', 'flight', 'race', 'board'], GO = 2.5, one = inside(world, t, lang, calm), places = all('.inside .lines li')
let W = 1, H = 1, time = 0, count = 0, narrow = false, lamps = [0, 0, 0, 0, 0], want = null, scene = 'adventure', clock = 0, from = null, way = 1, room = 1, camera = null, eye = null, speed = 0, seen = true
const size = () => { W = stage.clientWidth; H = stage.clientHeight; narrow = W < 860; world.size(W, H, min(narrow ? 2 : 1.5, devicePixelRatio || 1) * (W > 1800 ? .8 : 1)); for (const e of all('.compass')) e.offsetWidth_ = e.offsetWidth || undefined; if (calm) frame(0) }
/** To the next flight: the one we leave goes on under us while we go to the other. */
const fly = name => { if (name === scene) return; from = { scene, clock, at: way < 1 ? camera : null }; scene = name; clock = 0; way = 0; for (const e of all('[data-flight]')) e.classList.toggle('now', e.dataset.flight === name) }
const hudOf = () => scene === 'still' ? 'adventure' : scene, beside_ = () => view.is === 'top' || view.is === 'in'
const frame = s => {
  time += s; clock += s; count++; const f = FLIGHTS[scene]; if (view.is === 'top' && !calm && clock > f.time) return fly(ORDER[(ORDER.indexOf(scene) + 1) % 4]), frame(0)
  way = min(1, way + s / GO); const k = soft(way), now = f.at(clock); let c = now
  if (from) { const old = from.at ?? FLIGHTS[from.scene].at(from.clock += s), far = Math.hypot(...old.eye.map((v, i) => v - now.eye[i])); c = { eye: old.eye.map((v, i) => mix(v, now.eye[i], k) + (i === 1 ? sin(k * PI) * min(14, far * .16) : 0)), turn: swing(old.turn, now.turn, k), nod: mix(old.nod, now.nod, k) - sin(k * PI) * min(.3, far * .004), zoom: mix(old.zoom, now.zoom, k) }; if (way === 1) from = null }
  // beside the words of the first view: the camera looks a little to their side, and what it follows stands in the free part
  room = calm ? +beside_() : clamp(room + (beside_() ? s : -s) / 1.6, 0, 1); const part = f => FLIGHTS[f]?.aside ?? [0, 0], A = part(scene), B = from ? part(from.scene) : A, r = narrow ? 0 : soft(room), beside = [0, 1].map(i => mix(B[i], A[i], k) * r)
  const heading = c.turn; camera = c; c = { ...c, eye: [c.eye[0] - beside[1], c.eye[1], c.eye[2]], turn: c.turn - beside[0], nod: c.nod - (narrow ? { top: .3, in: .36, value: .36, over: 0 }[view.is] : 0) }; const goal = want ?? (from && way < .5 ? lamps : f.lamps?.(clock)) ?? [1, 1, 1, 1, 1]; lamps = lamps.map((v, i) => clamp(v + clamp(goal[i] - v, -s * 1.4, s * 1.4), 0, 1)); if (calm) lamps = goal.slice()
  const pads = (way < .45 && from ? FLIGHTS[from.scene] : f).pads(way < .45 && from ? from.clock : clock, time)
  if (s && scene === 'race' && way > .4 && count % 9 === 0) { const p = pads[count / 9 % 5 | 0]; world.ring(p.x - 1, p.z, .5) }
  if (s && eye) speed = mix(speed, Math.hypot(...c.eye.map((v, i) => v - eye[i])) / s * 3.6, .12); eye = c.eye; world.eye = c.eye; world.step(s); if (view.is === 'in') { want = one.lamps; const n = one.k > .5 ? 1 : 0; places.forEach((e, i) => e.classList.toggle('now', calm || i === n)) } world.draw({ ...c, lamps, pads }); one.step(s, view.is === 'in' && (way > .5 || calm), lamps, W, H, narrow)
  const on = calm || (way > .62 && (view.is !== 'top' || clock < f.time - .25)), id = hudOf(), hud = made[id]; for (const n in made) if (made[n].on !== (on && n === id)) { made[n].on = on && n === id; made[n].e.classList.toggle('on', made[n].on) }
  if (hud) hud.draw({ scene, t: clock, W, H, narrow, spot: world.spot, ground: (x, y) => world.ground(x, y), eye: c.eye, turn: heading, nod: c.nod, speed, lamps, pads, tick: calm || count % 8 === 0 })
}

// ---- the picture comes apart
const spring = (v, stiff, slow = 2 * Math.sqrt(stiff)) => ({ v, to: v, d: 0, step(h) { this.d += ((this.to - this.v) * stiff - this.d * slow) * h; this.v += this.d * h }, set(x) { this.v = this.to = x; this.d = 0 } })
const apart = spring(0, 14), turn = spring(0, 30, 5.2), lean = spring(0, 40), given = v => .5 * Math.tanh(v / .5)
const POSE = { k: .44, x: .15, y: .03, turn: -34, gap: 240 }, GAP = () => narrow ? 110 : POSE.gap
const pose = s => {
  apart.to = view.is === 'over' ? 1 : 0; if (calm) apart.set(apart.to); else apart.step(s); if (!press) { turn.to = view.is === 'over' && !calm ? .12 * sin(time * .55) : 0; turn.step(s); lean.step(s) }
  const p = clamp(apart.v, 0, 1.05); if (p < .002) { if (rig.flat) return; rig.flat = true; rig.style.transform = ''; for (const e of panes) e.style.transform = ''; rig.classList.remove('apart'); return } rig.flat = false; rig.classList.add('apart')
  const k = narrow ? .47 : POSE.k, gap = GAP() * p; rig.style.setProperty('--p', p.toFixed(3)); rig.style.setProperty('--gap', GAP() + 'px'); rig.style.transform = `translate(${(narrow ? W * .02 * p : W * POSE.x * p).toFixed(1)}px,${((narrow ? -H * .13 : H * POSE.y) * p).toFixed(1)}px) scale(${mix(1, k, p).toFixed(4)}) rotateX(${((9 + lean.v * 60) * p).toFixed(2)}deg) rotateY(${((POSE.turn + given(turn.v) * 57) * p).toFixed(2)}deg) translateZ(${(-gap).toFixed(1)}px)`
  panes.forEach((e, i) => { e.style.transform = `translateZ(${(gap * i).toFixed(1)}px)` })
}
let press = null; rig.addEventListener('pointerdown', e => { if (view.is === 'over' && !e.button) press = { x: e.clientX, y: e.clientY, id: e.pointerId } })
addEventListener('pointermove', e => { if (!press) return; const d = (e.clientX - press.x) * .0052; if (!press.on && abs(e.clientX - press.x) < 6) return; if (!press.on) { press.on = true; rig.setPointerCapture(press.id); stage.classList.add('held') } turn.v = clamp(turn.v + d, -1.6, 1.6); turn.d = 0; if (e.pointerType === 'mouse') lean.v = .1 * Math.tanh(-(e.clientY - press.y) / H * 3); press.x = e.clientX })
for (const n of ['pointerup', 'pointercancel']) addEventListener(n, () => { press = null; stage.classList.remove('held') })

// ---- the lines that change the page
const V = { health: 100, lamps: 0, accent: '#FFCF5C', v: 73 }, lines = all('.value .lines li'), life = made.adventure, ACCENTS = ['#F78BB6', '#7FD6FF', '#FFCF5C']
const put = (k, v) => { V[k] = v; for (const e of all(`.show [data-v=${k}]`)) e.textContent = v; if (k === 'accent') page.style.setProperty('--accent', v) }
for (const k of ['health', 'lamps', 'accent']) put(k, V[k])
let step = -1, since = 0, painted = 0; const LAST = [4.4, 3.8, 5.2, 3.6]
const type = (li, k) => { const c = li.querySelector('code'); c.style.setProperty('--w', k); c.classList.toggle('typing', k < 1) }
const play = s => {
  if (view.is !== 'value') { if (step >= 0) { step = -1; want = null; lines.forEach(l => { l.classList.remove('now'); type(l, 1) }); life.health = 100; life.oranges = 3; put('health', 100); put('lamps', 0); put('accent', '#FFCF5C'); page.classList.remove('press', 'low') } return }
  if (calm) { if (step !== 9) { step = 9; want = [1, 1, 1, 1, 1]; put('health', 35); life.health = 35; put('lamps', 5) } return }
  since += s; if (step < 0 || since > LAST[step]) { step = (step + 1) % 4; since = 0; if (!step) { want = [0, 0, 0, 0, 0]; put('lamps', 0); put('health', 100); life.health = 100; life.oranges = 3 } lines.forEach((l, i) => l.classList.toggle('now', i === step)) }
  type(lines[step], clamp(since / .9, 0, 1)); const a = since - 1.05, glide = to => { life.health = abs(to - life.health) < .4 ? to : mix(life.health, to, 1 - exp(-s * 5)) }
  if (step === 0 && a > 0) { if (V.health !== 35) { put('health', 35); page.classList.add('low') } glide(35) }
  if (step === 1) { page.classList.toggle('press', a > .55 && a < .95); if (a > .8 && V.health !== 65) { put('health', 65); life.oranges = 2; page.classList.remove('low') } if (a > .8) glide(65) }
  if (step === 2) { const n = clamp(Math.floor(a / .6) + 1, 0, 5); want = [0, 4, 1, 2, 3].map(r => +(r < n)).map((v, i) => [0, 1, 2, 3, 4].indexOf(i) >= 0 ? v : 0); if (a > 0 && V.lamps !== n) put('lamps', n) }
  if (step === 3 && a > 0 && painted !== 1) { painted = 1; put('accent', ACCENTS[(ACCENTS.indexOf(V.accent) + 1) % 3]) } if (step !== 3) painted = 0
}

// ---- the overlay: a click beside a message goes through it, a click on it stays
const arrow = $('.arrow'), drops = all('.drop'), note = $('.note'); let beat = 0, fell = 0
const through = s => {
  if (view.is !== 'over' || calm) { beat = 0; fell = 0; note.classList.remove('sent', 'down'); return } beat += s; const b = beat % 9, water = world.spot([32.5, .1, 25]), A = water ? [clamp(water[0], .3, .7) * W, clamp(water[1], .3, .72) * H] : [W * .5, H * .5], r = note.querySelector('.yes'), B = [note.offsetLeft + r.offsetLeft + r.offsetWidth * .6, note.offsetTop + r.offsetTop + r.offsetHeight * .6], S = [W * .3, H * .78]
  const p = b < 1.6 ? [S, A, soft((b - .5) / 1.1)] : b < 5 ? [A, B, soft((b - 3.6) / 1.1)] : [B, S, soft((b - 7) / 1.4)], x = mix(p[0][0], p[1][0], p[2]), y = mix(p[0][1], p[1][1], p[2]), down = (b > 1.75 && b < 1.95) || (b > 4.95 && b < 5.15)
  arrow.style.transform = `translate3d(${x.toFixed(1)}px,${y.toFixed(1)}px,${(GAP() * 2 * clamp(apart.v, 0, 1) + 26 - (down ? 24 : 0)).toFixed(1)}px)`
  if (b > 1.8 && b < 2.4 && fell !== 1) { fell = 1; drops.forEach((d, i) => { d.style.left = A[0] + 'px'; d.style.top = A[1] + 'px'; d.style.setProperty('--z', (2 - i) * GAP() + 'px'); d.classList.remove('go'); void d.offsetWidth; d.classList.add('go') }); setTimeout(() => { if (water) world.ring(32.5, 25, 2.4) }, 420) }
  note.classList.toggle('down', b > 4.95 && b < 5.15); note.classList.toggle('sent', b > 5.15 && b < 8.4); if (b < 1) fell = 0
}

// ---- the engines: one value, in five lines and on one page
const five = $('.five'), fig = $('.five figure'); let shownAt = false, wait5 = 0, n5 = 0
const VALUES = [73, 35, 100, 58], line5 = s => { if (!shownAt || calm) return; wait5 += s; if (wait5 > 2.2) { wait5 = 0; n5++; set5(VALUES[n5 % 4]) } }, set5 = v => { for (const e of five.querySelectorAll('[data-v=v]')) { e.textContent = v; e.classList.remove('new'); void e.offsetWidth; e.classList.add('new') } fig.querySelector('b').textContent = v; fig.querySelector('span i').style.transform = `scaleX(${v / 100})` }
set5(73)

// ---- the two clocks: the pictures of the game come at an even pace; each shows the last page that was ready
const clocks = $('.clocks'), ink = clocks.querySelector('canvas'), x2 = ink.getContext('2d'), photo = Object.assign(new Image, { src: '../../home/sections/game/pc/trial-all/still.jpg', onload: () => drawClocks() }); let ticking = false, flow = 0
const LONG = [1.3, 1.5, 3.6, 1.2, 1.7, 1.4, 2.7, 1.3, 1.6, 1.4], SUM = LONG.reduce((a, b) => a + b), LIFE = [100, 92, 85, 64, 58, 41, 35, 60, 72, 88]
const drawClocks = () => {
  const w = clocks.clientWidth, h = clocks.clientHeight, dots = min(2, devicePixelRatio || 1), small = w < 700; if (ink.width !== Math.round(w * dots) || ink.height !== Math.round(h * dots)) { ink.width = Math.round(w * dots); ink.height = Math.round(h * dots) } x2.setTransform(dots, 0, 0, dots, 0, 0); x2.clearRect(0, 0, w, h)
  const u = small ? 96 : 150, tall = u * .58, y1 = 38, y2 = h - 62, now = w - (small ? 26 : 60), box = (x, y, a, b, r) => { x2.beginPath(); x2.roundRect(x, y, a, b, r) }, say = (v, x, y, size) => { x2.font = `500 ${size}px Fira, sans-serif`; x2.textBaseline = 'middle'; x2.fillText(v, x, y) }, ends = []
  let a = (Math.floor((flow - now / u) / SUM) - 1) * SUM; for (let n = Math.round(a / SUM) * LONG.length; a < flow + 1; n++) {
    const i = (n % 10 + 10) % 10, b = a + LONG[i], X = now + (a - flow) * u, done = clamp((flow - a) / LONG[i], 0, 1), wide = LONG[i] * u - 8; ends.push([b, i])
    if (X + wide > -20 && X < now) { x2.save(); box(X, y2, wide * done, 50, 12); x2.clip(); x2.fillStyle = done < 1 ? '#D9CDB0' : '#FFF3D6'; x2.fillRect(X, y2, wide, 50); x2.fillStyle = '#2C2012'; say(LIFE[i], X + 16, y2 + 26, 22); x2.fillStyle = '#E4D3AA'; box(X + 64, y2 + 20, max(0, wide - 82), 11, 5); x2.fill(); x2.fillStyle = '#FF7E6B'; box(X + 64, y2 + 20, max(0, (wide - 82) * LIFE[i] / 100), 11, 5); x2.fill(); x2.restore() } a = b
  }
  for (let n = Math.floor(flow); n > flow - now / u - 1; n--) {
    const X = now + (n - flow) * u - u + 8, last = ends.filter(([b]) => b <= n).at(-1); if (!last) continue; const L = now + (last[0] - flow) * u - 14, wide = u - 10, shift = (((n * 7) % 60 + 60) % 60) / 60
    if (n - last[0] < 1) { x2.strokeStyle = '#FFCF5C'; x2.lineWidth = 2; const T = X + wide / 2; x2.beginPath(); x2.moveTo(L, y2); x2.bezierCurveTo(L, y2 - 44, T, y1 + tall + 50, T, y1 + tall + 4); x2.stroke(); x2.fillStyle = '#FFCF5C'; x2.beginPath(); x2.arc(L, y2, 4, 0, 7); x2.fill() }
    x2.save(); box(X, y1, wide, tall, 10); x2.clip(); if (photo.naturalWidth) { const s = photo.naturalWidth * .62; x2.drawImage(photo, photo.naturalWidth * (.08 + .22 * shift), photo.naturalHeight * .16, s, s * tall / wide, X, y1, wide, tall) } else { x2.fillStyle = '#17414A'; x2.fillRect(X, y1, wide, tall) }
    x2.fillStyle = '#FFF3D6'; box(X + 8, y1 + tall - 34, 46, 26, 8); x2.fill(); x2.fillStyle = '#2C2012'; x2.textAlign = 'center'; say(LIFE[last[1]], X + 31, y1 + tall - 20, 17); x2.textAlign = 'left'; x2.restore()
  }
}

// ---- what is in sight, and the time
const look = new IntersectionObserver(l => { for (const e of l) e.target.share = e.intersectionRatio; const best = all('[data-view]').reduce((a, b) => (b.share ?? 0) > (a.share ?? 0) ? b : a); const is = best.dataset.view; if (is === view.is || !best.share) return; view.is = is; stage.dataset.view = is; if (is === 'top') { want = null; if (!calm) fly('adventure') } else fly(is === 'in' ? 'desk' : 'still'); if (is === 'in') one.begin(); if (is === 'over') want = [1, 1, 1, 1, 1]; if (calm) { way = 1; from = null; if (is === 'top') { scene = 'adventure'; clock = 9.4 } frame(0); play(0); pose(0); frame(0) } }, { threshold: [0, .2, .4, .5, .6, .8, 1] }); for (const e of all('[data-view]')) look.observe(e)
new IntersectionObserver(l => { seen = l.at(-1).isIntersecting }).observe(stage); new IntersectionObserver(l => { shownAt = l.at(-1).isIntersecting }, { threshold: .4 }).observe(five); new IntersectionObserver(l => { ticking = l.at(-1).isIntersecting }).observe(clocks)
stage.dataset.view = 'top'; $('[data-flight=adventure]').classList.add('now'); if (calm) { clock = 9.4; flow = 12.6 } size(); new ResizeObserver(size).observe(stage); drawClocks(); new ResizeObserver(drawClocks).observe(clocks)
let last = 0; const loop = now => { const gap = now - last; if (!document.hidden && gap > 14) { const s = last ? min(.05, gap / 1000) : 0; last = now; if (seen) { play(s); frame(s); pose(s); through(s) } line5(s); if (ticking) { flow += s * .95; drawClocks() } } requestAnimationFrame(loop) }
if (calm) { const again = () => { frame(0); if (!world.picture.set) setTimeout(again, 120); else setTimeout(() => frame(0), 700) }; again() } else requestAnimationFrame(loop)
window.gaming = { POSE, fly, view, get scene() { return scene }, skip(v) { clock = v; way = 1; from = null } }; window.done = true

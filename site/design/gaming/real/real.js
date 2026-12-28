// The game of the page above, alone in a window, to play it and to measure it in LilyFrame: WebGL 2 for the world, HTML and CSS for the interface.
//   bash site/design/gaming/real/open.sh "design/gaming/window.html?lang=fr" 980x612
// Three flights, one after the other, without end, until one plays: the button, or a click on the picture. (`&play`: at once.)
import { marsh } from '../world.js'
import { FLIGHTS, PHONE, clamp, mix, soft, swing } from '../flights.js'
import { huds } from '../huds.js'
import { yours } from '../yours.js'
import { words } from '../words.js'
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', { sin, min, PI } = Math, GO = 2.5
/** [the flight, the moment of it where we arrive, how long it is held] */
const TOUR = [['adventure', 4.6, 19.6], ['flight', .6, 8.4], ['race', .2, 7.6]], LENGTH = TOUR.reduce((a, [, , s]) => a + s, 0)
const screen_ = document.querySelector('.screen'), page = document.querySelector('.page'), canvas = document.querySelector('canvas'), button = document.querySelector('.start'), world = await marsh(canvas, lang), calm = matchMedia('(prefers-reduced-motion: reduce)').matches
const made = Object.fromEntries(TOUR.map(([k]) => { const h = huds[k](words[lang]); page.append(h.e); return [k, h] }))
const me = yours({ world, t: words[lang], lang, calm, page, canvas, rig: screen_, loose: true, leave: () => leave() }); let W = 1, H = 1, shown = null, eye = null, speed = 0, lamps = [0, 0, 0, 0, 0], count = 0
const size = () => { W = innerWidth; H = innerHeight; world.size(W, H, min(2, devicePixelRatio || 1)) }; size(); addEventListener('resize', size)

/** Where the tour is at `t`: the flight, its own time, the one before it, and how far we are from one to the other. */
const place = t => { t = ((t % LENGTH) + LENGTH) % LENGTH; let i = 0; while (t >= TOUR[i][2]) t -= TOUR[i++][2]; const [name, at] = TOUR[i], [old, was, held] = TOUR[(i + TOUR.length - 1) % TOUR.length]; return { name, clock: at + t, old, before: was + held + t, way: min(1, t / GO), rest: TOUR[i][2] - t } }
const draw = (t, s) => {
  const p = place(t), k = soft(p.way), f = FLIGHTS[p.name], now = f.at(p.clock), old = FLIGHTS[p.old].at(p.before), far = Math.hypot(...old.eye.map((v, i) => v - now.eye[i]))
  const c = p.way === 1 ? now : { eye: old.eye.map((v, i) => mix(v, now.eye[i], k) + (i === 1 ? sin(k * PI) * min(14, far * .16) : 0)), turn: swing(old.turn, now.turn, k), nod: mix(old.nod, now.nod, k) - sin(k * PI) * min(.3, far * .004), zoom: mix(old.zoom, now.zoom, k) }
  const early = p.way < .45, pads = early ? FLIGHTS[p.old].pads(p.before, t) : f.pads(p.clock, t), goal = early ? FLIGHTS[p.old].lamps(p.before) : f.lamps(p.clock); lamps = lamps.map((v, i) => v + clamp(goal[i] - v, -s * 1.4, s * 1.4)); count++
  if (s && p.name === 'race' && p.way > .4 && count % 18 === 0) { const q = pads[count / 18 % 5 | 0]; world.ring(q.x - 1, q.z, .5) }
  if (s && eye) speed = mix(speed, Math.hypot(...c.eye.map((v, i) => v - eye[i])) / s * 3.6, .06); eye = world.eye = c.eye; world.step(s); if (p.name === 'adventure' && p.clock > 5) me.pocket(); made.adventure.e.classList.toggle('reads', me.glance(s, c, p.name === 'adventure' && p.clock > PHONE[0] && p.clock < PHONE[1])); world.draw({ ...c, lamps, pads }); shown = { ...c, lamps, pads }
  for (const n in made) { const on = n === p.name && p.way > .62 && p.rest > .25; if (made[n].on !== on) { made[n].on = on; made[n].e.classList.toggle('on', on) } }
  made[p.name].draw({ scene: p.name, t: p.clock, W, H, narrow: false, spot: world.spot, ground: (x, y) => world.ground(x, y), eye: c.eye, turn: c.turn, nod: c.nod, speed, lamps, pads, tick: count % 16 === 0 })
}
let t = -3, last = 0
// ---- in, and out again
const begin = () => { if (me.on) return; if (!shown) draw(t, 0); for (const n in made) { made[n].on = false; made[n].e.classList.remove('on') } me.start(shown); screen_.classList.add('playing') }
const leave = () => { if (!me.on) return; lamps = me.stop().lamps; screen_.classList.remove('playing'); eye = null; button.focus({ preventScroll: true }); if (!calm) canvas.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 600 }) }
button.textContent = words[lang].play; button.addEventListener('click', begin); let down = null; canvas.addEventListener('pointerdown', e => { down = me.on ? null : [e.clientX, e.clientY] }); canvas.addEventListener('pointerup', e => { if (down && Math.hypot(e.clientX - down[0], e.clientY - down[1]) < 6) begin(); down = null })
const loop = now => { const s = last ? min(.05, (now - last) / 1000) : 0; last = now; if (me.on) me.step(s, W, H, false); else { t += s; draw(t, s) } requestAnimationFrame(loop) }; requestAnimationFrame(loop)
if (/[?&]play\b/.test(location.search)) begin()
window.real = { me, begin, leave }

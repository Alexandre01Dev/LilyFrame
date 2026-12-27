// The game of the page above, alone in a window, to see and to measure it in LilyFrame: WebGL 2 for the world, HTML and CSS for the interface.
//   bash site/design/gaming/real/open.sh "design/gaming/window.html?lang=fr" 980x612
// Three flights, one after the other, without end.
import { marsh } from '../world.js'
import { FLIGHTS, clamp, mix, soft, swing } from '../flights.js'
import { huds } from '../huds.js'
import { words } from '../words.js'
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', { sin, min, PI } = Math, GO = 2.5
/** [the flight, the moment of it where we arrive, how long it is held] */
const TOUR = [['adventure', 4.6, 11.4], ['flight', .6, 8.4], ['race', .2, 7.6]], LENGTH = TOUR.reduce((a, [, , s]) => a + s, 0)
const page = document.querySelector('.page'), world = await marsh(document.querySelector('canvas'), lang)
const made = Object.fromEntries(TOUR.map(([k]) => { const h = huds[k](words[lang]); page.append(h.e); return [k, h] }))
let W = 1, H = 1, eye = null, speed = 0, lamps = [0, 0, 0, 0, 0], count = 0
const size = () => { W = innerWidth; H = innerHeight; world.size(W, H, min(2, devicePixelRatio || 1)) }; size(); addEventListener('resize', size)

/** Where the tour is at `t`: the flight, its own time, the one before it, and how far we are from one to the other. */
const place = t => { t = ((t % LENGTH) + LENGTH) % LENGTH; let i = 0; while (t >= TOUR[i][2]) t -= TOUR[i++][2]; const [name, at] = TOUR[i], [old, was, held] = TOUR[(i + TOUR.length - 1) % TOUR.length]; return { name, clock: at + t, old, before: was + held + t, way: min(1, t / GO), rest: TOUR[i][2] - t } }
const draw = (t, s) => {
  const p = place(t), k = soft(p.way), f = FLIGHTS[p.name], now = f.at(p.clock), old = FLIGHTS[p.old].at(p.before), far = Math.hypot(...old.eye.map((v, i) => v - now.eye[i]))
  const c = p.way === 1 ? now : { eye: old.eye.map((v, i) => mix(v, now.eye[i], k) + (i === 1 ? sin(k * PI) * min(14, far * .16) : 0)), turn: swing(old.turn, now.turn, k), nod: mix(old.nod, now.nod, k) - sin(k * PI) * min(.3, far * .004), zoom: mix(old.zoom, now.zoom, k) }
  const early = p.way < .45, pads = early ? FLIGHTS[p.old].pads(p.before, t) : f.pads(p.clock, t), goal = early ? FLIGHTS[p.old].lamps(p.before) : f.lamps(p.clock); lamps = lamps.map((v, i) => v + clamp(goal[i] - v, -s * 1.4, s * 1.4)); count++
  if (s && p.name === 'race' && p.way > .4 && count % 18 === 0) { const q = pads[count / 18 % 5 | 0]; world.ring(q.x - 1, q.z, .5) }
  if (s && eye) speed = mix(speed, Math.hypot(...c.eye.map((v, i) => v - eye[i])) / s * 3.6, .06); eye = world.eye = c.eye; world.step(s); world.draw({ ...c, lamps, pads })
  for (const n in made) { const on = n === p.name && p.way > .62 && p.rest > .25; if (made[n].on !== on) { made[n].on = on; made[n].e.classList.toggle('on', on) } }
  made[p.name].draw({ scene: p.name, t: p.clock, W, H, narrow: false, spot: world.spot, ground: (x, y) => world.ground(x, y), eye: c.eye, turn: c.turn, nod: c.nod, speed, lamps, pads, tick: count % 16 === 0 })
}
let t = -3, last = 0
const loop = now => { const s = last ? min(.05, (now - last) / 1000) : 0; last = now; t += s; draw(t, s); requestAnimationFrame(loop) }; requestAnimationFrame(loop)

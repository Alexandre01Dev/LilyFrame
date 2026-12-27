// Five Lamps in a window of its own: hud.html?play. The page of the interface stays as it is; the world comes under it, on a canvas, and the game
// gives it its values. No frame between them, so it opens the same in a browser and in FrogLight, LilyFrame's window:
//   bash site/design/gaming/real/open.sh "home/sections/game/pc/frogs/hud/hud.html?play&lang=fr" 1280x800
// Arrows or WASD to walk, the mouse held to look around, Space to jump, E to act, 1 to 5 for the bag, F and G to answer.
import { build } from './world.js'
import { Picture } from './picture.js'
import { Play } from './play.js'
import { strings } from './strings.js'
const q = new URLSearchParams(location.search), t = (strings[q.get('lang')] ?? strings.en).game, page = window.program, { min, max, abs, sqrt } = Math
const canvas = document.createElement('canvas'); canvas.style.cssText = 'position:fixed;left:0;top:0;width:100%;height:100%;display:block'; document.documentElement.style.background = '#0A232B'; document.body.prepend(canvas)
// (LilyFrame draws a backdrop-filter outside a piece that is turned in space, up to the box around it: site/design/GAPS.md, point 22. Here the rim is plain.)
document.head.append(Object.assign(document.createElement('style'), { textContent: '.glass{backdrop-filter:none;border-color:#FFFFFF59}' }))
/** Long work, a few milliseconds at a time, so that the window answers meanwhile. */
const slowly = work => new Promise(done => { const some = () => { const end = performance.now() + 9; let r; do r = work.next(); while (!r.done && performance.now() < end); if (r.done) done(r.value); else setTimeout(some, 1) }; some() })
const world = await slowly(build({})), picture = new Picture(canvas, world); await new Promise(r => setTimeout(r, 20))
page.set('task', t.task); page.set('until', t.until)
const play = new Play(world, page, t); page.define('answer', (what, n) => play.answer(what, n)); page.define('again', () => play.begin())
play.alone = false; play.begin(); play.heading = play.turn // (it is yours at once)

// ---- the hands
const LETTERS = { KeyF: 0, KeyG: 1 }
addEventListener('keydown', e => {
  if (e.metaKey || e.ctrlKey || e.altKey) return; if (/^(Arrow|Space)/.test(e.code)) e.preventDefault(); play.keys.add(e.code); if (e.repeat) return
  if (e.code === 'Space') play.jump(); else if (e.code === 'KeyE' || e.code === 'Enter') { if (play.over && play.over.t > 1.2) play.begin(); else play.act() } else if (e.code in LETTERS) page.call('pick', LETTERS[e.code]); else if (/^Digit[1-5]$/.test(e.code)) play.take(+e.code[5] - 1)
})
addEventListener('keyup', e => play.keys.delete(e.code)); addEventListener('blur', () => play.keys.clear())
let held = null; canvas.addEventListener('pointerdown', e => { held = { x: e.clientX, y: e.clientY, far: 0 } })
addEventListener('pointermove', e => { if (!held) return; const dx = e.clientX - held.x, dy = e.clientY - held.y; play.heading += dx * .0042; play.look = max(-1.2, min(1.2, play.look - dy * .0042)); held.far += abs(dx) + abs(dy); held.x = e.clientX; held.y = e.clientY })
addEventListener('pointerup', () => { if (held && held.far < 6) play.act(); held = null })

// ---- time
const fit = () => { const w = innerWidth, h = innerHeight; picture.size(w, h, min(2, devicePixelRatio || 1, sqrt(1.6e6 / (w * h)))) }; addEventListener('resize', fit); play.step(1 / 60); fit()
let last = 0; const loop = now => { const dt = min(.05, last ? (now - last) / 1000 : 0); last = now; play.step(dt); if (play.again) { play.again = false; play.begin(); play.step(.001) } picture.draw(play); requestAnimationFrame(loop) }; requestAnimationFrame(loop)
await slowly(world.lighten()); picture.relight()

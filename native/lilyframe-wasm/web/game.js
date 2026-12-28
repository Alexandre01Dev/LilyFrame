// Five Lamps with its HUD drawn by LilyFrame, compiled to WebAssembly: the browser gives the canvas, WebGL 2 and the input. There
// is no element of the HUD in this document: its page is laid out and painted in the engine's memory, and shown as a texture.
// ?lang=fr, ?wasm=<file>, ?stats, ?still (the game does not go on: only the HUD's own changes are drawn), ?whole (the HUD in one
// picture, tilted by the engine and not by WebGL).
// Arrows or WASD to walk; a press takes the mouse, which looks around, and Escape gives it back; Space to jump, E or a press to act, 1
// to 5 or the wheel for the bag, F and G to answer.
import { engine, over } from './lilyframe.js'
import { World } from './dom.js'
import logic from './hud/hud.js'
const FROGS = '../site/home/sections/game/pc/frogs/', HUD = 'home/sections/game/pc/frogs/hud/', FONT = 'home/fonts/FiraSans-Medium.woff2'
const [{ build }, { Picture }, { Play }, { strings }] = await Promise.all(['world', 'picture', 'play', 'strings'].map((n) => import(`${FROGS}${n}.js`)))
const q = new URLSearchParams(location.search), t = (strings[q.get('lang')] ?? strings.en).game, { min, max, abs, sqrt } = Math, started = performance.now()
const canvas = document.querySelector('canvas'), box = document.querySelector('pre'), times = { layout: [], paint: [], upload: [], hud: [] }

// ---- the engine and the HUD's page
const ART = ['basile', 'frost', 'ines', 'lamp', 'lantern', 'lily', 'lotus', 'me', 'mint', 'net', 'nour', 'orange', 'phone', 'plank', 'theo', 'wave', 'whistle', 'wisp'].map((n) => `${HUD}art/${n}.svg`)
const files = Object.fromEntries(await Promise.all([FONT, ...ART, HUD + 'hud.css', HUD + 'hud.html'].map(async (n) => [n, new Uint8Array(await (await fetch(n.endsWith('.html') ? 'hud/hud.html' : '../site/' + n)).arrayBuffer())])))
// (Its logic is Froglet's, hud/hud.flet: it is told what changed, and what it sends is for the game.)
const told = {}, send = (channel, payload) => told[channel]?.(...JSON.parse(payload)); let hears
const world = new World((of) => { const made = logic({ ...of, globalThis: { froglet: { send } } }); hears = made.hear; made.start() }), lf = await engine(q.get('wasm') ?? '../lilyframe_wasm.wasm', world)
const tell = (channel, value = null) => { try { hears(channel, JSON.stringify(value)) } catch (e) { console.error(e) } }, page = { set: tell, call: tell, define: (channel, f) => { told[channel] = f } }
// (The glass over the game is the game's to draw, as in LilyFrame's window: frogs/window.js.)
files[HUD + 'hud.css'] = new TextEncoder().encode(new TextDecoder().decode(files[HUD + 'hud.css']) + '\n.glass{backdrop-filter:none;border-color:#FFFFFF59}' + (q.has('calm') ? '*,::before,::after{animation:none!important}' : ''))
for (const n in files) lf.put(n, files[n]); lf.font(files[FONT])
const density = (w = innerWidth, h = innerHeight) => min(2, devicePixelRatio || 1, sqrt(1.6e6 / (w * h)))
const first = performance.now(); lf.open(HUD + 'hud.html', innerWidth, innerHeight, density()); lf.whole(q.has('whole')); lf.frame(); lf.frame(); lf.times.shown = performance.now() - first

// ---- the game, as it is
const slowly = (work) => new Promise((done) => { const some = () => { const end = performance.now() + 9; let r; do r = work.next(); while (!r.done && performance.now() < end); if (r.done) done(r.value); else setTimeout(some, 1) }; some() })
const ground = await slowly(build({})), picture = new Picture(canvas, ground), hud = over(picture.g, lf)
page.set('task', t.task); page.set('until', t.until)
const play = new Play(ground, page, t); page.define('answer', (what, n) => play.answer(what, n)); page.define('again', () => play.begin())
play.alone = false; play.begin(); play.heading = play.turn

// ---- the hands, as on the site: a press on the game takes the pointer (moving it looks around, Escape gives it back). A free one is
// the HUD's first; what the HUD does not have under it is the game's.
const mods = (e) => e.shiftKey | e.ctrlKey << 1 | e.altKey << 2 | e.metaKey << 3
const act = () => { if (play.over && play.over.t > 1.2) play.begin(); else play.act() }
addEventListener('keydown', (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey) return; if (/^(Arrow|Space|Tab)/.test(e.code)) e.preventDefault(); lf.key(e); play.keys.add(e.code); if (e.repeat) return
  if (e.code === 'Space') play.jump(); else if (e.code === 'KeyE' || e.code === 'Enter') act(); else if (e.code === 'KeyF' || e.code === 'KeyG') page.call('pick', e.code === 'KeyF' ? 0 : 1); else if (/^Digit[1-5]$/.test(e.code)) play.take(+e.code[5] - 1)
})
addEventListener('keyup', (e) => { lf.key(e); play.keys.delete(e.code) }); addEventListener('blur', () => play.keys.clear())
const taken = () => document.pointerLockElement === canvas, turn = (dx, dy, k) => { play.heading += dx * k; play.look = max(-1.2, min(1.2, play.look - dy * k)) }
/** (Asked for twice, a browser says that the pointer is lost; refused, the mouse held looks around.) */
let asking = false; const lock = () => { if (asking || taken()) return; asking = true; const end = () => { asking = false }; let p; try { p = canvas.requestPointerLock() } catch {} if (p?.then) p.then(end, end); else setTimeout(end, 200) }
const free = (e, kind = 'move') => lf.pointer(kind, e.clientX, e.clientY, kind === 'move' ? 0 : e.button, mods(e))
/** The HUD's own under the pointer: a button, a thing of the bag. The rest of it, seen or not (the ring of a blow), lets the pointer through. */
const under = () => { const e = world.target, own = e?.closest?.('button') ?? e?.closest?.('.bag li'); return own?.isConnected ? own : null }
let held = null
canvas.addEventListener('pointerdown', (e) => {
  if (taken()) { if (e.button === 0) act(); else if (e.button === 2) play.next(1); return }
  free(e); free(e, 'down'); const own = under(); if (own) { if (own.tag === 'li') play.take(own.parentNode.children.indexOf(own)); return } canvas.setPointerCapture(e.pointerId); held = { x: e.clientX, y: e.clientY, far: 0 }; if (e.pointerType !== 'touch') lock()
})
addEventListener('pointermove', (e) => {
  if (taken()) { turn(e.movementX, e.movementY, .0024); return } if (!held) { free(e); return }
  const dx = e.clientX - held.x, dy = e.clientY - held.y; turn(dx, dy, .0042); held.far += abs(dx) + abs(dy); held.x = e.clientX; held.y = e.clientY
})
addEventListener('pointerup', (e) => { if (!taken() || held) free(e, 'up'); if (held && held.far < 6) act(); held = null })
canvas.addEventListener('pointerleave', (e) => { if (!held) lf.pointer('leave', e.clientX, e.clientY) }); canvas.addEventListener('contextmenu', (e) => e.preventDefault())
document.addEventListener('pointerlockchange', () => { if (taken()) lf.pointer('leave', 0, 0) })
let rolled = 0; canvas.addEventListener('wheel', (e) => { e.preventDefault(); rolled += e.deltaMode ? e.deltaY * 30 : e.deltaY; if (abs(rolled) >= 40) { play.next(Math.sign(rolled)); rolled = 0 } }, { passive: false })

// ---- time
const fit = () => { const w = innerWidth, h = innerHeight; picture.size(w, h, density()); if (lf.size[0] !== w || lf.size[1] !== h || lf.scale !== density()) lf.resize(w, h, density()) }; addEventListener('resize', fit); play.step(1 / 60); fit()
const note = (name, value) => { const all = times[name]; all.push(value); if (all.length > 600) all.shift() }
let last = 0, frames = 0, asked = 0
const loop = (now) => {
  const dt = min(.05, last ? (now - last) / 1000 : 0); last = now; frames++
  if (!q.has('still')) { play.step(dt); if (play.again) { play.again = false; play.begin(); play.step(.001) } }
  if (lf.wanted()) { const s = performance.now(); lf.frame(); hud.take(); asked++; note('layout', lf.last.layout); note('paint', lf.last.paint); note('upload', lf.last.upload); note('hud', performance.now() - s) }
  const hand = !held && under() ? 'pointer' : 'default'; if (canvas.style.cursor !== hand) canvas.style.cursor = hand
  if (picture.draw(play)) hud.show()
  requestAnimationFrame(loop)
}; requestAnimationFrame(loop)
const half = (all, k = .5) => all.length ? [...all].sort((a, b) => a - b)[Math.floor((all.length - 1) * k)] : 0
const stats = () => ({ start: lf.times, readyAfter: ready, frames, hudFrames: asked, hudDrawn: lf.drawn, memoryMB: lf.e.memory.buffer.byteLength / 1048576, pictures: lf.pictures.map((p) => [p.width, p.height]), ...Object.fromEntries(Object.keys(times).map((n) => [n, { median: +half(times[n]).toFixed(2), p95: +half(times[n], .95).toFixed(2), of: times[n].length }])) })
const ready = performance.now() - started; window.test = { lf, hud, world, page, play, picture, stats, times }
if (q.has('stats')) { box.hidden = false; setInterval(() => { const s = stats(); box.textContent = `HUD in ${s.pictures.length} pictures  painted ${s.hudDrawn} times in ${s.frames} pictures\nlayout ${s.layout.median} ms  paint ${s.paint.median} ms  to the texture ${s.upload.median} ms\nengine ready in ${Math.round(s.start.compiled + s.start.opened + s.start.shown)} ms  memory ${Math.round(s.memoryMB)} MB` }, 500) }
await slowly(ground.lighten()); picture.relight()

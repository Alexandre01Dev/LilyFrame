// perf.js: how much this machine can do, and who draws when. One file, no dependency, for every page of the site.
//
// THREE LEVELS
//   'still'  no WebGL and no loop: pictures made beforehand, moved by transform and opacity only. Every page begins here, on every machine.
//   'light'  the scene itself, with fewer dots.
//   'high'   the scene as it was designed.
// Sixty pictures a second at every level: when a machine cannot, adjust its raster budget first. One goes up once, and only when the
// machine has proved by measurement that it has the room (prove(), below); one goes down at the first signs, and does not come back up.
//
// WHAT A PAGE USES
//   import { perf } from '../perf/perf.js'
//   perf.level                  'still', 'light' or 'high', now
//   perf.on(f)                  f(level) at each change (not at once); gives what stops it
//   perf.near(element, f)       f() once, when the element is less than a window away: the time to bring a picture or a module
//   perf.dots(w, h, most)       how many dots for each point of the page a canvas of w x h points may have (never more than `most` in all)
//   perf.busy(true / false)     something long and wanted is under way (an export): no judgement of the pictures meanwhile
//
//   const s = perf.scene(element, { load, draw, free })      one moving scene
//     from: 'high'              only at that level (otherwise from 'light' on)
//     load(level)               the scene is near and the machine can: bring what it needs, make the card ready; may return a promise.
//                               Never called at the level 'still': what the page shows then has to be there already, under the canvas.
//     draw(past, now)           one picture. `past`: the seconds since the last one (they shrink to nothing when the scene goes to rest).
//                               Returns 'idle' while only the water moves, true while something must go to its end, false when nothing moves.
//     free()                    the scene is far, or the level fell to 'still': give everything back (textures, buffers, the context).
//     s.ask()                   something has changed: one more picture (even when another scene has the turn)
//     s.hold() / s.release()    stopped by the page, or by the visitor
//
// WHAT IT DOES FOR THEM
//   - One loop for the whole page. Only the scene that takes the most of the window is drawn; nothing is when the tab is hidden.
//   - After REST seconds without the pointer, the keys or the wheel, the water slows down and the loop stops: a page left open costs nothing.
//   - At most ALIVE scenes hold the card; the others have given everything back. They are made one at a time, including while scrolling towards an animated section.
//   - It measures the time between pictures and goes down by itself.
//
// FOR THE STYLES: <html data-level="…">. What costs (a blur behind something, a reflection, a large soft shadow) is written for [data-level=high] alone.
//
// TO LOOK: ?perf shows the level, the reasons, the pictures and the memory. ?level=still, light or high imposes one.
// The reasons and the figures behind the numbers: ../page/PERFORMANCE.md.
const REST = 30, ALIVE = 2, LEVELS = ['still', 'light', 'high'], { min, max, sqrt } = Math
const query = new URLSearchParams(location.search), forced = LEVELS.includes(query.get('level')) ? query.get('level') : null
const above = (() => { try { for (let w = self; w !== w.parent;) if ((w = w.parent).__perf) return w.__perf } catch {} return null })() // (a page shown in a page that uses this file too)
// Re-evaluate each page. A frame lost on one page says nothing about the next.
const now = () => performance.now(), after = ms => new Promise(r => setTimeout(r, ms)), picture = () => new Promise(r => requestAnimationFrame(r)), middle = list => [...list].sort((a, b) => a - b)[list.length >> 1] ?? 0

let level = 'still', scale = 1, why = 'the beginning', beat = 1000 / 60, held = 0
const told = new Set(), scenes = new Set(), facts = {}, mark = name => { document.documentElement.dataset.level = name }; mark(level)

function set(next, reason) {
  why = reason; if (next === level) return
  mark(next); level = next; scale = 1
  for (const f of told) f(level); for (const s of scenes) if (!s.can) s.drop(); settle()
}

// ---- The proof. It runs once the page is there, quiet and read: it costs a few milliseconds, spread over many pictures.
/** What the machine says of itself is only used to stay low: never to go up. */
function modest() {
  const { connection } = navigator
  if (connection?.saveData) return 'less data was asked for'
  // Network latency says nothing about local drawing speed.
  // Privacy protections may round memory and core counts. Measure the device instead.
  return null
}
/** A fixed piece of arithmetic, about one millisecond on a machine of today; the best of five, in five pictures. */
function sum() { let x = 1.1, n = 0; const list = new Float64Array(512); for (let i = 0; i < 20000; i++) { x = Math.sin(x * 1.7 + i) * 1.3; list[i & 511] += x; n += list[(i * 7) & 511] > 0 ? 1 : 0 } return n }
async function processor() { let best = 1e9; for (let i = 0; i < 5; i++) { await picture(); const t = now(); sum(); best = min(best, now() - t) } return best }
/** A small square of water, drawn many times where nobody sees it: how many milliseconds for a million dots. Null when no card answers. */
async function card() {
  const canvas = document.createElement('canvas'); canvas.width = canvas.height = 4
  const g = canvas.getContext('webgl2', { failIfMajorPerformanceCaveat: true, antialias: false, depth: false, alpha: false }); if (!g) return null
  const end = () => { g.getExtension('WEBGL_lose_context')?.loseContext(); canvas.width = canvas.height = 0 }
  const info = g.getExtension('WEBGL_debug_renderer_info'), name = info ? String(g.getParameter(info.UNMASKED_RENDERER_WEBGL)) : ''; if (/swiftshader|llvmpipe|softpipe|software|basic render/i.test(name)) { end(); return null }
  const wait = g.getExtension('KHR_parallel_shader_compile'), id = g.createProgram(), t0 = now()
  for (const [kind, code] of [[g.VERTEX_SHADER, 'void main(){gl_Position=vec4(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.,0.,1.);}'], [g.FRAGMENT_SHADER, 'precision highp float;out vec4 o;uniform float T;float h(vec2 p){vec3 q=fract(vec3(p.xyx)*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}float n(vec2 p){vec2 i=floor(p),f=p-i;f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}void main(){vec2 p=gl_FragCoord.xy*.11;float s=0.;for(int i=0;i<24;i++)s+=n(p*(1.+float(i)*.21)+T+s*.1);o=vec4(s*.001);}']]) { const s = g.createShader(kind); g.shaderSource(s, '#version 300 es\n' + code); g.compileShader(s); g.attachShader(id, s) }
  g.linkProgram(id); if (wait) for (let i = 0; i < 200 && !g.getProgramParameter(id, wait.COMPLETION_STATUS_KHR); i++) await picture()
  if (!g.getProgramParameter(id, g.LINK_STATUS)) { end(); return null } facts.compile = Math.round(now() - t0)
  const side = 256, t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); g.texStorage2D(g.TEXTURE_2D, 1, g.RGBA8, side, side); g.bindFramebuffer(g.FRAMEBUFFER, g.createFramebuffer()); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, t, 0); g.viewport(0, 0, side, side); g.useProgram(id); g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE); const T = g.getUniformLocation(id, 'T'), dot = new Uint8Array(4)
  const once = many => { const t1 = now(); for (let i = 0; i < many; i++) { g.uniform1f(T, i * .37); g.drawArrays(g.TRIANGLES, 0, 3) } g.readPixels(0, 0, 1, 1, g.RGBA, g.UNSIGNED_BYTE, dot); return now() - t1 }
  await picture(); let first = once(1); await picture(); first = min(first, once(1)); if (first > 6) { end(); return first / (side * side / 1e6) } // (one square alone is already long)
  const times = []; for (let i = 0; i < 5; i++) { await picture(); times.push(once(1), once(9)) } end()
  const one = middle(times.filter((_, i) => !(i % 2))), nine = middle(times.filter((_, i) => i % 2)); return max(.01, nine - one) / (8 * side * side / 1e6) // (the way there and back is taken away; blended, or some cards would only draw the last one)
}
/** Observe twelve frame intervals while testing the two processors. */
async function rhythm() { const list = []; let before = await picture(); for (let i = 0; i < 12; i++) { const t = await picture(); list.push(t - before); before = t } beat = min(...[middle(list)].map(v => max(6, v))); return list.filter(v => v > beat * 1.5).length }

// How long a machine may take. The processor: that sum, 1 to 1.8 ms on an Apple M2. The card: a scene costs about COST times the test (4.4 ms for a million dots
// on an M2 at rest), dot for dot; so the time of one picture can be told before anything heavy is asked for. Half of a picture's time, no more: the rest is room.
const ROOM = { sum: 2.6, picture: 8 }, COST = .75, FULL = 2.6e6, SMALL = 7e5
async function prove() {
  if (forced) return set(forced, 'asked for in the address')
  if (above) return set(LEVELS[min(LEVELS.indexOf(above.level), 1)], 'the page around it decides')
  const low = modest(); if (low) return why = low
  if (typeof WebGL2RenderingContext !== 'function') return why = 'no WebGL 2'
  // The hero has already been laid out. Do not wait for all the images
  // further down the page, or run the CPU and GPU probes in series.
  while (document.hidden) await after(250)
  await picture()
  const [speed, missed, ms] = await Promise.all([processor(), rhythm(), card()])
  facts.sum = +speed.toFixed(2); facts.beat = +beat.toFixed(1); facts.missed = missed
  if (ms === null) return why = 'no graphics card answers'
  facts.card = +ms.toFixed(2)
  const pixels = min(FULL, innerWidth * innerHeight * min(2, devicePixelRatio || 1) ** 2)
  const high = speed <= ROOM.sum && missed <= 2 && ms * COST * pixels / 1e6 <= ROOM.picture
  set(high ? 'high' : 'light', 'proved')
}

// ---- One loop for everybody.
let frame = 0, last = 0, moved = -1e9, active = null, pace = 1, warm = 0, all = null; const times = []
/** Who has the turn: the scene that is the most in view. */
function settle() {
  const best = [...scenes].filter(s => s.room > 0 && !s.held).sort((a, b) => b.room - a.room)[0] ?? null; if (best !== active) { active = best; warm = 0; times.length = 0 }
  if (level === 'still') { cancelAnimationFrame(frame); frame = 0; return } queue(); run()
}
let making = null, later = 0, scrolled = -1e9
/** Scenes are made one at a time, the nearest first. Do not postpone visible motion while the pointer moves. */
function queue() {
  clearTimeout(later); if (making || level === 'still' || document.hidden) return
  const wanted = [...scenes].filter(s => s.close && !s.held && s.can).sort((a, b) => b.room - a.room || a.away() - b.away()).slice(0, ALIVE); for (const s of scenes) if (s.there && !s.close) s.drop()
  const next = wanted.find(s => !s.there); if (!next) return; // Avoid building and immediately dropping textures when scrolling by pages.
  const wait = next.does.keepMotion ? 0 : max(160 - (now() - moved), 380 - (now() - scrolled))
  if (wait > 0) { later = setTimeout(queue, wait + 10); return }
  for (const s of scenes) if (s.there && !wanted.includes(s)) s.drop()
  making = next; Promise.resolve(next.does.load(level)).then(() => { making = null; if (!next.close || !next.can) { next.there = true; next.drop() } else { next.there = true; next.due = true } warm = 0; settle() }, e => { making = null; next.held = true; console.warn('scene:', e.message); settle() })
}
const resting = () => now() - max(moved, begun) > REST * 1000; let begun = 0
function run() { if (frame || document.hidden || level === 'still') return; if (active?.there && (active.due || active.lively === true || active.lively && !resting()) || [...scenes].some(s => s.there && s.due && s.room > 0)) { last = 0; warm = 0; frame = requestAnimationFrame(tick) } }
function tick(t) {
  frame = 0; const past = last ? t - last : beat; if (last && past < 11) { frame = requestAnimationFrame(tick); return } // (a screen faster than 60: one picture out of two)
  last = t; pace = resting() && active?.lively !== true ? max(0, pace - past / 1500) : min(1, pace + past / 500); if (warm++ > 4 && !held) judge(past)
  for (const s of scenes) if (s.there && s !== active && s.due && s.room > 0) { s.due = false; s.lively = s.does.draw(0, t) }
  let again = false; if (active?.there && (active.due || active.lively) && level !== 'still') { active.due = false; active.lively = active.does.draw(min(.1, past / 1000) * (active.lively === true ? 1 : pace * pace * (3 - 2 * pace)), t); again = active.due || active.lively === true || active.lively && pace > 0 }
  if (again && !document.hidden && !frame) frame = requestAnimationFrame(tick)
}
/** Three pictures late among the last thirty: fewer dots, twice at most; then the level below. */
function judge(past) {
  if (past > 700 || forced || now() - scrolled < 350) return; times.push(past > beat * 1.45 ? 1 : 0); if (times.length > 30) times.shift(); if (times.reduce((a, b) => a + b, 0) < 3) return
  times.length = 0; warm = -10; if (scale > .6) { scale *= .75; for (const f of told) f(level); for (const s of scenes) s.due = s.there } else if (level === 'high') set('light', 'pictures were late')
  // Never turn a running 3D scene into a poster on a late frame.
}
const wake = e => { moved = e?.timeStamp || now(); if (e?.type === 'scroll') scrolled = moved; run() }
let listening = false; const listen = () => { if (listening || level === 'still') return; listening = true; begun = now(); for (const n of ['pointermove', 'pointerdown', 'wheel', 'keydown', 'touchstart', 'scroll']) addEventListener(n, wake, { passive: true, capture: true }) }
document.addEventListener('visibilitychange', () => { if (document.hidden) { cancelAnimationFrame(frame); frame = 0 } else { begun = now(); settle() } })

// An observer may report the next section before its neighbour has updated
// its visible height. Rank them once, after all callbacks for this frame.
// Otherwise a scroll can discard and recreate the canvas already in view.
let visibilityFrame = 0
function visibilityChanged() {
  if (!visibilityFrame) visibilityFrame = requestAnimationFrame(() => { visibilityFrame = 0; settle() })
}
class Scene {
  constructor(element, does) {
    Object.assign(this, { element, does, room: 0, close: false, there: false, held: false, due: false, lively: false }); scenes.add(this)
    this.eye = new IntersectionObserver(l => { const e = l.at(-1); this.room = e.isIntersecting ? e.intersectionRect.height : 0; visibilityChanged() }, { threshold: [0, .1, .25, .4, .55, .7, .85, 1] }); this.eye.observe(element)
    this.scout = new IntersectionObserver(l => { this.close = l.at(-1).isIntersecting; visibilityChanged() }, { rootMargin: '70% 0px' }); this.scout.observe(element)
  }
  get can() { return LEVELS.indexOf(level) >= max(1, LEVELS.indexOf(this.does.from)) }
  away() { const r = this.element.getBoundingClientRect(); return r.top > innerHeight ? r.top - innerHeight : r.bottom < 0 ? -r.bottom : 0 }
  ask() { this.due = true; run() }
  hold() { this.held = true; settle() }
  release() { this.held = false; settle() }
  drop() { if (!this.there) return; this.there = false; this.lively = false; this.does.free?.() }
  end() { this.drop(); this.eye.disconnect(); this.scout.disconnect(); scenes.delete(this); settle() }
}

export const perf = {
  get level() { return level }, get why() { return why }, get scale() { return scale }, get facts() { return facts },
  on(f) { told.add(f); return () => told.delete(f) },
  near(element, f, margin = '100% 0px') { const eye = new IntersectionObserver(l => { if (l.some(e => e.isIntersecting)) { eye.disconnect(); f() } }, { rootMargin: margin }); eye.observe(element) },
  dots(w, h, most = FULL) { const k = (level === 'high' ? min(2, devicePixelRatio || 1) : min(.8, devicePixelRatio || 1)) * scale; return min(k, sqrt((level === 'high' ? most : min(most, SMALL)) / max(1, w * h))) },
  busy(on) { held += on ? 1 : -1; times.length = 0; warm = 0 },
  scene: (element, does) => new Scene(element, does),
}
self.__perf = perf
perf.on(listen); prove().catch(e => { why = e.message })
if (query.has('perf')) import('./panel.js').then(m => m.panel(perf, () => ({ active, scenes, beat })))

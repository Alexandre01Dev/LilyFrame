// stage.js: what the scenes of the night have in common: the set for a wide or a tall place, its size, and the two ways of showing it (../perf/perf.js).
//   const s = stage(box, set, { narrow, focus, options, made, step, ends })
//   box: an empty element. A still picture stands in it, always: it is the scene at the level 'still', and what one sees until the scene is there.
//   options(name, view): what else night.js wants (may be a promise);   picture(name): which still picture, now
//   made(n, view, s): the night is there (night.js), or null: only the still picture is. Called at the beginning (null), and at each change.
//   step(past, time): before each picture → { …what n.draw takes, lively: something must go to its end }
//   s.wake(): something has changed, draw.   s.moving: the scene itself is there.   s.sized: called when the place of things has changed
import { look, square } from './sums.js'
import { detail } from '../perf/detail.js'
import { perf } from '../perf/perf.js'
export const calm = matchMedia('(prefers-reduced-motion: reduce)')
const FULL = 2.6e6 // the canvas never has more dots

export function stage(box, set, { narrow = '(max-width: 999px)', focus = { wide: [.8, .35], tall: [.5, .1] }, options = () => ({}), made = () => {}, step = () => ({}), sharp = set.sharp ?? false, picture = name => name + '.webp' } = {}) {
  const folder = new URL('../' + set.files, import.meta.url), slim = matchMedia(narrow); box.classList.add('night-box'); box.innerHTML = '<img alt="" aria-hidden="true" decoding="async"><canvas aria-hidden="true"></canvas>'
  let image = box.querySelector('img'), asked = ''; let canvas = box.querySelector('canvas'), n = null, name = slim.matches ? 'tall' : 'wide', awake = false, time = 40, W = 0, H = 0, late = false
  const density = () => sharp ? detail(W, H) : perf.dots(W, H, FULL)
  const view = () => set.views[name]
  const place = () => { const v = view(), k = Math.max(W / v.frame[0], H / v.frame[1]), f = focus[name]; return { k, x: (v.frame[0] - W / k) * f[0], y: (v.frame[1] - H / k) * f[1] } }
  const lie = (one = image) => { const { k, x, y } = place(), [w, h] = view().frame; one.width = w; one.height = h; one.style.transform = `translate(${-x * k}px,${-y * k}px) scale(${k})` }
  /** The still picture of this moment: the first one is simply there, the others come softly over the one before. */
  const show = () => {
    const file = picture(name); if (!late || file === asked) return; const first = !asked; asked = file; if (first) { image.src = new URL(file, folder); return }
    const next = Object.assign(new Image(), { alt: '', src: new URL(file, folder) }); next.ariaHidden = 'true'; next.decode().catch(() => {}).then(() => { if (asked !== file) return; const old = image; lie(next); old.after(next); image = next; const end = () => old.remove(); n ? end() : next.animate([{ opacity: 0 }, { opacity: 1 }], 300).finished.then(end, end) })
  }
  function fit() {
    if (!box.clientWidth) return; W = box.clientWidth; H = box.clientHeight; const other = slim.matches ? 'tall' : 'wide'
    if (other !== name) { name = other; show(); if (n) { scene.drop(); queueMicrotask(() => scene.release()) } else made(null, view(), api) }
    lie()
    if (n) n.size(W, H, density(), focus[name]); api.sized?.(); wake()
  }
  async function load() {
    const mine = name, v = view(), { k } = place(); let got = null; got = await (await import('./night.js')).night(canvas, v, folder, { name, fine: k * density() * 1.05, ...await options(name, v, density()) }); if (!got) throw Error('no WebGL 2')
    if (mine !== name || !box.isConnected) { got.free(); renew(); return load() }
    n = got; canvas.addEventListener('webglcontextlost', e => { e.preventDefault(); if (n) scene.drop() }, { once: true }); made(n, v, api); n.size(W, H, density(), focus[name]); api.sized?.(); requestAnimationFrame(() => requestAnimationFrame(() => n && box.classList.add('ready')))
  }
  const renew = () => { const c = canvas.cloneNode(); c.width = c.height = 1; canvas.width = canvas.height = 1; canvas.replaceWith(c); canvas = c }
  /** The card gets everything back; a new canvas is there for the next time. */
  function free() { const gone = n; n = null; box.classList.remove('ready'); gone?.free(); renew(); api.closed?.(); made(null, view(), api); api.sized?.() }
  function draw(past) { if (!n) return false; if (!calm.matches) time += past; const what = step(past, time) ?? {}; if (!n) return false; n.draw({ time, liveliness: calm.matches ? 0 : 1, ...what }); return what.lively ? true : calm.matches ? false : 'idle' }
  const scene = perf.scene(box, { from: 'light', keepMotion: true, load, draw, free }), wake = () => scene.ask()
  const api = { pause() { awake = false }, resume() { awake = true; wake() }, wake, get night() { return n }, get moving() { return !!n }, get view() { return view() }, get name() { return name }, get time() { return time }, get awake() { return awake }, picture: show, folder, canvas: () => canvas,
    /** Where a point of the world is in the box, in pixels of the page. */
    at(p) { const { k, x, y } = place(), [a, b] = look(view(), p); return [(a - x) * k, (b - y) * k] },
    /** Where the frame of the set is in the box: how large, its left, its top. */
    get frame() { const { k, x, y } = place(); return [k, -x * k, -y * k] },
    /** The CSS that lays an element of w x h on four corners of the world. */
    lay(corners, w, h) { const q = square(corners.map(api.at)).from; return `matrix3d(${[q[0] / w, q[1] / w, 0, q[2] / w, q[3] / h, q[4] / h, 0, q[5] / h, 0, 0, 1, 0, q[6], q[7], 0, 1].map(v => +v.toFixed(9)).join()})` } }
  queueMicrotask(() => { if (!n) made(null, view(), api); fit() }); new ResizeObserver(fit).observe(box); perf.on(() => { if (n && !sharp) fit() }); calm.addEventListener('change', wake)
  // Keep the coordinates and state, but release large poster images far outside the viewport.
  const nearby = new IntersectionObserver(entries => {
    late = entries.at(-1).isIntersecting
    if (late) show()
    else if (asked) { asked = ''; image.removeAttribute('src') }
  }, { rootMargin: '100% 0px' })
  nearby.observe(box); return api
}

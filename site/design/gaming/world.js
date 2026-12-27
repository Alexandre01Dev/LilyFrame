// The world of Five Lamps, without its game: the site's own code (home/sections/game), and a camera that anyone may hold.
import { build, heightOf, LAMPS, MAP } from '../../home/sections/game/pc/frogs/world.js'
import { Picture } from '../../home/sections/game/pc/frogs/picture.js'
import { Play } from '../../home/sections/game/pc/frogs/play.js'
import { strings } from '../../home/sections/game/pc/frogs/strings.js'
export { LAMPS, MAP }
export const WATER = .1

/** The solids and the light of the lamps, made beside the page so that it never stops; in the page itself where there is no worker. */
const make = async () => {
  try {
    const worker = new Worker(new URL('../../home/sections/game/pc/frogs/world-worker.js', import.meta.url), { type: 'module' }); let first, lit; const ready = new Promise((ok, no) => { first = ok; worker.onerror = no }), light = new Promise(ok => { lit = ok })
    worker.onmessage = ({ data }) => { if (data instanceof ArrayBuffer) { lit(data); worker.terminate() } else first(data) }; const world = await ready; world.high = heightOf(world.top); return { world, light }
  } catch { const all = g => { let r; do r = g.next(); while (!r.done); return r.value }, world = all(build({})); all(world.lighten()); return { world, light: Promise.resolve(null) } }
}

/** `draw(camera)`: { eye: [x, y, z], turn, nod, zoom }, and anything else of the game's state (play.js) one wants otherwise. */
export async function marsh(canvas, lang = 'fr') {
  const { world, light } = await make(); world.lamps.forEach((l, i) => Object.assign(LAMPS[i], l)); /* (made in the worker, the lamps come back with their place) */ const picture = new Picture(canvas, world), play = new Play(world, { set() {}, call() {} }, strings[lang].game); play.alone = true; play.step(1 / 60)
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) picture.settled = true
  light.then(data => { if (data) { world.mesh.data = data; picture.relight() } })
  return {
    world, picture, play, size: (w, h, dots) => picture.size(w, h, dots), step(s) { play.time += s }, ring: (x, z, strength) => play.ring(x, z, strength),
    draw: camera => picture.draw(Object.assign(Object.create(play), { held: null, zoom: 1, water: WATER, glow: 0 }, camera)),
    /** Where a place of the world is in the picture, from 0 to 1, and how far; null behind the camera. */
    spot(p) { const m = picture.view?.VP; if (!m) return null; const [x, y, w] = [0, 1, 3].map(r => m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]); return w < .1 ? null : [x / w / 2 + .5, .5 - y / w / 2, w] },
    /** Where the picture's point (x, y), from -1 to 1, meets the water. */
    ground(x, y) { const v = picture.view; if (!v) return [0, 0]; const { right, up, ahead, f } = v, a = canvas.width / canvas.height, d = [0, 1, 2].map(i => ahead[i] + right[i] * x * a / f + up[i] * y / f), e = this.eye, k = d[1] < -.02 ? Math.min(140, e[1] / -d[1]) : 140; return [e[0] + d[0] * k, e[2] + d[2] * k] }, eye: [0, 1, 0],
  }
}

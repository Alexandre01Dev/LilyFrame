// The laptop, open on a crate of the second island. It is of the same make as the phone: flat facets, one frank colour, the same mark.
// Its solids belong to the ground, so the lamps light it without a line for it. What lives on its screen is in screen.js, the file of the
// old computer, for which this one is only another place, another size and another format of the same page.
import { facet, block, loft, outline, mark, mul, move, size, turnX, turnY } from './phone.js'
const { min, max, hypot } = Math

/** The square of the map with its crate, how high the crate is, and how high the way is stopped there: nobody climbs on it. */
export const STAND = { cell: [6, 29], table: 2, stop: 2.6 }
/** Like the old computer, a little more than twice a real one. It looks towards the boards by which one comes. */
const K = 0.022, TURN = 1.2, OPEN = 0.3, PLACE = mul(move(6.5, STAND.table, 29.5), turnY(TURN), size(K), move(-0.4, 0, 1.2)), LID = mul(PLACE, move(0, 1.75, -10.9), turnX(-OPEN))
/** In centimetres: the body, and the picture with its middle above the hinge. */
const W = 33, D = 22.6, PIC = { w: 29.6, h: 29.6 * 640 / 1000, y: 11.3 }
const HUES = { body: '#FF6B57', well: '#C9453A', key: '#FFF1CF', far: '#F5C9A8', pad: '#E85D4C', glass: '#0B1216' }

/** Builds something at zero, then sets it where `M` says. */
const set = (m, M, make) => { const own = { rows: [], index: [] }, k = m.rows.length; make(own); for (const r of own.rows) { const { p: [x, y, z], n } = r, v = [0, 1, 2].map((i) => M[i] * n[0] + M[4 + i] * n[1] + M[8 + i] * n[2]), l = hypot(...v); m.rows.push({ ...r, p: [0, 1, 2].map((i) => M[i] * x + M[4 + i] * y + M[8 + i] * z + M[12 + i]), n: v.map((c) => c / l) }) } for (const i of own.index) m.index.push(k + i) }
/** A slab with cut corners: how high (or deep) each loop is, and how much smaller. */
const slab = (m, w, h, r, steps, colour, lay) => loft(m, steps.map(([d, less]) => outline(w - 2 * less, h - 2 * less, r - less * 0.5, 0, 2).map(([x, y]) => lay(x, y, d))), colour)
/** A key: its top, a little smaller than its foot, and four sides. */
const cap = (m, x, z, w, d, colour) => { const foot = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([a, b]) => [x + a * w / 2, 1.72, z + b * d / 2]), top = foot.map(([a, , b]) => [x + (a - x) * (1 - 0.3 / w), 2.2, z + (b - z) * 0.84]), low = [x, 0, z]; facet(m, top, low, colour); for (let i = 0; i < 4; i++) { const j = (i + 1) % 4; facet(m, [foot[i], foot[j], top[j], top[i]], low, colour, 0.86) } }
const flat = (x, z, y) => [x, y, z], up = (x, y, z) => [x, y + D / 2, z], under = [0, -50, 0], behind = [0, 11, -50]

/** Everything that stands there, put in the mesh of the ground. */
export function laptop(m) {
  set(m, PLACE, (m) => {
    slab(m, W, D, 1.9, [[0, 0.7], [0.5, 0], [1.35, 0], [1.7, 0.4]], HUES.body, flat)
    facet(m, outline(29.4, 11.1, 0.6, 0, 1).map(([x, z]) => [x, 1.72, z - 4]), under, HUES.well); facet(m, outline(9.4, 5.4, 0.6, 0, 1).map(([x, z]) => [x, 1.72, z + 6.4]), under, HUES.pad)
    // five rows of keys; the long one is in the last
    for (let row = 0; row < 5; row++) { let x = -14.35; for (const w of row === 4 ? [1.5, 1.2, 1.3, 6, 1.3, 1.2, 1.5] : row < 2 ? [...Array(12).fill(1), 2] : [2, ...Array(12).fill(1)]) { const l = w * 2.05; cap(m, x + l / 2, -8.4 + row * 2.17, l - 0.26, 1.9, w > 1 && w < 3 ? HUES.far : HUES.key); x += l } }
  })
  for (const x of [-9.5, 9.5]) set(m, PLACE, (m) => block(m, [5, 1.3, 1.3], 0.35, HUES.well, move(x, 1.75, -10.9)))
  set(m, LID, (m) => {
    slab(m, W, D, 1.9, [[-0.95, 0.5], [-0.6, 0], [-0.15, 0], [0, 0.3]], HUES.body, up)
    facet(m, outline(PIC.w + 1.5, PIC.h + 1.5, 0.9, 0, 2).map(([x, y]) => [x, y + PIC.y + 0.4, 0.03]), behind, HUES.glass)
    mark(m, 0, D / 2, -0.98, 0.33, [0, D / 2, 50])
  })
}

/** Its screen, for screen.js. The table that stops its light is its own body: the keys are lit, the ground under it is not. */
const o = [0, 1, 2].map((i) => LID[4 + i] * (PIC.y + 0.4) + LID[8 + i] * 0.06 + LID[12 + i]), axis = (i) => [0, 1, 2].map((j) => LID[i * 4 + j] / K)
export const LAPTOP = { at: { o, X: axis(0), Y: axis(1), Z: axis(2) }, size: PIC.w * K, format: [1000, 640], round: 0.35 * K, light: 18, sill: [0.5, -0.42, 0], seat: { far: 1.36, up: 0.34, low: 0.1, wide: 0.88, tall: 0.74 } }
/** One sees it from afar by its light: a halo in the night, behind its lid so that the page stays clear; it goes when one comes near.
 *  And when one sits before it, the lantern is put down: the screen alone lights the keys. */
export const shining = (screen) => Object.assign(screen, {
  /** `s`: the game; `flames`: the halos of this picture, eight numbers each: where, how large, which colour, how strong. */
  halo(s, flames) { const [x, y, z] = o, [a, , c] = LAPTOP.at.Z, dx = s.eye[0] - x, dz = s.eye[2] - z, far = hypot(dx, dz), front = min(1, max(0, (dx * a + dz * c) / far + 0.35)), k = min(1, max(0, (far - 3) / 6)) * front * this.lit; if (k > 0.01) flames.push(x - a * 0.3, y + 0.04, z - c * 0.3, 1.45, 0.34, 0.62, 0.86, 0.72 * k) },
  view(play) { const v = Object.getPrototypeOf(this).view.call(this, play); return v === play ? v : Object.assign(v, { glow: play.glow + (0.4 - play.glow) * this.p }) },
})

/** Several screens, for the game to deal with as with one: the one in front of which one stands answers the act key. */
export const several = (...all) => ({
  all, get on() { return all.some((s) => s.on) }, step(dt, play) { for (const s of all) s.step(dt, play) }, view(play) { return (all.find((s) => s.p) ?? all[0]).view(play) }, leave(now) { for (const s of all) s.leave(now) },
  wants(play) { const sat = all.find((s) => s.on); if (sat) return sat.wants(play); for (const s of all) { const a = s.wants(play); if (a) return a } return null },
})

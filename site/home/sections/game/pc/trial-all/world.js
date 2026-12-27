// The world of the game: a map drawn with letters, one letter for one square metre, and the things that stand on it.
// From it come the heights one walks on, the mesh of cubes, and the light each lamp will throw, worked out once.
//   g h k  grass, low to high      p  boardwalk      s  low stones, under water long before the end
import { computer, hides, ROOM } from './computer.js'
import { solids } from './phone.js'
import { laptop, STAND } from './laptop.js'
export const MAP = [
  '                                                    ',
  '                                                    ',
  '                                                    ',
  '                                                    ',
  '            gggg                                    ',
  '            ggggggg                  ggg            ',
  '           gghhhhgggg             gggggggg          ',
  '          ggghkkkhhgg       pppppggggggggggg        ',
  '         ggghkkkkkhggg      pppppggggggggggg        ',
  '         ggghhkkkkhhgg      pp    gggggggggg        ',
  '         ggghhhhhhhgggpppppppp    ggggggggg         ',
  '         gggghhhggggggpppppppp     ggggggg          ',
  '          gggggggggggg             ggggggg          ',
  '           gggggggggg               ggggg           ',
  '            ggg                        ss           ',
  '             ss                        ss           ',
  '             ss                        ss           ',
  '             ss                        ssssss       ',
  '         ssssss                        ssssss       ',
  '         ssssss                            ss       ',
  '         ss                                ss       ',
  '         ss                                ss       ',
  '         ggg                              ggg       ',
  '       gggggg                            ggggg      ',
  '      ggggggg                           ggggggg     ',
  '     gggggggg                           ggggggg     ',
  '     gggggggg                           ggggggg     ',
  '     ggggggggg                          ggggggg     ',
  '    ggggggggggppp                         ssgg      ',
  '     gggggggggppp      gggggggg           ss        ',
  '     gggggggg  pp     ggggggggg           ss        ',
  '        ggggg  pp    gggggggggg           ss        ',
  '         ggg   pp    gggggggggg           ss        ',
  '               ppppppggggggggggpppppssssssss        ',
  '               pppppppgggggggggpppppssssssss        ',
  '                        gggggg                      ',
  '                         ggg                        ',
  '                         pp                         ',
  '                       pppp                         ',
  '                       pppp                         ',
  '                         pp                         ',
  '                         pp                         ',
  '                         pp                         ',
  '                                                    ',
]
export const heightOf = top => (x, z) => (x < 0 || z < 0 || x >= WIDE || z >= LONG ? DEEP : top[z * WIDE + x])
export const WIDE = MAP[0].length, LONG = MAP.length, DEEP = -2
const TOP = { ' ': DEEP, g: 1, h: 1.5, k: 2, p: 1, s: 0.42 }

/** Who waits for which lamp, where it stands, where their lily pad comes from and where it stops. (Lily is inside the ring of paths: from outside, one would cross the stones.) */
export const LAMPS = [
  { who: 'nour', x: 28, z: 30, stop: [33, 29.2], from: [25.5, 19.5], colour: '#6D5BFF' },
  { who: 'basile', x: 7, z: 25, stop: [2.6, 28.4], from: [-12, 40], colour: '#14C4B2' },
  { who: 'ines', x: 15, z: 8, stop: [8.2, 6.2], from: [-10, -8], colour: '#FFC42B' },
  { who: 'theo', x: 38, z: 8, stop: [45.4, 9.6], from: [66, -4], colour: '#2F7BFF' },
  { who: 'mint', x: 43, z: 25, stop: [48.4, 24.2], from: [70, 30], colour: '#3FBC86' },
]
export const START = { x: 26, z: 42, heading: 0 }

/** Stacks of cubes: where, how many, which colour. They stop the way, and tell one landing from another. */
const STACKS = [
  [23, 30, 1, 0], [22, 31, 1, 0], [22, 30, 2, 0], [29, 34, 1, 'wood'],
  [5, 26, 1, 1], [6, 29, 1, 'wood'], [5, 27, 2, 1], [10, 24, 1, 1],
  [18, 7, 1, 2], [19, 8, 1, 2], [19, 7, 2, 2], [12, 12, 1, 'stone'], [11, 6, 1, 'stone'],
  [41, 6, 1, 3], [42, 7, 2, 3], [41, 7, 3, 3], [35, 12, 1, 'wood'], [36, 5, 1, 'stone'],
  [40, 24, 2, 4], [40, 25, 1, 4], [41, 27, 1, 'stone'],
]
/** What lies about to be found: `kind`, place. */
export const FINDS = [['net', 24.4, 32.6], ['orange', 15.9, 31.2], ['plank', 11.6, 27.2], ['orange', 28.9, 8.1], ['plank', 36.4, 11.2], ['orange', 40.6, 19]]

/** The friends, as one sees them: hair, face. */
const FACES = { nour: ['#33203F', '#DDA57A'], basile: ['#C2622E', '#F1C9A5'], ines: ['#5A3420', '#BD7F55'], theo: ['#E6C065', '#F3CFAE'], mint: ['#1E2A38', '#96633F'] }
const HUES = { grass: ['#2FA96A', '#36B372', '#2B9E63'], wood: ['#E0A564', '#D6995A', '#E7AF70'], stone: ['#8FA3C4', '#869ABC', '#99ACCB'], reed: ['#5BB06F', '#4C9F66', '#6CBB78'], ear: '#5C3A28', blade: ['#46C486', '#37AE73', '#63D394'], flower: ['#EFF7F2', '#F78BB6', '#FFD15C'], pad: '#249A5B', petal: '#F78BB6', heart: '#FFD15C', pole: '#2B4753' }
export const linear = (h) => [1, 3, 5].map((i) => (parseInt(h.slice(i, i + 2), 16) / 255) ** 2.2)
/** Always the same chance for the same place. */
const chance = (x, z, n = 0) => { const v = Math.sin(x * 127.1 + z * 311.7 + n * 74.7) * 43758.5453; return v - Math.floor(v) }

/** How the shader dresses a face: grass seen from above, a bank (its top edge lighter), a crate. */
export const TURF = 1, BANK = 2, CRATE = 3
/** Faces, gathered corner by corner, then packed for the graphics card. */
export class Mesh {
  constructor() { this.rows = []; this.index = [] }
  get mark() { return this.index.length }
  /** One flat face: a corner, two sides, which way it looks. `uv`: how long its sides are, `from`: where they begin. */
  face(at, u, v, n, colour, { uv = [1, 1], from = [0, 0], shade = [1, 1, 1, 1], sway = [0, 0, 0, 0], floats = 0, glow = 0, skin = 0 } = {}) {
    const c = typeof colour === 'string' ? linear(colour) : colour, k = this.rows.length
    for (const [i, [a, b]] of [[0, 0], [1, 0], [1, 1], [0, 1]].entries()) this.rows.push({ p: at.map((s, j) => s + u[j] * a + v[j] * b), n, c, shade: shade[i], uv: [from[0] + uv[0] * a, from[1] + uv[1] * b], sway: sway[i], floats, glow, skin })
    this.index.push(k, k + 1, k + 2, k, k + 2, k + 3)
  }
  /** A box standing on (x, y, z), the middle of its foot. `edge` 0: no groove at its borders. */
  box([x, y, z], [w, h, d], colour, { edge = 0, sway = 0, foot = true, turn = 0, ...more } = {}) {
    const from = this.rows.length, x0 = x - w / 2, z0 = z - d / 2, U = edge ? [1, 1] : [0, 0], low = !sway ? [0, 0, 0, 0] : foot ? [sway, sway, sway, sway] : [0, 0, sway, sway], all = { uv: U, ...more }
    this.face([x0, y + h, z0 + d], [w, 0, 0], [0, 0, -d], [0, 1, 0], colour, { ...all, sway: [sway, sway, sway, sway] })
    this.face([x0, y, z0 + d], [w, 0, 0], [0, h, 0], [0, 0, 1], colour, { ...all, sway: low }); this.face([x0 + w, y, z0], [-w, 0, 0], [0, h, 0], [0, 0, -1], colour, { ...all, sway: low })
    this.face([x0 + w, y, z0 + d], [0, 0, -d], [0, h, 0], [1, 0, 0], colour, { ...all, sway: low }); this.face([x0, y, z0], [0, 0, d], [0, h, 0], [-1, 0, 0], colour, { ...all, sway: low })
    if (foot) this.face([x0, y, z0], [w, 0, 0], [0, 0, d], [0, -1, 0], colour, all)
    if (turn) { const s = Math.sin(turn), c = Math.cos(turn); for (const r of this.rows.slice(from)) { const [a, b] = [r.p[0] - x, r.p[2] - z]; r.p = [x + a * c - b * s, r.p[1], z + a * s + b * c]; r.n = [r.n[0] * c - r.n[2] * s, r.n[1], r.n[0] * s + r.n[2] * c] } }
  }
  /** A leaf that lies flat: round, with a notch behind. */
  leaf([x, y, z], r, colour, sides) {
    const k = this.rows.length, all = { n: [0, 1, 0], c: linear(colour), shade: 1, uv: [0, 0], sway: 0, floats: 0, glow: 0, skin: 0 }
    this.rows.push({ ...all, p: [x, y, z] }, ...sides.map((a) => ({ ...all, p: [x + Math.sin(a) * r, y, z + Math.cos(a) * r] }))); for (let i = 1; i < sides.length; i++) this.index.push(k, k + i, k + i + 1)
  }
  /** 36 bytes a corner: place, colour and shade, side and which flame, five lamps, sway, float, skin, and where on the face. */
  pack() {
    const data = new ArrayBuffer(this.rows.length * 36), f = new Float32Array(data), b = new Uint8Array(data), byte = (v) => Math.max(0, Math.min(255, Math.round(v * 255)))
    this.rows.forEach((r, i) => { const k = i * 36; f.set(r.p, i * 9); b.set([...r.c.map((v) => byte(Math.sqrt(v))), byte(r.shade)], k + 12); b.set([...r.n.map((v) => byte(v * 0.5 + 0.5)), r.glow], k + 16); b.set([0, 0, 0, 0, 0, byte(r.sway), byte(r.floats), r.skin], k + 20); f.set(r.uv, i * 9 + 7) })
    return { data, index: new Uint32Array(this.index) }
  }
}

/** The things that move or that one carries, each in its own place around zero. */
const MODELS = {
  lantern(m) { m.box([0, 0, 0], [0.34, 0.06, 0.34], '#3B4C55'); m.box([0, 0.06, 0], [0.24, 0.32, 0.24], '#FFC24D', { glow: 6, edge: 1 }); m.box([0, 0.38, 0], [0.36, 0.06, 0.36], '#3B4C55'); m.box([0, 0.44, 0], [0.16, 0.07, 0.16], '#3B4C55'); for (const [a, b] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) m.box([a * 0.14, 0.05, b * 0.14], [0.035, 0.35, 0.035], '#3B4C55') },
  orange(m) { m.box([0, 0, 0], [0.36, 0.34, 0.36], '#FF8A1E', { edge: 1 }); m.box([0, 0.34, 0], [0.06, 0.08, 0.06], '#4B3A1E'); m.box([0.1, 0.38, 0], [0.18, 0.04, 0.1], '#36B372') },
  plank(m) { for (const [i, y] of [0, 0.13, 0.26].entries()) m.box([0, y, 0], [0.92, 0.11, 0.34], HUES.wood[i], { turn: i * 0.35 }) },
  net(m) { m.box([0, 0, 0], [0.07, 0.95, 0.07], '#C98B4B'); for (const y of [0.95, 1.5]) m.box([0, y, 0], [0.62, 0.06, 0.06], '#EFF7F2'); for (const x of [-0.28, 0.28]) m.box([x, 1.01, 0], [0.06, 0.49, 0.06], '#EFF7F2'); for (let i = 0; i < 4; i++) { m.box([-0.165 + i * 0.11, 1, 0], [0.022, 0.5, 0.022], '#8FE6D6'); m.box([0, 1.08 + i * 0.105, 0], [0.5, 0.022, 0.022], '#8FE6D6') } },
  whistle(m) { for (const [h, d] of [[0.42, 0.18], [0.18, 0.42], [0.32, 0.32]]) m.box([0, -h / 2, -0.14], [0.2, h, d], '#F78BB6'); m.box([0, 0.05, 0.16], [0.17, 0.14, 0.4], '#F78BB6'); m.box([0, 0.045, 0.37], [0.18, 0.15, 0.07], '#FFD15C'); m.box([0, 0.1, 0.03], [0.21, 0.1, 0.07], '#7A2E50'); for (const [y, z, h, d] of [[0.09, -0.42, 0.035, 0.16], [-0.05, -0.42, 0.035, 0.16], [-0.05, -0.49, 0.17, 0.035]]) m.box([0, y, z], [0.035, h, d], '#FFD15C') },
  wisp(m) { m.box([0, -0.17, 0], [0.34, 0.34, 0.34], '#D9F7FF', { glow: 7 }) },
  deck(m) { for (let i = 0; i < 4; i++) m.box([0, -0.1, -0.375 + i * 0.25], [1, 0.12, 0.225], HUES.wood[i % 3]) },
  /** A friend on a lily pad, looking towards -z: the leaf and its rim, a lantern in front, and behind them the reed that carries their name. */
  pad(m, { who, colour }) {
    const y = 0.24, r = 1.12, sides = [...Array(15)].map((_, i) => 0.17 + (2 * Math.PI - 0.34) * i / 14), [hair, face] = FACES[who], both = (f) => { f(-1); f(1) }
    m.leaf([0, y, 0], r, HUES.pad, sides); for (let i = 0; i < 14; i++) { const a = (sides[i] + sides[i + 1]) / 2; m.box([Math.sin(a) * r, 0.08, Math.cos(a) * r], [0.5, 0.29, 0.05], HUES.blade[0], { turn: -a }); if (i % 2) m.box([Math.sin(a) * 0.6, y, Math.cos(a) * 0.6], [0.03, 0.012, 0.95], HUES.blade[1], { turn: -a }) }
    m.box([0, y, -0.76], [0.24, 0.05, 0.24], '#3B4C55'); m.box([0, y + 0.05, -0.76], [0.18, 0.24, 0.18], '#FFC24D', { glow: 8, edge: 1 }); m.box([0, y + 0.29, -0.76], [0.26, 0.05, 0.26], '#3B4C55'); m.box([0, y + 0.34, -0.76], [0.1, 0.05, 0.1], '#3B4C55')
    m.box([0, 0.1, 0.86], [0.055, 2, 0.055], HUES.reed[0])
    // sitting: legs, body, arms, head
    m.box([0, y, -0.12], [0.8, 0.17, 0.42], '#26334D'); m.box([0, y + 0.08, 0.12], [0.42, 0.58, 0.28], colour); both((k) => { m.box([k * 0.27, y + 0.17, 0.04], [0.13, 0.44, 0.22], colour); m.box([k * 0.27, y + 0.14, -0.13], [0.12, 0.12, 0.2], face); m.box([k * 0.08, y + 0.8, -0.085], [0.045, 0.065, 0.02], '#1B1626') })
    m.box([0, y + 0.66, 0.08], [0.33, 0.33, 0.31], face); m.box([0, y + 0.95, 0.09], [0.38, 0.12, 0.38], hair); m.box([0, y + 0.72, 0.265], [0.38, 0.24, 0.05], hair)
    if (who === 'basile') { m.box([0, y + 0.12, 0.35], [0.38, 0.27, 0.1], '#C98B4B'); m.box([0, y + 0.37, 0.35], [0.28, 0.2, 0.1], '#C98B4B'); m.box([0, y + 0.5, 0.35], [0.07, 0.66, 0.05], '#5C3A28'); m.box([0, y + 1.16, 0.35], [0.12, 0.16, 0.05], '#5C3A28') }
    if (who === 'ines') { m.box([0.66, y, 0.1], [0.42, 0.27, 0.42], HUES.wood[0], { edge: 1, skin: CRATE }); for (const [a, b] of [[-0.09, -0.08], [0.1, 0], [-0.05, 0.11]]) m.box([0.66 + a, y + 0.25, 0.1 + b], [0.16, 0.14, 0.16], '#FF8A1E') }
  },
}

/** The whole world, a little at a time: call next() until `done`, its value is the world. `things`: solids of others that move or come and go,
 *  { name: (mesh) => ... }; the picture draws one with part(name, matrix). `ground(mesh, high)`: solids that never move; the lamps light them. */
export function* build({ things = {}, ground } = {}) {
  const at = (x, z) => MAP[z]?.[x] ?? ' ', top = new Float32Array(WIDE * LONG).fill(DEEP), hue = Array(WIDE * LONG).fill(null), kind = Array(WIDE * LONG).fill(' ')
  for (let z = 0; z < LONG; z++) for (let x = 0; x < WIDE; x++) { const c = at(x, z), i = z * WIDE + x; kind[i] = c; top[i] = TOP[c]; hue[i] = 'ghk'.includes(c) ? HUES.grass[Math.floor(chance(x, z) * 3)] : null }
  for (const [x, z, n, c] of STACKS) { const i = z * WIDE + x; top[i] += n; kind[i] = 'x'; hue[i] = typeof c === 'number' ? LAMPS[c].colour : HUES[c][Math.floor(chance(x, z) * 3)] }
  for (const [x, z] of ROOM.cells) top[z * WIDE + x] = ROOM.stop
  const high = heightOf(top)
  for (const l of LAMPS) l.y = high(l.x, l.z)

  const mesh = new Mesh(), solid = (x, z) => { const c = kind[z * WIDE + x]; return c !== undefined && 'ghkx'.includes(c) }
  // ---- the cubes of the ground: a top, and the sides that are seen; a corner beside something higher is darker
  for (let z = 0; z < LONG; z++, yield) for (let x = 0; x < WIDE; x++) {
    const i = z * WIDE + x, c = kind[i], h = top[i]; if (c === ' ') continue
    if (c === 's') { const a = chance(x, z), b = chance(x, z, 1); mesh.box([x + 0.5 + (a - 0.5) * 0.08, -1, z + 0.5 + (b - 0.5) * 0.08], [0.9, 1.36 + a * 0.08, 0.9], HUES.stone[Math.floor(b * 3)], { foot: false, edge: 1 }); continue }
    if (c === 'p') {
      const along = z > 36 ? 0 : at(x, z - 1) === 'p' && at(x, z + 1) === 'p' ? 0 : at(x - 1, z) === 'p' && at(x + 1, z) === 'p' ? 1 : 0
      for (let k = 0; k < 3; k++) { const o = -1 / 3 + k / 3, wood = HUES.wood[Math.floor(chance(x, z, k) * 3)]; mesh.box(along ? [x + 0.5 + o, 0.86, z + 0.5] : [x + 0.5, 0.86, z + 0.5 + o], along ? [0.3, 0.14, 1] : [1, 0.14, 0.3], wood, { foot: true }) }
      // (Posts stand on the outer side, every third metre.)
      const out = [[-1, 0], [1, 0], [0, -1], [0, 1]].filter(([a, b]) => at(x + a, z + b) === ' ')
      if (out.length && (along ? x : z) % 3 === 1) { const [a, b] = out[0]; mesh.box([x + 0.5 + a * 0.52, -1, z + 0.5 + b * 0.52], [0.16, 2.55, 0.16], '#B07A45', { foot: false }) }
      continue
    }
    const col = linear(hue[i]), dark = (a, b) => (high(x + a, z + b) > h + 0.1 ? 1 : 0), corner = (a, b) => 1 - 0.17 * (dark(a, 0) + dark(0, b) + dark(a, b))
    mesh.face([x, h, z + 1], [1, 0, 0], [0, 0, -1], [0, 1, 0], col, { shade: [corner(-1, 1), corner(1, 1), corner(1, -1), corner(-1, -1)], skin: c === 'x' ? CRATE : TURF })
    for (const [a, b, p, u] of [[0, 1, [x, z + 1], [1, 0]], [0, -1, [x + 1, z], [-1, 0]], [1, 0, [x + 1, z + 1], [0, -1]], [-1, 0, [x, z], [0, 1]]]) {
      const foot = solid(x + a, z + b) ? high(x + a, z + b) : -1
      // (Cut every metre from the top down; the second number of `from` says how far below the top one is: 8 at the top.)
      for (let up = h; up > foot + 0.01; up -= 1) { const low = Math.max(foot, up - 1), k = low === foot && foot > 0 ? 0.72 : 1; mesh.face([p[0], low, p[1]], [u[0], 0, u[1]], [0, up - low, 0], [a, 0, b], col, { uv: [1, up - low], from: [0, 8 + low - h], shade: [k, k, 1, 1], skin: c === 'x' ? CRATE : BANK }) }
    }
  }
  // ---- small things in the grass: blades, flowers, a pebble
  for (let z = 0; z < LONG; z++, yield) for (let x = 0; x < WIDE; x++) {
    if (!'ghk'.includes(kind[z * WIDE + x]) || kind[z * WIDE + x] === ' ' || LAMPS.some((l) => l.x === x && l.z === z)) continue
    const y = high(x, z), c = chance(x, z, 40), px = x + 0.2 + chance(x, z, 41) * 0.6, pz = z + 0.2 + chance(x, z, 42) * 0.6
    if (c < 0.5) for (let k = 0; k < 6; k++) { const a = k * 2.4, r = 0.03 + 0.022 * k; mesh.box([px + Math.cos(a) * r, y, pz + Math.sin(a) * r], [0.026, 0.13 + chance(x, z, 61 + k) * 0.24, 0.026], HUES.blade[k % 3], { sway: 0.34, foot: false }) }
    if (c > 0.36 && c < 0.5) for (let k = 0; k < 2; k++) { const a = px + 0.13 * (k ? 1 : -1), b = pz + 0.1, h = 0.26 + chance(x, z, 71 + k) * 0.16, hue = HUES.flower[Math.floor(c * 97) % 3]; mesh.box([a, y, b], [0.022, h, 0.022], HUES.blade[1], { sway: 0.34, foot: false }); mesh.box([a, y + h, b], [0.085, 0.035, 0.085], hue, { sway: 0.34 }); mesh.box([a, y + h + 0.035, b], [0.035, 0.025, 0.035], hue === HUES.flower[2] ? '#C9762B' : HUES.heart, { sway: 0.34 }) }
    if (c > 0.95) mesh.box([px, y, pz], [0.26, 0.11, 0.2], HUES.stone[1], { turn: c * 9, foot: false })
  }
  // ---- the lamps: a post, a glass, a lid
  LAMPS.forEach((l, i) => {
    const [x, y, z] = [l.x + 0.5, l.y, l.z + 0.5]
    mesh.box([x, y, z], [0.62, 0.22, 0.62], HUES.pole); mesh.box([x, y + 0.22, z], [0.17, 2.1, 0.17], HUES.pole); mesh.box([x, y + 2.32, z], [0.56, 0.1, 0.56], HUES.pole)
    mesh.box([x, y + 2.42, z], [0.42, 0.56, 0.42], '#FFC24D', { glow: i + 1, edge: 1 }); mesh.box([x, y + 2.98, z], [0.66, 0.1, 0.66], HUES.pole); mesh.box([x, y + 3.08, z], [0.26, 0.12, 0.26], HUES.pole)
    l.light = [x, y + 2.7, z]
  })
  // ---- reeds along the land, lily pads farther out
  const near = (x, z, r, what) => { for (let b = -r; b <= r; b++) for (let a = -r; a <= r; a++) if (what.includes(at(x + a, z + b))) return true; return false }
  for (let z = -3; z < LONG + 3; z++, yield) for (let x = -3; x < WIDE + 3; x++) {
    if (at(x, z) !== ' ' || LAMPS.some((l) => Math.hypot(l.stop[0] - x, l.stop[1] - z) < 3.2)) continue
    const shore = near(x, z, 1, 'ghk'), way = near(x, z, 1, 'ps'), c = chance(x, z, 5)
    if (shore && !way && c < 0.42) for (let k = 0; k < 6; k++) { const a = chance(x, z, 10 + k), b = chance(x, z, 20 + k), h = 1.7 + chance(x, z, 30 + k) * 1.5; mesh.box([x + a, -0.6, z + b], [0.05, h + 0.6, 0.05], HUES.reed[k % 3], { sway: 0.5 + 0.2 * h, foot: false }); if (k % 2) mesh.box([x + a, h - 0.42, z + b], [0.095, 0.42, 0.095], HUES.ear, { sway: 0.5 + 0.2 * h }) }
    else if (!shore && near(x, z, 4, 'ghps') && chance(x, z, 6) < 0.085) {
      const s = 0.75 + chance(x, z, 7) * 0.7, t = chance(x, z, 8) * 1.5; mesh.box([x + 0.5, 0.015, z + 0.5], [s, 0.035, s], HUES.pad, { floats: 1, turn: t })
      if (chance(x, z, 9) < 0.45) { for (let k = 0; k < 4; k++) mesh.box([x + 0.5 + Math.sin(k * 1.571 + t) * 0.15, 0.05, z + 0.5 + Math.cos(k * 1.571 + t) * 0.15], [0.2, 0.17, 0.2], HUES.petal, { floats: 1, turn: t }); mesh.box([x + 0.5, 0.05, z + 0.5], [0.15, 0.27, 0.15], HUES.heart, { floats: 1, turn: t }) }
    }
  }

  ground?.(mesh, high); computer(mesh); yield; laptop(mesh); top[STAND.cell[1] * WIDE + STAND.cell[0]] = STAND.stop; yield; const still = mesh.rows.length
  // ---- the things, after the ground in the same buffer
  const parts = { ground: [0, mesh.mark] }, add = (name, make) => { const from = mesh.mark; make(); parts[name] = [from, mesh.mark - from] }
  for (const name of ['lantern', 'orange', 'plank', 'net', 'whistle', 'wisp', 'deck']) add(name, () => MODELS[name](mesh))
  for (const l of LAMPS) add('pad-' + l.who, () => MODELS.pad(mesh, l)); for (const name in things) add(name, () => things[name](mesh))
  for (const [name, make] of Object.entries(solids)) add(name, () => make(mesh))
  const packed = mesh.pack()
  return { mesh: packed, lighten: () => lighten(mesh.rows, still, packed.data, (x, z) => (ROOM.cells.some((c) => c[0] === x && c[1] === z) ? ROOM.table : x === STAND.cell[0] && z === STAND.cell[1] ? STAND.table : high(x, z))), parts, top, kind, high, map: MAP, start: START, lamps: LAMPS, finds: FINDS, wide: WIDE, long: LONG }
}

/** The light: from each corner, is the lamp seen? Four places in the glass, so that the shadows have a soft edge.
 *  It is long, so it is done a little at a time: call next() until it says `done`, then give the numbers to the card again. */
function* lighten(rows, count, data, high) {
  const bytes = new Uint8Array(data), ground = new Map(), tall = (x, z) => { const k = x * 4096 + z; let h = ground.get(k); if (h === undefined) ground.set(k, h = high(x, z)); return h }
  for (let r = 0; r < count; r++) {
    const { p, n } = rows[r], x = p[0] + n[0] * 0.09, y = p[1] + n[1] * 0.09, z = p[2] + n[2] * 0.09
    for (let i = 0; i < 5; i++) {
      const [lx, ly, lz] = LAMPS[i].light, dx = lx - x, dy = ly - y, dz = lz - z, far = Math.hypot(dx, dy, dz); if (far > 15 || dx * n[0] + dy * n[1] + dz * n[2] <= 0) continue
      const steps = Math.ceil(far / 0.34); let seen = 0
      for (let c = 0; c < 4; c++) { const ex = dx + (c & 1 ? 0.35 : -0.35), ez = dz + (c & 2 ? 0.35 : -0.35); let free = 1; for (let k = 1; k < steps; k++) { const t = k / steps; if (tall(Math.floor(x + ex * t), Math.floor(z + ez * t)) > y + dy * t) { free = 0; break } } seen += free && !hides(x, y, z, ex, dy, ez) }
      bytes[r * 36 + 20 + i] = seen * 63.75
    }
    if (r % 64 === 63) yield
  }
  rows.length = 0
}

// The six devices of the pond, as solids. All sizes in pixels at scale 1: x to the right, y up from the water, z towards us.
//   page    the layout of the application, in its own pixels
//   screen  the living rectangle: width, height, radius, height of its middle above the water, how far it leans back
//   body    what holds the screen: solids around its middle, which grow out of the page while it turns
//   around  the rest: it comes out of the water
//   tall, wide: the room it takes; most: how large it may be shown; yaw: how it stands turned; swing: how far it turns on its way
//   afloat  how far in front of its axis the edge is that touches the water, for what lies on it (`pitch`: how far it leans towards us)
import { slab, sweep, strap, round, lathe, join, move, size, turnX, turnY, turnZ, mul } from './solid.js'
const { PI, sin, cos } = Math
const curve = (P, n = 8) => { const l = []; for (let i = 0; i < P.length - 1; i++) { const [a, b, c, d] = [P[Math.max(0, i - 1)], P[i], P[i + 1], P[Math.min(P.length - 1, i + 2)]]; for (let j = 0; j < n; j++) { const t = j / n; l.push([0, 1, 2].map(k => .5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t ** 3))) } } l.push(P.at(-1)); return l }
const BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, rise = h => u => move(0, -h * (1 - u)), part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box })

const watch = () => { const Y = 176, loop = Array.from({ length: 56 }, (_, i) => { const a = i / 56 * 2 * PI; return [0, Y + 190 * sin(a), -122 + 96 * cos(a)] }), steel = { colour: '#D8D2C8', skin: [.3, 1, 0, 0] }; return {
  page: [200, 244], tall: 376, wide: 300, most: 1.3, yaw: .44, swing: .8, lens: 1500, screen: { w: 214, h: 261, r: 52, y: Y, z: 0, lean: 0 },
  body: [part(slab(238, 285, 16, 66, 7), BLACK, [0, 0, -9], [238, 285]), part(slab(254, 301, 46, 76, 19), steel, [0, 0, -34], [254, 301]), part(mul_(lathe([[0, 11], [14, 11], [18, 7], [18, -9], [0, -9]], 40), turnY(PI / 2)), steel, [134, 46, -32]), part(slab(9, 66, 15, 4, 3), steel, [128, -44, -32])],
  around: [{ mesh: sweep(strap(172, 13, 5), loop, { closed: true }), colour: '#FF8C6B', skin: [.66, 0, .08, 0], come: u => mul(move(0, Y), size(1, .62 + .38 * u, .02 + .98 * u), move(0, -Y)) }],
} }
const mul_ = (m, M) => join([[m, M]])

const phone = () => { const green = { colour: '#17B26A', skin: [.34, .8, .15, 0] }; return {
  page: [300, 620], tall: 526, wide: 300, most: 1.12, yaw: .4, swing: .85, lens: 1700, screen: { w: 246, h: 508, r: 34, y: 259, z: 0, lean: 0 },
  body: [part(slab(257, 519, 8, 39, 3), BLACK, [0, 0, -5], [257, 519]), part(slab(264, 526, 25, 43, 8), green, [0, 0, -17], [264, 526]), part(slab(5, 64, 10, 2, 2), green, [133.5, 84, -17]), part(join([[slab(5, 40, 10, 2, 2), move(0, 28)], [slab(5, 40, 10, 2, 2), move(0, -28)]]), green, [-133.5, 96, -17])], around: [],
} }

const laptop = () => { const cream = { colour: '#FFEBC2', skin: [.5, .12, .12, 0] }, lean = .2, y = 16 + 212 * cos(lean), keys = []; for (let r = 0; r < 5; r++) { const n = r === 4 ? 0 : 14, w = 40.5; for (let i = 0; i < n; i++) keys.push([slab(36, 31, 4, 5, 1.4, 3), move((i - 6.5) * w, 158 - r * 36, 8)]) } keys.push([slab(238, 31, 4, 5, 1.4, 3), move(0, 14, 8)]); for (const x of [-263, -222.500, -182, -141.500, 141.500, 182, 222.500, 263]) keys.push([slab(36, 31, 4, 5, 1.4, 3), move(x, 14, 8)]); const lie = mul(move(0, 7, 206), turnX(-PI / 2)); return {
  page: [760, 475], tall: 500, wide: 756, most: 1.05, yaw: .16, swing: .5, pitch: .17, lens: 2900, afloat: 418, screen: { w: 624, h: 390, r: 6, y, z: -212 * sin(lean) + 0, lean },
  body: [part(slab(640, 408, 4, 13, 1.5), BLACK, [0, 0, -3], [640, 408]), part(slab(654, 422, 9, 19, 4), cream, [0, 0, -8], [654, 422])],
  around: [[slab(654, 424, 14, 19, 5), cream], [join(keys), { colour: '#4A3F2C', skin: [.6, 0, .1, 0] }], [mul_(slab(214, 128, 2, 11, .8), move(0, -112, 7)), { colour: '#F4DDAC', skin: [.42, .1, .14, 0] }]].map(([mesh, look]) => ({ mesh: mul_(mesh, lie), ...look, come: u => size(1, .2 + .8 * u, .001 + u) })),
} }

const car = () => { const dark = { colour: '#262C36', skin: [.74, 0, .05, 0] }, hide = { colour: '#171B21', skin: [.52, 0, .12, 0] }, wheel = mul(move(-218, 103, 78), turnX(-.36)), rim = Array.from({ length: 60 }, (_, i) => { const a = i / 60 * 2 * PI; return [101 * cos(a), 101 * sin(a), 0] }), up = u => move(0, -260 * (1 - u)); return {
  page: [760, 262], tall: 392, wide: 806, most: 1, yaw: .1, swing: .42, lens: 2900, screen: { w: 690, h: 238, r: 20, y: 268, z: 0, lean: .06 },
  body: [part(slab(706, 254, 15, 27, 4), BLACK, [0, 0, -8.5], [706, 254])],
  around: [{ mesh: slab(786, 156, 170, 52, 34), ...dark, at: move(0, 58, -72), come: up }, { mesh: slab(744, 5, 5, 2.4, 2), colour: '#4FE0EE', skin: [.5, 0, 0, 1.3], at: move(0, 74, 14), come: up }, { mesh: join([-1, 1].map(s => [slab(120, 26, 12, 9, 4), move(s * 300, 34, 10)]).concat([[slab(150, 26, 12, 9, 4), move(20, 34, 10)]])), ...hide, come: up },
    { mesh: join([[sweep(round(12.5, 16), rim, { closed: true, side: (t) => [cos(t * 2 * PI), sin(t * 2 * PI), 0] }), wheel], [slab(82, 62, 24, 26, 9), mul(wheel, move(0, -4, -6))], [slab(76, 24, 12, 9, 5), mul(wheel, move(-63, 4, -8))], [slab(76, 24, 12, 9, 5), mul(wheel, move(63, 4, -8))], [slab(26, 74, 12, 9, 5), mul(wheel, move(0, -61, -8))]]), ...hide, come: up }],
} }

const wall = () => { const amber = { colour: '#FFB534', skin: [.8, 0, 0, 0] }, steel = { colour: '#E8E2D6', skin: [.26, 1, 0, 0] }; return {
  page: [240, 384], tall: 420, wide: 316, most: 1.24, yaw: .4, swing: .8, lens: 1500, open: true, disc: [0, 64.500, 94], screen: { w: 270, h: 432, r: 14, y: 202, z: 0, lean: 0 },
  body: [part(slab(270, 432, 34, 14, 5), amber, [0, 0, -18], [270, 432]), part(lathe([[95, 6], [96, 13], [100, 17], [106, 17], [110, 13], [111, 0]], 72), steel, [0, 64.500, 0])], around: [],
} }

const post = () => { const violet = { colour: '#4A31A6', skin: [.5, 0, .25, 0] }, sun = { colour: '#FFC24D', skin: [.5, 0, .2, 0] }, hide = { colour: '#1A1430', skin: [.5, 0, .2, 0] }, up = u => move(0, -430 * (1 - u)); return {
  page: [236, 268], tall: 488, wide: 404, most: 1.14, yaw: .42, swing: .8, lens: 1700, screen: { w: 206, h: 234, r: 18, y: 338, z: 0, lean: 0 },
  body: [part(slab(220, 248, 12, 25, 4), BLACK, [0, 0, -7], [220, 248])],
  around: [{ mesh: slab(250, 510, 108, 48, 15), ...violet, at: move(0, 231, -64), come: up }, { mesh: slab(150, 5, 6, 2.4, 2), ...sun, skin: [.5, 0, 0, 1.2], at: move(0, 474, -13), come: up },
    { mesh: join([[slab(40, 104, 34, 15, 9), mul(move(152, 196, -42), turnZ(-.08))], [slab(32, 40, 26, 11, 7), mul(move(148, 256, -42), turnZ(-.08))], [slab(20, 60, 60, 9, 6), move(128, 214, -58)]]), ...hide, come: up },
    { mesh: sweep(round(8, 12), curve([[156, 148, -42], [166, 104, -34], [186, 52, -14], [178, 14, 4], [146, 10, 2], [122, 40, -30], [112, 62, -52]])), ...sun, come: up }],
} }
export const DEVICES = { watch, phone, laptop, car, wall, post }

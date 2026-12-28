// The two things that are more than a screen: a car's dashboard and a thermostat. Each has its own page (cockpit.js, dial.js) and its own solids; what turns on them turns with the page.
//   page, screen, body, around: as in home/pond/devices.js. `hand` is what the page gives back: how far the wheel or the ring is turned.
import { slab, sweep, round, lathe, join, move, turnX, turnY, turnZ, size, mul } from '../../home/pond/solid.js'
import { leaf } from './gadgets.js'
import cockpit from './cockpit.js'
import dial from './dial.js'
const { PI, sin, cos, abs, sign, max, min } = Math, STEEL = { colour: '#D8D2C8', skin: [.27, 1, 0, 0] }, DARK = { colour: '#3A3D42', skin: [.3, .9, .1, 0] }, BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box })
/** Thin ribs around a wheel of radius r, d deep: what a finger holds. */
const ribs = (n, r, w, d, z = 0, t = 2.6) => join(Array.from({ length: n }, (_, i) => { const a = i / n * 2 * PI; return [slab(t, w, d, t / 2, min(1, t / 3), 2), mul(turnZ(a), move(0, r, z))] }))

const car = (hand, narrow) => {
  const hide = { colour: '#1B2027', skin: [.6, 0, .1, 0] }, soft = { colour: '#2A313A', skin: [.78, 0, .04, 0] }, light = { colour: '#4FE0EE', skin: [.5, 0, 0, 1.3] }, up = u => move(0, -280 * (1 - u)), w = narrow ? 420 : 940, h = narrow ? 372 : 271, W = w + 74, y = 134 + h / 2, wx = narrow ? -122 : -304, wk = narrow ? .68 : 1
  // the wheel: a rim that is nearly round, flat below; two arms, a foot of steel, and the leaf in its middle
  const rim = Array.from({ length: 84 }, (_, i) => { const a = i / 84 * 2 * PI, k = v => sign(v) * abs(v) ** .86; return [112 * k(cos(a)), -84 + 7 * Math.log(1 + Math.exp((100 * k(sin(a)) + 84) / 7)), 0] }), wheel = mul(move(wx, 98 * wk + (narrow ? 1 : 5), 96), turnX(-.34), size(wk)), turned = u => mul(up(u), wheel, turnZ(-(hand.steer ?? 0)))
  const around = [
    { mesh: slab(narrow ? 190 : 420, 90, 42, 16, 9), ...DARK, at: move(0, 128, -48), come: up }, // (what carries the screen)
    { mesh: slab(W, 132, 190, 48, 34), ...soft, at: move(0, 48, -84), come: up }, { mesh: slab(W - 34, 30, 12, 13, 5), ...hide, at: move(0, 88, 12), come: up }, { mesh: slab(W - 30, 3.6, 14, 1.8, 1.5), ...STEEL, at: move(0, 105, 12), come: up }, { mesh: slab(W - 30, 3.6, 14, 1.8, 1.5), ...STEEL, at: move(0, 71, 12), come: up }, { mesh: slab(W - 44, 4.5, 6, 2.2, 2), ...light, at: move(0, 61, 14), come: up },
    { mesh: join(Array.from({ length: Math.floor((W - 60) / 17) }, (_, i, n = Math.floor((W - 60) / 17)) => [slab(2.6, 25, 9, 1.3, 1, 3), mul(move((i - (n - 1) / 2) * 17, 88, 17), turnY(.5))])), ...DARK, come: up },
    ...(narrow ? [96] : [60, 132, 380]).flatMap(x => [{ mesh: lathe([[0, 17], [19, 17], [22, 14], [22, -8]], 48), ...STEEL, at: move(x, 30, 16), come: up }, { mesh: ribs(44, 22.4, 1.6, 18), ...DARK, at: move(x, 30, 21), come: up }, { mesh: lathe([[25, 1.5], [28.5, 1.5]], 48), ...light, at: move(x, 30, 12.4), come: up }]),
    { mesh: join([[sweep(round(13, 18), rim, { closed: true, side: t => [cos(t * 2 * PI), sin(t * 2 * PI), 0] })], [slab(84, 60, 26, 27, 10), move(0, 0, -5)], [slab(80, 25, 13, 10, 5), move(-62, 3, -9)], [slab(80, 25, 13, 10, 5), move(62, 3, -9)]]), ...hide, come: turned },
    { mesh: join([[slab(9, 70, 9, 4, 3), mul(move(-15, -50, -9), turnZ(.1))], [slab(9, 70, 9, 4, 3), mul(move(15, -50, -9), turnZ(-.1))], [slab(44, 3, 4, 1.5, 1), move(-72, -8, -1)], [slab(44, 3, 4, 1.5, 1), move(72, -8, -1)]]), ...STEEL, come: turned },
    { mesh: join([[lathe([[0, 4], [6, 4], [7.5, 2], [7.5, -4]], 24), move(-74, 5, -2)], [lathe([[0, 4], [6, 4], [7.5, 2], [7.5, -4]], 24), move(74, 5, -2)]]), ...DARK, come: turned },
    ...leaf(17, 0, 0, 0).map(p => ({ mesh: p.mesh, colour: p.colour, skin: [.4, .2, .4, .16], come: u => mul(turned(u), move(-p.at[0], p.at[1], 8.6), turnY(PI)) })),
  ]
  return {
    page: narrow ? [420, 372] : [1040, 300], tall: y + h / 2 + 14, wide: W + 8, most: 1.24, fill: narrow ? .92 : .76, yaw: .1, swing: .42, lens: 2900, stay: 8.2, screen: { w, h, r: 26, y, z: 0, lean: .07 },
    body: [part(slab(w + 17, h + 17, 12, 34, 4), BLACK, [0, 0, -7], [w + 17, h + 17]), part(slab(w + 25, h + 25, 12, 38, 4), STEEL, [0, 0, -16], [w + 25, h + 25])], around,
  }
}
const wall = hand => {
  const cream = { colour: '#EFE9DD', skin: [.42, 0, .35, 0] }, lean = .12, y = 208, base = mul(move(0, y, 0), turnX(-lean)), grow = u => size(max(.01, u)), turned = u => mul(base, grow(u), turnZ(-(hand.angle ?? 0)))
  return {
    page: [300, 300], tall: 392, wide: 372, most: 1.3, yaw: .42, swing: .8, lens: 1500, stay: 7.4, screen: { w: 266, h: 266, r: 133, y, z: 0, lean },
    body: [part(slab(276, 276, 10, 138, 3, 28), BLACK, [0, 0, -5.4], [276, 276])],
    around: [
      // the ring: steel, turned on a lathe, with its ribs; one mark tells how far it is turned
      { mesh: lathe([[136, -4], [138, 6], [142, 10], [160, 10], [166, 6], [168, -2]], 128), ...STEEL, come: turned }, { mesh: lathe([[168, -2], [168, -34], [164, -38]], 128), ...DARK, come: turned }, { mesh: ribs(96, 168.6, 4.4, 28, -18, 6), ...STEEL, come: turned }, { mesh: slab(5, 15, 3, 2.5, 1), colour: '#FF8038', skin: [.4, 0, .3, .5], come: u => mul(turned(u), move(0, 151, 10.2)) },
      // what holds it: a body behind, a neck and a heavy round foot
      { mesh: lathe([[164, -40], [160, -52], [120, -66], [0, -70]], 96), ...cream, come: u => mul(base, grow(u)) }, { mesh: slab(74, 190, 20, 14, 8), ...STEEL, at: mul(move(0, 92, -62), turnX(-.2)), come: u => move(0, -300 * (1 - u)) }, { mesh: lathe([[0, 13], [112, 13], [119, 10], [122, 4], [122, -6]], 96), ...STEEL, at: mul(move(0, 8, -20), turnX(-PI / 2)), come: u => move(0, -300 * (1 - u)) },
    ],
  }
}
/** The things by the name of the app they replace once they are whole objects. */
export const THINGS = { drive: { app: cockpit, device: car }, heat: { app: dial, device: wall } }

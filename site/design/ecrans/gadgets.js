// The screens of direction D as solids, seen from every side, and the page that comes off its screen in layers when one turns it.
// The solids, their light and the six devices of the apps are the site's own code (home/pond).
import { DEVICES } from '../../home/pond/devices.js'
import { slab, move, turnX, mul } from '../../home/pond/solid.js'
const { PI, sin, cos, tan, abs, min, max } = Math, part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box }), BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, rise = h => u => move(0, -h * (1 - u))
/** The leaf of LilyFrame, flat, on the back of a device: whoever turns it finds it. */
const disc = (r, a0, a1, n = 40) => { const p = [0, 0, 0], q = [0, 0, -1], i = []; for (let k = 0; k <= n; k++) { const a = a0 + (a1 - a0) * k / n; p.push(r * cos(a), r * sin(a), 0); q.push(0, 0, -1); if (k) i.push(0, k, k + 1) } return { p, n: q, i } }
export const leaf = (r, x, y, z) => [part(disc(r, PI, 2.5 * PI), { colour: '#4FB36B', skin: [.55, 0, .3, .1] }, [x, y, z]), part(disc(r * .34, 0, 2 * PI), { colour: '#F78BB6', skin: [.55, 0, .3, .12] }, [x - r * .52, y + r * .52, z])]
const lenses = (x, y, z, k, l) => [part(slab(66 * k, 66 * k, 9, 19 * k, 3), l, [x, y, z - 3]), ...[[-14, 14], [14, -14]].map(([a, b]) => part(slab(25 * k, 25 * k, 6, 12.5 * k, 2), BLACK, [x + a * k, y + b * k, z - 8])), part(slab(9 * k, 9 * k, 4, 4.5 * k, 1), { colour: '#FFF2D0', skin: [.4, 0, .4, .5] }, [x + 14 * k, y + 14 * k, z - 7])]
const paint = (dev, from, to) => { const one = p => from.includes(p.colour) ? { ...p, colour: to[from.indexOf(p.colour)] } : p; return { ...dev, body: dev.body.map(one), around: dev.around.map(one) } }

/** `kind` of a window, and its size in the row: [width, height, , radius]. The page is the window itself. */
export function gadget(kind, [a, b, , r]) {
  const page = [a, b], hand = (u, colour, more) => { const w = a * u, h = b * u, R = r * u, look = { colour, skin: [.32, .85, .18, 0] }; return { page, tall: h + 18, wide: w + 40, most: 1.35, yaw: .34, swing: .9, lens: 1700, screen: { w, h, r: R, y: h / 2 + 5, z: 0, lean: 0 }, body: [part(slab(w + 8, h + 8, 8, R + 4, 3), BLACK, [0, 0, -5], [w + 8, h + 8]), part(slab(w + 15, h + 15, 25, R + 8, 8), look, [0, 0, -17], [w + 15, h + 15]), ...more(w, h, look), ...leaf(26, 0, 6, -30.2)], around: [] } }
  if (kind === 'iphone') return hand(1.9, '#C9BFB2', (w, h, l) => [part(slab(5, 66, 10, 2, 2), l, [w / 2 + 8, 84, -17]), part(slab(5, 42, 10, 2, 2), l, [-w / 2 - 8, 120, -17]), part(slab(5, 42, 10, 2, 2), l, [-w / 2 - 8, 66, -17]), ...lenses(w / 2 - 46, h / 2 - 50, -29, 1.1, l)])
  if (kind === 'android') return hand(1.84, '#3E6F8C', (w, h, l) => [part(slab(5, 52, 10, 2, 2), l, [w / 2 + 8, 60, -17]), part(slab(w + 13, 54, 8, 4, 3), l, [0, h / 2 - 62, -32]), ...[-52, 0].map(x => part(slab(34, 34, 6, 17, 2), BLACK, [x, h / 2 - 62, -36])), part(slab(11, 11, 4, 5, 1), { colour: '#FFF2D0', skin: [.4, 0, .4, .5] }, [40, h / 2 - 62, -36])])
  if (kind === 'tablet') return hand(1.76, '#8D97A8', (w, h, l) => [part(slab(52, 5, 9, 2, 2), l, [w / 2 - 60, h / 2 + 8, -17]), ...lenses(w / 2 - 44, h / 2 - 44, -29, .8, l)])
  if (kind === 'watch') { const d = DEVICES.watch(); return { ...d, page, most: 1.5, screen: { ...d.screen, h: 214 * b / a, r: r * 214 / a }, body: [...d.body, part(slab(132, 132, 10, 66, 5), BLACK, [0, 0, -60])] } }
  if (kind === 'web') { const u = 1.62, w = a * u, h = b * u, look = { colour: '#E9E4DA', skin: [.42, .25, .16, 0] }, y = 104 + h / 2; return { page, tall: h + 116, wide: w + 40, most: 1.2, yaw: .3, swing: .7, lens: 2300, screen: { w, h, r: r * u, y, z: 0, lean: 0 }, body: [part(slab(w + 10, h + 10, 8, r * u + 5, 2), BLACK, [0, 0, -5], [w + 10, h + 10]), part(slab(w + 20, h + 20, 26, r * u + 10, 8), look, [0, 0, -18], [w + 20, h + 20]), ...leaf(34, 0, 10, -31.4)], around: [{ mesh: slab(84, 190, 16, 10, 5), ...look, at: mul(move(0, 96, -52), turnX(-.1)), come: rise(150) }, { mesh: slab(250, 176, 11, 26, 4), ...look, at: mul(move(0, 7, -34), turnX(-PI / 2)), come: rise(150) }] } }
  const d = DEVICES.laptop(), back = -13.4; return { ...(kind === 'windows' ? paint(d, ['#FFEBC2', '#4A3F2C', '#F4DDAC'], ['#4C5A6B', '#141B22', '#5B6A7C']) : d), page, most: 1.2, yaw: .3, body: [...(kind === 'windows' ? paint(d, ['#FFEBC2'], ['#4C5A6B']) : d).body, ...leaf(30, 0, 0, back)] }
}
export const own = app => { const d = DEVICES[app.device](); return { ...d, body: app.device === 'phone' ? [...d.body, ...leaf(26, 0, 6, -30.2), ...lenses(80, 205, -29, 1, { colour: '#17B26A', skin: [.34, .8, .15, 0] })] : d.body, most: d.most * 1.25 } }

/** What comes off the screen, and how far, in pixels of a page 270 high. Behind zero: deeper than the glass. */
const LAYERS = {
  run: [['.page>b', 78], ['.page>span', 54], ['.page>em', 70], ['.sun+.hill', -20], ['.sun', -52], ['.arc', -52]],
  heat: [['.dial svg', 34], ['.dial b', 88], ['.told strong', 62], ['.told span', 42]],
  talk: [['header .about', 40], ['header .list', 62], ['.foot form', 56], ['li:not(.me) .bubble', 50], ['li.me .bubble', 92]],
  notebook: [['header', 14], ['canvas[data-key]', 40], ['canvas[data-key]+svg', 40], ['.tool', 78], ['.ink', 84], ['.sheet', 60], ['.drop', 78]],
  cockpit: [[".speed", 56], [".range", 40], [".turn", 48], [".eta", 26], [".song", 20], [".air", 24]], dial: [["b", 40], [".room", 24], [".says", 24], ["svg", 10]],
  drive: [['.speed', 76], ['.unit', 58], [':scope>svg', 30], ['.route', 54], ['nav', 34]], charge: [['.sum', 80], ['.told', 58], ['.go', 84], ['.how', 66], ['.plot', 30], ['.left', 50], ['.tongue', 50]],
}
export function layers(app, id, wide, high) {
  const known = new Set(), l = []; for (const [s, z] of LAYERS[id] ?? []) for (const e of app.querySelectorAll(s)) if (!known.has(e) && ![...known].some(k => k.contains(e) || e.contains(k))) { known.add(e); l.push([e, z * high / 270, e instanceof SVGElement && e.tagName !== 'svg']) }
  return {
    /** yaw: how it is turned. Straight on, everything is on the screen; the more one turns, the more it comes off. */
    set(yaw, pitch, open) {
      const face = cos(yaw), k = open * min(1, abs(sin(yaw)) * 2.2 + abs(pitch) * 3) * 1.35 * min(1, max(0, face * 3)), t = sin(yaw) / max(.42, face), v = tan(pitch), most = wide * .17 // (however far one turns, nothing leaves its screen for good)
      for (const [e, z, drawn] of l) { const x = most * Math.tanh(z * k * t / most), y = z * k * v; e.style.translate = k < .004 ? '' : `${x.toFixed(2)}px ${y.toFixed(2)}px`; if (drawn) e.style.scale = z < 0 && k > .004 ? (1 - z * k * .006).toFixed(4) : ''; else e.style.filter = k < .02 ? '' : `drop-shadow(${(-x * .72).toFixed(1)}px ${(z * k * .16 - y * .5).toFixed(1)}px ${(z * k * .11).toFixed(1)}px rgba(2,18,24,.42))` }
      return k
    },
    end() { for (const [e] of l) e.style.translate = e.style.scale = e.style.filter = '' },
  }
}

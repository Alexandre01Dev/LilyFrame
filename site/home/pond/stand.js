// How a page stands in space, from its poster to the screen of its device. One and the same eye for the page (a CSS matrix) and for the
// solids around it (WebGL), so that they fit to the pixel. The eye looks straight ahead from the height of the horizon; x to the right,
// y up from the water, z towards us.
import { I, mul, move, size, turnX, turnY } from './solid.js'
const { PI, sin, min, max, abs, sign, hypot } = Math, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t
export const ease = (a, b, t) => { t = clamp((t - a) / (b - a), 0, 1); return t * t * (3 - 2 * t) }
const PANE = { p: [-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], n: [0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1], i: [0, 1, 2, 0, 2, 3] }

/** The solids of a device: `w` by `h` is the size of its screen now, `g` how far its body has grown, `u` how far the rest has come. */
function build(dev, Q, w, h, g, u) {
  const s = dev.screen, edge = (v, S, L) => abs(v) > S / 2 ? sign(v) * (L / 2 + (abs(v) - S / 2) * g) : v * L / S, l = []
  if (g > .01) for (const p of dev.body) { const [x, y, z] = p.at, at = p.box ? mul(Q, move(x * w / s.w, y * h / s.h, z * g), size((w + (p.box[0] - s.w) * g) / p.box[0], (h + (p.box[1] - s.h) * g) / p.box[1], g)) : mul(Q, move(edge(x, s.w, w), edge(y, s.h, h), z * g), size(max(.01, ease(.3, 1, g)))); l.push({ ...p, at }) }
  if (u > .004) for (const p of dev.around) l.push({ ...p, at: mul(p.come?.(u) ?? I, p.at ?? I) }); return l
}
/** How far from its axis a device reaches, and how high, whatever way it turns. */
export function bounds(dev) {
  let r = 0, top = 0; const s = dev.screen; for (const { mesh: { p }, at: A } of build(dev, mul(move(0, s.y, s.z), turnX(-s.lean)), s.w, s.h, 1, 1)) for (let i = 0; i < p.length; i += 3) { const X = A[0] * p[i] + A[4] * p[i + 1] + A[8] * p[i + 2] + A[12], y = A[1] * p[i] + A[5] * p[i + 1] + A[9] * p[i + 2] + A[13], Z = A[2] * p[i] + A[6] * p[i + 1] + A[10] * p[i + 2] + A[14]; r = max(r, hypot(X, Z)); top = max(top, y) }
  return { r, top }
}

/** o: 0 the poster, 1 the device. x, foot: where it stands on the picture; eye: how high the horizon is above its foot. a, b: the poster on
 *  the picture; k0, K: how large a pixel of the page is there, at the beginning and at the end. c: the scale of the device. yaw: its turn. */
export function stand(dev, { o, x, foot, eye, sink, a, b, k0, K, c, yaw }) {
  const [pw, ph] = dev.page, s = dev.screen, L = dev.lens * max(.7, c), g = ease(.08, .72, o), u = ease(.28, 1, o), W = mix(a, pw * K, o), H = mix(b, ph * K, o), k = mix(k0, K, o), lw = W / c, lh = H / c
  const mid = mix((b / 2 - sink) / c, s.y, o) + sin(PI * o) * 12, tilt = (dev.pitch ?? 0) * u, lift = (dev.afloat ?? 0) * sin(tilt) * u * c, M = mul(move(0, lift, 0), turnY(yaw), turnX(tilt), size(c)), Q = mul(move(0, mid, s.z * o), turnX(-s.lean * o)), T = mul(M, Q)
  const css = mul([1, 0, 0, 0, 0, -1, 0, 0, -x / L, (eye - foot) / L, 0, -1 / L, x, foot, 0, 1], T, [k / c, 0, 0, 0, 0, -k / c, 0, 0, 0, 0, 1, 0, -lw / 2, lh / 2, 0, 1]); for (const i of [2, 6, 14, 8, 9, 11]) css[i] = 0; css[10] = 1
  const { r, top } = dev.reach ??= bounds(dev), R = r * c, near = L / (L - R), dn = L - R * 1.1 - 20, df = L + R * 1.1 + 40, n = (df + dn) / (df - dn), pane = { mesh: PANE, at: mul(Q, size(lw / 2, lh / 2, 1)), glass: [lw / 2, lh / 2, mix(9 / c, s.r, o)] }
  return {
    W, H, w: W / k, h: H / k, under: lift ? 0 : max(0, (lh / 2 - mid) * c / k), css: `matrix3d(${css.map(v => +v.toFixed(9)).join(',')})`, grown: g, middle: foot - mid * c - lift,
    box: { x: x - R * near - 4, y: foot - (max(top, lh) * c + lift) * near - 24, w: 2 * R * near + 8, h: (max(top, lh) * c + lift) * near + 24 + eye * (near - 1) + 14 },
    parts: [...build(dev, Q, lw, lh, g, u), pane],
    /** What the solids need to be drawn in the rectangle R of the picture, or in its mirror. */
    view(R, flip = false) {
      const V = mul([2 / R.w, 0, 0, 0, 0, -2 / R.h, 0, 0, 0, 0, 1, 0, -2 * R.x / R.w - 1, 1 + 2 * R.y / R.h, 0, 1], [1, 0, 0, 0, 0, -1, 0, 0, -x / L, (eye - foot) / L, -n / L, -1 / L, x, foot, n - 2 * df * dn / ((df - dn) * L), 1])
      return { M, V: flip ? mul(V, size(1, -1, 1)) : V, eye: flip ? -eye : eye, lens: L, cut: dev.afloat ? -1e5 : 2.5, lamp: [T[12], T[13], T[14]], lampSize: [W / 2, H / 2], lampTurn: [0, 1, 2, 4, 5, 6, 8, 9, 10].map(i => T[i] / c), disc: dev.disc ? [...dev.disc, 0] : [0, 0, 0, 0], part: [W / k / pw, H / k / ph], shine: g, picture: flip }
    },
  }
}

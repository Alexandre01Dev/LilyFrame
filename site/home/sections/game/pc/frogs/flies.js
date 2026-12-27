// The flies: they come out of the reeds to a lamp that is lit, and turn round it. The frogs come for them.
const { sin, cos, PI, max, min, atan2 } = Math
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t), soft = (t) => { t = max(0, min(1, t)); return t * t * (3 - 2 * t) }
export const FLIES = 9
/** A fly, made of boxes like everything in this world; its wings high or low. */
export const fly = (m, high) => {
  m.box([0, -0.035, 0.02], [0.075, 0.07, 0.1], '#3A3348'); m.box([0, -0.025, -0.06], [0.055, 0.055, 0.05], '#5D5272')
  for (const k of [-1, 1]) m.box([k * 0.085, high ? 0.065 : 0.03, 0.02], [0.11, 0.014, 0.075], '#EAF7F2')
}
/** Where fly `k` is round a light, at a moment. `come`: from 0, somewhere in the reeds, to 1, at the lamp. */
export const buzz = (light, k, time, come) => {
  const a = time * (1.5 + 0.23 * (k % 5)) * (k % 2 ? 1 : -1) + k * 2.4, r = 0.55 + 0.34 * sin(time * 0.7 + k * 1.9) + 0.08 * (k % 3), at = [light[0] + r * cos(a) + 0.05 * sin(time * 13 + k), light[1] + 0.4 * sin(time * 1.1 + k * 1.3) + 0.06 * sin(time * 17 + k * 2), light[2] + r * sin(a) + 0.05 * cos(time * 11 + k)]
  const q = soft(come * 1.9 - k * 0.1); if (q >= 1) return { at, turn: -a + (k % 2 ? PI : 0), q }
  const b = k * 2.4, far = [light[0] + 9 * cos(b), light[1] - 1.5 + 0.5 * sin(time * 2 + k), light[2] + 9 * sin(b)], p = mix(far, at, q); p[1] += 0.3 * sin(time * 5 + k) * (1 - q); return { at: p, turn: atan2(far[0] - at[0], far[2] - at[2]), q }
}

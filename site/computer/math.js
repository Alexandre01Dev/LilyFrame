// The little algebra the scene needs. Matrices are column-major: WebGL and CSS both want them so.
export const { PI, sin, cos, tan, min, max, abs, sqrt, hypot, exp, log, floor, ceil, round, atan2, sign } = Math
export const mix = (a, b, t) => a + (b - a) * t
export const clamp = (v, a = 0, b = 1) => max(a, min(b, v))
export const smooth = (a, b, v) => { v = clamp((v - a) / (b - a)); return v * v * (3 - 2 * v) }

export const add = (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
export const mix3 = (a, b, t) => [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
export const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
export const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
export const length = a => hypot(a[0], a[1], a[2])
export const unit = a => { const l = length(a) || 1; return [a[0] / l, a[1] / l, a[2] / l] }

export const times = (a, b) => { const o = Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]; return o }
/** A rigid frame from its three axes and its origin. */
export const frame = (x, y, z, o) => [...x, 0, ...y, 0, ...z, 0, ...o, 1]
/** Standing at `o`, turned by `yaw` around y, then leaning by `lean` around its own x (positive: backwards). */
export const place = (o, yaw = 0, lean = 0) => { const c = cos(yaw), s = sin(yaw), a = cos(lean), b = -sin(lean); return frame([c, 0, -s], [s * b, a, c * b], [s * a, -b, c * a], o) }
/** The inverse of a rigid frame. */
export const undo = m => { const o = [m[12], m[13], m[14]], x = [m[0], m[1], m[2]], y = [m[4], m[5], m[6]], z = [m[8], m[9], m[10]]; return [x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, o), -dot(y, o), -dot(z, o), 1] }
export const at = (m, p) => [0, 1, 2].map(i => m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i])
export const along = (m, v) => [0, 1, 2].map(i => m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2])
/** Numbers that look random and are always the same. */
export const dice = seed => () => { seed = (seed + 0x6D2B79F5) | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296 }

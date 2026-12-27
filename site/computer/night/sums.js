// sums.js: the small sums of the scenes, apart from what draws them (night.js), so that a page that only shows pictures needs nothing else.
export const axes = turn => { const a = turn * Math.PI / 180; return { x: [Math.cos(a), 0, -Math.sin(a)], y: [0, 1, 0], z: [Math.sin(a), 0, Math.cos(a)] } }
export const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
/** Where a point of the world is, in the pixels of the set. */
export function look(view, p) { const l = (view.lean ?? 0) * Math.PI / 180, [x, y, z] = p.map((v, i) => v - view.eye[i]), c = Math.cos(l), s = Math.sin(l), Y = y * c - z * s, Z = z * c + y * s; return [view.middle[0] - x / Z * view.focal, view.middle[1] + Y / Z * view.focal] }
/** The projective map that sends the four corners (left top, right top, right foot, left foot) to the unit square, column after column. */
export function square([[x0, y0], [x1, y1], [x2, y2], [x3, y3]]) {
  const dx1 = x1 - x2, dx2 = x3 - x2, dx3 = x0 - x1 + x2 - x3, dy1 = y1 - y2, dy2 = y3 - y2, dy3 = y0 - y1 + y2 - y3, D = dx1 * dy2 - dx2 * dy1, g = (dx3 * dy2 - dx2 * dy3) / D, h = (dx1 * dy3 - dx3 * dy1) / D
  const [a, b, c, d, e, f] = [x1 - x0 + g * x1, x3 - x0 + h * x3, x0, y1 - y0 + g * y1, y3 - y0 + h * y3, y0]
  const A = e - f * h, B = c * h - b, C = b * f - c * e, E = f * g - d, F = a - c * g, G = c * d - a * f, H = d * h - e * g, I = b * g - a * h, J = a * e - b * d; return { to: [A, E, H, B, F, I, C, G, J], from: [a, d, g, b, e, h, c, f, 1] }
}

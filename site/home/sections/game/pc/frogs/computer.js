// The old computer of the marsh. It is the machine of the page Unbound, with the same measures (centimetres), cut in flat facets like the
// rest of this world, and simplified where nobody looks. It stands on two crates, on a few boards beside the path, and belongs to the
// ground: the lamps light it and the water shows it without a line for it. What is alive on its screen is in screen.js.
const { sin, cos, min, max, hypot, PI } = Math

/** How large it stands in a world of cubes of one metre: a little more than twice the real one. */
const K = 0.022
/** Where: the middle of its front, on the table; how far it turns towards the path; how far it leans back. */
const AT = [24, 1.72, 38.6], TURN = 0.24, LEAN = 0.035
/** The squares of the map it takes, how high the table is there (for the light), and how high the way is stopped (nobody climbs on it). */
export const ROOM = { cells: [[23, 38], [24, 38]], table: AT[1], stop: 2.6 }

// ---- the measures of the real one: the picture, the face around it, the things below it
const PIC = { w: 36, h: 21, bx: 0.46, by: 0.6, y: 14.68, z: -2.6 }, FACE = { w: 41.56, h: 27.66 }, CHIN = 1.88, FOOT = 1.55
// (Its plastic is greyer than the real one: the lantern, which is orange, makes it cream again. As it was, it looked like the wood of its table.)
const SHELL = [0.56, 0.58, 0.56], BEZEL = [0.30, 0.29, 0.27], DARK = [0.022, 0.021, 0.019], BOARD = [0.50, 0.51, 0.48], KEYS = [[0.62, 0.63, 0.59], [0.19, 0.18, 0.165], [0.80, 0.20, 0.36]], LEAF = [0.035, 0.36, 0.13], BEAD = [0.90, 0.20, 0.42]
const WOOD = ['#E0A564', '#D6995A', '#E7AF70', '#B07A45'], CRATE = 3, CAPS = 4 // (skins of the shader)

// ---- frames: where something is and which way it looks. X to the right as one faces it, Y up, Z towards you
const frame = (o, turn, lean) => { const [s, c, a, b] = [sin(turn), cos(turn), sin(lean), cos(lean)]; return { o, X: [c, 0, -s], Y: [-s * a, b, -c * a], Z: [s * b, a, c * b] } }
const at = ({ o, X, Y, Z }, [x, y, z]) => [0, 1, 2].map((i) => o[i] + (X[i] * x + Y[i] * y + Z[i] * z) * K)
const CASE = frame([AT[0], AT[1] + FOOT * K, AT[2]], TURN, LEAN), LOW = frame(AT, TURN, 0), BOARDS = frame(at(LOW, [-1.2, 0.75, 10.3]), TURN + 0.05, -0.07), LAID = { o: BOARDS.o, X: BOARDS.X, Y: BOARDS.Z.map((v) => -v), Z: BOARDS.Y }
const minus = (a, b) => a.map((v, i) => v - b[i]), cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], unit = (v) => { const l = hypot(...v) || 1; return v.map((x) => x / l) }

// ---- solids of flat facets
/** One flat piece, its corners turning left for who sees it. `uv`: a place in the letters of the keys. */
function facet(m, points, colour, { shade = 1, uv, skin = 0, glow = 0 } = {}) {
  let n = [0, 0, 0]; points.forEach((p, i) => { const c = cross(p, points[(i + 1) % points.length]); n = n.map((v, j) => v + c[j]) }); n = unit(n)
  const k = m.rows.length; points.forEach((p, i) => m.rows.push({ p, n, c: colour, shade, uv: uv ? uv[i] : [0, 0], sway: 0, floats: 0, glow, skin })); for (let i = 2; i < points.length; i++) m.index.push(k, k + i - 1, k + i)
}
/** A box in a frame, from one corner to the other; its back is left out. */
function brick(m, F, [x0, y0, z0], [x1, y1, z1], colour, more) {
  const V = (x, y, z) => at(F, [x, y, z]), put = (...p) => facet(m, p, colour, more)
  put(V(x0, y0, z1), V(x1, y0, z1), V(x1, y1, z1), V(x0, y1, z1)); put(V(x0, y1, z1), V(x1, y1, z1), V(x1, y1, z0), V(x0, y1, z0)); put(V(x0, y0, z0), V(x1, y0, z0), V(x1, y0, z1), V(x0, y0, z1))
  put(V(x1, y0, z1), V(x1, y0, z0), V(x1, y1, z0), V(x1, y1, z1)); put(V(x0, y0, z0), V(x0, y0, z1), V(x0, y1, z1), V(x0, y1, z0))
}
/** A rectangle with cut corners, seen from the front, turning left. `bx`, `by`: how far the middle of its sides bows out. */
function outline({ w, h, r, x = 0, y = 0, z = 0, bx = 0, by = 0 }, [nx, ny, nc] = [6, 4, 2]) {
  const a = w / 2 - r, b = h / 2 - r, P = [], corner = (cx, cy, from) => { for (let i = 0; i <= nc; i++) { const t = (from + i / nc) * PI / 2; P.push([cx + r * cos(t), cy + r * sin(t)]) } }, side = (x0, y0, x1, y1, n) => { for (let i = 1; i < n; i++) P.push([x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n]) }
  corner(a, b, 0); side(a, b + r, -a, b + r, nx); corner(-a, b, 1); side(-a - r, b, -a - r, -b, ny); corner(-a, -b, 2); side(-a, -b - r, a, -b - r, nx); corner(a, -b, 3); side(a + r, -b, a + r, b, ny)
  return P.map(([p, q]) => { const u = p / (w / 2), v = q / (h / 2); return [x + p + bx * u * (1 - v * v), y + q + by * v * (1 - u * u), z] })
}
/** Loops joined one after the other, from the hole in the middle outwards and to the back; one colour for each step. */
const skin = (m, F, loops, colours) => loops.slice(1).forEach((B, k) => { const A = loops[k].map((p) => at(F, p)), C = B.map((p) => at(F, p)); A.forEach((p, j) => { const n = (j + 1) % A.length; facet(m, [p, C[j], C[n], A[n]], colours[k]) }) })
/** A cord along some points. */
const cord = (m, points, r, colour) => points.slice(1).forEach((q, i) => { const p = points[i], d = unit(minus(q, p)), a = unit(cross(d, Math.abs(d[1]) > 0.8 ? [1, 0, 0] : [0, 1, 0])), b = cross(d, a), V = (o, s, t) => o.map((v, j) => v + (a[j] * s + b[j] * t) * r); for (const [s, t, u, v] of [[1, 1, 1, -1], [1, -1, -1, -1], [-1, -1, -1, 1], [-1, 1, 1, 1]]) facet(m, [V(p, s, t), V(p, u, v), V(q, u, v), V(q, s, t)].reverse(), colour) })

// ---- the case: one skin, from the edge of the glass to the back
function shell(m) {
  const hole = { w: PIC.w + 0.84 - 2 * PIC.bx, h: PIC.h + 0.84 - 2 * PIC.by, r: 2.1, y: PIC.y, bx: PIC.bx, by: PIC.by }, mouth = { w: PIC.w + 1.56, h: PIC.h + 1.56, r: 2.5, y: PIC.y, bx: 0.24, by: 0.18, z: -0.7 }, lip = { ...mouth, w: mouth.w + 1.3, h: mouth.h + 1.3, r: 3.1, z: 0 }
  const face = (d, z) => ({ w: FACE.w - 2 * d, h: FACE.h - 2 * d, r: max(0.6, 1.9 - d), y: FACE.h / 2, z }), tub = (w, h, y, z, r = 3) => ({ w: FACE.w * w, h: FACE.h * h, r, y: FACE.h * y, z })
  const loops = [{ ...hole, z: -5 }, { ...hole, z: -2.9 }, mouth, lip, face(0.85, 0), face(0.25, -0.25), face(0, -0.85), face(0, -12.2), face(0.45, -12.25), face(0.45, -12.8), tub(0.98, 0.975, 0.5, -13, 2), tub(0.905, 0.87, 0.469, -22.6), tub(0.747, 0.685, 0.401, -32.2), tub(0.674, 0.599, 0.373, -37), tub(0.64, 0.565, 0.373, -37.7)].map((o) => outline(o))
  skin(m, CASE, loops, [DARK, BEZEL, SHELL, SHELL, SHELL, SHELL, SHELL, DARK, DARK, DARK, SHELL, SHELL, SHELL, SHELL]); facet(m, loops.at(-1).map((p) => at(CASE, p)).reverse(), SHELL)
  facet(m, [[-19, 3, -5], [19, 3, -5], [19, 27, -5], [-19, 27, -5]].map((p) => at(CASE, p)), DARK) // (dark behind the glass)
  brick(m, LOW, [-FACE.w * 0.4, 0, -24], [FACE.w * 0.4, FOOT + 0.8, -2.9], DARK) // what it stands on, set back in the dark
  // below the picture: the badge, the loudspeaker, its lamp, the drive
  const [bx, by] = [-18.6, CHIN], disc = (cx, cy, r, from, to, n) => Array.from({ length: n + 1 }, (_, i) => { const a = (from + (to - from) * i / n) * PI; return at(CASE, [cx + r * cos(a), cy + r * sin(a), 0.05]) })
  for (const [a, b] of [[0.5, 1.25], [1.25, 2]]) facet(m, [at(CASE, [bx, by, 0.05]), ...disc(bx, by, 0.72, a, b, 4)], LEAF); facet(m, disc(bx + 0.36, by + 0.36, 0.27, 0, 1.75, 7), BEAD)
  for (let i = 0; i < 9; i++) brick(m, CASE, [-15.5 + i * 0.56, CHIN - 0.77, 0], [-15.28 + i * 0.56, CHIN + 0.77, 0.03], DARK)
  brick(m, CASE, [5.8, CHIN - 0.28, 0], [6.8, CHIN + 0.08, 0.12], [1, 0.5, 0.1], { glow: 6 })
  brick(m, CASE, [7.7, CHIN - 0.86, 0], [18.8, CHIN + 0.86, 0.16], SHELL.map((v) => v * 0.93)); brick(m, CASE, [8.8, CHIN + 0.08, 0], [17.6, CHIN + 0.36, 0.2], DARK); brick(m, CASE, [12.25, CHIN - 0.2, 0], [14.15, CHIN + 0.5, 0.24], DARK); brick(m, CASE, [16.4, CHIN - 0.62, 0], [17.7, CHIN - 0.26, 0.34], SHELL)
  // the vents of the tub, on its sides and on its top
  const wide = (z) => { const [a, b] = z > -22.6 ? [[0.98, 0.975, 0.5, -13], [0.905, 0.87, 0.469, -22.6]] : [[0.905, 0.87, 0.469, -22.6], [0.747, 0.685, 0.401, -32.2]], t = (z - a[3]) / (b[3] - a[3]), [w, h, y] = [0, 1, 2].map((i) => a[i] + (b[i] - a[i]) * t); return [FACE.w * w / 2 + 0.04, FACE.h * (y + h / 2) + 0.04] }
  for (let i = 0; i < 7; i++) { const z = -15 - i * 1.9, y = [FACE.h * 0.36, FACE.h * 0.66]; for (const s of [1, -1]) { const q = [[s * wide(z)[0], y[0], z], [s * wide(z - 0.8)[0], y[0], z - 0.8], [s * wide(z - 0.8)[0], y[1], z - 0.8], [s * wide(z)[0], y[1], z]].map((p) => at(CASE, p)); facet(m, s > 0 ? q : q.reverse(), DARK) } facet(m, [[-7, wide(z)[1], z], [7, wide(z)[1], z], [7, wide(z - 0.8)[1], z - 0.8], [-7, wide(z - 0.8)[1], z - 0.8]].map((p) => at(CASE, p)), DARK) }
}

// ---- the keyboard. The keys stand at the same places in every language; only their letters change
const ROWS = {
  en: ['`|1|2|3|4|5|6|7|8|9|0|-|=|back:2', 'tab:1.5|Q|W|E|R|T|Y|U|I|O|P|[|]|\\:1.5', 'ctrl:1.75|A|S|D|F|G|H|J|K|L|;|\'|return:2.25', 'shift:2.25|Z|X|C|V|B|N|M|,|.|/|shift:2.75', 'caps:1.5|alt:1.25| :7.5|alt:1.25|:1|esc:2.5'],
  fr: ['@|&|é|"|\'|(|§|è|!|ç|à|)|-|back:2', 'tab:1.5|A|Z|E|R|T|Y|U|I|O|P|^|$|*:1.5', 'ctrl:1.75|Q|S|D|F|G|H|J|K|L|M|ù|return:2.25', 'shift:2.25|W|X|C|V|B|N|,|;|:|=|shift:2.75', 'caps:1.5|alt:1.25| :7.5|alt:1.25|:1|esc:2.5'],
}, PAD = ['clr|=|/|*', '7|8|9|-', '4|5|6|+', '1|2|3', '0:2|.|enter'], U = 1.88, CELLS = [12, 7]
function keys(lang) {
  const all = [], line = (text, x, row, pad) => { for (const t of text.split('|')) { const [, label, w] = /^(.*?)(?::([\d.]+))?$/s.exec(t), k = +w || 1; if (label || k > 1) all.push({ label: label.trim(), x: x + k * U / 2, z: (row - 2) * U, w: k, row, tone: label === 'return' ? 2 : label.length > 1 || (pad && !/\d/.test(label)) ? 1 : 0 }); x += k * U } }
  ;(ROWS[lang] || ROWS.en).forEach((r, i) => line(r, -19.45 * U / 2, i)); PAD.forEach((r, i) => line(r, (15.45 - 19.45 / 2) * U, i, true)); return all
}
/** The place of a letter in their picture: a little inside, for the shader draws a groove at 0 and at 1. */
const cell = (i, a, b) => [0.04 + 0.92 * (i % CELLS[0] + a) / CELLS[0], 0.04 + 0.92 * (Math.floor(i / CELLS[0]) + b) / CELLS[1]]
/** All the letters on one picture, white on black. */
export function caps(lang) {
  const c = document.createElement('canvas'), x = c.getContext('2d'); c.width = 1024; c.height = 600; x.fillStyle = '#000'; x.fillRect(0, 0, 1024, 600); x.fillStyle = '#fff'; x.textBaseline = 'middle'
  keys(lang).forEach(({ label }, i) => { const [u, v] = cell(i, 0.5, 0.5), [l, t] = cell(i, 0.14, 0.32), big = label.length < 2; x.textAlign = big ? 'center' : 'left'; x.font = `500 ${big ? 42 : 25}px Fira, sans-serif`; x.fillText(label, (big ? u : l) * 1024, (big ? v : t) * 600 + (big ? 3 : 0)) }); return c
}
function board(m) {
  const H = 1.9, W = 39.2, D = 11.9, o = (d, z, r = 1.1) => outline({ w: W - 2 * d, h: D - 2 * d, r, z }, [1, 1, 2]), F = BOARDS
  skin(m, LAID, [o(1.05, H - 0.06, 0.2), o(1, H, 0.2), o(0.4, H, 0.8), o(0, H - 0.4), o(0, 0.3), o(0.4, 0)], [DARK, BOARD, BOARD, BOARD, BOARD]); facet(m, o(1.05, H - 0.05, 0.2).map((p) => at(LAID, p)), BOARD.map((v) => v * 0.2))
  keys('en').forEach((k, i) => {
    const low = H - 0.05, h = 0.95 + [0.12, 0, 0, 0.05, 0.1][k.row], tilt = [-0.10, -0.05, 0.02, 0.08, 0.11][k.row], a = k.w * U / 2 - 0.05, b = U / 2 - 0.05, c = a - 0.27, d = b - 0.23, y = (z) => low + h - tilt * z, tint = KEYS[k.tone]
    const foot = [[-a, b], [a, b], [a, -b], [-a, -b]].map(([x, z]) => at(F, [k.x + x, low, k.z + z])), top = [[-c, d], [c, d], [c, -d], [-c, -d]].map(([x, z]) => at(F, [k.x + x, y(z), k.z + z - 0.07]))
    for (const [j, n] of [[0, 1], [1, 2], [3, 0]]) facet(m, [foot[j], foot[n], top[n], top[j]], tint, { shade: 0.86 })
    // (a letter at the left end of a wide key; the rest of it is bare)
    const s = min(1, d / c), mid = [top[0].map((v, j) => v + (top[1][j] - v) * s), top[3].map((v, j) => v + (top[2][j] - v) * s)]; facet(m, [top[0], mid[0], mid[1], top[3]], tint, { skin: CAPS, uv: [cell(i, 0, 1), cell(i, 1, 1), cell(i, 1, 0), cell(i, 0, 0)] }); if (s < 0.99) facet(m, [mid[0], top[1], top[2], mid[1]], tint)
  })
}

/** Everything that stands there, put in the mesh of the ground. */
export function computer(m) {
  // two crates, three boards across them, a post at the corner of the boards
  for (const i of [0, 1]) m.box([23.5 + i, 1, 38.5], [1, 0.66, 1], WOOD[i], { edge: 1, skin: CRATE, foot: false }); for (let i = 0; i < 4; i++) for (let k = 0; k < 3; k++) m.box([23.3 + k * 0.7, 1.66, 38.065 + i * 0.29], [0.7, 0.06, 0.275], WOOD[i % 3]); m.box([22.98, -1, 39.7], [0.16, 2.55, 0.16], WOOD[3], { foot: false })
  shell(m); board(m)
  // the curled cord from the keyboard round the machine: small beads, and the other one, that goes over the edge and into the pond
  const from = [[17.6, 1, 4.4], [21.5, 0.7, 5], [25.5, 0.7, 1], [25.6, 0.7, -8], [22, 0.7, -18], [15, 0.7, -25]], bead = [0.055, 0.052, 0.047]; let n = 0
  for (let i = 1; i < from.length; i++) { const [a, b] = [from[i - 1], from[i]], l = hypot(...minus(b, a)), k = Math.round(l / 1.15); for (let j = 0; j < k; j++) { const p = at(LOW, a.map((v, c) => v + (b[c] - v) * j / k)), s = n++ % 2 ? 0.026 : 0.017; m.box([p[0], AT[1] + 0.002, p[2]], [s, 0.028, s], bead, { turn: n * 0.9, foot: false }) } }
  const y = AT[1] + 0.012; cord(m, [at(CASE, [-9, 3, -37]), at(LOW, [-11, 0.6, -39]), [23.42, y, 38.1], [23.2, y, 38.42], [23.05, y, 38.6], [22.94, y - 0.02, 38.64], [22.9, 1.2, 38.68], [22.88, 0.5, 38.72], [22.7, -0.6, 38.8]], 0.009, bead)
}

/** Does the case stand between a place and a lamp? `d`: the way to it. */
export function hides(x, y, z, dx, dy, dz) {
  const X = AT[0] - x, Z = AT[2] - 0.2 - z, k = max(0, min(1, (X * dx + Z * dz) / (dx * dx + dz * dz))); if ((X - dx * k) ** 2 + (Z - dz * k) ** 2 > 0.6 || y > AT[1] + 0.7) return false // (it passes beside)
  const p = minus([x, y, z], CASE.o), into = (v) => [CASE.X, CASE.Y, CASE.Z].map((a) => (a[0] * v[0] + a[1] * v[1] + a[2] * v[2]) / K), a = into(p), d = into([dx, dy, dz]), W = FACE.w / 2
  return [[-W, W, 0, FACE.h, -12.6, -1.5], [-W * 0.84, W * 0.84, 0, 22, -37, -12.6]].some((b) => { let t0 = 0, t1 = 1; for (let i = 0; i < 3; i++) { const k = 1 / (d[i] || 1e-9), u = (b[i * 2] - a[i]) * k, v = (b[i * 2 + 1] - a[i]) * k; t0 = max(t0, min(u, v)); t1 = min(t1, max(u, v)) } return t0 < t1 })
}

/** Its screen, for screen.js: where, how large (metres), and what the old tube does to a picture: its sides bow out, its corners are round. */
const kx = PIC.bx / (PIC.w / 2), ky = PIC.by / (PIC.h / 2)
export const SCREEN = {
  at: { ...CASE, o: at(CASE, [0, PIC.y, PIC.z]) }, size: PIC.w * K, format: [760, 443],
  bow: [(1 / (1 - kx) - 1) / (1 - ky) ** 2, (1 / (1 - ky) - 1) / (1 - kx) ** 2], round: 1.15 * K, ball: 60 * K, rise: 1.95 * K, sill: [(39.07 - at(CASE, [0, PIC.y, PIC.z])[2]) / cos(TURN), -(PIC.y + FOOT) * K, Math.tan(TURN)],
}

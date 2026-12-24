// The machine, its keyboard and the stage: solids made of numbers. Lengths are in centimetres, y is up, the water is y = 0.
import { PI, sin, cos, min, max, mix, clamp, add, cross, unit, length, place, times, at, along, dice } from './math.js'

/** What a surface is made of: the shader has one branch for each. */
export const KIND = { shell: 0, bezel: 1, board: 2, key: 3, wood: 4, cord: 5, foot: 6, post: 7 }

// ---- The measures. The picture is 4:3; everything else was drawn around it.
export const PICTURE = { w: 23.6, h: 17.7, y: 19.5, z: -3.05 }
const FACE = { w: 35.6, h: 32.4, r: 2.1 }, DECK = { y: 5.6, w: 104, planks: 7, plank: 10.3, gap: .55, thick: 2.8 }

// ---- Solids: closed loops joined one after the other.
/** A rounded rectangle, seen from the front, turning left: `n` = [points across, points up, points in a corner]. */
function outline({ w, h, r, x = 0, y = 0 }, [nx, ny, nc]) {
  r = max(1e-4, min(r, w / 2, h / 2)); const P = [], a = w / 2 - r, b = h / 2 - r
  const corner = (cx, cy, from) => { for (let i = 0; i <= nc; i++) { const t = (from + i / nc) * PI / 2; P.push([x + cx + r * cos(t), y + cy + r * sin(t)]) } }
  const side = (x0, y0, x1, y1, n) => { for (let i = 1; i < n; i++) P.push([x + mix(x0, x1, i / n), y + mix(y0, y1, i / n)]) }
  corner(a, b, 0); side(a, b + r, -a, b + r, nx); corner(-a, b, 1); side(-a - r, b, -a - r, -b, ny); corner(-a, -b, 2); side(-a, -b - r, a, -b - r, nx); corner(a, -b, 3); side(a + r, -b, a + r, b, ny)
  return P
}
class Solid {
  constructor() { Object.assign(this, { where: [], way: [], own: [], what: [], faces: [], boxes: [], count: 0 }) }
  /** Joins loops of points. Seen from outside, each loop turns left and the next one lies further back. `sharp`: loops where the surface breaks. */
  skin(loops, m, what, { sharp = [], own = p => p, ends = false } = {}) {
    const rows = []; loops.forEach((L, k) => { if (sharp.includes(k)) rows.push([L, k, -1], [L, k, 1]); else rows.push([L, k, 0]) })
    const n = loops[0].length, first = this.count
    rows.forEach(([L, k, side], row) => {
      const before = loops[side === 1 || k === 0 ? k : k - 1], after = loops[side === -1 || k === loops.length - 1 ? k : k + 1]
      for (let j = 0; j < n; j++) {
        const p = L[j], round = add(L[(j + 1) % n], L[(j + n - 1) % n], -1), back = add(after[j], before[j], -1)
        let w = cross(back, round); if (length(w) < 1e-7) { const q = k ? loops[k - 1] : loops[k + 1]; w = cross(back, add(q[(j + 1) % n], q[(j + n - 1) % n], -1)) } // (the point where a cap closes)
        w = unit(w); this.where.push(...at(m, p)); this.way.push(...along(m, w)); this.own.push(...own(p, w)); this.what.push(...what); this.count++
        if (row < rows.length - 1 && !(side === -1)) { const a = first + row * n + j, b = first + row * n + (j + 1) % n; this.faces.push(a, a + n, b, b, a + n, b + n) }
      }
    })
    return this
  }
  /** What stands in the way of light, for the baking: a plain box in the frame `group`. `tone` : how much light it gives back. */
  box(group, c, h, tone) { this.boxes.push({ group, c, h, tone }) }
}
/** A chain of steps between two outlines. */
const between = (a, b, n) => Array.from({ length: n }, (_, i) => { const t = (i + 1) / n, o = {}; for (const k in a) o[k] = mix(a[k], b[k], t); return o })
/** A quarter of a round edge, from facing the front to facing the side. `w`, `h`: the outline outside. */
const edge = (o, R, z, n, from = 0, to = 1) => Array.from({ length: n + 1 }, (_, i) => { const t = mix(from, to, i / n) * PI / 2, d = R * (1 - sin(t)); return { ...o, w: o.w - 2 * d, h: o.h - 2 * d, r: max(.05, o.r - d), z: z - R * (1 - cos(t)) } })
const cut = (o, n) => outline(o, n).map(([x, y]) => [x, y, o.z])
/** A tube along a path of points. */
function tube(S, path, r, sides, what) {
  let up = [0, 1, 0]; const loops = path.map((p, i) => {
    const t = unit(add(path[min(i + 1, path.length - 1)], path[max(i - 1, 0)], -1)); const a = unit(cross(up, t)); up = cross(t, a)
    return Array.from({ length: sides }, (_, j) => { const k = -j / sides * 2 * PI; return add(add(p, a, r * cos(k)), up, r * sin(k)) })
  })
  S.skin(loops, place([0, 0, 0]), what, { own: p => p })
}
/** A soft curve through points. */
const curve = (P, n) => { const o = []; for (let i = 0; i < P.length - 1; i++) for (let k = 0; k < n; k++) { const t = k / n, [a, b, c, d] = [P[max(0, i - 1)], P[i], P[i + 1], P[min(P.length - 1, i + 2)]]; o.push([0, 1, 2].map(j => .5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t * t * t))) } o.push(P.at(-1)); return o }

// ---- The case: one skin from the edge of the glass to the back.
function shell(S, M) {
  const N = [10, 9, 13], o = { x: 0, y: PICTURE.y }, mouth = { ...o, w: 28.2, h: 22.2, r: 2.7, z: -.42 }, glass = { ...o, w: 24.5, h: 18.6, r: 2.6, z: -3.3 }
  // the frame of the glass
  S.skin([{ ...glass, z: -4 }, glass, ...between(glass, mouth, 6)].map(q => cut(q, N)), M, [KIND.bezel, 0, 0, 0], { sharp: [1] })
  // the lip, the face, the round edge, the side, a groove, then the tub that holds the tube
  const lip = Array.from({ length: 5 }, (_, i) => { const t = i / 4 * 1.02; return { ...o, w: mouth.w + 2 * (.5 * sin(t)), h: mouth.h + 2 * (.5 * sin(t)), r: 2.7 + .5 * sin(t), z: -.42 + .42 * sin(t * 1.54) } })
  const face = { x: 0, y: FACE.h / 2, w: FACE.w, h: FACE.h, r: FACE.r }, R = 1.05, bend = edge(face, R, 0, 6), side = { ...face, z: -12.2 }, neck = { ...face, w: FACE.w - .9, h: FACE.h - .9, r: 1.8 }
  const tub = [[0, 34.9, 31.6, 1.9, 16.2], [.05, 34.9, 31.6, 1.9, 16.2], [.2, 34.2, 30.6, 2.4, 15.9], [.4, 32.2, 28.2, 3.2, 15.2], [.6, 29.4, 25.2, 3.8, 14.1], [.8, 26.6, 22.2, 4, 13], [.95, 24.8, 20.2, 4, 12.3], [1, 24, 19.4, 3.8, 12.1]].map(([t, w, h, r, y]) => ({ x: 0, y, w, h, r, z: mix(-13, -37, t) }))
  const back = [{ ...tub.at(-1), w: 23, h: 18.4, r: 3.4, z: -37.7 }, { ...tub.at(-1), w: 14, h: 11, r: 2, z: -37.7 }, { ...tub.at(-1), w: .01, h: .01, r: .001, z: -37.7 }]
  const loops = [...lip, ...between(lip.at(-1), bend[0], 9), ...bend.slice(1), ...between(bend.at(-1), side, 8), { ...neck, z: -12.25 }, { ...neck, z: -12.75 }, ...tub, ...back], g = lip.length + 9 + bend.length - 1 + 8 - 1
  S.skin(loops.map(q => cut(q, N)), M, [KIND.shell, 0, 0, 0], { sharp: [g, g + 1, g + 2, g + 3] })
  // what it stands on, set back in the dark
  const foot = { x: 0, w: 27, h: 21, r: 3, y: 16 }
  S.skin([[0, 27], [.3, 27.6], [2.3, 27.6], [2.6, 26]].map(([z, w]) => outline({ ...foot, w, h: w - 6 }, [4, 4, 5]).map(([x, y]) => [x, z - 2.6, y - 32])), M, [KIND.foot, 0, 0, 0], { sharp: [1, 2] })
  const T = .62, t = PICTURE.y + 11.4, b = PICTURE.y - 11.4
  S.box(1, [0, (t + FACE.h) / 2, -6.3], [17.7, (FACE.h - t) / 2, 6.2], T); S.box(1, [0, b / 2, -6.3], [17.7, b / 2, 6.2], T)
  for (const s of [-1, 1]) S.box(1, [s * 16, PICTURE.y, -6.3], [1.7, 11.4, 6.2], T)
  S.box(1, [0, PICTURE.y, -4.4], [14.3, 11.4, .8], .06); S.box(1, [0, 15.8, -17.5], [16.6, 14.8, 4.8], T); S.box(1, [0, 14, -26], [14.6, 12.4, 4.6], T); S.box(1, [0, 12.4, -34], [12.4, 10, 3.6], T); S.box(1, [0, -1.3, -16], [13.4, 1.3, 10.4], .1)
}

// ---- The keyboard.
const ROWS = {
  en: ['`|1|2|3|4|5|6|7|8|9|0|-|=|back:2', 'tab:1.5|Q|W|E|R|T|Y|U|I|O|P|[|]|\\:1.5', 'ctrl:1.75|A|S|D|F|G|H|J|K|L|;|\'|return:2.25', 'shift:2.25|Z|X|C|V|B|N|M|,|.|/|shift:2.75', 'caps:1.5|alt:1.25| :7.5|alt:1.25|:1|esc:2.5'],
  fr: ['@|&|é|"|\'|(|§|è|!|ç|à|)|-|back:2', 'tab:1.5|A|Z|E|R|T|Y|U|I|O|P|^|$|*:1.5', 'ctrl:1.75|Q|S|D|F|G|H|J|K|L|M|ù|return:2.25', 'shift:2.25|W|X|C|V|B|N|,|;|:|=|shift:2.75', 'caps:1.5|alt:1.25| :7.5|alt:1.25|:1|esc:2.5'],
}
const PAD = ['clr|=|/|*', '7|8|9|-', '4|5|6|+', '1|2|3|', '0:2|.|enter']
function board(S, M, lang) {
  const W = 40.6, D = 15.2, H = 1.9, U = 1.88, keys = [], top = H + .02
  const body = { x: 0, y: 0, w: W, h: D, r: 1.1 }, flat = (o, y) => outline(o, [26, 9, 4]).map(([x, z]) => [x, y, z])
  const rim = edge(body, .5, 0, 4).reverse().map(q => flat(q, H + q.z)) // (the round edge, from the side to the top)
  S.skin([flat({ ...body, w: W - .8, h: D - .8 }, 0), flat(body, .35), flat(body, .9), ...rim, ...[.9, .74, .56, .38, .2, .04].map(k => flat({ ...body, w: W * k + (k > .8 ? 1.4 : 0), h: D * k * (k > .8 ? 1 : .96), r: 1.1 * k }, H))], M, [KIND.board, 0, 0, 0], { sharp: [1] })
  S.box(2, [0, H / 2 - .05, 0], [W / 2 - .1, H / 2 - .05, D / 2 - .1], .5)
  const put = (label, x, z, w, row, tone) => {
    const cell = keys.push({ label, w, tone }) - 1, lift = [.12, 0, 0, .05, .1][row] ?? 0, tilt = [-.10, -.05, .02, .08, .11][row] ?? 0, g = .1, w0 = w * U - g, d0 = U - g, h = .92 + lift, inset = .27, space = w > 5
    const ring = (ww, dd, r, y, dz = 0) => outline({ x, y: z + dz, w: ww, h: dd, r }, [2, 2, 3]).map(([px, pz]) => { const u = (px - x) / (w0 / 2), v = (pz - z) / (d0 / 2), dish = space ? -.05 * v * v : .075 * (1 - min(1, u * u * (w > 1.2 ? .5 : 1))); return [px, top + y + (y > .5 ? -tilt * (pz - z) - (y >= h ? dish : dish * .5) : 0), pz] })
    const tw = w0 - inset * 2, td = d0 - inset * 1.7, dz = -.07
    const own = p => [(p[0] - x) / (tw / 2) , (p[2] - z - dz) / (td / 2), 0]
    S.skin([ring(w0, d0, .16, 0), ring(w0 - .04, d0 - .04, .16, .12), ring(tw + .16, td + .16, .26, h - .1, dz), ring(tw + .05, td + .05, .24, h - .025, dz), ring(tw - .08, td - .08, .2, h, dz), ring(tw * .6, td * .6, .14, h, dz), ring(tw * .25, td * .25, .06, h, dz), ring(.002, .002, .0005, h, dz)], M, [KIND.key, cell, tone, w], { own })
    S.box(2, [x, top + h / 2 - .04, z + dz / 2], [w0 / 2 - .13, h / 2 - .06, d0 / 2 - .13], tone === 1 ? .22 : tone === 2 ? .4 : .6)
  }
  const left = -W / 2 + 1.25, z0 = -D / 2 + 1.6 + 2.05
  const line = (text, x, z, row, all) => { for (const t of text.split('|')) { const [, label, w] = /^(.*?)(?::([\d.]+))?$/s.exec(t), k = +w || 1, soft = label.length > 1 || (all && !/\d/.test(label)); if (label !== '' || k > 1) put(label.trim(), x + k * U / 2, z, k, row, label === 'return' ? 2 : soft ? 1 : 0); x += k * U } }
  ;(ROWS[lang] || ROWS.en).forEach((r, i) => line(r, left, z0 + i * U, i)); PAD.forEach((r, i) => line(r, left + 15.45 * U, z0 + i * U, i, true))
  for (let i = 0; i < 10; i++) put('F' + (i + 1), left + (i * 1.32 + floorGroup(i) * .5 + .62) * U, z0 - 1.5 * U + .15, 1.24, 0, 1)
  return keys
}
const floorGroup = i => (i > 4 ? 1 : 0)
/** The same keys, by the place they have on the visitor's own keyboard. */
export const CODES = 'Backquote Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace Tab KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Backslash CapsLock KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Enter ShiftLeft KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight ControlLeft AltLeft Space AltRight Escape NumLock NumpadEqual NumpadDivide NumpadMultiply Numpad7 Numpad8 Numpad9 NumpadSubtract Numpad4 Numpad5 Numpad6 NumpadAdd Numpad1 Numpad2 Numpad3 Numpad0 NumpadDecimal NumpadEnter F1 F2 F3 F4 F5 F6 F7 F8 F9 F10'.split(' ')

// ---- The stage: planks across, two beams below, four posts in the water.
function stage(S, G) {
  const d = dice(7), { w, planks, plank, gap, thick, y } = DECK, deep = planks * (plank + gap) - gap, list = []
  for (let i = 0; i < planks; i++) {
    const z = -deep / 2 + i * (plank + gap) + plank / 2, W = plank + (d() - .5) * .5, L = w + (d() - .5) * 3.4, x = (d() - .5) * 2.2, lift = (d() - .5) * .34, roll = (d() - .5) * .022, turn = (d() - .5) * .006
    const M = times(G, [cos(turn), 0, -sin(turn), 0, 0, cos(roll), sin(roll), 0, sin(turn), -sin(roll), cos(roll), 0, x, y - thick / 2 + lift, z, 1]), o = { w: W, h: thick, r: .42 }
    const steps = [[-L / 2, .7], [-L / 2 + .14, .2], [-L / 2 + .5, 0]]; for (let k = 1; k < 40; k++) steps.push([-L / 2 + .5 + (L - 1) * k / 40, 0]); steps.push([L / 2 - .5, 0], [L / 2 - .14, .2], [L / 2, .7])
    const loops = steps.map(([px, i]) => outline({ ...o, w: W - i, h: thick - i, r: .42 }, [5, 2, 3]).map(([pz, py]) => [px, py, pz])), cap = (x, k) => outline({ ...o, w: W * k, h: thick * k, r: .1 }, [5, 2, 3]).map(([pz, py]) => [x, py, pz])
    S.skin([cap(-L / 2, .02), ...loops, cap(L / 2, .02)], M, [KIND.wood, i, d(), 0], { sharp: [1, loops.length] })
    S.box(0, [x, y - thick / 2 + lift - .05, z], [L / 2 - .1, thick / 2 - .05, W / 2 - .08], .24); list.push({ z, W, L, x })
  }
  for (const x of [-w / 2 + 16, w / 2 - 16]) { // (all of it far enough under the planks not to be seen from where one stands)
    const beam = { x, y: y - thick - 1.7, w: 6.6, h: 3.6, r: .4 }, front = deep / 2 - 19, long = deep - 23, half = k => outline({ ...beam, w: beam.w * k, h: beam.h * k, r: .4 * k }, [2, 2, 3])
    S.skin([[0, .01], [0, .96], [.3, 1], [long - .3, 1], [long, .96], [long, .01]].map(([z, k]) => half(k).map(([px, py]) => [px, py, front - z])), G, [KIND.post, 1, 0, 0], { sharp: [1, 4] }); S.box(0, [x, beam.y, front - long / 2], [3.2, 1.7, long / 2], .2)
    for (const z of [front - long + 5, front - 5]) S.skin([4.6, 2.6, 1, 0, -1, -4, -9].map(h => Array.from({ length: 28 }, (_, j) => { const t = -j / 28 * 2 * PI, r = 4 + .13 * sin(3 * t + x) + .08 * sin(7 * t); return [x + r * cos(t), h, z + r * sin(t)] })), G, [KIND.post, 0, 0, 0])
  }
  return { list, deep }
}

/** Everything that stands on the water. `lang` changes the letters of the keyboard. */
export function model(lang = 'en') {
  const S = new Solid(), G = place([13, 0, -3], .10), machine = place([1, DECK.y + 2.6, -4], -.45, .075), kb = place([-11, DECK.y + .25, 21.4], -.36, -.105)
  // (the back of the keyboard is up on its two feet)
  const lifted = times(kb, place([0, .9, 0])), deck = stage(S, G); shell(S, machine); const keys = board(S, lifted, lang)
  for (const x of [-16.5, 16.5]) S.skin([0, .2, 2.4].map(h => outline({ x, y: -6.6, w: 3, h: .8, r: .3 }, [1, 1, 3]).map(([px, pz]) => [px, h - 2.2, pz])), lifted, [KIND.foot, 0, 0, 0])
  // the coiled cord from the keyboard to the machine, and the one that goes into the pond
  const a = at(lifted, [14.6, 1, -7.4]), b = at(machine, [12.2, 1.7, .2]), low = DECK.y + .85, soft = curve([a, [a[0] + 2.2, low, a[2] - 2.6], [a[0] + 8.2, low, a[2] + 1.5], [a[0] + 11.2, low, a[2] - 5.2], [mix(a[0], b[0], .9) + 6, low + .1, b[2] + 5.4], add(b, along(machine, [0, 0, 1]), 2.6), b], 60)
  const coil = []; let turn = 0; soft.forEach((p, i) => { const t = unit(add(soft[min(i + 1, soft.length - 1)], soft[max(0, i - 1)], -1)), u = unit(cross(t, [0, 1, 0])), v = cross(u, t), k = min(1, i / 26, (soft.length - 1 - i) / 26), r = .5 * clamp(k * 1.6 - .5); for (let q = 0; q < 4; q++) { const w = turn += .235 * (r > 0 ? 1.6 : 1); coil.push(add(add(add(p, soft[min(i + 1, soft.length - 1)].map((c, j) => (c - p[j]) * q / 4)), u, r * cos(w)), v, r * sin(w))) } })
  tube(S, coil, .15, 6, [KIND.cord, 0, 0, 0])
  // a plug at each end
  const plug = (m, r, l) => S.skin([[0, .8], [0, 1], [l * .62, 1], [l * .7, .8], [l, .62], [l, .01]].map(([z, k]) => Array.from({ length: 14 }, (_, j) => [r * k * cos(j / 7 * PI), r * k * sin(j / 7 * PI), -z])), m, [KIND.cord, 0, 0, 0], { sharp: [1, 4] })
  plug(times(machine, [-1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 12.2, 1.75, -.1, 1]), .62, 2.3); plug(times(lifted, place([14.6, 1, -7.3])), .55, 1.9)
  const c = at(machine, [9, 3.4, -37.4]), y = DECK.y + .34, wire = curve([c, add(c, along(machine, [.2, -.1, -1]), 3), [c[0] + 9, y, c[2] - 4], [c[0] + 21, y, c[2] + 7], [c[0] + 25, y, c[2] + 21], [c[0] + 21.5, y, c[2] + 37], [c[0] + 25.6, y, c[2] + 52], [c[0] + 26.2, y - 1.4, c[2] + 56.4], [c[0] + 26.4, 0, c[2] + 57.4], [c[0] + 26.8, -9, c[2] + 57.8]], 16)
  tube(S, wire, .34, 8, [KIND.cord, 1, 0, 0])
  // light needs to know where the picture is: its middle, and its two axes
  const screen = times(machine, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, PICTURE.y, PICTURE.z, 1])
  // the glass: a piece of a sphere behind the opening, its middle a little behind the front of the case
  const R = 34, rise = 1.75, gx = 26, gy = 20, glass = { where: [], way: [], faces: [] }
  for (let j = 0; j <= gy; j++) for (let i = 0; i <= gx; i++) { const x = (i / gx - .5) * 26.4, y = (j / gy - .5) * 20.6, z = Math.sqrt(R * R - x * x - y * y) - R + rise; glass.where.push(...at(screen, [x, y, z])); glass.way.push(...along(screen, unit([x, y, z - rise + R]))); if (i < gx && j < gy) { const k = j * (gx + 1) + i; glass.faces.push(k, k + 1, k + gx + 1, k + 1, k + gx + 2, k + gx + 1) } }
  return { solid: S, glass, keys, screen, deck: { ...deck, frame: G, y: DECK.y, w: DECK.w }, groups: [G, machine, lifted], coil: soft, wire }
}

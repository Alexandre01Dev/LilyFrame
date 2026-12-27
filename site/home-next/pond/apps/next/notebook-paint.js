// What is drawn is kept as paths: so the mirror still opens what the hand has left, and they make the SVG. A thing: { d: its path,
// ink ('' rubs out), a: opacity, m: repeated by the mirror, w: how much wider }, or { lotus: its three colours }.
import { PI, sin, cos, min, floor, atan2, clamp, mix } from '../tools.js'
const { hypot, ceil, abs, sign } = Math, short = P => P.map(v => +v.toFixed(1)), shape = P => `M${short(P)}Z`
export const W = 680, H = 440, CX = 340, CY = 220, LINE = 334, FLIP = [1, 0, 0, -.5, 0, LINE * 1.5] // the sheet, its heart, the edge of the water, and what the water does

export const disc = (x, y, r) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z`
/** A petal from (x, y), turned by `a`, `l` long, as plump as `w`. */
export const petal = (x, y, a, l, w) => { const p = (u, v) => short([x + sin(a) * u * l + cos(a) * v * w, y - cos(a) * u * l + sin(a) * v * w]); return `M${p(0, 0)}C${[p(.3, 1), p(.72, 1), p(1, 0), p(.72, -1), p(.3, -1), p(0, 0)]}Z` }
/** A line `w` wide, which the points of a hand only pull. `thin` at both ends, a short one is a petal already. */
export const stroke = (P, w, thin) => {
  const S = [P[0]], L = [], R = [], gap = (a, b) => hypot(a[0] - b[0], a[1] - b[1]); let all = 0, was, discs = ''
  P.forEach((b, i) => { const a = S.at(-1), c = P[i + 1]?.map((v, k) => (v + b[k]) / 2) ?? b, n = ceil(gap(a, c) / 4); if (i) for (let j = 1; j <= n; j++) S.push(a.map((v, k) => mix(mix(v, b[k], j / n), mix(b[k], c[k], j / n), j / n))) })
  const far = S.map((p, i) => all += gap(p, S[i - 1] ?? p)); if (all < 3) return disc(...P[0], w / 2)
  S.forEach((p, i) => { // where it turns short, discs do the work
    const [x, y] = p, a = S[i - 1] ?? p, b = S[i + 1] ?? p, t = atan2(b[1] - a[1], b[0] - a[0]), h = w / 2 * (thin ? sin(clamp(min(far[i], all - far[i]) / min(w * 2.6, all / 2), .05, 1) * PI / 2) : 1), d = (t - was + 3 * PI) % (2 * PI) - PI, tight = gap(p, a) < h * abs(d), l = tight && d > 0 ? 0 : h, r = tight && d < 0 ? 0 : h
    if (tight || !thin && !(far[i] % all)) discs += disc(x, y, h); L.push([x - sin(t) * l, y + cos(t) * l]); R.unshift([x + sin(t) * r, y - cos(t) * r]); was = t
  }); return shape([...L, ...R].flat()) + discs
}

// the mirror: how each copy is turned, and how strong it is (between two numbers, the last one is half there)
const ONE = [1, 0, 0, 1, 0, 0, 1], ORDER = [6, -6, 5, -5, 4, -4, 3, -3, 2, -2, 1, -1, 0], there = (q, n) => clamp(q < 0 ? n + 2 * q : n - 2 * q + 1, 0, 1)
export const copies = n => ORDER.filter(q => there(q, n)).map(q => { const t = q / n * 2 * PI, c = cos(t), s = sin(t); return [c, s, -s, c, CX - c * CX + s * CY, CY - s * CX - c * CY, there(q, n)] })

// the lotus, in profile or (o: 1) seen from above with n petals; the boat
export const LOTUS = { lotus: ['#2f9e63', '#e2558e', '#f896bc'] }, SUNSET = [
  { ink: '#FFBD64', d: disc(380, 193, 81) },
  { ink: '#449B81', d: 'M75 332Q161 145 330 274Q476 157 605 332Z' },
  { ink: '#185E58', d: 'M125 332Q285 199 452 332ZM424 332L489 149L562 332Z' },
]
const FAN = [[0, 196, 48], [.36, 140, 38], [.7, 178, 46], [1.02, 124, 34], [1.36, 150, 40]], bloom = ([pad, dark, light], n, o) => {
  const y = mix(300, CY, o), Y = mix(334, CY, o), R = mix(172, 106, o), r = mix(38, 106, o), out = [{ ink: pad, d: `M${CX + .949 * R} ${Y + .315 * r}A${R} ${r} 0 1 1 ${CX + .998 * R} ${Y - .06 * r}L${CX + 6 - 6 * o} ${mix(336, CY, o)}Z` }]
  for (const [half, ink, l, w] of [[0, dark, 134, 41], [.5, light, 92, 30]]) for (const k of ORDER) { const q = k - sign(k) * half, [a, L, V] = FAN[2 * abs(q)] ?? [1.4, 0, 0], long = mix(L, l * there(q, n), o); if (long > 1 && (k || !half)) out.push({ ink, d: petal(CX, y, mix(sign(q) * a, q / n * 2 * PI, o), long, mix(V, w * min(1, 7 / n), o)) }) }
  return [...out, { ink: '#FFC24D', d: disc(CX, y, 15 * o) }]
}

const list = (s, open) => s.things.flatMap(o => o.lotus ? bloom(o.lotus, s.n, open) : o).flatMap(o => (o.m ? copies(s.n) : [ONE]).map(M => [o, M.slice(0, 6), (o.a ?? 1) * M[6]]))
/** A whole sheet on the canvas `c`: `k` dots for one unit, from X; `t`: where the water is; `veil`: laid over what is there. */
export const render = (c, s, k, X, open = 0, t = 0, veil = 1) => {
  const { width: w, height: h } = c, x = c.getContext('2d'), own = c.own ??= document.createElement('canvas'), edge = floor(LINE * k), wash = (ink, y) => { x.fillStyle = ink; x.fillRect(0, y, w, h) }
  const layer = flip => {
    own.width = w; own.height = h; const x = own.getContext('2d'); x.setTransform(k, 0, 0, k, -X * k, 0); if (flip) x.transform(...FLIP)
    for (const [o, M, a] of list(s, open)) { const p = o.p ??= new Path2D(o.d); x.save(); x.transform(...M); x.globalAlpha = a; if (!o.ink) x.globalCompositeOperation = 'destination-out'; x.fillStyle = x.strokeStyle = o.ink || '#000'; x.fill(p); if (o.w) { x.lineWidth = o.w; x.stroke(p) } x.restore() }
  }
  x.globalAlpha = veil; wash(s.paper, 0)
  if (s.sea) { wash(s.sea, edge); if (s.on) { layer(true); x.globalAlpha = veil / 2; for (let y = edge; y < h; y += 3) x.drawImage(own, 0, y, w, 3, sin(y / k * .26 - t) * 2.4 * k, y, w, 3); x.globalAlpha = veil } } // the water gives it back
  layer(); x.drawImage(own, 0, 0); x.globalAlpha = 1
}
export const svg = (s, open) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}"><path fill="${s.paper}" d="M0 0H${W}V${H}H0Z"/>${s.sea ? `<path fill="${s.sea}" d="M0 ${LINE}H${W}V${H}H0Z"/>${s.on ? `<use href="#a" opacity=".5" transform="matrix(${FLIP})"/>` : ''}` : ''}<g id="a">${list(s, open).map(([o, M, a]) => `<path fill="${o.ink || s.paper}" stroke="${o.ink}" stroke-width="${o.w ?? 0}" opacity="${a}" transform="matrix(${M})" d="${o.d}"/>`).join('')}</g></svg>`

const N = W + 2, SIDES = [[-N, 0, 1], [1, 1, N + 1], [N, N + 1, N], [-1, N, 0]]
/** What a colour poured at (px, py) covers, as a path around it, or nothing if it is the paper. D: the dots of the sheet. */
export const pour = (D, px, py, low) => {
  const M = new Uint8Array(N * (H + 2)), at = (x, y) => (y + 1) * N + x + 1, dot = i => ((floor(i / N) - 1) * W + i % N - 1) * 4, C = dot(at(px, py)), heap = [at(px, py)], next = {}; let out = ''
  while (heap.length) { const i = heap.pop(), x = i % N, k = dot(i); if (M[i] || !x || x > W || i < N || i > N * (H + 1) || abs(D[k] - D[C]) + abs(D[k + 1] - D[C + 1]) + abs(D[k + 2] - D[C + 2]) > 60) continue; M[i] = 1; heap.push(i - 1, i + 1, i - N, i + N) }
  if ([0, W - 1].every(x => M[at(x, 0)] && M[at(x, low)])) return
  M.forEach((v, i) => { if (v) for (const [o, a, b] of SIDES) if (!M[i + o]) (next[i + a] ??= []).push(i + b) }) // walks around it, then smooths
  for (const from in next) { const l = []; for (let v = +from, to; to = next[v];) { l.push(v); if (to.length < 2) delete next[v]; v = to.pop() } if (l.length > 17) out += shape(l.flatMap((_, i) => { if (i % 2) return []; let x = 0, y = 0; for (let k = -3; k < 4; k++) { const v = l.at((i + k) % l.length); x += v % N - 1; y += floor(v / N) - 1 } return [x / 7, y / 7] })) }
  return out
}

// The frog of Froglet, as its own site draws it (froglet, Site/home/ambush.js, walk.js, puppet.js): paths in an SVG, built from joints. She sits, her hands
// and her feet stay on the ground, the rest follows. Nothing of the drawing is changed here but one thing: `scarf`, by which one tells the friends apart.
const NS = 'http://www.w3.org/2000/svg', { sin: S, cos: C, PI, abs, max, min, hypot, exp } = Math
export const el = (n, p, a = {}) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); p?.append(e); return e }, set = (e, k, v) => e.setAttribute(k, v), mix = (a, b, t) => a + (b - a) * t, clamp = (x, a, b) => max(a, min(b, x))
const doux = t => t * t * (3 - 2 * t), mel = mix, HEAD = 'M84,300 C90,262 100,225 112,186 C123,142 140,123 176,121 L540,112 C574,111 583,132 560,152 C492,210 332,274 210,316 C188,324 150,330 118,322 C92,314 86,290 84,300 Z'
const CHIN = 'M188,290 C300,256 462,190 530,136 C554,128 560,146 540,157 C474,208 330,275 212,311 C194,314 178,300 188,290 Z', HINGE = [200, 306]
export const TONGUE = '#FF6F61', GROUND = 800
const p1 = p => p[0].toFixed(1) + ',' + p[1].toFixed(1), G = '#86C440', FAR = '#6FAE33', EDGE = '#5B9A28', YELLOW = '#FFD25A', PUPIL = '#173D2B'
let count = 0
const near = (a, b, dt, k) => mix(a, b, 1 - exp(-dt * k))
function contour(P, w) {                      // le bord d'un trait dont la largeur change, bouts ronds
  const A = [], B = [], n = P.length
  for (let i = 0; i < n; i++) { const a = P[max(0, i - 1)], b = P[min(n - 1, i + 1)], l = hypot(b[0] - a[0], b[1] - a[1]) || 1, x = -(b[1] - a[1]) / l * w[i], y = (b[0] - a[0]) / l * w[i]; A.push([P[i][0] + x, P[i][1] + y]); B.push([P[i][0] - x, P[i][1] - y]) }
  const e = w[n - 1].toFixed(1), s = w[0].toFixed(1)
  return `M${A.map(p1).join('L')}A${e},${e} 0 0 0 ${p1(B[n - 1])}L${B.reverse().map(p1).join('L')}A${s},${s} 0 0 0 ${p1(A[0])}Z`
}
function tube(Q, W, pas = 9) {               // une courbe par des points, une largeur a chaque point
  const P = [], w = [], n = Q.length - 1, g = i => Q[max(0, min(n, i))]
  for (let i = 0; i < n; i++) for (let j = 0; j < pas + (i === n - 1); j++) {
    const t = j / pas, [a, b, c, d] = [g(i - 1), g(i), g(i + 1), g(i + 2)], f = k => .5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t * t * t)
    P.push([f(0), f(1)]); w.push(mel(W[i], W[i + 1], doux(t)) / 2)
  }
  return contour(P, w)
}
function limb(a, b, h, W) {                   // un bras souple : un seul arrondi
  const dx = b[0] - a[0], dy = b[1] - a[1], c = [a[0] + dx * .5 + dy * h * 2, a[1] + dy * .5 - dx * h * 2], P = [], w = []
  for (let i = 0; i <= 14; i++) { const t = i / 14, u = 1 - t; P.push([u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]]); w.push((t < .5 ? mel(W[0], W[1], doux(t * 2)) : mel(W[1], W[2], doux(t * 2 - 1))) / 2) }
  return contour(P, w)
}
/** A hand or a foot flat on the ground: a palm and three fingers with round tips. */
const paw = (x, y, s, spread) => [[1, -9], [.8, 4], [.46, 11]].map(([a, b]) => { const tx = x + spread * a, ty = y + b * s, r = (11.5 * s).toFixed(1); return tube([[x - 12 * s, y - 14 * s], [x + spread * a * .5, y - 12 * s + b * .5], [tx, ty]], [36 * s, 17 * s, 13 * s], 5) + `M${(tx - r).toFixed(1)},${ty.toFixed(1)}a${r},${r} 0 1 0 ${2 * r},0a${r},${r} 0 1 0 ${-2 * r},0Z` }).join('')

export function figure(svg, scarf = '#FF6F61') {
  const id = 'amb' + ++count, all = el('g', svg), defs = el('defs', all), clips = {}
  const shadow = el('ellipse', all, { cx: 110, cy: GROUND + 2, rx: 250, ry: 10, fill: '#0F5C50', opacity: .09 })
  const part = (fill, p = all) => el('path', p, { fill, 'stroke-linejoin': 'round' })
  // a line where one part passes over another: seen only inside the part below
  let seams = 0; const seam = (under, from = .12, to = .5) => {                   // it fades in from the joint, as a fold of skin does
    if (!clips[under]) clips[under] = el('path', el('clipPath', defs, { id: id + under })); const n = id + 'f' + ++seams, fade = el('linearGradient', defs, { id: n, gradientUnits: 'userSpaceOnUse' }); for (const [o, a] of [[0, 0], [from, 0], [to, 1]]) el('stop', fade, { offset: o, 'stop-color': EDGE, 'stop-opacity': a })
    const line = el('path', el('g', all, { 'clip-path': `url(#${id}${under})` }), { fill: 'none', stroke: `url(#${n})`, 'stroke-width': 12, 'stroke-linejoin': 'round' }); return (d, a, b) => { set(line, 'd', d); if (a) { set(fade, 'x1', a[0]); set(fade, 'y1', a[1]); set(fade, 'x2', b[0]); set(fade, 'y2', b[1]) } } }
  const legF = part(FAR), armF = part(FAR), body = part(G)
  const head = el('g', all), eyeF = el('g', head); el('circle', eyeF, { cx: 338, cy: 118, r: 50, fill: YELLOW }); const pupF = el('g', eyeF); el('rect', pupF, { x: -21, y: -21, width: 42, height: 42, rx: 7, fill: PUPIL }); el('circle', pupF, { cx: 10, cy: -10, r: 6.5, fill: '#fff' }); const lidF = el('circle', head, { cx: 338, cy: 118, r: 49, fill: G, opacity: 0 })
  const throat = el('path', head, { fill: G }), palate = el('path', head, { fill: '#B8443B' }), root = el('path', head, { fill: 'none', stroke: TONGUE, 'stroke-width': 36, 'stroke-linecap': 'round' }), chin = el('path', head, { d: CHIN, fill: G })
  el('path', head, { d: HEAD, fill: G }); const eye = el('g', head), iris = el('circle', eye, { cx: 258, cy: 142, r: 62, fill: YELLOW }), pup = el('g', eye); el('rect', pup, { x: -27, y: -27, width: 54, height: 54, rx: 8, fill: PUPIL }); el('circle', pup, { cx: 13, cy: -13, r: 8.5, fill: '#fff' })
  const lid = el('g', head, { opacity: 0 }); el('circle', lid, { cx: 258, cy: 142, r: 61, fill: G }); el('path', lid, { d: 'M224,140C238,166 278,166 292,140', fill: 'none', stroke: PUPIL, 'stroke-width': 11, 'stroke-linecap': 'round' })
  const knot = part(scarf), band = part(scarf), fold = el('path', all, { fill: 'none', stroke: '#0B2A22', 'stroke-opacity': .22, 'stroke-width': 7, 'stroke-linecap': 'round' })
  const shinSeam = seam('body', 0, .01), shin = part(G), footSeam = seam('shin', 0, .01), foot = part(G), thighSeamLow = seam('shin', 0, .3), thighSeam = seam('body', .16, .62), thigh = part(G), armSeam = seam('body', .1, .42), arm = part(G)
  const P = { rise: 0, dx: 0, tilt: -10, mouth: 0, px: 6, py: 0, iris: 1, shut: 0, breath: 0, gulp: 0 }; let blink = 2, mouthAt = [530, 160], N = [0, 0], turn = 0
  // the mouth: the chin turns around its hinge
  const jaw = () => { const a = 25 * P.mouth * PI / 180, q = (x, y) => [HINGE[0] + (x - HINGE[0]) * C(a) - (y - HINGE[1]) * S(a), HINGE[1] + (x - HINGE[0]) * S(a) + (y - HINGE[1]) * C(a)], e = q(540, 158); return { q, e, l: [(526 + e[0]) / 2 - 14, (150 + e[1]) / 2 + 8] } }
  /** Where the neck and the mouth are, and how the head leans: what `point` and `mouth` answer from. The lines follow in draw(). */
  const stand = () => { N = [214 + 40 * P.rise + P.dx, 548 - 34 * P.rise - 4 * P.breath]; turn = P.tilt; mouthAt = jaw().l }
  function draw() {
    stand(); const r = P.rise, b = P.breath, H = [-28 + 26 * r, 702 - 34 * r], K = [138 + 18 * r, 648 - 40 * r]
    { const n = (x, y) => [N[0] + x, N[1] + y], w = 6 * S(b * 1.3 + r * 5); set(knot, 'd', tube([n(70, 22), n(92 + w, 62), n(88 + 2 * w, 118)], [30, 40, 48], 7)); set(band, 'd', tube([n(-58, -4), n(-6, 22), n(46, 28), n(92, 4)], [40, 46, 46, 36], 7)); set(fold, 'd', `M${n(60, 12)}Q${n(70, 28)} ${n(62, 46)}`) }
    const at = (t, x, y) => [mix(N[0], H[0], t) + x, mix(N[1], H[1], t) + y]
    const dBody = tube([[N[0] + 34, N[1] - 92], [N[0] + 18, N[1] - 16], at(.40, 6, 6), at(.76, 2, 0), [H[0] - 16, H[1] + 10]], [88, 134, 170 + 7 * b, 178 + 5 * b, 138], 14); set(body, 'd', dBody); set(clips.body, 'd', dBody)
    // the hind leg, folded: hip at the back, knee up in front, heel back under the hip, and a long foot
    const heel = [-46, GROUND - 26], ball = [96, GROUND - 12]
    const dShin = tube([K, [mix(K[0], heel[0], .5) + 4, mix(K[1], heel[1], .5) + 14], heel], [70, 58, 46], 8); set(shin, 'd', dShin); set(clips.shin, 'd', dShin); shinSeam(dShin, K, heel)
    const dFoot = tube([heel, [22, GROUND - 17], ball], [46, 34, 34], 7) + paw(ball[0], GROUND - 9, 1, 92); set(foot, 'd', dFoot); footSeam(dFoot, heel, ball)
    const hip = [H[0] - 4, H[1] + 4], dThigh = tube([hip, [mix(H[0], K[0], .5) + 2, mix(H[1], K[1], .5) - 6], K], [150, 126, 76], 10); set(thigh, 'd', dThigh); thighSeam(dThigh, hip, K); thighSeamLow(dThigh, hip, K)
    set(legF, 'd', tube([[K[0] + 42, K[1] + 20], [mix(K[0] + 42, 16, .5), 742], [16, GROUND - 28]], [72, 54, 42], 6) + tube([[16, GROUND - 28], [92, GROUND - 20], [158, GROUND - 16]], [42, 34, 32], 5) + paw(158, GROUND - 13, .94, 88))
    const sh = [N[0] - 2, N[1] + 58], hand = [252, GROUND - 18], shF = [N[0] + 44, N[1] + 44], handF = [356, GROUND - 20]
    const dArm = limb(sh, hand, .15 + .05 * r, [80, 52, 38]) + paw(hand[0], GROUND - 9, .96, 78); set(arm, 'd', dArm); armSeam(dArm, sh, hand)
    set(armF, 'd', limb(shF, handF, .12 + .05 * r, [66, 46, 34]) + paw(handF[0], GROUND - 12, .9, 72))
    set(head, 'transform', `translate(${(N[0] - 128).toFixed(1)} ${(N[1] - 298).toFixed(1)}) rotate(${turn.toFixed(2)} 135 285)`)
    const shut = P.shut > .5 || blink < 0; set(eye, 'opacity', shut ? 0 : 1); set(lid, 'opacity', shut ? 1 : 0); set(eyeF, 'opacity', shut ? 0 : 1); set(lidF, 'opacity', shut ? 1 : 0); set(iris, 'r', (62 * P.iris).toFixed(1)); set(pup, 'transform', `translate(${(274 + P.px).toFixed(1)} ${(143 + P.py).toFixed(1)})`); set(pupF, 'transform', `translate(${(350 + P.px * .8).toFixed(1)} ${(116 + P.py * .7).toFixed(1)})`)
    const m = P.mouth, { q, e, l } = jaw(), f = q(330, 246)
    set(chin, 'transform', `rotate(${(25 * m).toFixed(2)} ${HINGE})`); set(palate, 'd', `M200,300L540,136Q${mix(536, 330, .55)},${mix(134, 240, .55) + 20 * m} ${e}L${f}Z`); set(root, 'd', `M262,272Q${(262 + l[0]) / 2},${(272 + l[1]) / 2 - 6} ${l}`); set(root, 'opacity', m > .12 ? 1 : 0)
    // the throat swells as she breathes, and when she swallows
    const g = 14 + 9 * b + 34 * P.gulp; set(throat, 'd', `M96,300C120,${330 + g} 190,${342 + g} 262,300C300,284 240,250 180,262Z`)
  }
  const point = (x, y) => { const a = turn * PI / 180, dx = x - 135, dy = y - 285; return [135 + dx * C(a) - dy * S(a) + N[0] - 128, 285 + dx * S(a) + dy * C(a) + N[1] - 298] }
  draw()
  return { P, draw, all, shadow, point, get mouth() { return point(...mouthAt) }, /** A moment later. `later`: its lines are not wanted yet; whoever looks at them calls draw() first. */ step(dt, later) { blink -= dt; if (blink < -.12) blink = Math.random() < .25 ? .16 : 1.6 + 2.8 * Math.random(); later ? stand() : draw() }, to(t, dt, k = 12) { for (const c in t) P[c] = near(P[c], t[c], dt, typeof k === 'number' ? k : k[c] ?? k._) } }
}


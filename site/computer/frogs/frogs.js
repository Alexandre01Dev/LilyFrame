// frogs.js, version 2: Froglet's mascot, jointed, and the lily pads it orders. Nothing to load, no dependency. See FROGS.md.
// The mascot is not redrawn here: the outline of the head, the centre line and the width of the body and of each limb, the eye, the mug and the parcel are those
// of Froglet's identity (froglet-identite/mascotte/*.svg, made by its marionnette.mjs); the open mouth is that of Site/home/pantin.js. Everything is flat.
// Each function gives a list of shapes; `paint` lays them on a canvas, `svg` writes them for a page.
//   paint(ctx, frog({ pose: 'sit', holds: 'mug' }))       box.innerHTML = svg(pad({ flower: 1 }), [-120, -80, 240, 160])
const { PI, sin, cos, min, max, hypot, floor, atan2 } = Math, TAU = 2 * PI, mix = (a, b, k) => a + (b - a) * k, clamp = (v, a = 0, b = 1) => min(b, max(a, v)), f1 = v => +v.toFixed(1), f2 = v => +v.toFixed(2)
const channels = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16))
/** A colour between two (#rrggbb), k from 0 to 1. */
export const blend = (a, b, k) => { const B = channels(b); return '#' + channels(a).map((v, i) => Math.round(mix(v, B[i], k)).toString(16).padStart(2, '0')).join('') }
/** Always the same "chance" for the same number. */
const luck = n => { const s = sin(n * 127.1 + 11.7) * 43758.5453; return s - floor(s) }

/** The colours of the identity. */
export const INK = { green: '#86C440', far: '#6FAE33', night: '#97D44E', nightFar: '#6FB038', iris: '#FFD25A', pupil: '#173D2B', white: '#FFFFFF', teal: '#138A7A', light: '#35C2AE', deep: '#0F6B5F', stool: '#1E5138', coral: '#FF6F61', rim: '#E2574A', cocoa: '#6B3F2A', marsh: '#FFF8EA', steam: '#A9D3C9', box: '#E9C590', flap: '#D9AE72', palate: '#B8443B' }
/** All of them are the same drawing: a green, and the darker one of the limbs that are behind. `night`: the lighter pair of the identity, for a dark ground. */
export const COATS = { lily: { skin: INK.green, far: INK.far }, mint: { skin: INK.light, far: INK.teal }, courier: { skin: INK.green, far: INK.far }, guest: { skin: INK.green, far: INK.far }, night: { skin: INK.night, far: INK.nightFar } }

// ---- lines
const closed = points => 'M' + points.map(p => f2(p[0]) + ' ' + f2(p[1])).join('L') + 'Z', line = points => 'M' + points.map(p => f2(p[0]) + ' ' + f2(p[1])).join('L')
const round = (x, y, rx, ry = rx) => `M${f2(x - rx)} ${f2(y)}A${f2(rx)} ${f2(ry)} 0 1 0 ${f2(x + rx)} ${f2(y)}A${f2(rx)} ${f2(ry)} 0 1 0 ${f2(x - rx)} ${f2(y)}Z`
const block = (x, y, w, h, r) => `M${x + r} ${y}H${x + w - r}Q${x + w} ${y} ${x + w} ${y + r}V${y + h - r}Q${x + w} ${y + h} ${x + w - r} ${y + h}H${x + r}Q${x} ${y + h} ${x} ${y + h - r}V${y + r}Q${x} ${y} ${x + r} ${y}Z`
const spin = (p, a, o) => { const c = cos(a), s = sin(a), x = p[0] - o[0], y = p[1] - o[1]; return [o[0] + x * c - y * s, o[1] + x * s + y * c, p[2]] }

// ---- the jointed mascot, in the units of the identity: the ground is y = 817, it stands 720 high
const GROUND = 817, MIDDLE = 110, UNIT = .14, NECK = [131, 330], SHOULDER = [123, 404], M = 26 // M: points along each piece
const HEAD = 'M81.5,330C81.5,276 105.9,209.1 117.1,166.5C123.9,140.7 146.9,122.5 173.6,121.8L548.4,112C557.7,111.8 566.2,117.4 569.5,126.1C572.9,134.8 570.4,144.7 563.3,150.7C492,210 311,281.3 193.9,322.2C185.9,325 180.5,332.6 180.5,341.1L176.2,350.1C166.7,371.5 143.6,383.3 120.7,378.4C97.8,373.6 81.5,353.4 81.5,330Z'
const JAW = 'M188,290C300,256 462,190 530,136C554,128 560,146 540,157C474,208 330,275 212,311C194,314 178,300 188,290Z', HINGE = [200, 306], EYE = [262, 142], BACK_EYE = [358, 124]
/** The width along a line, between keys [place 0 to 1, width], without a wave. */
function widths(keys) {
  const n = keys.length, x = keys.map(k => k[0]), y = keys.map(k => k[1]), h = [], d = [], m = []; for (let i = 0; i < n - 1; i++) { h.push(x[i + 1] - x[i]); d.push((y[i + 1] - y[i]) / h[i]) } m[0] = d[0]; m[n - 1] = d[n - 2]
  for (let i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : 3 * (h[i - 1] + h[i]) / ((2 * h[i] + h[i - 1]) / d[i - 1] + (h[i] + 2 * h[i - 1]) / d[i])
  return s => { let i = 0; while (i < n - 2 && s > x[i + 1]) i++; const t = clamp((s - x[i]) / h[i]), t2 = t * t, t3 = t2 * t; return y[i] * (2 * t3 - 3 * t2 + 1) + h[i] * m[i] * (t3 - 2 * t2 + t) + y[i + 1] * (3 * t2 - 2 * t3) + h[i] * m[i + 1] * (t3 - t2) }
}
/** Points evenly along a chain of cubic curves (p0, p1, p2, p3, p4…), each with its width; from and to: which part of it. */
function along(curves, keys, from = 0, to = 1) {
  const fine = []; for (let i = 0; i + 3 < curves.length; i += 3) { const [a, b, c, d] = curves.slice(i, i + 4); for (let k = i ? 1 : 0; k <= 60; k++) { const t = k / 60, u = 1 - t; fine.push([0, 1].map(j => u * u * u * a[j] + 3 * u * u * t * b[j] + 3 * u * t * t * c[j] + t * t * t * d[j])) } }
  const far = [0]; for (let i = 1; i < fine.length; i++) far.push(far[i - 1] + hypot(fine[i][0] - fine[i - 1][0], fine[i][1] - fine[i - 1][1])); const all = far.at(-1), wide = widths(keys)
  return Array.from({ length: M }, (_, i) => { const s = mix(from, to, i / (M - 1)), want = s * all; let k = 1; while (k < far.length - 1 && far[k] < want) k++; const t = (want - far[k - 1]) / (far[k] - far[k - 1] || 1); return [mix(fine[k - 1][0], fine[k][0], t), mix(fine[k - 1][1], fine[k][1], t), wide(s)] })
}
const ARM = [[0, 78], [.24, 57], [.6, 48], [1, 45]], ARM_FAR = [[0, 62], [.28, 48], [1, 39]], STICK = [[0, 99], [.38, 91], [1, 54]], LEG = [[0, 76], [.5, 52], [1, 40]], LEG_FAR = [[0, 62], [.5, 46], [1, 37]], TRUNK = [[0, 99], [1, 76]]
const upright = a => { const w = (a < 0 ? a * .8 : a * .45) * PI / 180, p = spin([-18, 122], w, [0, 0]); return [NECK, [NECK[0] + p[0], NECK[1] + p[1]], [93, 610], [103, 790]] }
const stick = (a, rest) => ({ body: along(upright(a), STICK, 0, .62), leg: along(upright(a), STICK, .62, 1), legFar: along(upright(a), [[0, 62], [1, 37]], .62, 1), head: a, ...rest })
const REST = along([SHOULDER, [60, 444], [12, 500], [4, 580]], ARM), REST_FAR = along([[117, 408], [220, 430], [300, 470], [330, 540]], ARM_FAR), arm = (...p) => along([SHOULDER, ...p], ARM), hidden = along([[117, 408], [104, 470], [104, 520], [102, 560]], ARM_FAR)
/** The poses of the identity: the same numbers as in marionnette.mjs. */
const POSES = {
  stand: stick(2, { arm: along([[122, 404], [60, 444], [12, 500], [4, 580]], ARM), armFar: REST_FAR, legFar: along([[112, 540], [134, 620], [184, 680], [186, 780]], LEG_FAR), look: [4, 0], two: 1 }),
  walk: { body: along([NECK, [116, 410], [102, 480], [104, 560]], TRUNK), leg: along([[104, 560], [128, 652], [222, 676], [228, 794]], LEG), legFar: along([[106, 556], [90, 640], [-34, 654], [-40, 772]], LEG_FAR), arm: along([[124, 404], [88, 470], [40, 520], [-20, 548]], ARM), armFar: along([[117, 408], [170, 470], [230, 520], [286, 512]], ARM_FAR), head: -3, look: [4, 0] },
  sit: { body: along([NECK, [113, 430], [92, 556], [152, 614]], [[0, 99], [.6, 84], [1, 84]]), leg: along([[152, 614], [204, 664], [330, 640], [430, 664], [486, 680], [500, 730], [560, 738]], [[0, 84], [.45, 64], [1, 40]]), legFar: along([[160, 622], [230, 662], [350, 610], [450, 632], [520, 646], [530, 704], [602, 706]], [[0, 58], [.6, 48], [1, 35]]), arm: arm([190, 510], [320, 556], [430, 486]), armFar: along([[136, 412], [230, 470], [330, 500], [420, 476]], ARM_FAR), head: 10, look: [4, 7], stool: 1 },
  jump: { body: along([NECK, [146, 410], [70, 462], [10, 516]], TRUNK), leg: along([[10, 516], [-44, 568], [-96, 640], [-176, 664]], LEG), legFar: along([[38, 494], [14, 560], [34, 600], [-20, 652], [-50, 684], [-70, 700], [-104, 742]], LEG_FAR), arm: along([[116, 400], [226, 436], [340, 384], [420, 300]], ARM), armFar: along([[104, 410], [20, 414], [-60, 380], [-112, 330]], ARM_FAR), head: -22, look: [4, -5] },
  carry: stick(-12, { arm: arm([180, 486], [290, 512], [396, 504]), armFar: arm([170, 480], [270, 500], [360, 500]).map(([x, y, w]) => [x, y, w * .8]), look: [2, 3] }),
  wave: stick(-4, { arm: arm([280, 440], [410, 400], [452, 270]), armFar: along([[114, 410], [60, 460], [10, 520], [-10, 600]], ARM_FAR), look: [0, 0] }),
  cheer: { body: along([NECK, [140, 408], [92, 478], [108, 552]], TRUNK), leg: along([[108, 552], [128, 632], [174, 680], [178, 776]], LEG), legFar: along([[108, 552], [56, 612], [-38, 606], [-46, 704]], LEG_FAR), arm: along([[124, 402], [246, 436], [370, 372], [420, 236]], ARM), armFar: along([[116, 406], [20, 414], [-50, 330], [-62, 220]], ARM_FAR), head: -16, look: [4, -3], joy: 1 },
  push: { body: along([NECK, [118, 410], [100, 480], [102, 560]], TRUNK), leg: along([[102, 560], [132, 650], [190, 690], [186, 790]], LEG), legFar: along([[100, 556], [90, 640], [-20, 668], [-52, 790]], LEG_FAR), arm: arm([206, 452], [318, 482], [427, 478]), armFar: hidden, head: 5, look: [4, 3] },
}
export const POSE_NAMES = Object.keys(POSES)
/** The outline of a piece: its line, its width on both sides, its two ends round. */
function limb(p) {
  const n = p.length, left = [], right = [], way = i => { const a = p[max(0, i - 1)], b = p[min(n - 1, i + 1)], l = hypot(b[0] - a[0], b[1] - a[1]) || 1; return [(b[0] - a[0]) / l, (b[1] - a[1]) / l] }
  for (let i = 0; i < n; i++) { const [dx, dy] = way(i), [x, y, w] = p[i]; left.push([x + dy * w / 2, y - dx * w / 2]); right.push([x - dy * w / 2, y + dx * w / 2]) }
  const end = (i, back) => { const [dx, dy] = way(i), a = atan2(dy, dx) + (back ? PI : 0), [x, y, w] = p[i]; return Array.from({ length: 11 }, (_, k) => { const b = a - PI / 2 + PI * (k + 1) / 12; return [x + cos(b) * w / 2, y + sin(b) * w / 2] }) }
  return closed([...left, ...end(n - 1, 0), ...right.reverse(), ...end(0, 1)])
}

/** The eye of the identity. shut: closed, one line; joy: the line is turned over. */
function eye([x, y], r, look, skin, shut, joy) {
  if (shut) return [{ d: round(x, y, r * .955), fill: skin }, { d: joy ? `M${x - 36} ${y + 12}C${x - 21} ${y - 21} ${x + 20} ${y - 21} ${x + 36} ${y + 12}` : `M${x - 33} ${y - 3}C${x - 19} ${y + 25} ${x + 19} ${y + 25} ${x + 34} ${y - 3}`, stroke: INK.pupil, w: 11.5 }]
  const k = r / 62, px = x + (17 + look[0]) * k, py = y + (1 + look[1]) * k, s = 54 * k; return [{ d: round(x, y, r), fill: INK.iris }, { d: block(f1(px - s / 2), f1(py - s / 2), f1(s), f1(s), 9 * k), fill: INK.pupil }, { d: round(px + 13 * k, py - 13 * k, 8.8 * k), fill: INK.white }]
}
/** The head, in its own units, before it is turned around the neck. */
function headShapes({ skin, far, look, lid, joy, mouth, two, wears }) {
  const shut = lid > .5, out = []; if (two) out.push(...(shut ? [{ d: round(...BACK_EYE, 48), fill: far }] : eye(BACK_EYE, 50, look, skin)))
  if (mouth > .04) { const a = 25 * mouth * PI / 180, [hx, hy] = HINGE, q = (x, y) => spin([x, y], a, HINGE), b = q(540, 158), m = q(330, 246), l = [(526 + b[0]) / 2 - 14, (150 + b[1]) / 2 + 8]
    out.push({ d: `M200 300L540 136Q${f1(mix(536, 330, .55))} ${f1(mix(134, 240, .55) + 20 * mouth)} ${f1(b[0])} ${f1(b[1])}L${f1(m[0])} ${f1(m[1])}Z`, fill: INK.palate }); if (mouth > .12) out.push({ d: `M262 272Q${f1((262 + l[0]) / 2)} ${f1((272 + l[1]) / 2 - 6)} ${f1(l[0])} ${f1(l[1])}`, stroke: INK.coral, w: 36 })
    out.push({ m: [cos(a), sin(a), -sin(a), cos(a), hx - hx * cos(a) + hy * sin(a), hy - hx * sin(a) - hy * cos(a)], kids: [{ d: JAW, fill: skin }] }) }
  out.push({ d: HEAD, fill: skin }, ...eye(EYE, 62, look, skin, shut, joy))
  if (wears.includes('cap')) out.push({ d: 'M112 204L42 236', stroke: INK.rim, w: 24 }, { d: 'M104 222C70 214 74 150 100 112C126 74 176 60 206 78C224 90 222 108 208 122L126 214C120 221 112 224 104 222Z', fill: INK.coral }, { d: 'M111 212L208 108', stroke: INK.rim, w: 13 })
  if (wears.includes('flower')) out.push({ m: [1, 0, 0, 1, 146, 122], kids: bloom(38) })
  return out
}
/** A small flat flower, seen from the front. */
const bloom = r => [...[0, 1, 2, 3, 4].map(i => { const a = i / 5 * TAU - PI / 2; return { d: round(cos(a) * r * .62, sin(a) * r * .62, r * .48), fill: '#F78BB6' } }), { d: round(0, 0, r * .34), fill: INK.iris }]
/** What it can hold, drawn from the hand. */
const HELD = {
  mug: steam => [{ d: 'M25.5 -18.2A34.7 34.7 0 1 0 -43.9 -18.2A34.7 34.7 0 1 0 25.5 -18.2ZM9.3 -18.2A18.5 18.5 0 1 1 -27.7 -18.2A18.5 18.5 0 1 1 9.3 -18.2Z', fill: INK.coral }, { d: 'M-.2 -67.5L116.2 -67.5L114.8 2.7C114.3 23.4 97.4 40 76.7 40L39.3 40C18.6 40 1.7 23.4 1.2 2.7Z', fill: INK.coral }, { d: round(58, -67.5, 58.2, 14.6), fill: INK.rim }, { d: round(58, -66.4, 48.2, 9.5), fill: INK.cocoa },
    { d: 'M39.1 -81.4L51.2 -83.6C54.6 -84.2 57.8 -81.9 58.3 -78.6L59.5 -72C60.1 -68.6 57.9 -65.4 54.5 -64.8L42.4 -62.7C39 -62.1 35.8 -64.3 35.3 -67.7L34.1 -74.3C33.5 -77.6 35.7 -80.8 39.1 -81.4Z', fill: INK.marsh }, { d: 'M69.1 -79.5L79 -77.6C82 -77 84 -74.1 83.4 -71L82.6 -66.7C82 -63.6 79 -61.6 76 -62.2L66.1 -64.1C63.1 -64.7 61.1 -67.7 61.7 -70.7L62.5 -75.1C63.1 -78.1 66.1 -80.1 69.1 -79.5Z', fill: INK.marsh },
    ...(steam === null ? [] : [[40, -94], [78, -90]].map(([x, y], i) => { const k = ((steam + i * .35) % 1 + 1) % 1; return { alpha: f2(min(1, k * 3) * (1 - k ** 2)), d: `M${x} ${f1(y + 10 - 28 * k)}c-14 -18 12 -34 -2 -56`, stroke: INK.steam, w: 10 } }))],
  parcel: () => [{ d: block(-184, -174, 216, 158, 16), fill: INK.box }, { d: block(-184, -174, 216, 42, 14), fill: INK.flap }, { d: block(-98, -174, 44, 78, 3), fill: INK.coral }, { d: 'M-30 -54L-5 -54L-16 -65M-5 -54L-16 -43', stroke: INK.pupil, w: 8 }],
}

/**
 * The mascot. Origin: the ground under it; about 100 high; it looks to the right.
 * pose: one of POSE_NAMES, or [from, to, k] between two of them. On top of the pose: head, lean, arm, armFar, leg, legFar: degrees added (minus: up, or back);
 * look: [x, y], minus 1 to 1; lid: more than .5 is closed; joy: closed and glad; mouth 0 to 1; squash 0 to 1 (minus: stretched); wears: 'cap', 'napkin', 'flower';
 * holds: 'mug' or 'parcel', or shapes of your own in the units of the identity; steam: 0 to 1, again and again; grow: its size; stool: false takes it away; water: hides what is under that height.
 */
export function frog(options = {}) {
  const { pose = 'stand', coat = 'lily', lean = 0, squash = 0, wears = [], holds = null, steam = .4, grow = 1, water = null, lid = 0, mouth = 0 } = options, c = typeof coat === 'string' ? COATS[coat] ?? COATS.lily : coat, [from, to, k] = Array.isArray(pose) ? pose : [pose, pose, 0], A = POSES[from], B = POSES[to], mixed = name => k ? A[name].map((p, i) => p.map((v, j) => mix(v, B[name][i][j], k))) : A[name], number = name => mix(A[name] ?? 0, B[name] ?? 0, k), D = PI / 180
  const body = mixed('body'), hip = body[M - 1], bend = lean * D, bent = body.map((p, i) => spin(p, bend * (1 - (i / (M - 1)) ** 2), hip)), neck = bent[0], carry = p => spin(p, bend * .92, hip), limbs = {}
  for (const name of ['arm', 'armFar', 'leg', 'legFar']) { const p = mixed(name), turn = (options[name] ?? 0) * D, up = name.startsWith('arm'); let q = turn ? p.map(v => spin(v, turn, p[0])) : p; if (up && bend) { const o = carry(p[0]); q = q.map(v => [v[0] + o[0] - p[0][0], v[1] + o[1] - p[0][1], v[2]]) } limbs[name] = q }
  const look = [number('look') || 0, 0], base = [mix(A.look[0], B.look[0], k), mix(A.look[1], B.look[1], k)], want = options.look; look[0] = clamp(base[0] + (want ? want[0] * 14 : 0), -19, 12); look[1] = clamp(base[1] + (want ? want[1] * 14 : 0), -16, 16)
  const turn = number('head') + (options.head ?? 0) + lean * .6, joy = options.joy ?? (number('joy') > .5), t = turn * D, C = cos(t), S = sin(t), seat = options.stool ?? (number('stool') > .98), out = []
  const hand = limbs.arm.at(-1), item = holds ? { m: [grow, 0, 0, grow, f1(hand[0]), f1(hand[1])], kids: Array.isArray(holds) ? holds : HELD[holds](steam) } : null
  if (seat) out.push({ d: block(86, 660, 150, 112, 22), fill: INK.stool })
  out.push({ d: limb(limbs.legFar), fill: c.far }, { d: limb(limbs.armFar), fill: c.far }, { d: limb(limbs.leg), fill: c.skin }, { d: limb(bent), fill: c.skin })
  out.push({ m: [C, S, -S, C, neck[0] - NECK[0] * C + NECK[1] * S, neck[1] - NECK[0] * S - NECK[1] * C], kids: headShapes({ ...c, look, lid: joy ? 1 : lid, joy, mouth, two: options.two ?? (number('two') > .5), wears }) })
  if (item) out.push(item); out.push({ d: limb(limbs.arm), fill: c.skin })
  if (wears.includes('napkin')) { const o = [neck[0] - NECK[0], neck[1] - NECK[1]], at = (x, y) => { const p = spin([x + o[0], y + o[1]], bend * .9, neck); return [p[0], p[1]] }; out.push({ d: closed([at(86, 350), at(26, 326), at(36, 388)]), fill: INK.marsh }, { d: closed([at(80, 336), at(181, 350), at(206, 470), at(118, 446), at(76, 372)]), fill: INK.marsh }) }
  const sx = UNIT * (1 + .16 * squash), sy = UNIT * (1 - .22 * squash), all = { m: [sx, 0, 0, sy, -MIDDLE * sx, -GROUND * sy], kids: out }
  return water === null ? [all] : [{ clip: `M-160 -260H200V${f2(-water)}H-160Z`, kids: [all] }]
}
/** The head alone, its origin at the neck: for something small. */
export function face({ coat = 'lily', look = [0, 0], lid = 0, joy = false, mouth = 0, head = 0, two = false, wears = [] } = {}) {
  const c = typeof coat === 'string' ? COATS[coat] ?? COATS.lily : coat, t = head * PI / 180, C = cos(t) * UNIT, S = sin(t) * UNIT; return [{ m: [C, S, -S, C, -NECK[0] * C + NECK[1] * S, -NECK[0] * S - NECK[1] * C], kids: headShapes({ ...c, look: [4 + look[0] * 14, look[1] * 14], lid: joy ? 1 : lid, joy, mouth, two, wears }) }]
}
/** Its shadow on the ground, as in the identity. */
export const shadow = (w = 17, fill = '#0F2A1E') => [{ d: round(0, 0, w, w * .13), fill }]

// ---- the pad: flat, like the one the mascot sits on; a disc with a notch. `tilt`: 1 seen from above, .4 from the edge of the pond. Origin: its middle, on the water.
const LEAF = { top: INK.teal, deep: INK.deep, rim: INK.light, under: '#0B5148', vein: INK.light }
export const NOTCH = { at: .62, wide: .46 } // radians: its middle (0: to the right, then towards the reader), its opening
/** The shares of a pad cut for `many`: [from, to] in radians. All equal: the notch is nobody's. */
export const shares = (many, notch = NOTCH) => { const from = notch.at + notch.wide / 2, one = (TAU - notch.wide) / many; return Array.from({ length: many }, (_, i) => [from + i * one, from + (i + 1) * one]) }
/**
 * many: into how many shares it is cut (1: whole); cut: 0 to 1, how far the lines of the cut are drawn; away: distance of each share from the middle
 * ([d, …] or one number); only: number of the one share to draw; veins 0 to 1, dew: how many drops, flower 0 to 1; wave: a function (angle) → height of the edge.
 */
export function pad({ r = 100, tilt = .46, notch = NOTCH, many = 1, cut = 1, away = 0, only = null, veins = 1, dew = 0, flower: open = 0, bloomAt = [-.16, -.10], colours = LEAF, wave = null, thick = 1, seed = 1, petals } = {}) {
  const up = Math.sqrt(max(0, 1 - tilt * tilt)), P = (x, y, z = 0) => [x, y * tilt - z * up], C = { ...LEAF, ...colours }, out = [], from = notch.at + notch.wide / 2, whole = TAU - notch.wide, at = (a, k) => P(cos(a) * r * k, sin(a) * r * k, wave ? wave(a) * k : 0)
  const slices = many > 1 ? shares(many, notch) : [[from, from + whole]], deep = r * .055 * thick * up, order = slices.map((s, i) => [s, i]).filter(([, i]) => only === null || i === only).sort(([a], [b]) => sin((a[0] + a[1]) / 2) - sin((b[0] + b[1]) / 2)), RIBS = 11, corner = (many > 1 ? .035 : .05)
  for (const [[a0, a1], i] of order) {
    const middle = (a0 + a1) / 2, d = Array.isArray(away) ? away[i] ?? 0 : away, [mx, my] = P(cos(middle) * d, sin(middle) * d), n = max(8, Math.ceil((a1 - a0) / TAU * 120)), arc = (k, t0 = 0, t1 = 0) => Array.from({ length: n + 1 }, (_, j) => at(mix(a0 + t0, a1 - t1, j / n), k))
    // the two corners of the edge are a little round, as everything is in the identity
    const open0 = d > .4 || only !== null || i === 0, open1 = d > .4 || only !== null || i === slices.length - 1, t0 = open0 ? corner * 1.3 : 0, t1 = open1 ? corner * 1.3 : 0
    const rim = [...(open0 ? [at(a0, 1 - corner * 1.6), at(a0 + corner * .3, 1 - corner * .5)] : []), ...arc(1, t0, t1), ...(open1 ? [at(a1 - corner * .3, 1 - corner * .5), at(a1, 1 - corner * 1.6)] : [])], top = closed([[0, 0], ...rim]), side = p => [p[0], p[1] + deep], kids = []
    if (deep > .2) kids.push({ d: closed([side([0, 0]), ...rim.map(side)]), fill: C.under }, { d: closed([[0, 0], ...rim.flatMap((p, j) => j ? [] : [p]), side(rim[0]), side([0, 0])]), fill: C.under }, { d: closed([[0, 0], rim.at(-1), side(rim.at(-1)), side([0, 0])]), fill: C.under })
    kids.push({ d: top, fill: C.top })
    if (veins > .02) for (let k = 0; k < RIBS; k++) { const a = from + whole * (k + .5) / RIBS, edge = min(a - a0, a1 - a); if (edge < .07) continue; const far = .16 + .64 * clamp(veins * 1.25 - .25 * luck(k + seed)), near = max(.16, min(.5, .05 / Math.sin(min(PI / 2, edge)))); if (far > near) kids.push({ d: line([at(a, near), at(a, far)]), stroke: C.vein, w: r * .022 }) }
    for (let k = 0; k < dew; k++) { const a = from + whole * luck(k * 3 + seed), e = .30 + .54 * Math.sqrt(luck(k * 5 + 2 * seed)), q = r * (.020 + .020 * luck(k * 7 + 1)); if (a > a0 + .12 && a < a1 - .12) kids.push(...drop(...at(a, e), q, tilt)) }
    out.push({ m: [1, 0, 0, 1, f2(mx), f2(my)], kids })
  }
  if (many > 1 && only === null && !(Array.isArray(away) ? away.some(d => d > .4) : away > .4)) slices.slice(1).forEach(([a], i) => { const k = clamp(cut * (many - 1) - i); if (k > .001) out.push({ d: line([[0, 0], at(a, k)]), stroke: C.under, w: r * .026 }) })
  if (open > .01 && only === null) { const [x, y] = P(bloomAt[0] * r, bloomAt[1] * r); out.push({ d: round(x, y + r * .012, r * .20 * open, r * .20 * open * tilt), fill: C.deep }, { m: [1, 0, 0, 1, f2(x), f2(y)], kids: flower({ r: r * .40, tilt, open, petals }) }) }
  return out
}
/** A drop of dew: one flat light spot. */
export const drop = (x, y, r, tilt = 1) => [{ d: round(x, y, r, r * mix(1, .8, 1 - tilt)), fill: '#BFEDE3' }]

/** A water lily, flat: petals behind, petals in front, a heart. r: length of its petals; open: 0 closed bud to 1; origin: its foot. petals: [light, middle, dark]. */
export function flower({ r = 40, tilt = .46, open = 1, petals = ['#FFC9DC', '#F78BB6', '#DD5F92'] } = {}) {
  const [pale, middle, deep] = petals, side = 1 - .35 * tilt, out = [], leaf = (a, l, w, fill) => { const s = sin(a), c = cos(a), p = (u, v) => [u * c - v * s, u * s + v * c], tip = p(l, 0), h = l * w, q = (u, v) => p(u, v).map(f2).join(' '); return { d: `M0 0C${q(l * .30, -h)} ${q(l * .72, -h * .92)} ${tip.map(f2).join(' ')}C${q(l * .72, h * .92)} ${q(l * .30, h)} 0 0Z`, fill } }
  if (tilt > .8) { for (const [n, l, w, off, fill] of [[8, 1, .30, 0, middle], [8, .70, .32, .5, pale]]) for (let i = 0; i < n; i++) out.push(leaf((i + off) / n * TAU, r * l * mix(.4, 1, open), w, fill)); out.push({ d: round(0, 0, r * .17 * open), fill: INK.iris }); return out }
  // seen from the edge of the pond: a fan
  const fan = (n, spread, l, w, fill, lift) => { for (let i = 0; i < n; i++) { const u = n > 1 ? i / (n - 1) * 2 - 1 : 0, a = -PI / 2 + u * spread * mix(.12, 1, open), k = 1 - .10 * (1 - u * u) * lift; out.push(leaf(a, r * l * k * mix(side, 1, u * u * open), w, fill)) } }
  fan(6, 1.28, .98, .27, deep, 1); fan(5, .98, .98, .29, middle, 0); if (open > .55) out.push({ d: round(0, -r * .42, r * .20 * open, r * .15 * open), fill: INK.iris }); fan(4, 1.42, .74, .30, middle, 1); fan(3, .74, .62, .36, pale, .4); return out
}

// ---- onto a canvas, or into a page
/** Lays the shapes where the canvas is: move it (translate, scale) before. */
export function paint(ctx, shapes) {
  for (const s of shapes) {
    const deeper = s.m || s.clip || s.alpha !== undefined; if (deeper) ctx.save(); if (s.alpha !== undefined) ctx.globalAlpha *= s.alpha; if (s.m) ctx.transform(...s.m); if (s.clip) ctx.clip(new Path2D(s.clip))
    if (s.kids) paint(ctx, s.kids)
    else { const p = new Path2D(s.d), ink = v => { if (typeof v === 'string') return v; const g = ctx.createLinearGradient(v.x1, v.y1, v.x2, v.y2); for (const [k, c] of v.stops) g.addColorStop(k, c); return g }; if (s.fill) { ctx.fillStyle = ink(s.fill); ctx.fill(p, 'evenodd') } if (s.stroke) { ctx.strokeStyle = ink(s.stroke); ctx.lineWidth = s.w ?? 1; ctx.lineCap = ctx.lineJoin = 'round'; ctx.stroke(p) } }
    if (deeper) ctx.restore()
  }
}
let made = 0
/** The same shapes as the text of an SVG. `view`: [x, y, width, height]; `more`: attributes of the <svg>, or false for its inside only. */
export function svg(shapes, view = [-60, -112, 160, 120], more = 'aria-hidden="true"') {
  const id = 'fr' + (++made).toString(36), defs = []; let n = 0; const ink = v => { if (typeof v === 'string') return v; const name = id + n++; defs.push(`<linearGradient id="${name}" gradientUnits="userSpaceOnUse" x1="${f2(v.x1)}" y1="${f2(v.y1)}" x2="${f2(v.x2)}" y2="${f2(v.y2)}">${v.stops.map(([k, c]) => `<stop offset="${k}" stop-color="${c}"/>`).join('')}</linearGradient>`); return `url(#${name})` }
  const one = s => { let a = ''; if (s.alpha !== undefined) a += ` opacity="${f2(s.alpha)}"`; if (s.m) a += ` transform="matrix(${s.m.map(v => +v.toFixed(4)).join()})"`; if (s.clip) { const name = id + n++; defs.push(`<clipPath id="${name}"><path d="${s.clip}"/></clipPath>`); a += ` clip-path="url(#${name})"` } return s.kids ? `<g${a}>${s.kids.map(one).join('')}</g>` : `<path d="${s.d}" fill="${s.fill ? ink(s.fill) : 'none'}"${s.fill ? ' fill-rule="evenodd"' : ''}${s.stroke ? ` stroke="${ink(s.stroke)}" stroke-width="${f2(s.w ?? 1)}" stroke-linecap="round" stroke-linejoin="round"` : ''}${a}/>` }
  const inside = shapes.map(one).join(''), text = `${defs.length ? `<defs>${defs.join('')}</defs>` : ''}${inside}`; return more === false ? text : `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${view.join(' ')}" ${more}>${text}</svg>`
}

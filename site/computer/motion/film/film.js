// film.js: a lily pad ordered by frogs: it comes by water, it is measured, cut, and each one floats off on its share. The last one is for you.
// Five seconds, 150 pictures, drawn on a canvas, all of it flat like the mascot; a number is always the same picture, and the last goes on into the first.
//   const f = film(score); await f.ready; f.paint(ctx, 84, 1280); f.write({ shares: 5 })
import { frog, pad, flower, shares, paint as lay, NOTCH } from '../../frogs/frogs.js'
import { COUNT, RATE, LONG, PETALS } from './score.js'
const { PI, sin, cos, min, max, exp, abs, floor } = Math, TAU = 2 * PI, W = 1280, H = 720, TILT = .46, R = 232, FAR = 122, TALL = 1.62 // FAR: where the water meets the other bank; TALL: the size of a frog near the great pad
const DARK = '#173D2B', SHADE = '#B4553F', FOAM = '#FFF6DC'
const clamp = (v, a = 0, b = 1) => min(b, max(a, v)), mix = (a, b, k) => a + (b - a) * k, span = (t, a, b) => clamp((t - a) / (b - a)), soft = k => k * k * k * (k * (k * 6 - 15) + 10), out = k => 1 - (1 - k) ** 3, into = k => k * k * k
/** Goes past its place, comes back, and stays. */
const spring = (s, quick = 5.5, beat = 9) => s <= 0 ? 0 : 1 - exp(-quick * s) * (cos(beat * s) + quick / beat * sin(beat * s))
const luck = n => { const s = sin(n * 91.7 + 4.1) * 43758.5453; return s - floor(s) }, LETTERS = 'Fira, "Fira Sans", system-ui, sans-serif'

export function film(score) {
  const ready = Promise.all(['500 120px Fira', '400 40px Fira'].map(f => (globalThis.document ?? globalThis).fonts.load(f, 'Votre nénuphar Your lily pad 83°').catch(() => {})))
  const colours = () => PETALS[score.petals] ?? PETALS.pink
  const write = (change = {}) => { Object.assign(score, change) }

  // ---- the pond, the sun low: a few flat tones, one over the other
  const BANDS = [[FAR, '#FFF0C0'], [150, '#FFE3A1'], [205, '#FFD488'], [300, '#FFC276'], [430, '#FFB06B'], [580, '#FF9E69']]
  const lights = Array.from({ length: 54 }, (_, i) => { const d = luck(i) ** 1.5; return { x: luck(i + 200) * 1500 - 110, y: FAR + 12 + d * 570, w: mix(34, 190, d) * mix(.5, 1.25, luck(i + 300)), h: mix(1.6, 7, d), sway: mix(8, 38, d), at: luck(i + 400) * TAU, dark: luck(i + 500) > .62 } }).filter(l => l.y < 628 || l.y > 694)
  const lens = (c, x, y, w, h) => { c.beginPath(); c.roundRect(x, y - h / 2, w, h, h / 2); c.fill() }
  function pond(c, t) {
    c.fillStyle = '#FFD9B0'; c.fillRect(-80, -80, W + 160, FAR + 90); c.fillStyle = '#FFE6C4'; c.beginPath(); c.arc(842, FAR + 4, 190, 0, 7); c.fill(); c.fillStyle = '#FFF3DC'; c.beginPath(); c.arc(842, FAR + 4, 118, 0, 7); c.fill(); c.fillStyle = '#FF8F6B'; c.beginPath(); c.arc(842, FAR - 12, 52, 0, 7); c.fill()
    for (const [h, ink, n] of [[46, '#F3B08C', 3], [26, '#D98A72', 11]]) { c.fillStyle = ink; c.beginPath(); c.moveTo(-90, FAR); for (let x = -90; x <= W + 90; x += 8) c.lineTo(x, FAR - h * (.45 + .30 * sin(x * .011 + n) + .17 * sin(x * .027 + n * 2))); c.lineTo(W + 90, FAR); c.fill() }
    BANDS.forEach(([y, ink], i) => { c.fillStyle = ink; c.beginPath(); c.moveTo(-90, H + 90); c.lineTo(-90, y); for (let x = -90; x <= W + 90; x += 14) c.lineTo(x, y + (i ? i * 2.1 * sin(x * .013 / (1 + i * .12) + i * 2 + TAU * t / LONG) : 0)); c.lineTo(W + 90, H + 90); c.fill() })
    for (const l of lights) { const d = (l.y - FAR) / 600, x = l.x + sin(TAU * t / LONG + l.at) * l.sway, k = .55 + .45 * sin(TAU * t / LONG * 2 + l.at * 3), near = abs(x + l.w / 2 - 842) < mix(60, 300, d); if (k < .2) continue; c.fillStyle = near && !l.dark ? FOAM : l.dark ? '#F08E62' : '#FFE1A6'; c.globalAlpha = l.dark ? .5 : near ? 1 : .8; lens(c, x + l.w * (1 - k) / 2, l.y, l.w * k, l.h) } c.globalAlpha = 1
  }
  /** A ring that opens on the water, `s` seconds after what made it. */
  function ring(c, x, y, s, big = 1) { if (s <= 0 || s > 1.4) return; for (const late of [0, .17]) { const u = (s - late) / 1.2; if (u <= 0 || u >= 1) continue; const r = big * (26 + 185 * out(u)); c.lineWidth = 7 * big * (1 - u); c.strokeStyle = FOAM; c.beginPath(); c.ellipse(x, y, r, r * TILT, 0, 0, 7); c.stroke() } }
  function splash(c, x, y, s, seed, big = 1) { if (s <= 0 || s > .7) return; c.fillStyle = FOAM; for (let i = 0; i < 9; i++) { const a = -PI * (.14 + .72 * luck(seed + i)), v = 330 * big * mix(.45, 1, luck(seed + i * 7)), X = x + cos(a) * v * s * .8, Y = y + sin(a) * v * s + 760 * s * s, r = big * mix(4, 9, luck(seed + i * 3)) * (1 - s / .75); if (Y < y + 8) { c.beginPath(); c.arc(X, Y, r, 0, 7); c.fill() } } }
  const put = (c, x, y, k, shapes, flip = 1, turn = 0) => { c.save(); c.translate(x, y); if (turn) c.rotate(turn); c.scale(k * flip, k); lay(c, shapes); c.restore() }
  /** What the water gives back of something that stands at x, y. */
  const mirror = (c, x, y, k, shapes, flip = 1, a = .17) => { c.save(); c.globalAlpha *= a; c.translate(x, y); c.scale(k * flip, -k * .6); lay(c, shapes); c.restore() }
  const under = (c, x, y, rx, a = .30, ink = SHADE) => { c.save(); c.globalAlpha *= a; c.fillStyle = ink; c.beginPath(); c.ellipse(x, y, rx, rx * TILT, 0, 0, 7); c.fill(); c.restore() }, onto = (c, x, y, rx) => { c.fillStyle = '#0F6B5F'; c.beginPath(); c.ellipse(x, y, rx, rx * .2, 0, 0, 7); c.fill() }

  // ---- who goes where. Share 0 is yours, 1 is Lily's, the last is Mint's; between them the one who brings it, then a guest.
  const cast = many => ['you', 'lily', ...['courier', 'guest'].slice(0, many - 3), 'mint'], WEARS = { lily: ['flower'], mint: [], courier: ['cap'], guest: ['napkin'] }, flipOf = name => name === 'mint' || name === 'guest' ? -1 : 1
  const HOME = { lily: [214, 548, .98], mint: [1066, 548, .98], courier: [196, 150, .34], guest: [1090, 150, .34], you: [640, 512, 1.1] }
  const WAIT = { lily: [206, 506, -190, 1], mint: [1052, 486, 1500, 1], guest: [934, 268, 1430, .72] } // where they wait for it, where they come from, their size

  /** The great pad, `s` seconds after the film began: it comes from the far bank and grows. */
  const great = s => { const u = s - score.arrives, k = clamp(u / 1.18), e = out(k) + .030 * exp(-5 * max(0, u - .8)) * sin(9 * max(0, u - .8)), bob = u > .9 ? 5 * exp(-2.1 * (u - .9)) * sin(8 * (u - .9)) : 0; return { x: mix(-330, 640, e), y: mix(178, 440, soft(k) * .35 + e * .65) + bob, k: mix(.40, 1, e), speed: 1 - k } }

  /** Everything at one moment; `s` goes past the end for what is still there when the film starts again. */
  function scene(c, s) {
    const many = score.shares, who = cast(many), cuts = shares(many), P = great(s), things = [], add = (y, draw) => things.push([y, draw]), away = into(clamp(max(0, s - LONG) / .62)), parted = s > score.leave, kPad = P.k, waves = a => 1.6 * sin(a * 3 - s * 5) * (P.speed * 2.4 + .5)
    if (s < score.leave && s > score.arrives) { const v = P.speed; if (v > .02) for (let i = 1; i < 5; i++) { const b = great(max(score.arrives, s - i * .06)); c.globalAlpha = v * (1 - i / 5); c.lineWidth = 9 * b.k; c.strokeStyle = FOAM; c.beginPath(); c.ellipse(b.x, b.y + 6, R * b.k * (1.05 + i * .06), R * b.k * TILT * (1.05 + i * .06), 0, 0, 7); c.stroke() } c.globalAlpha = 1; ring(c, 640, 446, s - score.arrives - .98, 2.1) }

    // ---- each share: where it is once it is cut
    const place = i => {
      const [a0, a1] = cuts[i], m = (a0 + a1) / 2, name = who[i], u = s - score.leave - (name === 'you' ? 0 : .02 * i), part = R * .085 * spring(u, 7, 10), [hx, hy, hk] = HOME[name], go = soft(span(u, name === 'you' ? .30 : .66 + .05 * i, name === 'you' ? 1.35 : 1.82 + .1 * i)), drift = s - score.leave, k = mix(kPad, hk, go), cx = cos(m) * R * .60, cy = sin(m) * R * .60 * TILT
      let x = mix(P.x + cos(m) * part, hx - cx * hk, go), y = mix(P.y + sin(m) * part * TILT, hy - cy * hk, go); x += sin(TAU * drift / 5 + i * 2) * 7 * go * hk; y += sin(TAU * drift / 2.5 + i) * 3 * go * hk
      if (away) { const side = name === 'you' ? 0 : hx < 640 ? -1 : 1; x += side * 560 * away; y += name === 'you' ? 420 * away : 60 * away * hk }
      return { x, y, k, cx: x + cx * k, cy: y + cy * k, i, name }
    }
    const land = { lily: score.leave + .70, mint: score.leave + .80, courier: score.leave + .42, guest: score.leave + .90 }, dip = name => { const u = s - land[name]; return u > 0 ? 11 * exp(-4 * u) * sin(12 * u) : 0 }, seatOf = (name, q) => [q.cx - flipOf(name) * (name === 'courier' ? 4 : 34) * q.k, q.cy + 14 * q.k, TALL * q.k]

    if (!parted) {
      const seen = span(s, score.cut, score.leave - .05), kick = [0, 1, 2, 3, 4].reduce((a, i) => { const u = s - score.cut - i * .12; return a + (i < many && u > 0 ? 6 * exp(-9 * u) * sin(20 * u) : 0) }, 0)
      if (s >= score.arrives) add(P.y, () => { under(c, P.x + 4, P.y + 24 * kPad, R * 1.03 * kPad); put(c, P.x, P.y + kick * .5, kPad, pad({ r: R, tilt: TILT, many: seen > 0 ? many : 1, cut: soft(seen), flower: s < score.cut - .12 ? 1 : 0, bloomAt: [0, -.03], wave: waves, petals: colours() })) })
      if (s > score.measure) add(P.y + 1, () => measure(c, s, P, cuts))
      if (seen > 0) add(P.y + 2, () => cuts.forEach(([a], i) => { const u = s - score.cut - i * .12, k = clamp(u / .15); if (!i || u <= 0 || u > .42) return; const e = 1 - clamp((u - .1) / .3), from = R * max(0, k * 1.25 - .7), to = R * 1.22 * k; c.lineCap = 'round'; c.strokeStyle = '#FFFFFF'; c.lineWidth = 10 * e; c.beginPath(); c.moveTo(P.x + cos(a) * from, P.y + sin(a) * from * TILT); c.lineTo(P.x + cos(a) * to, P.y + sin(a) * to * TILT); c.stroke(); splash(c, P.x + cos(a) * R, P.y + sin(a) * R * TILT, u - .12, i * 13, .8) }))
    } else for (let i = 0; i < many; i++) {
      const q = place(i), name = q.name, down = name === 'you' ? 0 : dip(name) * q.k, sit = name !== 'you' && s > land[name], hold = blossom(s)
      add(name === 'you' ? q.cy + 14 : q.cy, () => {
        under(c, q.cx + 3, q.cy + 18 * q.k, R * .47 * q.k); const f = sit ? frog(pose(name, s, land[name])) : null, [fx, fy, fk] = seatOf(name, q); if (sit) mirror(c, fx, q.cy + 62 * q.k, fk, f, flipOf(name))
        ring(c, q.cx, q.cy, s - (land[name] ?? 99), .9 * q.k); put(c, q.x, q.y + down, q.k, pad({ r: R, tilt: TILT, many, only: i, wave: a => 2 * sin(a * 3 - s * 4) }))
        if (sit) { onto(c, fx + flipOf(name) * (name === 'courier' ? 0 : 10) * q.k, fy - 2 * q.k + down, 34 * q.k); put(c, fx, fy + down, fk, f, flipOf(name)) }
        if (name === 'you' && hold.on) put(c, q.cx - 2, q.cy + 12 * q.k, q.k * hold.k, flower({ r: 96, tilt: TILT, open: hold.open, petals: colours() }))
      })
    }
    // the flower jumps while one cuts, and comes down on the last share
    const b = blossom(s); if (!b.on && b.y !== undefined) add(900, () => { under(c, P.x, P.y + 30, 60 * (1 - b.high * .4), .5 * (1 - b.high), '#0A4239'); put(c, b.x(place(0)), b.y, b.k, flower({ r: 96, tilt: TILT, open: b.open, petals: colours() }), 1, b.turn) })

    // ---- the frogs, before they have their share
    for (const name of ['lily', 'mint', 'guest']) {
      if (!who.includes(name)) continue; const [wx, wy, from, k] = WAIT[name], side = flipOf(name), late = name === 'lily' ? .10 : name === 'mint' ? .22 : .34, near = spring(s - late, 3.1, 3.4), x = mix(from, wx, near), bob = sin(TAU * s / 2.5 + side) * 3, i = who.indexOf(name), leap = land[name] - .42, u = s - leap, back = u > 0 ? into(clamp(u / 1.5)) * 620 + 60 * out(clamp(u / .5)) : 0
      if (back < 560 && s < LONG) add(wy, () => { const X = x - side * back, f = u <= 0 ? frog(pose(name, s)) : null; under(c, X, wy + 15 * k + bob, 92 * k); ring(c, wx, wy, u, .8 * k); if (f) mirror(c, X, wy + 38 * k + bob, TALL * k, f, side); put(c, X, wy + bob + (u > 0 ? 7 * exp(-3 * u) * sin(11 * u) : 0), k, pad({ r: 92, tilt: TILT, seed: side + 4, notch: { at: side > 0 ? 2.5 : .7, wide: .4 }, wave: a => 1.4 * sin(a * 3 - s * 4) })); if (f) { onto(c, X, wy + 5 * k + bob, 30 * k); put(c, X, wy + 8 * k + bob, TALL * k, f, side) } })
      if (u > 0 && s <= land[name]) add(max(wy + 1, place(i).cy + 40), () => jump(c, name, u / .42, [wx, wy + 8 * k, TALL * k], seatOf(name, place(i))))
    }
    // the one who brings it: he walks in the water behind it, and has his share too when there are four
    { const i = who.indexOf('courier'), leap = land.courier - .42, u = i < 0 ? s - score.leave : s - leap, k = kPad, free = i < 0 ? into(clamp(u / 2.2)) : 0, x = P.x - (R * .86 + 66) * k - free * 520, y = P.y - (R * .52 * TILT - 40) * k - free * 40
      if (s >= score.arrives && (i < 0 ? free < .95 : u <= 0)) add(P.y - 60, () => { const f = frog(pose('courier', s)), low = y - 13 * TALL * k; for (let j = 0; j < 3; j++) { const w = (s * 2.2 + j / 3) % 1, a = P.speed > .05 ? 1 : .45; c.globalAlpha = a; c.strokeStyle = FOAM; c.lineWidth = 6 * k * (1 - w); c.beginPath(); c.ellipse(x - 26 * w * k * (P.speed > .05 ? 1 : 0), low, (22 + 58 * w) * k, (8 + 22 * w) * k, 0, 0, 7); c.stroke() } c.globalAlpha = 1; mirror(c, x, low - 13 * TALL * k * .6, TALL * k, f); put(c, x, y, TALL * k, f) })
      if (i > 0 && u > 0 && s <= land.courier) add(place(i).cy + 40, () => { ring(c, x, y - 20, u, .7); splash(c, x, y - 20, u, 71, .9); jump(c, 'courier', u / .42, [x, y, TALL * k], seatOf('courier', place(i))) }) }

    add(288, () => title(c, s)); things.sort((a, b) => a[0] - b[0]).forEach(([, draw]) => draw())
  }

  /** How a frog stands at that moment; `since`: when it landed on its share. */
  function pose(name, s, since) {
    const n = { lily: 0, mint: 1, courier: 2, guest: 3 }[name], breath = sin(TAU * s / 2.5 + n), at = (s * .4 + n * .37) % 1, base = { coat: name, wears: WEARS[name], lid: at > .92 && at < .97 ? 1 : 0 }
    if (since !== undefined) {
      const u = s - since, squash = .8 * exp(-8 * u) * cos(11 * u); if (name === 'courier') { const k = soft(span(u, .15, .5)); return { ...base, pose: ['stand', 'wave', k], squash, two: k < .5, arm: k * 13 * sin(u * 9) * exp(-max(0, u - 1.7) * 2), look: [.2, 0] } }
      const k = soft(span(u, .10, .42)), calm = u > 1.25, sip = soft(span(u, .95, 1.35)) * (1 - soft(span(u, 2.0, 2.4))); return { ...base, pose: ['stand', 'sit', k], squash, stool: k > .35, two: k < .5, holds: u > .40 ? 'mug' : null, grow: spring(u - .40, 8, 13), steam: s * .8 % 1, lid: calm ? 1 : base.lid, arm: -13 * sip, armFar: -13 * sip, head: 4 * sip + 1.2 * breath }
    }
    if (name === 'courier') { const go = span(s - score.arrives, 1.15, .75), stride = sin(s * 13), rest = soft(span(s, score.arrives + 1.1, score.arrives + 1.45)); return { ...base, water: 13, pose: ['push', 'stand', rest], leg: go * 20 * (1 + stride), legFar: -go * 21 * (1 + stride), head: 3 * go * stride - 4 * rest, look: [.4, .5], lean: 5 * go } }
    // they see it come, they are glad, then they are serious
    const glad = spring(s - .62 - n * .08, 8, 11) * (1 - soft(span(s, score.measure - .05 + n * .06, score.measure + .20 + n * .06))), hop = max(0, sin((s - .62 - n * .08) * 11)) * clamp(glad), down = soft(span(s, score.leave - .10 + n * .10, score.leave + .08 + n * .10)), start = [0, 1, 2, 3, 4].reduce((a, i) => { const u = s - score.cut - i * .12; return a + (i < score.shares && u > 0 ? exp(-13 * u) : 0) }, 0), serious = span(s, score.measure, score.measure + .3)
    return { ...base, pose: ['stand', 'cheer', clamp(glad, 0, 1.15)], joy: glad > .55, two: glad < .3, lean: 9 * serious * (1 - down) - 5 * start, head: 6 * serious - 9 * start, look: [.4, .9 * serious], mouth: .45 * min(1, start), squash: .55 * down - .25 * hop, arm: -46 * serious * (1 - down) }
  }
  function jump(c, name, k, a, b) { const x = mix(a[0], b[0], k), high = 4 * k * (1 - k), y = mix(a[1], b[1], k) - high * 132 * b[2] / TALL, z = mix(a[2], b[2], k), side = flipOf(name), air = clamp(min(k / .22, (1 - k) / .25)); under(c, x, mix(a[1], b[1], k), 40 * z / TALL * (1 - .4 * high), .3); put(c, x, y, z, frog({ coat: name, wears: WEARS[name], pose: ['stand', 'jump', air], squash: -.35 * high, head: mix(-4, 14, k), mouth: .5 * high, two: false }), side) }

  /** The flower: it jumps out of the way when one begins to cut, turns in the air, and lands on the last share. */
  function blossom(s) {
    const from = score.cut - .12, land = score.leave + .55, k = clamp((s - from) / (land - from)); if (s < from) return { on: false }
    if (k < 1) { const high = 4 * k * (1 - k), y0 = great(s).y - 6; return { on: false, high, x: q => mix(640, q.cx, soft(clamp((k - .4) / .6))), y: y0 + 62 * k ** 2 - 285 * high, k: 1 + .12 * high, turn: sin(k * PI * 2) * .3, open: 1 - .5 * high } }
    const u = s - land; return { on: true, k: 1 + .16 * exp(-6 * u) * cos(13 * u), open: 1 - .35 * exp(-5 * u) * cos(11 * u) }
  }
  /** One is serious: the notch is nobody's, the rest is divided. */
  function measure(c, s, P, cuts) {
    const k = out(span(s, score.measure, score.cut + .05)), off = span(s, score.leave - .16, score.leave), from = cuts[0][0], to = mix(from, cuts.at(-1)[1], k), rr = R * 1.13, e = (a, r) => [P.x + cos(a) * r, P.y + 6 + sin(a) * r * TILT]; c.save(); c.globalAlpha = 1 - off; c.strokeStyle = DARK; c.lineCap = 'round'; c.lineWidth = 4; c.beginPath(); c.ellipse(P.x, P.y + 6, rr, rr * TILT, 0, from, to); c.stroke()
    c.lineWidth = 3; for (let a = from, j = 0; a <= to + 1e-6; a += PI / 36, j++) { const [x0, y0] = e(a, rr), [x1, y1] = e(a, rr + (j % 6 ? 9 : 20)); c.beginPath(); c.moveTo(x0, y0); c.lineTo(x1, y1); c.stroke() }
    const angle = Math.round((cuts[0][1] - cuts[0][0]) * 180 / PI) + '°'; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillStyle = '#FFFFFF'; c.font = `500 ${score.shares > 4 ? 42 : 50}px ${LETTERS}`; cuts.forEach(([a0, a1], i) => { const z = spring(s - score.measure - .10 - i * .085, 9, 13); if (z <= 0) return; const [x, y] = e((a0 + a1) / 2, R * .62); c.fillStyle = '#138A7A'; c.beginPath(); c.ellipse(x + 4, y - 4, 58 * z, 30 * z, 0, 0, 7); c.fill(); c.save(); c.translate(x + 6, y - 4); c.scale(z, z); c.fillStyle = '#FFFFFF'; c.fillText(angle, 0, 0); c.restore() }); c.restore()
  }

  // ---- the title: letters that stand up out of the water
  function title(c, s) {
    const all = [...score.title], base = 288; let size = 164; c.save(); c.textAlign = 'left'; c.textBaseline = 'alphabetic'; const face = z => { c.font = `500 ${z}px ${LETTERS}` }; face(size); const wide = () => all.map((_, i) => c.measureText(all.slice(0, i + 1).join('')).width); let w = wide(); const room = 1070; if (w.at(-1) > room) { size *= room / w.at(-1); face(size); w = wide() } const left = 640 - w.at(-1) / 2, gone = max(0, s - LONG), count = all.length
    all.forEach((ch, i) => {
      if (!ch.trim()) return; const x = left + (i ? w[i - 1] : 0), own = c.measureText(ch).width, u = s - score.words - i * min(.045, .6 / count), up = spring(u, 5.6, 9.5); if (u <= 0) return; const sink = into(clamp((gone - i * .008) / .34)), y = base + size * 1.02 * (1 - up) + size * 1.05 * sink + sin(TAU * s / 2.5 + i * .55) * 2.6, lean = (1 - up) * (i % 2 ? .16 : -.13)
      if (i % 3 === 1) ring(c, x + own / 2, base + 3, u, .34); splash(c, x + own / 2, base, u - .04, i * 17, .42)
      const draw = () => { c.translate(x + own / 2, y); c.rotate(lean); c.fillStyle = DARK; c.fillText(ch, -own / 2, 0) }
      c.save(); c.beginPath(); c.rect(-90, -90, W + 180, base + 95); c.clip(); draw(); c.restore()
      c.save(); c.beginPath(); c.rect(-90, base + 5, W + 180, 120); c.clip(); c.globalAlpha = .16 * clamp(up) * (1 - sink); c.translate(0, base * 1.6 + 8); c.scale(1, -.6); draw(); c.restore()
      c.fillStyle = FOAM; if (sink < 1) lens(c, x - own * .06, base + 5, own * 1.12, 5)
    }); c.restore()
  }
  function below(c, s) {
    const words = score.below.split(' '), gone = clamp((s - LONG) / .3), size = 45; c.save(); c.font = `500 ${size}px ${LETTERS}`; c.textAlign = 'left'; c.textBaseline = 'alphabetic'; const fit = min(1, 860 / c.measureText(score.below).width); let x = 640 - c.measureText(score.below).width * fit / 2
    words.forEach((word, i) => { const u = s - score.words - .72 - i * .06, k = out(clamp(u / .45)); c.save(); c.translate(x, 672 + 26 * (1 - k) + 40 * gone * gone); c.scale(fit, fit); c.globalAlpha = k * (1 - gone); c.fillStyle = DARK; c.fillText(word, 0, 0); c.restore(); x += c.measureText(word + ' ').width * fit }); c.restore()
  }
  /** Two dark leaves and a bud, very near: the picture has a depth. */
  function nearby(c, t) { const k = sin(TAU * t / LONG), dark = { top: '#0F5C50', under: '#0A4239', vein: '#138A7A', deep: '#0A4239' }; put(c, 30 + 8 * k, 742 + 4 * k, 1, pad({ r: 236, tilt: TILT, seed: 3, notch: { at: 5.35, wide: .42 }, colours: dark })); put(c, 1276 + 8 * k, 748 - 3 * k, 1, pad({ r: 214, tilt: TILT, seed: 5, notch: { at: 3.9, wide: .42 }, colours: dark })); put(c, 1206 + 8 * k, 706 - 3 * k, 1, flower({ r: 74, tilt: TILT, open: .32, petals: colours() })) }

  function paint(c, n, wide = c.canvas.width) {
    const t = clamp(n, 0, COUNT - 1) / RATE, K = wide / W; c.save(); c.setTransform(K, 0, 0, K, 0, 0); c.beginPath(); c.rect(0, 0, W, H); c.clip()
    // the eye comes a little nearer while one cuts
    const z = 1 + .07 * soft(span(t, .5, score.cut)) * (1 - soft(span(t, score.leave + .1, score.words + .5))); c.translate(640, 430); c.scale(z, z); c.translate(-640, -430)
    pond(c, t); if (t < 1.1) scene(c, t + LONG); scene(c, t); nearby(c, t); if (t < 1.1) below(c, t + LONG); below(c, t); c.restore()
  }
  return { score, ready, paint, write }
}

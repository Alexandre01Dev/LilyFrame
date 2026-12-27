// The car's screen: a town at night, seen from behind the car, and the way one follows through it. Everything on it moves by itself: the road turns, the wheel turns with it
// (`steer`), the car slows down before a corner. The town is made of numbers only: a grid of streets, bent a little, so that no street is quite straight.
import { $, PI, sin, cos, min, max, round, floor, clamp, mix, blend, calm, number, clock, line } from '../../home/pond/apps/tools.js'
const { hypot, atan2, abs, ceil } = Math

// ---- the town: X by Y metres between two streets
const X = 92, Y = 78, chance = (i, j, k = 0) => { const v = sin(i * 127.1 + j * 311.7 + k * 74.7) * 43758.5453; return v - floor(v) }
const bent = (x, y) => [x + 13 * sin(y / 88) + 5 * sin(y / 37 + 1), y + 11 * sin(x / 104) + 4 * sin(x / 41 + 2)]
const ring = (x, y, a, b, n = 18, k = 0) => Array.from({ length: n }, (_, i) => { const t = i / n * 2 * PI, r = 1 + k * sin(t * 3 + x); return bent(x + a * r * cos(t), y + b * r * sin(t)) })
/** One block: its houses (four corners, a height), or a garden with its trees, or a pond with its leaves. */
const blocks = new Map(), block = (i, j) => {
  const key = i + ',' + j; let b = blocks.get(key); if (b) return b; if (blocks.size > 700) blocks.clear()
  const x = i * X, y = j * Y, r = chance(i, j), M = 9; b = { houses: [], ground: [M, X - M].flatMap((u, n) => (n ? [Y - M, M] : [M, Y - M]).map(v => bent(x + u, y + v))) }
  if (r < .13) { b.water = ring(x + X / 2, y + Y / 2, 31, 23, 22, .07); b.leaves = Array.from({ length: 5 }, (_, n) => ring(x + X / 2 + 19 * cos(n * 1.9 + i), y + Y / 2 + 12 * sin(n * 1.9 + i), 4.6, 4.6, 10)) }
  else if (r < .29) { b.garden = true; b.trees = Array.from({ length: 9 }, (_, n) => [...bent(x + 16 + chance(i, j, n) * (X - 32), y + 15 + chance(j, i, n) * (Y - 30)), 3.4 + 2.6 * chance(n, i, j)]) }
  else { const cols = r > .72 ? 2 : 3, w = (X - 2 * M) / cols, h = (Y - 2 * M) / 2; for (let c = 0; c < cols; c++) for (let q = 0; q < 2; q++) { const k = chance(i * 3 + c, j * 2 + q, 5); if (k < .1) continue; const g = 2 + 2.4 * chance(c + i, q + j, 9), x0 = x + M + c * w + g, x1 = x + M + (c + 1) * w - g, y0 = y + M + q * h + g, y1 = y + M + (q + 1) * h - g; b.houses.push({ p: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(v => bent(...v)), h: 6 + 17 * k * k + (r > .9 ? 12 * k : 0), k, mid: bent((x0 + x1) / 2, (y0 + y1) / 2) }) } }
  blocks.set(key, b); return b
}

// ---- the way: up two streets, right for one, up two, left for one, and again. Corners are rounded; `at(s)` is where one is after s metres
const LEGS = [[0, 1, 2 * Y], [1, 0, X], [0, 1, 2 * Y], [-1, 0, X]], R = 19, ROUND = LEGS.reduce((a, l) => a + l[2], 0), CORNERS = LEGS.map(((a = 0) => ([, , l], i) => { a += l; const [p, q] = LEGS[i], [u, v] = LEGS[(i + 1) % 4]; return [a, p * v - q * u < 0 ? 1 : -1] })())
const straight = s => { const n = floor(s / ROUND); s -= n * ROUND; let x = 0, y = n * 4 * Y; for (const [p, q, l] of LEGS) { if (s <= l) return [x + p * s, y + q * s]; x += p * l; y += q * l; s -= l } return [x, y] }
const way = s => { const n = floor(s / ROUND), u = s - n * ROUND; for (const a of [0, ...CORNERS.map(c => c[0])]) { const d = u - a; if (abs(d) < R) { const t = d / R / 2 + .5, [A, B, C] = [a - R, a, a + R].map(v => straight(n * ROUND + v)); return [0, 1].map(k => A[k] * (1 - t) ** 2 + 2 * B[k] * t * (1 - t) + C[k] * t * t) } } return straight(s) }
const at = s => bent(...way(s)), heads = (s, d = 5) => { const [a, b] = at(s - d), [x, y] = at(s + d); return atan2(x - a, y - b) }, near = (a, b) => { while (a - b > PI) a -= 2 * PI; while (a - b < -PI) a += 2 * PI; return a }
const turnAfter = s => { const n = floor(s / ROUND), u = s - n * ROUND; for (let i = 0; i < 8; i++) { const [a, side] = CORNERS[i % 4], d = a + floor(i / 4) * ROUND - u; if (d > R * .35) return { d: max(0, d), side, n: n * 4 + i } } }

const NIGHT = '#081820', GROUND = '#0E2530', BLOCK = '#13303C', ROAD = '#345766', WAY = '#4FE0EE', HOUSE = ['#26505F', '#1C4150', '#3A6C7D'], FAR = 430
const ICON = { turn: '<path d="M7 21V12.500A4 4 0 0 1 11 8.500H18"/><path d="M13.500 3.500L18.800 8.500L13.500 13.500"/>', fan: '<path d="M12 12C9 8 10 4 13 4S15 9 12 12ZM12 12C16.500 10 20 12 19 15S14 15 12 12ZM12 12C11.500 17 8 20 5.500 18S8 13 12 12Z"/>', seat: '<path d="M7 4L9 14H17V20M9 14L6.500 14.500L7.500 20H17"/>' }
const COVER = '<svg viewBox="0 0 64 64" aria-hidden="true"><path fill="#F78BB6" d="M0 0H64V64H0Z"/><circle cx="43" cy="24" r="12" fill="#FFF0D4"/><path fill="#7A4BC2" d="M0 40Q16 27 34 38T64 34V64H0Z"/><path fill="#2B2A78" d="M0 50Q20 40 38 49T64 46V64H0Z"/></svg>'

export default {
  id: 'cockpit', glow: '#38C6D6', name: { en: 'Car', fr: 'Voiture' },
  words: {
    en: { streets: ['Lily Quay', 'Reed Street', 'Willow Lane', 'Mill Bridge'], to: 'Reed Pond', song: 'Blue Hour', by: 'Evening', left: 'km left' },
    fr: { streets: ['Quai des Nénuphars', 'Rue des Roseaux', 'Allée des Saules', 'Pont du Moulin'], to: 'Étang aux roseaux', song: 'Blue Hour', by: 'Soirée', left: 'd’autonomie' },
  },
  html: t => `<canvas></canvas><i class="dusk"></i><div class="speed"><b>50</b><span>km/h</span><i class="limit">50</i></div><div class="range"><i class="bar"><u></u></i><b>312 km</b><span>${t.left}</span></div>
<div class="turn"><i class="sign">${line(ICON.turn)}</i><div><b></b><span></span></div></div>
<div class="eta"><b>08:19</b><span class="to">${t.to}</span><span class="rest"></span></div><div class="song"><i class="cover">${COVER}</i><div><b>${t.song}</b><span>${t.by}</span></div><svg class="beat" viewBox="0 0 30 24" aria-hidden="true"><path/></svg></div>
<div class="air">${line(ICON.seat)}<b>20,5°</b>${line(ICON.fan)}<b>21°</b></div>`,
  mount(e, changed, t, lang) {
    const c = $('canvas', e), x = c.getContext('2d'), $e = q => $(q, e), [speed, sign, dist, street, rest, bar, beat] = ['.speed b', '.sign', '.turn b', '.turn span', '.rest', '.bar u', '.beat path'].map($e), handle = { glow: '#38C6D6', steer: 0 }
    let run = 0, live = false, then = 0, T = 0, s = CORNERS[0][0] - 74, v = 13.9, cam = heads(s), steer = 0, W = 0, H = 0 // s: how far one is on the way, v: metres a second
    // ---- the eye: behind the car and above it. A point of the town becomes a point of the screen, and how far it is
    let ex = 0, ey = 0, S = 0, C = 1, F = 0, mid = 0, tilt = .39, up = 40, st = sin(tilt), ct = cos(tilt)
    const see = ([a, b], h = 0) => { const dx = a - ex, dy = b - ey, side = dx * C - dy * S, deep = dx * S + dy * C, d = deep * ct - (h - up) * st, hi = (h - up) * ct + deep * st; return d < 6 ? null : [mid + side * F / d, H * .5 - hi * F / d, d] }
    const poly = (l, colour, a = 1) => { let n = 0; x.beginPath(); for (const p of l) { if (!p) return; x[n++ ? 'lineTo' : 'moveTo'](p[0], p[1]) } x.globalAlpha = a; x.fillStyle = colour; x.fill() }
    const haze = d => clamp((d - 120) / (FAR - 120), 0, 1) ** .8, tint = (colour, d) => blend(colour, NIGHT, haze(d))
    /** A band on the ground along points [x, y], w metres wide. */
    const band = (l, w, colour, a = 1, fades = false) => { for (let i = 1; i < l.length; i++) { const [p, q] = [l[i - 1], l[i]], u = q[0] - p[0], n = q[1] - p[1], k = w / 2 / (hypot(u, n) || 1), m = l[i + 1] ?? [q[0] + u, q[1] + n], g = w / 2 / (hypot(m[0] - p[0], m[1] - p[1]) || 1), o = l[i - 2] ?? [p[0] - u, p[1] - n], f = w / 2 / (hypot(q[0] - o[0], q[1] - o[1]) || 1); void k
      const A = [see([p[0] - (q[1] - o[1]) * f, p[1] + (q[0] - o[0]) * f]), see([p[0] + (q[1] - o[1]) * f, p[1] - (q[0] - o[0]) * f]), see([q[0] + (m[1] - p[1]) * g, q[1] - (m[0] - p[0]) * g]), see([q[0] - (m[1] - p[1]) * g, q[1] + (m[0] - p[0]) * g])]; if (A.every(Boolean)) poly(A, tint(colour, A[2][2]), fades ? a * (1 - haze(A[2][2])) : a) } }
    const part = (a, b, n) => Array.from({ length: n + 1 }, (_, i) => bent(mix(a[0], b[0], i / n), mix(a[1], b[1], i / n)))
    const draw = () => {
      const w = e.clientWidth, h = e.clientHeight, k = min(2, devicePixelRatio || 1); if (!w) return; if (c.width !== round(w * k) || c.height !== round(h * k)) { c.width = round(w * k); c.height = round(h * k) } W = w; H = h; const tall = w / h < 2
      x.setTransform(k, 0, 0, k, 0, 0); const [px, py] = at(s), back = tall ? 58 : 60; F = tall ? h * 1.02 : h * 1.3; mid = tall ? w * .5 : w * .455; up = tall ? 50 : 41; tilt = tall ? .5 : .4; st = sin(tilt); ct = cos(tilt); S = sin(cam); C = cos(cam); ex = px - S * back; ey = py - C * back
      x.globalAlpha = 1; x.fillStyle = GROUND; x.fillRect(0, 0, w, h)

      // which blocks are in sight, the far ones first
      const I = round(px / X), J = round(py / Y), list = []; for (let i = I - 6; i <= I + 5; i++) for (let j = J - 6; j <= J + 6; j++) { const m = see(bent((i + .5) * X, (j + .5) * Y)); const dx = (i + .5) * X - ex, dy = (j + .5) * Y - ey, deep = dx * S + dy * C, side = abs(dx * C - dy * S); if (deep > -60 && deep < FAR && side < deep * 1.35 * W / H / 2.2 + 130) list.push([deep, block(i, j), m]) } list.sort((a, b) => b[0] - a[0])
      for (const [d, b] of list) { if (d > 40) poly(b.ground.map(p => see(p)), tint(b.garden ? '#11382F' : BLOCK, d)); if (b.water) { poly(b.water.map(p => see(p)), tint('#125068', d)); for (const l of b.leaves) poly(l.map(p => see(p)), tint('#2F8C5A', d)) } }

      // the streets, then the way through them, and what drives on it
      for (let i = I - 6; i <= I + 6; i++) band(part([i * X, py - 110 * abs(C) - 260], [i * X, py + FAR], 34), i % 3 ? 7.5 : 11, ROAD)
      for (let j = J - 5; j <= J + 6; j++) band(part([px - 330, j * Y], [px + 330, j * Y], 34), j % 3 ? 7.5 : 11, ROAD)
      const ahead = Array.from({ length: 56 }, (_, i) => at(s - 26 + i * 6 + (i > 30 ? (i - 30) * 2 : 0))); band(ahead, 21, WAY, .1, true); band(ahead, 13, WAY, .2, true); band(ahead.slice(4), 7, WAY, 1); band(ahead.slice(0, 5), 7, '#2A7F90')
      for (let i = 0; i < 9; i++) { const u = s + 20 + (i + T * .9 % 1) * 17, a = heads(u, 3), [m, n] = at(u), f = (q, o) => see([m + sin(a) * q + cos(a) * o, n + cos(a) * q - sin(a) * o]); poly([f(2.6, 0), f(-.6, 2.5), f(-2.6, 2.5), f(.6, 0), f(-2.6, -2.5), f(-.6, -2.5)], '#063743', .75 * clamp(1.15 - i / 8, 0, 1)) }
      for (let i = I - 4; i <= I + 4; i++) for (let n = 0; n < 5; n++) { const up1 = chance(i, n, 3) > .5, v1 = 9 + 6 * chance(n, i, 1), y1 = ((chance(i, n) * 520 + (up1 ? 1 : -1) * v1 * T - py) % 520 + 780) % 520 - 150 + py, d = up1 ? 2.1 : -2.1, on = [i * X + d, y1], q = abs(way(s)[0] - i * X) < 12 && abs(y1 - py) < 260; if (q) continue; const P = [see(bent(on[0], on[1] - 2.4)), see(bent(on[0], on[1] + 2.4))]; if (!P[0] || !P[1]) continue; const back1 = up1 === C > 0; x.globalAlpha = 1 - haze(P[0][2]); x.strokeStyle = back1 ? '#FF6B5E' : '#FFE9B8'; x.lineWidth = max(1.2, 2.2 * F / P[0][2]); x.lineCap = 'round'; x.beginPath(); x.moveTo(P[0][0], P[0][1]); x.lineTo(P[1][0], P[1][1]); x.stroke() }

      // the houses and the trees: from the far ones to the near ones. A house beside the way stays low, so that one always sees where one goes
      const things = []; for (const [, b] of list) { for (const o of b.houses) { const dx = o.mid[0] - ex, dy = o.mid[1] - ey; things.push([dx * S + dy * C, o]) } if (b.trees) for (const o of b.trees) things.push([(o[0] - ex) * S + (o[1] - ey) * C, o]) } things.sort((a, b) => b[0] - a[0])
      for (const [d, o] of things) {
        if (d < 14 || d > FAR) continue; const fade = 1 - haze(d)
        if (!o.p) { const p = see(o, o[2] * 1.1); if (p) { x.globalAlpha = .92; x.fillStyle = tint('#1F5A45', d); x.beginPath(); x.arc(p[0], p[1], o[2] * F / p[2], 0, 7); x.fill(); x.fillStyle = tint('#2C7659', d); x.beginPath(); x.arc(p[0] - o[2] * F / p[2] * .22, p[1] - o[2] * F / p[2] * .25, o[2] * F / p[2] * .6, 0, 7); x.fill() } continue }
        const side = (o.mid[0] - ex) * C - (o.mid[1] - ey) * S, rise = o.h * (abs(side) < 46 ? clamp((d - 20) / 150, .2, 1) : 1), low = o.p.map(p => see(p)), top = o.p.map(p => see(p, rise)); if (low.some(p => !p) || top.some(p => !p)) continue
        const a = clamp((d - 30) / 60, .3, 1); for (let i = 0; i < 4; i++) { const n = (i + 1) % 4, [A, B] = [low[i], low[n]]; if ((B[0] - A[0]) * (top[i][1] - A[1]) - (B[1] - A[1]) * (top[i][0] - A[0]) >= 0) continue
          poly([A, B, top[n], top[i]], tint(HOUSE[i % 2], d), a); if (d < 210 && rise > 5) { const rows = min(4, floor(rise / 3.4)); x.lineWidth = max(.8, 1.25 * F / A[2]); x.lineCap = 'butt'; x.strokeStyle = '#FFD68A'; for (let r = 1; r <= rows; r++) for (let q = 0; q < 4; q++) { const z = chance(o.k * 91 + i, r * 5 + q); if (z < .56) continue; const f = r / (rows + 1), g = (q + .25) / 4, z1 = g + .13, P = (u, f) => [mix(mix(A[0], B[0], u), mix(top[i][0], top[n][0], u), f), mix(mix(A[1], B[1], u), mix(top[i][1], top[n][1], u), f)], [m1, m2] = P(g, f), [l1, l2] = P(z1, f); x.globalAlpha = a * fade * (.35 + .6 * z); x.beginPath(); x.moveTo(m1, m2); x.lineTo(l1, l2); x.stroke() } } }
        poly(top, tint(HOUSE[2], d), a); x.globalAlpha = .34 * fade * a; x.strokeStyle = '#8FE9F2'; x.lineWidth = 1; x.beginPath(); top.forEach((p, i) => x[i ? 'lineTo' : 'moveTo'](p[0], p[1])); x.closePath(); x.stroke()
      }
      x.globalAlpha = 1; const g = x.createLinearGradient(0, 0, 0, h * .42); g.addColorStop(0, NIGHT); g.addColorStop(1, NIGHT + '00'); x.fillStyle = g; x.fillRect(0, 0, w, h * .42)

      // the car: a white arrow that lies on the road, in its own light
      const a = heads(s, 4), f = (q, o, z = 0) => see([px + sin(a) * q + cos(a) * o, py + cos(a) * q - sin(a) * o], z), o = see([px, py]), r = 15 * F / o[2], pulse = T * .55 % 1; const G = x.createRadialGradient(o[0], o[1] / .5, 0, o[0], o[1] / .5, r * 2); G.addColorStop(0, 'rgba(79,224,238,.62)'); G.addColorStop(1, 'rgba(79,224,238,0)'); x.save(); x.scale(1, .5); x.fillStyle = G; x.fillRect(o[0] - r * 2, o[1] / .5 - r * 2, r * 4, r * 4); x.restore()
      x.globalAlpha = .5 * (1 - pulse); x.strokeStyle = WAY; x.lineWidth = 2; x.beginPath(); x.ellipse(o[0], o[1], r * (.5 + pulse), r * (.5 + pulse) * .5, 0, 0, 7); x.stroke()
      poly([f(8.2, 0), f(-6, 5.8), f(-3.3, 0), f(-6, -5.8)], '#04222B', .55); poly([f(8.2, 0, 1.8), f(-6, 5.8, 1.8), f(-3.3, 0, 1.8)], '#CDEFF3'); poly([f(8.2, 0, 1.8), f(-6, -5.8, 1.8), f(-3.3, 0, 1.8)], '#FFFFFF'); x.globalAlpha = 1
    }

    // ---- what is written, only when it changes
    const say = (n, v) => { if (n.textContent !== v) n.textContent = v }
    const write = () => {
      const n = turnAfter(s), d = round(n.d / 10) * 10; say(speed, String(round(v * 3.6))); say(dist, `${max(10, d)} m`); say(street, t.streets[((n.n % 4) + 4) % 4]); sign.classList.toggle('left', n.side < 0); const km = max(.4, 3.4 - (s - CORNERS[0][0] + 74) / 1000 % 3); say(rest, `${number(km, lang)} km`); bar.style.width = '74%'
      beat.setAttribute('d', [0, 1, 2, 3].map(i => { const l = 3 + 8 * abs(sin(T * (3.1 + i * .83) + i * 1.7)); return `M${4 + i * 7.2} ${12 - l}V${12 + l}` }).join(''))
    }
    const go = h => {
      T += h; const n = turnAfter(s), want = mix(6.8, 13.9, clamp((n.d - 16) / 46, 0, 1) ** .7); v += clamp(want - v, -7 * h, 4.2 * h); s += v * h; const a = near(heads(s + 7, 7), cam); cam += (a - cam) * (1 - Math.exp(-h * 2.3)); const k = near(heads(s + 6, 4), heads(s, 4)) - heads(s, 4); steer += (clamp(k * 1.5, -1.25, 1.25) - steer) * (1 - Math.exp(-h * 5)); handle.steer = steer
    }
    const tick = now => { run = live ? requestAnimationFrame(tick) : 0; const h = min(.05, (now - then) / 1000); then = now; go(h); draw(); write() }
    for (let i = 0; i < 40; i++) go(.03); s = CORNERS[0][0] - 74; write()
    return Object.assign(handle, { shape() { draw() }, grow() { draw(); write() }, pause() { live = false; cancelAnimationFrame(run); run = 0 }, resume() { if (calm) { draw(); write(); return } live = true; then = performance.now(); if (!run) run = requestAnimationFrame(tick) } })
  },
}

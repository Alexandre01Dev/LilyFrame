// The weights where the machine has the room: the water of the graphics card, and over it the ropes, the irons, the drops and the bubbles,
// drawn again at each picture. The scene, the hands and the words are in weights.js.
import { STEP } from './water.js'
import { plants, drawLeaves } from './pads.js'
import { light } from './light.js'
import { TONES, iron } from './iron.js'
const { min, sin, hypot, exp, round, PI, max } = Math

/** `p`: what weights.js holds; `perf`: how many dots this machine can take. */
export async function painter(p, perf) {
  const { root, pool, scene, views, lotus, lang, t } = p, { world, water, rafts, irons, lines } = scene, calm = false, sheets = ['light', 'back', 'front'].map(n => Object.assign(document.createElement('canvas'), { className: n, ariaHidden: 'true' })), [glass, B, F] = sheets, back = B.getContext('2d'), front = F.getContext('2d')
  let W = 0, H = 0, y0 = 0, small = false, look = '', rays = null, row; const got = await light(glass)
  pool.prepend(glass, B); views.at(-1).after(F)
  const place = () => { ({ W, H, y0, small } = p); row = plants(W, small, rafts[0].w0); const d = min(2, devicePixelRatio || 1, max(1, perf.dots(W, H, 3.2e6))); for (const c of [back, front]) { c.canvas.width = round(W * d); c.canvas.height = round(H * d); c.setTransform(d, 0, 0, d, 0, 0) } dots() }, dots = () => got?.size(W, H, min(1, perf.dots(W, H)))
  const wear = v => { look = v; rays = v === 'lit' ? got : null; root.classList.toggle('lit', !!rays); root.classList.toggle('lit-canvas', look === 'lit' && !rays) }
  const drawWater = (x, t) => { // calm: a gradient, wide shafts of light, a few specks that rise, and the warm light under each window
    let g = x.createLinearGradient(0, y0, 0, H); g.addColorStop(0, '#15505C'); g.addColorStop(.22, '#0E3742'); g.addColorStop(1, '#040E12'); x.save(); x.beginPath(); x.moveTo(0, H); for (let X = 0; X <= W + 6; X += 6) x.lineTo(X, water.at(X)); x.lineTo(W, H); x.fillStyle = g; x.fill(); x.clip(); x.globalCompositeOperation = 'lighter'
    for (const r of rafts) { const R = 190 * (small ? .7 : 1); g = x.createRadialGradient(r.x, y0 - 20, 4, r.x, y0 - 20, R); g.addColorStop(0, 'rgba(255,150,40,.30)'); g.addColorStop(1, 'rgba(255,150,40,0)'); x.fillStyle = g; x.fillRect(r.x - R - 10, y0 - 30, R * 2 + 20, R + 10) }
    for (let i = 0; i < 7; i++) { const X = W * (.04 + i * .155) + 26 * sin(t * .13 + i * 2), l = 40 + 34 * sin(i * 3.1) ** 2, o = .035 + .02 * sin(t * .5 + i * 1.3); g = x.createLinearGradient(0, y0, 0, y0 + 480); g.addColorStop(0, `rgba(150,235,232,${o})`); g.addColorStop(1, 'rgba(150,235,232,0)'); x.fillStyle = g; x.beginPath(); x.moveTo(X, y0 - 30); x.lineTo(X + l, y0 - 30); x.lineTo(X + l * 2.1 - 130, y0 + 480); x.lineTo(X - 130 - l * .6, y0 + 480); x.fill() }
    x.globalCompositeOperation = 'source-over'; x.fillStyle = '#BFE9E6'; for (let i = 0; i < 46; i++) { const X = (i * 197.3 + 14 * sin(t * .3 + i)) % W, Y = y0 + 20 + ((i * 91.7 - t * (3 + i % 4)) % (H - y0) + (H - y0)) % (H - y0); x.globalAlpha = .1 + .12 * (i % 3) / 2; x.beginPath(); x.arc(X, Y, .8 + (i % 3) * .5, 0, 7); x.fill() } x.globalAlpha = 1; x.restore()
  }
  const at = x => water.at(x)
  // If WebGL is unavailable, keep the same garden on the 2D water.
  const drawStems = x => {
    x.save()
    x.strokeStyle = '#08262280'
    for (let i = 0; i < row.stems.length; i += 3) {
      const u = row.stems[i], bend = sin(water.t * .35 + i) * 22
      x.lineWidth = row.stems[i + 2]
      x.beginPath()
      x.moveTo(u, at(u))
      x.bezierCurveTo(u, y0 + 130, u + bend, H - 180, u - bend, H)
      x.stroke()
    }
    x.restore()
  }
  const drawRope = (x, P) => { const way = () => { x.beginPath(); x.moveTo(P[0][0], P[0][1]); for (let j = 1; j < P.length - 1; j++) x.quadraticCurveTo(P[j][0], P[j][1], (P[j][0] + P[j + 1][0]) / 2, (P[j][1] + P[j + 1][1]) / 2); x.lineTo(P.at(-1)[0], P.at(-1)[1]) }; x.lineCap = 'round'; x.lineJoin = 'round'; for (const [c, w, dash] of [['#5F5743', 3.8, []], ['#CDBF9B', 2.6, []], ['#F3EAD0', 1.3, [2.4, 4.4]]]) { x.strokeStyle = c; x.lineWidth = w; x.setLineDash(dash); way(); x.stroke() } x.setLineDash([]) }
  const draw = () => {
    const x = back, y = water.t
    x.clearRect(0, 0, W, H)
    if (rays) rays.draw(water, rafts.map(r => [r.x, r.y, .85, 0]), H - (small ? 26 : 40), row.stems)
    else drawWater(x, y)
    if (look === 'lit') {
      if (!rays) drawStems(x)
      const X = row.flower, dx = 30 * row.scale
      const angle = Math.atan2(at(X + dx) - at(X - dx), dx * 2) * .7
      lotus.style.transform = `translate(${X.toFixed(1)}px,${(at(X) + row.scale).toFixed(1)}px) rotate(${angle.toFixed(4)}rad) scale(${row.scale})`
    }
    x.font = `400 ${small ? 14 : 16}px Fira,sans-serif`; x.textBaseline = 'alphabetic'; const g0 = small ? 0 : W * .455
    for (let i = 1; i <= 4; i++) { const Y = round(y0 + i * 100 * scene.unit) + .5; x.strokeStyle = '#A8DAD72B'; x.lineWidth = 1; x.beginPath(); x.moveTo(g0, Y); x.lineTo(W, Y); x.stroke(); x.fillStyle = '#A3C8C5'; x.textAlign = small ? 'right' : 'left'; x.fillText(`${round(i * 100 / scene.zoom)} ${t.unit}`, small ? W - 12 : g0, Y - 7) }
    lines.forEach(P => P && drawRope(x, P)); irons.forEach((w, i) => { if (w.load > 3.5) iron(x, w, TONES[i], lang, p.over === i || world.hand?.s === w, y, y0) })
    if (!rays) { x.beginPath(); for (let X = 0; X <= W + 6; X += 6) x.lineTo(X, water.at(X)); x.strokeStyle = '#8FE0DC90'; x.lineWidth = 2; x.stroke() }
    for (const b of water.bubbles) { x.strokeStyle = '#C9F3EE88'; x.lineWidth = 1; x.beginPath(); x.arc(b.x, b.y, b.r, 0, 7); x.stroke(); x.fillStyle = '#E8FFFB55'; x.beginPath(); x.arc(b.x - b.r * .35, b.y - b.r * .35, b.r * .28, 0, 7); x.fill() }
    rafts.forEach((r, i) => { views[i].style.transform = `translate(${(r.x - r.w0 / 2).toFixed(2)}px,${(r.y - r.h0 / 2).toFixed(2)}px) rotate(${r.a.toFixed(4)}rad)` })
    const f = front; f.clearRect(0, 0, W, H); for (const r of rafts) { // the water that stands in front of a window
      const [l, , rr, b] = r.box; if (b < y0 - 60) continue; f.save(); f.translate(r.x, r.y); f.rotate(r.a); f.beginPath(); f.roundRect(-r.w0 / 2 - .5, -r.h0 / 2 - .5, r.w0 + 1, r.h0 + 1, 10.5); f.rotate(-r.a); f.translate(-r.x, -r.y); f.clip(); f.beginPath(); f.moveTo(l - 2, b + 4); for (let X = l - 2; X <= rr + 4; X += 6) f.lineTo(X, water.at(X)); f.lineTo(rr + 4, b + 4); const G = f.createLinearGradient(0, y0 - 10, 0, y0 + 130); G.addColorStop(0, rays ? '#1F636FB0' : '#15505CA8'); G.addColorStop(1, rays ? '#0B3440E0' : '#0E3742D8'); f.fillStyle = G; f.fill(); f.beginPath(); for (let X = l - 2; X <= rr + 4; X += 6) f.lineTo(X, water.at(X)); f.strokeStyle = rays ? '#C4FBF4C0' : '#8FE0DCC0'; f.lineWidth = rays ? 1.7 : 2; f.stroke(); f.restore() }
    // In front of the window masks, behind the spray and the hand.
    if (look === 'lit') drawLeaves(f, row.leaves, at, STEP)
    f.fillStyle = '#D5FBF6'; for (const d of water.drops) { f.globalAlpha = .85; const L = min(9, hypot(d.vx, d.vy) * .012), a = Math.atan2(d.vy, d.vx); f.beginPath(); f.ellipse(d.x, d.y, d.r + L * .5, d.r * .8, a, 0, 7); f.fill() } f.globalAlpha = 1
    const h = world.hand; if (h) { const [a, b] = h.s.out(...h.at), d = hypot(h.x - a, h.y - b), k = min(1, d / 170); f.lineCap = 'round'; f.strokeStyle = '#3B0B22'; f.lineWidth = 6 - 3 * k; f.beginPath(); f.moveTo(a, b); f.lineTo(h.x, h.y); f.stroke(); f.strokeStyle = '#F78BB6'; f.lineWidth = 4 - 2.4 * k; f.stroke(); f.fillStyle = '#F78BB6'; f.beginPath(); f.arc(a, b, 4.5, 0, 7); f.fill(); f.beginPath(); f.arc(h.x, h.y, 6, 0, 7); f.fill(); f.fillStyle = '#3B0B22'; f.beginPath(); f.arc(h.x, h.y, 2.4, 0, 7); f.fill() }
  }


  place(); wear(p.look)
  return { place, dots, wear, draw, get plants() { return row }, free() { got?.free(); for (const c of sheets) { c.width = c.height = 1; c.remove() } root.classList.remove('lit', 'lit-canvas') },
    /** For the still pictures (source/bake.mjs): the water and stems. The leaves go above the windows in both painters. */
    bake(look) { wear(look); const o = document.createElement('canvas'), k = B.width / W; o.width = B.width; o.height = B.height; const x = o.getContext('2d'); x.scale(k, k); if (rays) { got.size(W, H, k); rays.draw(water, rafts.map(r => [r.x, r.y, .85, 0]), H - (small ? 26 : 40), row.stems); x.drawImage(glass, 0, 0, W, H) } else { const g = x.createLinearGradient(0, 0, 0, y0); g.addColorStop(0, '#07161B'); g.addColorStop(1, '#0A2028'); x.fillStyle = g; x.fillRect(0, 0, W, H); drawWater(x, water.t); x.beginPath(); for (let X = 0; X <= W + 6; X += 6) x.lineTo(X, water.at(X)); x.strokeStyle = '#8FE0DC90'; x.lineWidth = 2; x.stroke() } return o.toDataURL() } }
}

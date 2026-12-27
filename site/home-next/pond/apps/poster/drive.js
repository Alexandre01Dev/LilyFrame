// The poster of the car: its closed window alone, for the opening of the page. On its dashboard: ../drive.js
import { $, sin, min, calm } from '../tools.js'
const W = 268, H = 226, D = 2, HZ = H * .47, MID = W / 2, HALF = min(W * .46, H * .62), END = H - HZ
export default {
  id: 'p-drive', device: 'car', near: 1, small: [W, H], glow: '#16C1C6', name: { en: 'Car', fr: 'Voiture' }, words: { en: {}, fr: {} },
  html: () => '<canvas aria-hidden="true"></canvas><b class="speed">72</b><span class="unit">km/h</span>',
  mount(e, changed) {
    const c = $('canvas', e), x = c.getContext('2d'); let way = 0, run = 0, wait = 0, then = 0 // way: in dashes of the road
    const poly = (colour, ...p) => { x.fillStyle = colour; x.beginPath(); for (let i = 0; i < p.length; i += 2) x.lineTo(p[i], p[i + 1]); x.fill() }, hill = (colour, y, a, f, s) => { const l = []; for (let i = 0; i <= W + 8; i += 8) l.push(i, y - a * (1 + sin(i / f + s))); poly(colour, 0, H, ...l, W, H) }
    const u = HALF / 124, box = (colour, a, b, w, h, r) => { x.fillStyle = colour; x.beginPath(); x.roundRect(MID + a * u, H * .93 + b * u, w * u, h * u, r * u); x.fill() }
    const view = () => {
      if (c.width !== W * D) Object.assign(c, { width: W * D, height: H * D }); x.setTransform(D, 0, 0, D, 0, 0); x.fillStyle = '#16C1C6'; x.fillRect(0, 0, W, H); hill('#0FA9B2', HZ + 6, H * .085, 46, 1.1); hill('#0B8F9A', HZ + 8, H * .04, 31, 3.4); x.fillRect(0, HZ + 6, W, H)
      poly('#173448', MID - 3, HZ + 2, MID + 3, HZ + 2, MID + HALF, H, MID - HALF, H); for (const s of [-1, 1]) poly('#fff', MID + s * 2.4, HZ + 2, MID + s * 3, HZ + 2, MID + s * HALF * .93, H, MID + s * HALF * .87, H)
      for (let i = 0; i < 12; i++) { const a = 1 + (i - way % 1) * .8, b = a + .4; if (b < 1) continue; const A = HZ + END / Math.max(1, a), B = HZ + END / b, w = y => HALF * .035 * (y - HZ) / END; poly('#fff', MID - w(B), B, MID + w(B), B, MID + w(A), A, MID - w(A), A) }
      box('#0A1A26', -37, -7, 15, 14, 4); box('#0A1A26', 22, -7, 15, 14, 4); box('#fff', -42, -31, 84, 31, 9); box('#FF3D3D', -38, -24, 17, 9, 3); box('#FF3D3D', 21, -24, 17, 9, 3); box('#C9DADF', -11, -15, 22, 8, 2)
    }
    // twelve pictures a second: a timer, then the next picture of the page
    const later = () => { wait = setTimeout(() => { run = requestAnimationFrame(tick) }, 66) }, tick = now => { way += Math.min(.12, (now - then) / 1000) * 2.448; then = now; view(); changed(); later() }
    return { shape: view, pause() { clearTimeout(wait); cancelAnimationFrame(run); wait = run = 0 }, resume() { if (!wait && !calm) { then = performance.now(); later() } }, state: () => ({ way }) }
  },
}

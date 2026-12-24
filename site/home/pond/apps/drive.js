// The car: a road that comes towards us. On its dashboard, one drives
import { $, $$, PI, sin, cos, min, max, round, clamp, mix, calm, number } from './tools.js'
export default {
  id: 'drive', device: 'car', near: 1, small: [268, 226], glow: '#16C1C6', name: { en: 'Car', fr: 'Voiture' },
  words: { en: { unit: 'km/h', go: 'Faster', slow: 'Slower', left: 'range', next: 'Reed Island', then: n => `in ${n} km`, music: 'Drunken Sailor' }, fr: { unit: 'km/h', go: 'Accélérer', slow: 'Ralentir', left: 'd’autonomie', next: 'Île aux Roseaux', then: n => `dans ${n} km`, music: 'Drunken Sailor' } },
  html: t => `<canvas data-key="box" aria-hidden="true"></canvas><b class="speed" data-key></b><span class="unit" data-key>${t.unit}</span><svg class="arc" viewBox="0 0 200 200" aria-hidden="true"><path/><path/></svg><dl><div><dt>${t.next}</dt><dd class="next"></dd></div><div><dt class="range"></dt><dd>${t.left}</dd><i><u></u></i></div></dl><p><button type="button" data-do="slow">${t.slow}</button><button type="button" data-do="go">${t.go}</button></p>`,
  mount(e, changed, t, lang) {
    const c = $('canvas', e), x = c.getContext('2d'), arcs = $$('.arc path', e); let speed = 72, want = 72, way = 0, km = 312, run = 0, then = 0, live = false, m = 0
    const arc = (a, b) => { const p = t => `${(100 + 84 * sin(t)).toFixed(1)} ${(100 - 84 * cos(t)).toFixed(1)}`; return `M${p(a)}A84 84 0 ${b - a > PI ? 1 : 0} 1 ${p(b)}` }; arcs[0].setAttribute('d', arc(-2.2, 2.2))
    const view = () => {
      const W = c.clientWidth || 268, H = c.clientHeight || 226, d = 2; if (c.width !== round(W * d) || c.height !== round(H * d)) { c.width = round(W * d); c.height = round(H * d) } x.setTransform(d, 0, 0, d, 0, 0)
      const hz = H * mix(.47, .40, m), mid = W / 2, half = min(W * .46, H * .62), P = z => hz + (H - hz) / z, hill = (y, a, f, s) => { x.beginPath(); x.moveTo(0, H); for (let i = 0; i <= W + 8; i += 8) x.lineTo(i, y - a * (1 + sin(i / f + s))); x.lineTo(W, H); x.fill() }
      x.fillStyle = '#16C1C6'; x.fillRect(0, 0, W, H); x.fillStyle = '#0FA9B2'; hill(hz + 6, H * .085, 46, 1.1); x.fillStyle = '#0B8F9A'; hill(hz + 8, H * .04, 31, 3.4); x.fillStyle = '#0B8F9A'; x.fillRect(0, hz + 6, W, H)
      x.fillStyle = '#173448'; x.beginPath(); x.moveTo(mid - 3, hz + 2); x.lineTo(mid + 3, hz + 2); x.lineTo(mid + half, H); x.lineTo(mid - half, H); x.fill(); x.fillStyle = '#fff'; for (const s of [-1, 1]) { x.beginPath(); x.moveTo(mid + s * 2.4, hz + 2); x.lineTo(mid + s * 3, hz + 2); x.lineTo(mid + s * half * .93, H); x.lineTo(mid + s * half * .87, H); x.fill() }
      for (let i = 0; i < 12; i++) { const a = 1 + (i + 1 - way % 1) * .8 - .8, b = a + .4; if (b < 1) continue; const A = P(max(1, a)), B = P(b), w = v => half * .035 * (v - hz) / (H - hz); x.beginPath(); x.moveTo(mid - w(B), B); x.lineTo(mid + w(B), B); x.lineTo(mid + w(A), A); x.lineTo(mid - w(A), A); x.fill() }
      const u = half / 124, cx = mid + half * .0, y = H * .93, box = (a, b, w, h, r, f) => { x.fillStyle = f; x.beginPath(); x.roundRect(cx + a * u, y + b * u, w * u, h * u, r * u); x.fill() }; box(-37, -7, 15, 14, 4, '#0A1A26'); box(22, -7, 15, 14, 4, '#0A1A26'); box(-28, -54, 56, 30, [15, 15, 3, 3], '#fff'); box(-22, -49, 44, 19, [10, 10, 2, 2], '#1C5566'); box(-42, -31, 84, 31, 9, '#fff'); box(-38, -24, 17, 9, 3, '#FF3D3D'); box(21, -24, 17, 9, 3, '#FF3D3D'); box(-11, -15, 22, 8, 2, '#C9DADF')
    }
    const told = () => { $('.speed', e).textContent = round(speed); arcs[1].setAttribute('d', arc(-2.2, -2.2 + 4.4 * clamp(speed / 140, .004, 1))); $('.range', e).textContent = `${round(km)} km`; $('dl u', e).style.width = km / 420 * 100 + '%'; $('.next', e).textContent = t.then(number(max(0, (km - 300) * .9), lang, 1)) }
    const tick = now => { run = live && !calm ? requestAnimationFrame(tick) : 0; if (now - then < (m > .02 ? 30 : 82)) return; const h = min(.12, (now - then) / 1000); then = now; speed += clamp(want - speed, -26 * h, 17 * h); way += speed * h * .034; km = max(8, km - speed * h / 900); view(); told(); changed() }
    e.addEventListener('click', v => { const b = v.target.closest('button')?.dataset.do; if (b) { want = clamp(round(want / 10) * 10 + (b === 'go' ? 10 : -20), 0, 130); if (calm) { speed = want; view(); told(); changed() } } }); told()
    return { grow(o) { m = o; view() }, shape(mode) { if (mode === 'small') { m = 0; want = 72 } view(); told() }, pause() { live = false; cancelAnimationFrame(run); run = 0 }, resume() { live = true; if (!run && !calm) run = requestAnimationFrame(tick); else if (calm) view() } }
  },
}

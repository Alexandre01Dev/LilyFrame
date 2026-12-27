// The thermostat's face: a round black glass, the temperature, and a mark for each tenth of a turn of its ring. The ring itself is steel (things.js): it turns with `angle`.
import { $, PI, sin, cos, max, min, round, clamp, mix, shade, calm, number } from '../../home/pond/apps/tools.js'
const SWEEP = 2.42, MARKS = 84, LOW = 14, HIGH = 28, WARMTH = [[16, '#4C9DFF'], [18.5, '#56C5E8'], [20.5, '#FFC24D'], [22, '#FF9A3D'], [24, '#FF7038']]
const spoke = (a, r0, r1) => `M${(150 + r0 * sin(a)).toFixed(1)} ${(150 - r0 * cos(a)).toFixed(1)}L${(150 + r1 * sin(a)).toFixed(1)} ${(150 - r1 * cos(a)).toFixed(1)}`, place = v => mix(-SWEEP, SWEEP, (v - LOW) / (HIGH - LOW))
/** What a hand does with it, by itself: up, a rest, down, a rest. From second to second the wanted temperature. */
const PLAN = [[0, 18.5], [1.5, 18.5], [3.7, 22.5], [6.4, 22.5], [8.4, 18.5], [10, 18.5]]
export default {
  id: 'dial', glow: '#FFB534', name: { en: 'Thermostat', fr: 'Thermostat' },
  words: { en: { room: 'Living room', on: 'The heating is on', off: 'Just right' }, fr: { room: 'Salon', on: 'Le chauffage tourne', off: 'Bonne température' } },
  html: t => `<i class="ember"></i><svg viewBox="0 0 300 300" aria-hidden="true"><path class="rest"/><path class="lit"/><path class="mark"/></svg><span class="room">${t.room}</span><b></b><span class="says"></span>`,
  mount(e, changed, t, lang) {
    const [rest, lit, mark, big, says] = ['.rest', '.lit', '.mark', 'b', '.says'].map(q => $(q, e)), handle = { glow: '#FFC24D', angle: 0 }; let run = 0, live = false, then = 0, T = 0, v = 18.5
    const wanted = s => { s %= 10; const i = PLAN.findIndex(p => p[0] > s), [a, A] = PLAN[max(0, i - 1)], [b, B] = PLAN[i < 0 ? 0 : i], k = clamp((s - a) / (b - a || 1), 0, 1); return mix(A, B, k * k * (3 - 2 * k)) }
    const draw = () => {
      const a = place(v), hue = shade(WARMTH, v), room = place(19.5); let on = '', off = ''; for (let i = 0; i <= MARKS; i++) { const k = mix(-SWEEP, SWEEP, i / MARKS), long = i % 6 ? 0 : 5; if (k >= min(a, room) - .01 && k <= max(a, room) + .01) on += spoke(k, 112 - 4, 131); else off += spoke(k, 114 - long, 129) }
      rest.setAttribute('d', off); lit.setAttribute('d', on); mark.setAttribute('d', spoke(a, 100, 134)); e.style.setProperty('--warm', hue); handle.glow = hue; handle.angle = a; const s = number(round(v * 2) / 2, lang) + '°'; if (big.textContent !== s) big.textContent = s; const w = v > 19.6 ? t.on : t.off; if (says.textContent !== w) says.textContent = w
    }
    const tick = now => { run = live ? requestAnimationFrame(tick) : 0; T += min(.05, (now - then) / 1000); then = now; v = wanted(T); draw() }
    if (calm) v = 21.5; draw(); return Object.assign(handle, { shape() {}, grow() {}, pause() { live = false; cancelAnimationFrame(run); run = 0 }, resume() { if (calm) return draw(); live = true; then = performance.now(); if (!run) run = requestAnimationFrame(tick) } })
  },
}

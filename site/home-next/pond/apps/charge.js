// The charging post: what goes into the battery of the boat
import { $, sin, min, max, floor, mix, calm, number } from './tools.js'
const FLOW = [0, .1, .42, .78, .95, 1, .99, 1, .97, .99, .94, .97, .92, .95, .9, .93, .91, .88, .9, .86]
export default {
  id: 'charge', device: 'post', near: 0, small: [262, 228], glow: '#8F6BFF', name: { en: 'Charging', fr: 'Recharge' },
  words: { en: { on: 'Charging', off: 'Stopped', stop: 'Stop', go: 'Start' }, fr: { on: 'En charge', off: 'Arrêtée', stop: 'Arrêter', go: 'Reprendre' } },
  html: t => `<b class="sum" data-key></b><span class="told" data-key></span><div class="plot" data-key="box"><svg viewBox="0 0 306 150" preserveAspectRatio="none" aria-hidden="true"><path class="area" fill="#5A3490"/><path class="ridge"/></svg><i class="spot"></i></div><button type="button" data-key>${t.stop}</button>`,
  mount(e, changed, t, lang) {
    const N = 40, P = Array.from({ length: N }, (_, i) => { const a = i / (N - 1) * (FLOW.length - 1), k = floor(a); return mix(FLOW[k], FLOW[min(k + 1, FLOW.length - 1)], a - k) }); let sum = 2.38, on = true, power = P[N - 1], timer = 0, n = 0
    const X = i => i / (N - 1) * 276, Y = v => 146 - v * 128, draw = () => { let d = `M0 ${Y(P[0]).toFixed(1)}`; for (let i = 1; i < N; i++) d += `L${X(i).toFixed(1)} ${Y(P[i]).toFixed(1)}`; $('.ridge', e).setAttribute('d', d); $('.area', e).setAttribute('d', d + `V150H0Z`); $('.spot', e).style.cssText = `left:${276 / 306 * 100}%;top:${(Y(P[N - 1]) / 150 * 100).toFixed(2)}%`; $('.sum', e).textContent = number(sum, lang, 2) + ' kWh'; $('.told', e).textContent = on ? `${t.on}, ${number(power * 7.4, lang)} kW` : t.off; $('button', e).textContent = on ? t.stop : t.go; e.classList.toggle('stopped', !on); changed() }
    const step = () => { n++; power += ((on ? .93 + .05 * sin(n * .7) : 0) - power) * .4; P.push(max(0, power)); P.shift(); sum += power * 7.4 * .8 / 3600 * 4; draw() }
    $('button', e).addEventListener('click', () => { on = !on; draw() }); draw(); return { pause() { clearInterval(timer); timer = 0 }, resume() { if (!timer && !calm) timer = setInterval(step, 800) } }
  },
}

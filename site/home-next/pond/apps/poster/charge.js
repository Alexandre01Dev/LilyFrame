// The poster of the charging post: its closed window alone, for the opening of the page. On the post: ../charge.js
import { $, sin, calm, number } from '../tools.js'
const N = 40, X = i => i / (N - 1) * 276, Y = v => 146 - v * 128
export default {
  id: 'p-charge', device: 'post', near: 0, small: [262, 228], glow: '#8F6BFF', name: { en: 'Charging', fr: 'Recharge' },
  words: { en: { on: 'Charging', stop: 'Stop' }, fr: { on: 'En charge', stop: 'Arrêter' } },
  html: t => `<b class="sum"></b><span class="told"></span><div class="plot"><svg viewBox="0 0 306 150" preserveAspectRatio="none" aria-hidden="true"><path class="area" fill="#5A3490"/><path class="ridge"/></svg><i class="spot"></i></div><button type="button">${t.stop}</button>`,
  mount(e, changed, t, lang) {
    let sum = 2.4, power = .86, n = 0, timer = 0; const next = () => power += (.93 + .05 * sin(++n * .7) - power) * .4, P = Array.from({ length: N }, next) // it has been charging for a while
    const draw = () => { const d = 'M' + P.map((v, i) => `${i ? X(i).toFixed(1) : 0} ${Y(v).toFixed(1)}`).join('L'); $('.ridge', e).setAttribute('d', d); $('.area', e).setAttribute('d', d + 'V150H0Z'); $('.spot', e).style.cssText = `left:${276 / 306 * 100}%;top:${(Y(P[N - 1]) / 150 * 100).toFixed(2)}%`; $('.sum', e).textContent = number(sum, lang, 2) + ' kWh'; $('.told', e).textContent = `${t.on}, ${number(power * 7.4, lang)} kW`; changed() }
    const step = () => { P.push(next()); P.shift(); sum += power * 7.4 * .8 / 900; draw() }; draw()
    return { pause() { clearInterval(timer); timer = 0 }, resume() { if (!timer && !calm) timer = setInterval(step, 800) }, state: () => ({ P: [...P], power, sum, n }) }
  },
}

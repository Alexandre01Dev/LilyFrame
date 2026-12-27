// The poster of the notebook: its closed window alone, for the opening of the page. Nothing moves in it. On the laptop: ../notebook.js
import { $, PI, sin, cos } from '../tools.js'
const INKS = ['#E2558E', '#2F9E63', '#2F62E0', '#F2872E', '#2B2838'], W = 176, H = 190, D = 2, K = H / 440 * D // the sheet is 440 high, and its middle is in the middle
const LOTUS = [[1.36, 150, 40, 0], [-1.36, 150, 40, 0], [.7, 178, 46, 0], [-.7, 178, 46, 0], [0, 196, 48, 0], [1.02, 124, 34, 1], [-1.02, 124, 34, 1], [.36, 140, 38, 1], [-.36, 140, 38, 1]]
export default {
  id: 'p-notebook', device: 'laptop', near: 1, small: [200, 290], glow: '#FFDDB0', name: { en: 'Notebook', fr: 'Carnet' }, words: { en: {}, fr: {} },
  html: (t, name) => `<header><b>${name}</b></header><canvas width="${W * D}" height="${H * D}" aria-hidden="true"></canvas><div class="inks">${INKS.map(c => `<i style="--ink:${c}"></i>`).join('')}</div>`,
  mount(e) {
    const x = $('canvas', e).getContext('2d'), petal = (a, l, w, fill) => { const P = (u, v) => [sin(a) * u + cos(a) * v, 300 - cos(a) * u + sin(a) * v]; x.fillStyle = fill; x.beginPath(); x.moveTo(...P(0, 0)); x.bezierCurveTo(...P(l * .3, w), ...P(l * .72, w), ...P(l, 0)); x.bezierCurveTo(...P(l * .72, -w), ...P(l * .3, -w), ...P(0, 0)); x.fill() }
    x.setTransform(K, 0, 0, K, W * D / 2, 0); x.fillStyle = INKS[1]; x.beginPath(); x.ellipse(0, 334, 172, 38, 0, .32, 2 * PI - .06); x.lineTo(6, 336); x.fill(); for (const [a, l, w, k] of LOTUS) petal(a, l, w, ['#E2558E', '#F896BC'][k])
    return { pause() {}, resume() {} }
  },
}

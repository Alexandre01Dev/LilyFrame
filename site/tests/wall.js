// What the pictures of a test are good for: prints dealt on the dark table, a new hand for each use. All of them were taken by LilyFrame.
import { choice } from '../design/choice/choice.js'
import { seen } from '../design/stage/stage.js'
import { LANGS } from './shop.js'
const R = { laptop: 760 / 475, tablet: 480 / 640, phone: 300 / 627, poster: 400 / 560 }
/** Where each print lies: [picture, shape, left, top, height, turn, a ring on it in hundredths, its words]. For a table of 1200 by 430, then for a phone's of 350 by 470. */
const HANDS = l => ({
  sizes: [['laptop-dark', 'laptop', 166, 0, 236, 1.5], ['laptop-light', 'laptop', 0, 158, 262, -1], ['tablet-dark', 'tablet', 716, 0, 306, 2], ['tablet-light', 'tablet', 560, 92, 328, -1.5], ['phone-dark', 'phone', 1040, 4, 342, 2.5], ['phone-light', 'phone', 924, 62, 358, -1]].map(([n, ...x]) => [`${l}-${n}`, ...x]),
  langs: LANGS.map((n, i) => [`lang-${n}`, 'phone', i * 201 + 4, i === 2 ? 0 : 26 + (i % 2) * 16, i === 2 ? 418 : 372, [-1, .8, 0, -.7, 1, -.6][i], i === 2 ? [3.5, 36.2, 44, 6.6] : null]),
  form: [0, 1, 2].map(i => [`${l}-form-${i}`, 'phone low', 71 + i * 380, [26, 14, 2][i], [388, 400, 414][i], [-1.4, .8, 0][i], i === 2 ? [5, 61.6, 90, 8.4] : null]),
  bug: [0, 1, 2, 3].map(i => [`${l}-step-${i}`, 'laptop', [0, 262, 516, 700][i], [6, 74, 6, 126][i], [176, 176, 176, 298][i], [-1.6, 1.2, -1, 0][i], i === 3 ? [69.5, 72, 27, 11] : null]),
  posters: [0, 1, 2, 3].map(i => [`${l}-poster-${i}`, 'poster', 14 + i * 300, [22, 4, 26, 8][i], 398, [-1.6, .9, -.8, 1.5][i]]),
  guide: [1, 2, 3].map((n, i) => [`${l}-guide-${n}`, 'crop', 14 + i * 400, 24, 296, [-1, .6, -.5][i], null, i]),
})
const SMALL = { sizes: [[142, 0, 130], [0, 72, 134], [222, 142, 172], [184, 236, 176], [84, 262, 205], [0, 238, 218]], langs: [0, 1, 2, 3, 4, 5].map(i => [(i % 3) * 122, i < 3 ? 0 : 262, 214]), form: [[0, 0, 214], [176, 0, 214], [66, 226, 240]], bug: [[0, 0, 102], [184, 0, 102], [0, 116, 102], [6, 236, 212]], posters: [0, 1, 2, 3].map(i => [(i % 2) * 178, i < 2 ? 0 : 238, 228]), guide: [[0, 0, 122], [150, 158, 122], [0, 316, 122]] }
export function wall(root, { lang, calm, t }) {
  const table = root.querySelector('.prints'), pick = root.querySelector('.choice'), say = root.querySelector('.say'), hands = HANDS(lang), ids = Object.keys(hands); let now = null, mine = false, live = false, timer = 0, W = 0, dealt = 0, when = 0
  const lay = () => { W = table.clientWidth; const small = W < 700, k = small ? W / 350 : W / 1290; table.style.height = `${(small ? 480 : 440) * k}px`; for (const e of table.querySelectorAll('figure:not(.gone)')) { const i = +e.dataset.i, p = hands[now][i], [x, y, h] = small ? SMALL[now][i] : [p[2], p[3], p[4]], r = p[1] === 'crop' ? 1.24 : p[1] === 'phone low' ? .72 : R[p[1]]; Object.assign(e.style, { left: (x + (small ? 0 : 45)) * k + 'px', top: y * k + 'px', width: h * r * k + 'px', height: h * k + 'px' }); e.style.setProperty('--turn', p[5] * (small ? .7 : 1) + 'deg') } }
  const deal = id => {
    dealt++; when = performance.now(); now = id; const [, text, alt, more] = t.kinds[id]; for (const e of table.querySelectorAll('figure:not(.gone)')) { const { opacity, transform } = getComputedStyle(e); e.style.setProperty('--seen', opacity); e.style.setProperty('--from', transform); e.classList.add('gone'); setTimeout(() => e.remove(), calm ? 0 : 520) }
    table.setAttribute('aria-label', alt); say.textContent = text
    hands[id].forEach(([src, shape, , , , , ring, n], i) => { const f = document.createElement('figure'); f.dataset.i = i; f.className = shape; f.style.setProperty('--i', i); f.innerHTML = `<div><img src="pictures/${src}.webp" alt="" draggable="false"></div>${ring ? `<i style="left:${ring[0]}%;top:${ring[1]}%;width:${ring[2]}%;height:${ring[3]}%"></i><figcaption>${more}</figcaption>` : ''}${n === undefined ? '' : `<figcaption>${more[n]}</figcaption>`}`; f.classList.toggle('right', id === 'form'); table.append(f) }); lay()
  }
  const next = () => { if (!live || mine || calm) return; const id = ids[(ids.indexOf(now) + 1) % ids.length]; choice(pick, change, id); deal(id); timer = setTimeout(next, 6500) }, change = id => { mine = true; say.setAttribute('aria-live', 'polite'); clearTimeout(timer); deal(id) }
  choice(pick, change, ids[0]); new ResizeObserver(() => { if (table.clientWidth !== W && now) lay() }).observe(table)
  // whoever looks at a print keeps it
  for (const [n, v] of [['pointerenter', true], ['pointerleave', false]]) table.addEventListener(n, e => { if (e.pointerType === 'touch' || mine) return; clearTimeout(timer); if (!v && live) timer = setTimeout(next, 3000) })
  return seen(table, v => { live = v; clearTimeout(timer); if (!v) return; if (!now) deal(ids[0]); if (!mine) timer = setTimeout(next, 6500) }, '-12% 0px', () => (mine || dealt >= ids.length) && performance.now() - when > 1500)
}

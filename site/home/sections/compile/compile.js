// What LilyFrame does to a page before it ships. A sheet of code goes under a press, a sealed file comes out, and the file opens: the very
// page that the code describes, pulled apart into the four things that are ready in it. One button leads; nothing moves before it.
import { strings } from './words.js'

const safe = s => s.replace(/</g, '&lt;')
const line = l => { let s = ''; for (let i = 0; i < l.length; i += 2) s += `<i class="${l[i]}">${safe(l[i + 1])}</i>`; return s }
const code = ([title, , act]) => [['m', '<main>'], ['m', '  <h1>', 't', title, 'm', '</h1>'], ['m', '  <img', 'n', ' src', 'c', '="lily.png"', 'm', '/>'], ['m', '  <p>', 'c', '{warmth}', 't', '°', 'm', '</p>'], ['m', '  <button>', 't', act, 'm', '</button>'], ['m', '</main>']]

const PRESS = '<svg viewBox="0 0 170 230" aria-hidden="true"><path d="M85 12v84" stroke="#8FB9BD" stroke-width="13" stroke-linecap="round"/><path d="M80 40l10-6M80 55l10-6M80 70l10-6M80 85l10-6" stroke="#3F6C73" stroke-width="2.6" stroke-linecap="round"/><path d="M48 13h74" stroke="#F78BB6" stroke-width="13" stroke-linecap="round"/><path d="M24 62v146M146 62v146" stroke="#225761" stroke-width="13" stroke-linecap="round"/><path d="M17 62h136" stroke="#2E8C97" stroke-width="19" stroke-linecap="round"/><g class="plate"><path d="M85 60v40" stroke="#8FB9BD" stroke-width="13"/><rect x="36" y="98" width="98" height="25" rx="7" fill="#4FB36B"/><rect x="36" y="98" width="98" height="8" rx="4" fill="#8FE0A4"/></g><rect x="8" y="190" width="154" height="40" rx="8" fill="#225761"/><rect x="8" y="190" width="154" height="10" rx="5" fill="#2E8C97"/></svg>'
const SEAL = '<svg viewBox="0 0 64 64" aria-hidden="true"><circle cx="32" cy="32" r="30" fill="#D65B8C"/><circle cx="32" cy="32" r="24" fill="#F78BB6"/><path fill="#fff" d="M32 15c5 6 5 13 0 20-5-7-5-14 0-20zm-14 8c7 1 11 5 12 13-8-1-12-6-12-13zm28 0c0 7-4 12-12 13 1-8 5-12 12-13zM17 38c9-3 21-3 30 0-6 7-24 7-30 0z"/></svg>'
const LILY = '<path fill="#2E8C97" d="M26 92c0 9 22 16 49 16s49-7 49-16-22-16-49-16-49 7-49 16z"/><path fill="#5CC582" d="M36 90c0 6 17 11 39 11s39-5 39-11-17-11-39-11-39 5-39 11z"/><g fill="#F78BB6"><path d="M75 44c11 13 11 28 0 42-11-14-11-29 0-42z"/><path d="M50 55c15 2 24 12 25 31-17-2-25-13-25-31zM100 55c0 18-8 29-25 31 1-19 10-29 25-31z"/></g><path fill="#D65B8C" d="M37 73c15-3 29 1 38 14-15 6-29 1-38-14zM113 73c-9 15-23 20-38 14 9-13 23-17 38-14z"/>'
/** The four sheets of the page: 150 by 190, each with only what it brings. */
const sheets = ([title, warm, act]) => [
  '<g fill="none" stroke="#BBD5D2" stroke-width="1.8"><rect x="16" y="15" width="70" height="19" rx="3"/><rect x="26" y="42" width="98" height="68" rx="3"/><rect x="50" y="118" width="50" height="20" rx="3"/><rect x="22" y="148" width="106" height="28" rx="3"/><path d="M8 7v176M8 24h8M8 76h18M8 128h42M8 162h14" stroke="#F2B44E"/></g>',
  '<rect width="150" height="190" rx="10" fill="#FBE7B5"/><rect x="26" y="42" width="98" height="68" rx="10" fill="#8FD9DF"/><rect x="22" y="148" width="106" height="28" rx="14" fill="#F2B44E"/>',
  `<clipPath id="lfb-pic"><rect x="26" y="42" width="98" height="68" rx="10"/></clipPath><g clip-path="url(#lfb-pic)"><rect x="26" y="42" width="98" height="68" fill="#17414A"/>${LILY}</g>`,
  `<g stroke="#FFD27A" stroke-width="1.2" stroke-dasharray="3 3"><path d="M10 31h130M10 135h130M10 167h130"/></g><g fill="#EFF7F2" font-family="Fira,sans-serif" font-weight="500"><text x="16" y="31" font-size="${title.length > 8 ? 16 : 18}">${title}</text><text x="75" y="135" font-size="20" text-anchor="middle">${warm}</text><text x="75" y="167" font-size="15" text-anchor="middle">${act}</text></g>`,
]

/** The page pulled apart: four sheets seen from the side, on the lines along which they left each other. */
const STEP = 176, corners = [[0, 40], [0, 230], [108, 6], [108, 196]]
const apart = t => `<svg class="apart" viewBox="0 0 680 286" aria-hidden="true"><g class="along">${corners.map(([x, y]) => `<path d="M${x + 14} ${y}h${3 * STEP}"/>`).join('')}</g>${sheets(t.page).map((s, i) => `<g class="layer" style="--i:${i}"><g transform="translate(${14 + i * STEP} 40) matrix(.72 -.225 0 1 0 0)"><rect class="glass" width="150" height="190" rx="10"/>${s}</g><text x="${68 + i * STEP}" y="262" text-anchor="middle">${t.layers[i]}</text></g>`).join('')}</svg>`

export function compile(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, pre = `<span>${t.source}</span><pre>${code(t.page).map(line).join('\n')}</pre>`
  root.classList.add('compile')
  root.innerHTML = `<div class="words"><h2>${t.title}</h2><ol>${t.steps.map(([a, b], i) => `<li${i ? '' : ' aria-current="step"'}><b>${a}</b> ${b}</li>`).join('')}</ol><button type="button" class="act">${t.acts[0]}</button><p class="aloud" role="status"></p><p class="note">${t.note}</p></div>
  <div class="scene" data-at="0" role="img" aria-label="${t.scene}">
    ${apart(t)}
    <div class="bench"><div class="shelf"></div>
    <div class="sheet">${pre}</div><div class="sheet copy">${pre}</div>
    <div class="press">${PRESS}</div>
    <div class="file"><i class="place"></i><div class="box"><i class="lid"></i><i class="front"></i><span class="seal">${SEAL}</span><b>${t.made}</b></div></div></div>
  </div>`
  const $ = s => root.querySelector(s), scene = $('.scene'), act = $('.act'), steps = [...root.querySelectorAll('li')]
  let at = 0
  act.addEventListener('click', () => {
    at = (at + 1) % 3; scene.dataset.at = at; act.textContent = t.acts[at]; $('.aloud').textContent = t.said[at]
    steps.forEach((l, i) => i === at ? l.setAttribute('aria-current', 'step') : l.removeAttribute('aria-current'))
  })
  return {}
}

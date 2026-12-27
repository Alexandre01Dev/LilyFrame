// What LilyFrame does to a page before it ships: a sheet of code, a press, a sealed box one opens. Nothing moves until one asks.
import { strings } from './words.js'

const CODE = [['m', '<main>'], ['m', '  <h1>', 't', 'Salon', 'm', '</h1>'], ['m', '  <Dial', 'n', ' value', 'c', '={21.5}', 'm', '/>'], ['m', '  <button>', 't', 'Plus chaud', 'm', '</button>'], ['m', '</main>']]
const line = l => { let s = ''; for (let i = 0; i < l.length; i += 2) s += `<i class="${l[i]}">${l[i + 1].replace(/</g, '&lt;')}</i>`; return s }
const PRESS = `<svg viewBox="0 0 190 250" aria-hidden="true"><path d="M95 8v92" stroke="#D9C9A3" stroke-width="15" stroke-linecap="round"/><path d="M89 34l12-7M89 50l12-7M89 66l12-7M89 82l12-7" stroke="#8E7B55" stroke-width="3" stroke-linecap="round"/><path d="M40 16h110" stroke="#F78BB6" stroke-width="16" stroke-linecap="round"/><path d="M30 60v168M160 60v168" stroke="#7A4B22" stroke-width="15" stroke-linecap="round"/><path d="M20 66h150" stroke="#B5743A" stroke-width="22" stroke-linecap="round"/><g class="plate"><rect x="42" y="106" width="106" height="26" rx="8" fill="#4FB36B"/><rect x="42" y="106" width="106" height="9" rx="4.5" fill="#8FE0A4"/></g><path d="M48 176h94" stroke="#FBE7B5" stroke-width="9" stroke-linecap="round"/><rect x="12" y="188" width="166" height="34" rx="11" fill="#B5743A"/><rect x="12" y="188" width="166" height="11" rx="5.5" fill="#DDA061"/></svg>`
const SEAL = '<svg viewBox="0 0 64 64" aria-hidden="true"><circle cx="32" cy="32" r="29" fill="#D65B8C"/><circle cx="32" cy="32" r="23" fill="#F78BB6"/><path fill="#fff" d="M32 15c5 6 5 13 0 20-5-7-5-14 0-20zm-14 8c7 1 11 5 12 13-8-1-12-6-12-13zm28 0c0 7-4 12-12 13 1-8 5-12 12-13zM17 38c9-3 21-3 30 0-6 7-24 7-30 0z"/></svg>'
const GLYPHS = [
  '<svg viewBox="0 0 120 92" aria-hidden="true"><path d="M60 24v18M60 42H24v14M60 42h36v14M60 42v14" stroke="#BBD5D2" stroke-width="4" fill="none"/><rect x="42" y="6" width="36" height="20" rx="5" fill="#F2B44E"/><rect x="8" y="56" width="32" height="28" rx="5" fill="#FBE7B5"/><rect x="46" y="56" width="28" height="28" rx="5" fill="#F39A7A"/><rect x="82" y="56" width="30" height="28" rx="14" fill="#5CC582"/></svg>',
  '<svg viewBox="0 0 120 92" aria-hidden="true"><path d="M22 20c26 0 22 26 44 26M22 46h44M22 72c26 0 22-26 44-26" stroke="#F3EAD0" stroke-width="3.4" fill="none"/><circle cx="18" cy="20" r="11" fill="#F78BB6"/><circle cx="18" cy="46" r="11" fill="#5CBBC4"/><circle cx="18" cy="72" r="11" fill="#F2B44E"/><rect x="64" y="30" width="50" height="32" rx="10" fill="#EFF7F2"/><path d="M76 46h26" stroke="#07161B" stroke-width="5" stroke-linecap="round"/></svg>',
  '<svg viewBox="0 0 120 92" aria-hidden="true"><g transform="rotate(-5 60 46)"><rect x="10" y="10" width="100" height="72" rx="5" fill="#EFF7F2"/><rect x="17" y="17" width="86" height="58" rx="2" fill="#173D63"/><circle cx="82" cy="32" r="8" fill="#FBE7B5"/><path d="M17 62c14-7 26-7 43 0s30 7 43 0v13H17z" fill="#2E8C97"/><ellipse cx="46" cy="60" rx="15" ry="4.5" fill="#5CC582"/><path d="M46 38c6 7 6 13 0 19-6-6-6-12 0-19zm-13 8c8 1 12 5 13 11-8 0-12-4-13-11zm26 0c-1 7-5 11-13 11 1-6 5-10 13-11z" fill="#F78BB6"/></g></svg>',
  '<svg viewBox="0 0 120 92" aria-hidden="true"><path d="M8 14h104M8 66h104" stroke="#BBD5D2" stroke-width="2" stroke-dasharray="4 5"/><text x="60" y="65" text-anchor="middle" font-family="Fira,sans-serif" font-weight="500" font-size="66" fill="#EFF7F2">Ag</text><path d="M20 84h80M20 78v12M62 78v12M100 78v12" stroke="#FFD27A" stroke-width="3"/></svg>',
]

export function compile(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, bar = (name, text, [from, to]) => `<div class="${name}"><dt>${text}</dt><dd><i style="--long:${to / 231}"></i><b>${from} ${t.to} ${to} ${t.unit}</b></dd></div>`
  root.classList.add('compile')
  root.innerHTML = `<div class="words"><h2>${t.title}</h2><ol>${t.steps.map(([a, b]) => `<li><b>${a}</b> ${b}</li>`).join('')}</ol></div>
  <div class="bench"><div class="line" aria-hidden="true"></div>
    <div class="sheet" role="img" aria-label="${t.scene}"><span>${t.source}</span><pre>${CODE.map(line).join('\n')}</pre></div>
    <div class="press">${PRESS}</div>
    <div class="box"><button type="button" aria-expanded="false" aria-controls="lfb-inside"><span class="lid"></span><span class="front"><span class="name">${t.made}</span></span><span class="seal">${SEAL}</span><span class="say">${t.open}</span></button></div>
    <ul class="inside" id="lfb-inside" inert>${t.inside.map(([a, b], i) => `<li style="--i:${i}">${GLYPHS[i]}<b>${a}</b><small>${b}</small></li>`).join('')}</ul>
  </div>
  <div class="proof"><h3>${t.proof}</h3><dl>${bar('ahead', t.ahead, [46, 52])}${bar('usual', t.usual, [208, 231])}</dl><p>${t.note}</p></div>`
  const button = root.querySelector('.box button'), inside = root.querySelector('.inside'), bench = root.querySelector('.bench')
  button.addEventListener('click', () => { const open = bench.classList.toggle('open'); button.setAttribute('aria-expanded', open); inside.inert = !open; button.querySelector('.say').textContent = open ? t.close : t.open })
  return {}
}

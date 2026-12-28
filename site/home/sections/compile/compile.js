// Your code becomes the app. One panel: the app at the left, and the two lines that make each of its layers at the right. On arrival the
// app opens into its layers, once and slowly, and each pair of lines is shown with its layer; then it rests. Pointing at a pair shows it.
import { strings } from './words.js'

const HILLS = '<svg viewBox="0 0 540 460" aria-hidden="true"><circle cx="392" cy="196" r="62" fill="#FFD27A"/><path fill="#4A6BE8" d="M0 332C70 268 128 250 196 286S330 372 396 330 498 250 540 262V460H0z"/><path fill="#2B4BC9" d="M0 392C88 338 170 330 250 366S420 414 540 336V460H0z"/><path fill="none" stroke="#FFE9C4" stroke-width="4" d="M0 392C88 338 170 330 250 366S420 414 540 336"/><circle cx="206" cy="348" r="9" fill="#fff"/></svg>'
/** From the top layer to the bottom one: [its number, the element, what is written in it, its rule]. */
const ROWS = t => [[3, 'button', `>${t.act}</`, 'background', '#07161b'], [2, 'h1', `>${t.km}</`, 'font', '500 132px Fira'], [1, 'img', ' src="hills.svg"', 'width', '100%'], [0, 'main', '', 'background', '#ff8c6b']]
const tag = (e, more) => `&lt;<i>${e}</i>${more.endsWith('</') ? more.slice(0, -2).replace('>', '&gt;') + `&lt;/<i>${e}</i>` : more}&gt;`

export function compile(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  root.classList.add('compile')
  root.innerHTML = `<div class="words"><h2>${t.title}</h2><p>${t.lead}</p><button type="button">${calm ? t.whole : t.apart}</button></div>
  <div class="panel${calm ? '' : ' whole'}"><div class="app" role="img" aria-label="${t.scene}"><div class="lay l0"></div><div class="lay l1">${HILLS}</div><div class="lay l2"><b>${t.km}</b></div><div class="lay l3"><span>${t.act}</span></div></div>
    <ul>${ROWS(t).map(([n, e, more, what, v]) => `<li data-n="${n}" style="--n:${n}"><code>${tag(e, more)}</code><code><i>${e}</i> { ${what}: ${v[0] === '#' ? `<s style="background:${v}"></s>` : ''}<b>${v}</b> }</code></li>`).join('')}</ul></div>
  <ol class="steps">${t.steps.map(([a, b]) => `<li><b>${a}</b><span>${b}</span></li>`).join('')}</ol>`
  const panel = root.querySelector('.panel'), button = root.querySelector('button'), rows = [...panel.querySelectorAll('li')]
  let mine = false, clocks = []
  const see = n => { if (n === undefined) delete panel.dataset.see; else panel.dataset.see = n }, quiet = () => { mine = true; clocks.forEach(clearTimeout); clocks = [] }
  const open = on => { panel.classList.toggle('whole', !on); button.textContent = on ? t.whole : t.apart; if (!on) see() }
  for (const r of rows) { r.addEventListener('pointerenter', () => { quiet(); see(r.dataset.n) }); r.addEventListener('pointerleave', () => see()) }
  button.addEventListener('click', () => { quiet(); see(); open(panel.classList.contains('whole')) })
  if (!calm) new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); if (mine) return; const at = (ms, f) => clocks.push(setTimeout(f, ms)); at(700, () => open(true)); [0, 1, 2, 3].forEach((n, i) => at(2300 + i * 1300, () => see(n))); at(2300 + 4 * 1300, () => see()) }, { threshold: .6 }).observe(panel)
  return {}
}

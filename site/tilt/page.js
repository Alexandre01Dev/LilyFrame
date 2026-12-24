// The test page: the home page as it is, and a small panel to choose how it turns.
// ?mode=arrive|scroll|hand  ?strength=0..100  ?lang=fr
import { tilt } from './tilt.js'

export const strings = {
  en: { panel: 'How the page turns', arrive: 'Arrive', scroll: 'Scroll', hand: 'Hand', strength: 'Strength',
    sayArrive: 'Press Arrive again to see it once more.', sayScroll: 'Go from one part of the page to the next.', sayHand: 'Hold an empty place and pull. Or KEY and the arrows.', sayTouch: 'Turn it with two fingers.', sayStill: 'Your system asks for less motion. Only Hand answers.' },
  fr: { panel: 'Comment la page tourne', arrive: 'Arrivée', scroll: 'Défilement', hand: 'Main', strength: 'Force',
    sayArrive: 'Appuyez encore sur Arrivée pour la revoir.', sayScroll: 'Passez d’une partie de la page à la suivante.', sayHand: 'Tenez un endroit vide et tirez. Sinon, KEY et les flèches.', sayTouch: 'Tournez-la avec deux doigts.', sayStill: 'Votre système demande moins de mouvement. Seule la main répond.' },
}
const query = new URLSearchParams(location.search), lang = query.get('lang') in strings ? query.get('lang') : 'en', words = strings[lang], MODES = ['arrive', 'scroll', 'hand']
const KEY = /Mac|iPhone|iPad/.test(navigator.platform) ? 'Option' : 'Alt', POSE = { arrive: [14, 28], scroll: [13, 10], hand: [-12, 26] } // as far as each goes, at a strength of 60
let mode = query.get('mode') || 'arrive'
const model = window.model = tilt(document.querySelector('main'), { mode, strength: (query.get('strength') ?? 60) / 100 })

// The home page is read from its own folder (`<base>`): its links to its own parts must stay on this page.
addEventListener('click', e => { const a = e.target.closest?.('a[href^="#"]'); if (a) a.href = location.pathname + location.search + a.getAttribute('href') }, true)
// Two things the page cannot say by itself: in the section on weights the water passes in front of the windows, so they stand lower than others; and the colours inside a frame cannot be read.
const tell = () => { for (const w of document.querySelectorAll('.harbour')) w.dataset.depth = 12; const first = document.querySelector('.start .page'); if (first) first.dataset.side = '#F78BB6'; return first && document.querySelector('.harbour') }
{ const wait = setInterval(() => { if (tell()) clearInterval(wait) }, 500) } // (its sections come one after the other)

// ---- the panel
const panel = document.createElement('form'); panel.className = 'tilt-panel'; panel.lang = lang; panel.dataset.depth = 'none'
panel.innerHTML = `<div class="ways" role="radiogroup" aria-label="${words.panel}">${MODES.map(m => `<button type="button" role="radio" data-mode="${m}">${words[m]}</button>`).join('')}</div>
  <label>${words.strength}<input type="range" min="0" max="100" value="${query.get('strength') ?? 60}"></label><p aria-live="polite"></p>`
const buttons = [...panel.querySelectorAll('button')], slider = panel.querySelector('input'), still = matchMedia('(prefers-reduced-motion: reduce)'), coarse = matchMedia('(pointer: coarse)')
function show() {
  for (const b of buttons) { b.setAttribute('aria-checked', b.dataset.mode === mode); b.tabIndex = b.dataset.mode === mode || (!MODES.includes(mode) && b === buttons[0]) ? 0 : -1 }
  panel.querySelector('p').textContent = (still.matches && mode !== 'hand' ? words.sayStill : { arrive: words.sayArrive, scroll: words.sayScroll, hand: coarse.matches ? words.sayTouch : words.sayHand }[mode] || '').replace('KEY', KEY)
  panel.querySelector('p').className = mode === 'hand' || still.matches ? 'told' : '' // (on a phone, only what one cannot guess is written)
  slider.style.setProperty('--at', slider.value + '%')
}
const choose = m => { mode = m; show(); model.set({ mode }) }
panel.onclick = e => { const b = e.target.closest('button'); if (b) choose(b.dataset.mode) }
panel.onkeydown = e => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key], i = buttons.indexOf(e.target); if (d && i >= 0 && !e.altKey) { e.preventDefault(); const b = buttons[(i + d + 3) % 3]; b.focus(); choose(b.dataset.mode) } }
panel.onsubmit = e => e.preventDefault()
// while one sets the strength, the page stands as far as it will go: one sees what one sets
slider.oninput = () => { const k = slider.value / 60, [x, y] = POSE[mode] || POSE.hand; show(); model.set({ strength: slider.value / 100 }); model.turn(x * k, y * k) }
slider.onchange = () => model.rest()
show(); document.body.append(panel)

// The agent of Unbound Browser, on the browser's own page: what it is, its window (agent/agent.js), and the links that lead on.
import { address } from './bar.js'
import { agent } from './agent/agent.js'
const lang = document.documentElement.lang, t = (fr, en) => lang === 'fr' ? fr : en, root = document.querySelector('#pilot')
root.innerHTML = `
  <div class="pilot-intro"><h2>${t('Votre IA essaie.<br>Vous décidez.', 'Your AI tries.<br>You decide.')}</h2>
    <p>${t('Bientôt, elle travaillera dans un navigateur invisible, en arrière-plan. Elle vous écrira ce qui ne va pas, et rien ne partira sans vous. Voici ce qu’elle verrait.', 'Soon, it will work in an invisible browser, in the background. It will write down what is wrong, and nothing will leave without you. This is what it would see.')}</p></div>
  <div class="pilot-window"></div>
  <p class="pilot-guides"><a class="pilot-guide" href="../../invisible/?lang=${lang}">${t('Voir le navigateur invisible', 'See the invisible browser')}</a><a class="pilot-guide" href="${address('docs', lang)}&topic=automation">${t('Lire le code d’un contrôle automatisé', 'See the code behind an automated check')}</a></p>`
const piece = agent(root.querySelector('.pilot-window'), { lang })
document.addEventListener('visibilitychange', () => document.hidden ? piece.pause() : piece.resume())

// The words and the link in the first screen, once it is there (topic.js mounts it).
async function connect() {
  const hero = document.querySelector('#browser')
  if (hero.getAttribute('aria-busy') === 'true') await new Promise(resolve => { const o = new MutationObserver(() => { if (!hero.hasAttribute('aria-busy')) { o.disconnect(); resolve() } }); o.observe(hero, { attributes: true, attributeFilter: ['aria-busy'] }) })
  const back = hero.querySelector('.far-words button')
  if (back) {
    hero.querySelector('.far-first').textContent = t(
      'LilyFrame dessine les pages et V8 exécute leur JavaScript dans une fenêtre écrite en Froglet. Bientôt, votre IA y essaiera une page à votre place et vous écrira ce qui ne va pas.',
      'LilyFrame draws pages and V8 runs their JavaScript in a window written in Froglet. Soon, your AI will try a page in it for you and write down what is wrong.',
    )
    back.before(Object.assign(document.createElement('a'), { className: 'night-first pilot-start', href: '#pilot', textContent: t('Voir la simulation', 'See the simulation') }))
    root.querySelector('.pilot-guides').append(Object.assign(document.createElement('a'), { className: 'pilot-guide', href: address('soon', lang), textContent: t('Piloter un formulaire pas à pas', 'Drive a form step by step') }))
  }
  if (location.hash === '#pilot') {
    const events = new AbortController(), align = () => { if (!events.signal.aborted && location.hash === '#pilot') root.scrollIntoView({ block: 'start', behavior: 'instant' }) }, size = new ResizeObserver(align), stop = () => { events.abort(); size.disconnect() }
    for (const type of ['pointerdown', 'wheel', 'touchstart', 'keydown', 'hashchange']) addEventListener(type, stop, { once: true, passive: true, capture: true, signal: events.signal })
    size.observe(hero); setTimeout(stop, 2500); await document.fonts.ready; align()
  }
}
connect()

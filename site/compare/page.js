// The page Compare. Two choices, one on each side; each view follows them. A view: view(root, { lang, calm }) puts its words in root and
// returns what to do when the choice changes, ({ ours, rival }).
import { nav } from '../nav/nav.js'
import { LOGO } from '../nav/logo.js'
import { choice } from '../design/choice/choice.js'
import { ropes } from './ropes.js'
import { systems } from './systems.js'
import { onweb } from './onweb.js'
import { host } from '../home/host.js'

const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', calm = matchMedia('(prefers-reduced-motion: reduce)').matches, $ = s => document.querySelector(s)
const t = {
  en: { page: 'LilyFrame, compared', about: 'The same small app in LilyFrame, Electron, Tauri and CEF: less memory, one process, one engine on every system.', without: 'Fully compiled', with: 'With Unbound', against: 'Compared with' },
  fr: { page: 'LilyFrame, comparé', about: 'La même petite app dans LilyFrame, Electron, Tauri et CEF\u00a0: moins de mémoire, un seul processus, un seul moteur sur chaque système.', without: 'Tout compilé', with: 'Avec Unbound', against: 'Comparé à' },
}[lang]
document.title = t.page; $('meta[name=description]').content = t.about
nav({ lang, here: 'compare' })

const asked = new URLSearchParams(location.search), chosen = { ours: asked.get('ours') === 'unbound' ? 'unbound' : 'froglet', rival: ['tauri', 'cef'].find(k => k === asked.get('with')) ?? 'electron' }
const picker = (side, title, options) => `<div class="picker" data-side="${side}"><p id="${side}">${side === 'ours' ? LOGO : ''}${title}</p><div class="choice" role="radiogroup" aria-labelledby="${side}">${options.map(([v, name]) => `<button type="button" role="radio" data-v="${v}" aria-checked="${chosen[side] === v}">${name}</button>`).join('')}</div></div>`
const sides = $('.against'); sides.innerHTML = picker('ours', 'LilyFrame', [['froglet', t.without], ['unbound', t.with]]) + picker('rival', t.against, [['electron', 'Electron'], ['tauri', 'Tauri'], ['cef', 'CEF 127']])
const views = [[ropes, '#less'], [systems, '#systems'], [onweb, '#web']].map(([view, at]) => view($(at), { lang, calm })), follow = () => views.forEach(v => v({ ...chosen }))
for (const p of sides.querySelectorAll('.picker')) choice(p.querySelector('.choice'), v => {
  chosen[p.dataset.side] = v; follow()
  const u = new URL(location.href); u.searchParams.set(p.dataset.side === 'ours' ? 'ours' : 'with', v); history.replaceState(null, '', u)
})
follow()
const stuck = () => sides.classList.toggle('stuck', scrollY > 30); addEventListener('scroll', stuck, { passive: true }); stuck()
// compiled before, open sooner: the section of the home page, as it is
const race = host($('#race'), './sections/race/race', 'race', { lang }).catch(e => { $('#race').hidden = true; console.warn('race: not shown,', e) })
// the views come after the page: a link straight to one of them has to be followed again
const aim = document.getElementById(location.hash.slice(1)); if (aim) race.then(() => aim.scrollIntoView({ behavior: 'instant' }))

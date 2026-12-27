// The page Compare. Two choices, one on each side; each view follows them. A view: view(root, { lang, calm }) puts its words in root and
// returns what to do when the choice changes, ({ ours, rival }).
import { bar } from '../home/bar.js'
import { choice } from '../design/choice/choice.js'
import { ropes } from './ropes.js'
import { ship } from './ship.js'
import { lacks } from './lacks.js'
import { systems } from './systems.js'
import { table } from './table.js'

const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', calm = matchMedia('(prefers-reduced-motion: reduce)').matches, $ = s => document.querySelector(s)
const t = {
  en: { page: 'LilyFrame, compared', about: 'The same small app in LilyFrame, Electron, Tauri and CEF: what each one takes, what you ship, and where LilyFrame loses.', without: 'Without JavaScript', with: 'With JavaScript', against: 'Compared with' },
  fr: { page: 'LilyFrame, comparé', about: 'La même petite app dans LilyFrame, Electron, Tauri et CEF\u00a0: ce que chacun prend, ce que vous livrez, et là où LilyFrame perd.', without: 'Sans JavaScript', with: 'Avec JavaScript', against: 'Comparé à' },
}[lang]
document.title = t.page; $('meta[name=description]').content = t.about
bar($('.site-bar'), $('.site-foot'), { lang, here: 'compare' })

const asked = new URLSearchParams(location.search), chosen = { ours: asked.get('ours') === 'unbound' ? 'unbound' : 'froglet', rival: ['tauri', 'cef'].find(k => k === asked.get('with')) ?? 'electron' }
const picker = (side, title, options) => `<div class="picker" data-side="${side}"><p id="${side}">${title}</p><div class="choice" role="radiogroup" aria-labelledby="${side}">${options.map(([v, name]) => `<button type="button" role="radio" data-v="${v}" aria-checked="${chosen[side] === v}">${name}</button>`).join('')}</div></div>`
const sides = $('.sides'); sides.innerHTML = picker('ours', 'LilyFrame', [['froglet', t.without], ['unbound', t.with]]) + picker('rival', t.against, [['electron', 'Electron'], ['tauri', 'Tauri'], ['cef', 'CEF 127']])
const views = [[ropes, '#less'], [ship, '#ship'], [lacks, '#lacks'], [systems, '#systems'], [table, '#figures']].map(([view, at]) => view($(at), { lang, calm })), follow = () => views.forEach(v => v({ ...chosen }))
for (const p of sides.querySelectorAll('.picker')) choice(p.querySelector('.choice'), v => {
  chosen[p.dataset.side] = v; follow()
  const u = new URL(location.href); u.searchParams.set(p.dataset.side === 'ours' ? 'ours' : 'with', v); history.replaceState(null, '', u)
})
follow()
const stuck = () => sides.classList.toggle('stuck', scrollY > 30); addEventListener('scroll', stuck, { passive: true }); stuck()

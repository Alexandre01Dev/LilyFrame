// The bar, the end of the page and the foot, the same on every page: nav({ lang, here, root }). `here`: the id of the page in pages.js. `root`: the way
// from the page to the folder of the site ('../' for most). It fills <header class="nav">, <div class="nav-next"> and <footer class="nav-foot">.
import { LOGO } from './logo.js'
import { PAGES, GROUPS, BAR, BESIDE, GUIDES, FOOT, ready, inside, listed, after } from './pages.js'
import { PICTURES } from './pictures.js'
import { choice } from '../design/choice/choice.js'
import { names } from './names.js'
import { DISCORD, dress } from './social.js'
import '../design/rest/rest.js' // (with nobody there, what turns without end on the page stands still)
const DOWN = '<svg viewBox="0 0 12 12" aria-hidden="true"><path d="m2 4 4 4 4-4"/></svg>', LANGUAGES = { en: ['EN', 'English'], fr: ['FR', 'Français'] }
const WORDS = {
  en: { home: 'LilyFrame, home page', stage: 'experimental', site: 'The site', beside: 'Beside it', menu: 'Menu', close: 'Close', language: 'Language', next: 'Next', say: 'Interfaces in HTML and CSS, in your own programs.', discord: 'Join LilyFrame on Discord', compare: 'Make up your mind', by: 'Created by Alexandre Taillet', marks: 'Apple, Windows and Electron are trademarks of their owners.' },
  fr: { home: 'LilyFrame, page d’accueil', stage: 'expérimental', site: 'Le site', beside: 'À côté', menu: 'Menu', close: 'Fermer', language: 'Langue', next: 'La suite', say: 'Des interfaces en HTML et CSS, dans vos programmes.', discord: 'Rejoindre LilyFrame sur Discord', compare: 'Se décider', by: 'Créé par Alexandre Taillet', marks: 'Apple, Windows et Electron sont des marques de leurs propriétaires.' },
}
export function nav({ lang = 'en', here = '', root = '../' } = {}) {
  const t = WORDS[lang] ?? WORDS.en, keep = new URLSearchParams(location.search).has('plan') ? '&plan' : '', name = id => PAGES[id][lang][0], line = id => PAGES[id][lang][1], group = PAGES[here]?.group
  const at = ({ url, ask = '' }) => url.includes('{lang}') ? url.replace('{lang}', lang) : `${url}?lang=${lang}${ask}${keep}`
  const to = (id, all) => `${PAGES[id].said ? `aria-label="${PAGES[id].said}${all ? `. ${line(id)}` : ''}" ` : ''}href="${root}${at(PAGES[id])}"${id === here ? ' aria-current="page"' : id === PAGES[here]?.of ? ' aria-current="true"' : ''}`, full = id => PAGES[id][lang][2] ?? name(id), link = id => `<a ${to(id)}>${name(id)}</a>`, own = GUIDES.filter(id => PAGES[id].of === here), aside = [...BESIDE.filter(ready), ...GUIDES.filter(id => PAGES[id].of !== 'scalpel' || here === 'scalpel')]
  const page = id => `<li><a class="nav-page" ${to(id, true)}>${PICTURES[id]}<b>${name(id)}</b><span>${line(id)}</span></a></li>`, small = id => `<li><a ${to(id)}>${PICTURES[id]}${full(id)}</a></li>`
  const groups = Object.keys(GROUPS).filter(g => inside(g).length), alone = BAR.filter(b => !GROUPS[b] && !PAGES[b].near && ready(b))
  const languages = () => `<div class="choice" role="radiogroup" aria-label="${t.language}">${Object.entries(LANGUAGES).map(([k, [short, full]]) => `<button type="button" role="radio" data-v="${k}" aria-checked="${k === lang}" aria-label="${full}">${short}</button>`).join('')}</div>`
  const bar = document.querySelector('.nav') ?? document.createElement('header'), logo = `<a class="nav-logo" href="${root}home/?lang=${lang}${keep}" aria-label="${t.home}">${LOGO}LilyFrame</a>`
  bar.innerHTML = `${logo.replace('</a>', `<small><b>0.0.1</b>${t.stage}</small></a>`)}
  <nav class="nav-main" aria-label="${t.site}">${BAR.map(b => GROUPS[b] ? groups.includes(b) ? `<button type="button" aria-expanded="false" aria-controls="nav-${b}" data-group="${b}"${b === group ? ' class="here"' : ''}>${GROUPS[b][lang]}${DOWN}</button>` : '' : ready(b) && !(b === 'docs' && own.length) ? link(b) : '').join('')}</nav>
  <nav class="nav-beside" aria-label="${t.beside}">${[...BESIDE.filter(ready), ...own].map(link).join('')}${languages()}</nav>
  ${groups.map(g => `<div class="nav-panel" id="nav-${g}"><ul>${inside(g).map(page).join('')}</ul></div>`).join('')}
  <button type="button" class="nav-menu" aria-expanded="false" aria-controls="nav-sheet">${t.menu}</button>
  <div class="nav-sheet" id="nav-sheet">${groups.map(g => `<h2>${GROUPS[g][lang]}</h2><ul>${listed(g).map(small).join('')}</ul>`).join('')}<h2>${t.compare}</h2><ul>${alone.map(small).join('')}</ul><h2>${t.beside}</h2><ul>${aside.map(small).join('')}</ul>${languages()}</div>`

  dress(bar, { lang })
  for (const e of bar.querySelectorAll('.choice')) choice(e, v => { const u = new URL(location.href); u.searchParams.set('lang', v); location.href = u.href })
  // the panels: a click, or the mouse that stays on the word; Escape, a click outside or the focus that leaves close them
  const buttons = [...bar.querySelectorAll('[data-group]')], menu = bar.querySelector('.nav-menu'), fine = matchMedia('(hover:hover) and (pointer:fine)').matches; let shown = null, timer = 0
  const show = g => { clearTimeout(timer); shown = g; for (const b of buttons) { b.setAttribute('aria-expanded', b.dataset.group === g); bar.querySelector(`#nav-${b.dataset.group}`).classList.toggle('shown', b.dataset.group === g) } bar.classList.toggle('open', !!g) }
  const sheet = on => { menu.setAttribute('aria-expanded', on); menu.textContent = on ? t.close : t.menu; bar.classList.toggle('open', on); document.documentElement.style.overflow = on ? 'hidden' : '' }
  for (const b of buttons) {
    const g = b.dataset.group, panel = bar.querySelector(`#nav-${g}`); let byMouse = false
    b.addEventListener('click', () => { if (byMouse && shown === g) { byMouse = false; return } show(shown === g ? null : g) })
    b.addEventListener('keydown', e => { if (e.key === 'ArrowDown') { e.preventDefault(); show(g); panel.querySelector('a').focus() } })
    // (the panels are written after the bar: the Tab key goes through the open one as if it stood right after its word)
    b.addEventListener('keydown', e => { if (e.key === 'Tab' && !e.shiftKey && shown === g) { e.preventDefault(); panel.querySelector('a').focus() } })
    panel.addEventListener('keydown', e => { const l = [...panel.querySelectorAll('a')], back = e.shiftKey; if (e.key !== 'Tab' || document.activeElement !== (back ? l[0] : l.at(-1))) return; e.preventDefault(); (back ? b : b.nextElementSibling ?? bar.querySelector('.nav-beside a')).focus(); if (!back) show(null) })
    if (fine) { b.addEventListener('mouseenter', () => { clearTimeout(timer); timer = setTimeout(() => { byMouse = shown !== g; show(g) }, shown ? 60 : 140) }); for (const e of [b, panel]) e.addEventListener('mouseleave', () => { clearTimeout(timer); timer = setTimeout(() => show(null), 240) }); panel.addEventListener('mouseenter', () => clearTimeout(timer)) }
  }
  menu.addEventListener('click', () => sheet(menu.getAttribute('aria-expanded') !== 'true'))
  addEventListener('keydown', e => { if (e.key !== 'Escape') return; if (shown) { const b = buttons.find(b => b.dataset.group === shown); show(null); b.focus() } else if (menu.getAttribute('aria-expanded') === 'true') { sheet(false); menu.focus() } })
  // the left and right arrows go along the bar, or along the panel one is in; an open panel follows
  bar.addEventListener('keydown', e => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key], at = document.activeElement; if (!by || e.metaKey || e.altKey || e.ctrlKey || at.closest('[role=radiogroup]')) return
    const panel = at.closest('.nav-panel,.nav-sheet'), l = [...(panel ?? bar).querySelectorAll('a,button')].filter(x => x.offsetWidth && (panel || !x.closest('.nav-panel,.nav-sheet,[role=radiogroup]'))), i = l.indexOf(at); if (i < 0) return
    e.preventDefault(); const to = l[(i + by + l.length) % l.length]; to.focus(); if (!panel && shown) show(to.dataset.group ?? null)
  })
  addEventListener('pointerdown', e => { if (shown && !bar.contains(e.target)) show(null) })
  bar.addEventListener('focusout', e => { if (shown && e.relatedTarget && !bar.contains(e.relatedTarget)) show(null) })
  matchMedia('(min-width:1121px)').addEventListener('change', () => { sheet(false); show(null) })
  const follow = () => bar.classList.toggle('follows', scrollY > 24); addEventListener('scroll', follow, { passive: true }); follow()

  const next = document.querySelector('.nav-next'), n = after(here)
  if (next && n) next.innerHTML = `<a ${to(n, true)}>${PICTURES[n]}<span><small>${t.next}</small><b>${name(n)}</b><span>${line(n)}</span></span></a>`
  const foot = document.querySelector('.nav-foot'), column = (title, ids) => ids.length ? `<div><h2>${title}</h2><ul>${ids.map(id => `<li><a ${to(id)}>${full(id)}</a></li>`).join('')}</ul></div>` : ''
  if (foot) foot.innerHTML = `<div class="rows"><div>${logo}<p>${t.say}</p><p><a class="community-text" href="${DISCORD}" target="_blank" rel="noopener noreferrer">${t.discord}</a></p></div>${groups.map(g => column(GROUPS[g][lang], listed(g))).join('')}${column(t.compare, alone)}${column(t.beside, FOOT.filter(ready))}</div><p class="last"><span>© 2026 Alexandre Taillet</span><span>${t.by}</span><span>${t.marks}</span></p>`
  names(lang)
}

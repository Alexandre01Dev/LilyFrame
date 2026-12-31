// Unbound has its own section navigation. The footer leads back to the LilyFrame project.
import { names } from '../../nav/names.js'
import { dress } from '../../nav/social.js'
const LANGUAGES = { en: 'English', fr: 'Français' }
const LOGO = '<svg viewBox="0 0 20 20" width="30" height="30" aria-hidden="true"><path fill="#4FB36B" d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg>'
const strings = {
  en: {
    home: 'LilyFrame, home page', learn: 'Learn', reference: 'Reference', studio: 'Studio', unbound: 'Unbound', enterprise: 'Enterprise', site: 'The site', beside: 'Beside it', menu: 'Menu', language: 'Language', stage: 'experimental', stageNote: 'Unbound Browser 0.3.21. Unbound still changes from one version to the next.',
    foot: { say: 'Interfaces in HTML and CSS, in your own programs.', by: 'Created by Alexandre Taillet', learn: ['Learn', ['The course', 'The guides', 'The reference']], around: ['Around it', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['The project', ['The measures', 'Enterprise', 'The licence', 'Where I stand on AI']], licence: 'LilyFrame, Unbound and Scalpel · AGPLv3, Community or Enterprise.', made: 'This site is made with Froglet and LilyFrame.' },
  },
  fr: {
    home: 'LilyFrame, page d’accueil', learn: 'Apprendre', reference: 'Référence', studio: 'Studio', unbound: 'Unbound', enterprise: 'Entreprises', site: 'Le site', beside: 'À côté', menu: 'Menu', language: 'Langue', stage: 'expérimental', stageNote: 'Unbound Browser 0.3.21. Unbound change encore d’une version à l’autre.',
    foot: { say: 'Des interfaces en HTML et CSS, dans vos programmes.', by: 'Créé par Alexandre Taillet', learn: ['Apprendre', ['Le cours', 'Les guides', 'La référence']], around: ['Autour', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['Le projet', ['Les mesures', 'Entreprises', 'La licence', 'Mon rapport à l’IA']], licence: 'LilyFrame, Unbound et Scalpel · AGPLv3, Community ou Enterprise.', made: 'Ce site est fait avec Froglet et LilyFrame.' },
  },
}

export const sections = ['script', 'scalpel', 'depth', 'browser', 'motion', 'soon', 'docs', 'begin']
const routes = ['javascript', 'scalpel', 'rendering', 'browser', 'cinema', 'coming-soon', 'docs', 'start']
export const titles = lang => lang === 'fr'
  ? ['JavaScript', 'Scalpel', 'Rendu 3D', 'Navigateur', 'Cinéma', 'À venir', 'Docs', 'Démarrer']
  : ['JavaScript', 'Scalpel', '3D rendering', 'Browser', 'Cinema', 'Coming soon', 'Docs', 'Get started']
export function address(id, lang) {
  const page = routes[sections.indexOf(id)]
  const query = new URLSearchParams({ lang })
  const level = new URLSearchParams(location.search).get('level')
  if (['high', 'light', 'still'].includes(level)) query.set('level', level)
  return (page ? './' + page + '.html' : './') + '?' + query
}

/** Fills an empty `<div class="site-bar" role="banner">` and an empty `<footer class="site-foot">`. `home`: the address of the home page's folder. */
export function bar(top, foot, { lang = 'en', home = '../home/' } = {}) {
  const t = strings[lang] || strings.en, start = `${home}?lang=${lang}`
  const labels = titles(lang)
  const section = document.body.dataset.section
  const visit = page => address(page, lang)
  const say = (fr, en) => lang === 'fr' ? fr : en
  const guide = topic => visit('docs') + '&topic=' + topic
  const link = (id, name, url = visit(id)) => `<a data-section="${id}" href="${url}"${section === id ? ' aria-current="page"' : ''}>${name}</a>`
  const group = (name, links) => `<details class="tool-group"><summary>${name}</summary><div class="tool-links">${links.join('')}</div></details>`
  const tools = [
    group('Applications', [
      link('tools', 'Frog Tools', guide('tools')),
      link('detect', say('Identifier le moteur', 'Identify the engine'), guide('detect')),
      link('electron', say('Intégrer Electron', 'Integrate Electron'), guide('electron')),
      link('hosts', say('Tauri et autres applications', 'Tauri and other apps'), guide('hosts')),
      link('checks', say('Valider un portage', 'Validate a port'), guide('checks')),
      link('licence', say('Licences et tarifs', 'Licensing and pricing'), guide('licence')),
    ]),
    group('Unbound Browser', [
      link('browser', say('Découvrir le navigateur', 'Explore the browser')),
      link('web', say('Ouvrir un site hors ligne', 'Take a site offline'), guide('browser') + '#clone'),
      link('automation', say('Automatisation et IA', 'Automation and AI'), guide('automation')),
      link('invisible', say('Navigateur invisible', 'Invisible browser'), `../../invisible/?lang=${lang}`),
    ]),
    group('Scalpel', [
      link('try', say('Essayer Scalpel ici', 'Try Scalpel here'), `../../scalpel/?lang=${lang}`),
      link('scalpel', say('Repérer une fuite de mémoire', 'Find a memory leak')),
      link('measure', say('Mesurer un processus', 'Measure a process'), guide('scalpel')),
    ]),
    link('docs', 'Docs'),
    link('begin', labels[sections.indexOf('begin')])
  ]
  top.classList.add('unbound-bar')
  top.innerHTML = `<a class="logo" href="${visit()}">${LOGO}Unbound<span class="version-badge" title="${t.stageNote}"><b>0.3.17</b>${t.stage}</span></a>
<button class="menu" type="button" aria-expanded="false" aria-controls="menu">${t.menu}</button>
<div class="panel" id="menu"><nav aria-label="Unbound">${tools.join('')}</nav>
<a class="return-home" href="${start}" aria-label="${t.home}">LilyFrame</a><label class="language"><span>${t.language}</span><select>${Object.entries(LANGUAGES).map(([key, name]) => `<option value="${key}" lang="${key}"${key === lang ? ' selected' : ''}>${name}</option>`).join('')}</select></label></div>`
  dress(top, { lang, sheet: '#menu' })
  top.querySelector('select').addEventListener('change', (e) => { const to = new URL(location.href); to.searchParams.set('lang', e.target.value); location.href = to.href })
  // The same disclosures work with a mouse, touch and the keyboard.
  const compact = matchMedia('(max-width:1160px)')
  const menu = top.querySelector('.menu'), groups = [...top.querySelectorAll('details')]
  const closeGroups = except => { for (const g of groups) if (g !== except) g.open = false }
  const open = on => {
    closeGroups()
    top.classList.toggle('open', on)
    menu.setAttribute('aria-expanded', String(on))
    if (on) top.querySelector('.panel').scrollTop = 0
  }
  for (const g of groups) {
    g.querySelector('summary').addEventListener('click', () => closeGroups(g))
    g.addEventListener('focusout', e => { if (!compact.matches && e.relatedTarget && !g.contains(e.relatedTarget)) g.open = false })
  }
  menu.addEventListener('click', () => open(!top.classList.contains('open')))
  top.addEventListener('click', e => { if (e.target.closest('a')) open(false) })
  addEventListener('pointerdown', e => {
    if (!top.contains(e.target)) open(false)
    else if (!compact.matches && !e.target.closest('details')) closeGroups()
  })
  top.addEventListener('focusout', e => { if (e.relatedTarget && !top.contains(e.relatedTarget)) open(false) })
  addEventListener('keydown', e => {
    if (e.key !== 'Escape') return
    const active = groups.find(g => g.open)
    if (active) { active.open = false; active.querySelector('summary').focus() }
    else if (top.classList.contains('open')) { open(false); menu.focus() }
  })
  compact.addEventListener('change', () => open(false))
  // (a mark at the top of the page says when it has left the window: nothing is asked at each scroll)
  const mark = Object.assign(document.createElement('i'), { ariaHidden: 'true' }); mark.style.cssText = 'position:absolute;top:0;left:0;width:1px;height:24px;pointer-events:none'; document.body.prepend(mark)
  new IntersectionObserver((seen) => top.classList.toggle('follows', !seen.at(-1).isIntersecting)).observe(mark)

  const f = t.foot, to = { [f.learn[1][2]]: `../../docs/${lang}/reference/index.html`, [f.learn[1][0]]: `../../docs/${lang}/learn/index.html`, [f.learn[1][1]]: `../../docs/${lang}/guides/index.html`, [f.around[1][0]]: `${start}#studio`, [f.around[1][1]]: visit(), [f.around[1][2]]: `/${lang}/index.html`, [f.project[1][0]]: `../../docs/${lang}/measures.html`, [f.project[1][1]]: `../../enterprise/?lang=${lang}`, [f.project[1][2]]: `../../licence/?lang=${lang}`, [f.project[1][3]]: `/${lang}/ai.html` }
  // The course, the guides, the reference and Froglet's site are not published beside this one yet: no link goes to a page that is not there.
  const there = (name) => name === f.project[1][2] || /^(\.\/|\.\.\/\.\.\/(home|enterprise|scalpel)\/)/.test(to[name] ?? '')
  const list = ([title, items]) => items.some(there) ? `<div><h3>${title}</h3><ul>${items.filter(there).map((name) => `<li><a href="${to[name] ?? '#'}">${name}</a></li>`).join('')}</ul></div>` : ''
  const examples = ['script','depth','motion','soon'].map(id => link(id, labels[sections.indexOf(id)]))
  const demos = `<nav class="demo-links" aria-label="${say('Démonstrations','Demos')}"><strong>${say('Démonstrations','Demos')}</strong>${examples.join('')}</nav>`
  foot.innerHTML = `${demos}<div class="rows"><div><div class="logo">${LOGO}LilyFrame</div><p>${f.say}</p><p class="by">${f.by}</p></div>${[f.learn, f.around, f.project].map(list).join('')}</div><p class="last"><span>© 2026 Alexandre Taillet</span><span>${f.licence}</span><span>${f.made}</span></p>`
  names(lang)
}

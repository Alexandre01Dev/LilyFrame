// The bar and the foot of LilyFrame's pages that stand beside the home page: games, companies, Nano, Scalpel. `here`: the page one is on.
const LANGUAGES = { en: 'English', fr: 'Français' }
const LOGO = '<svg viewBox="0 0 20 20" width="30" height="30" aria-hidden="true"><path fill="#4FB36B" d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg>'
const strings = {
  en: { home: 'LilyFrame, home page', stage: 'experimental', attempt: 'Try it', games: 'Games', enterprise: 'Enterprise', compare: 'Compare', site: 'The site', beside: 'Beside it', menu: 'Menu', language: 'Language', by: 'Created by Alexandre Taillet', made: 'Apple, Windows and Electron are trademarks of their owners.' },
  fr: { home: 'LilyFrame, page d’accueil', stage: 'expérimental', attempt: 'Essayer', games: 'Jeux', enterprise: 'Entreprises', compare: 'Comparer', site: 'Le site', beside: 'À côté', menu: 'Menu', language: 'Langue', by: 'Créé par Alexandre Taillet', made: 'Apple, Windows et Electron sont des marques de leurs propriétaires.' },
}
export function bar(top, foot, { lang = 'en', here = '' } = {}) {
  const t = strings[lang] ?? strings.en, q = `?lang=${lang}`, link = (id, name, url) => `<a href="${url}"${id === here ? ' aria-current="page"' : ''}>${name}</a>`
  top.innerHTML = `<a class="logo" href="../home/${q}" aria-label="${t.home}">${LOGO}LilyFrame<span class="version-badge"><b>0.1.0</b>${t.stage}</span></a><button class="menu" type="button" aria-expanded="false" aria-controls="menu">${t.menu}</button><div class="panel" id="menu"><nav aria-label="${t.site}">${link('start', t.attempt, `../home/${q}#start`)}${link('games', t.games, `../games/${q}`)}${link('enterprise', t.enterprise, `../enterprise/${q}`)}${link('compare', t.compare, `../compare/${q}`)}</nav>
<nav class="beside" aria-label="${t.beside}">${link('unbound', 'Unbound', `../computer/page/${q}`)}${link('scalpel', 'Scalpel', `../scalpel/${q}`)}</nav><label class="language"><span>${t.language}</span><select>${Object.entries(LANGUAGES).map(([k, n]) => `<option value="${k}" lang="${k}"${k === lang ? ' selected' : ''}>${n}</option>`).join('')}</select></label></div>`
  top.querySelector('select').addEventListener('change', e => { const u = new URL(location.href); u.searchParams.set('lang', e.target.value); location.href = u.href })
  const menu = top.querySelector('.menu'), open = on => { top.classList.toggle('open', on); menu.setAttribute('aria-expanded', String(on)) }
  menu.addEventListener('click', () => open(!top.classList.contains('open')))
  top.addEventListener('click', e => { if (e.target.closest('.panel a')) open(false) })
  addEventListener('pointerdown', e => { if (!top.contains(e.target)) open(false) })
  addEventListener('keydown', e => { if (e.key === 'Escape' && top.classList.contains('open')) { open(false); menu.focus() } })
  const follow = () => top.classList.toggle('follows', scrollY > 24); addEventListener('scroll', follow, { passive: true }); follow()
  if (foot) foot.innerHTML = `<p class="last"><span>© 2026 Alexandre Taillet</span><a href="../docs/${lang}/licence.html">${lang === 'fr' ? 'Licences et tarifs' : 'Licensing and pricing'}</a><span>${t.made}</span></p>`
}

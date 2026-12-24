// The bar at the top and the footer: those of the home page (home/home.js, home/home.css), with Unbound as the open entry and its own
// badge. When they change there, they change here too.
const LANGUAGES = { en: 'English', fr: 'Français' }
const LOGO = '<svg viewBox="0 0 20 20" width="30" height="30" aria-hidden="true"><path fill="#4FB36B" d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg>'
const strings = {
  en: {
    home: 'LilyFrame, home page', learn: 'Learn', reference: 'Reference', examples: 'Examples', studio: 'Studio', unbound: 'Unbound', enterprise: 'Enterprise', site: 'The site', beside: 'Beside it', menu: 'Menu', language: 'Language', stage: 'experimental', stageNote: 'Unbound Browser 0.3.17. Unbound still changes from one version to the next.',
    foot: { say: 'Interfaces in HTML and CSS, in your own programs.', by: 'Created by Alexandre Taillet', learn: ['Learn', ['The course', 'The guides', 'The examples', 'The reference']], around: ['Around it', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['The project', ['The measures', 'Enterprise', 'The licence', 'Where I stand on AI']], licence: 'LilyFrame and Unbound · AGPLv3, Community or Enterprise.', made: 'This site is made with Froglet and LilyFrame.' },
  },
  fr: {
    home: 'LilyFrame, page d’accueil', learn: 'Apprendre', reference: 'Référence', examples: 'Exemples', studio: 'Studio', unbound: 'Unbound', enterprise: 'Entreprises', site: 'Le site', beside: 'À côté', menu: 'Menu', language: 'Langue', stage: 'expérimental', stageNote: 'Unbound Browser 0.3.17. Unbound change encore d’une version à l’autre.',
    foot: { say: 'Des interfaces en HTML et CSS, dans vos programmes.', by: 'Créé par Alexandre Taillet', learn: ['Apprendre', ['Le cours', 'Les guides', 'Les exemples', 'La référence']], around: ['Autour', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['Le projet', ['Les mesures', 'Entreprises', 'La licence', 'Mon rapport à l’IA']], licence: 'LilyFrame et Unbound · AGPLv3, Community ou Enterprise.', made: 'Ce site est fait avec Froglet et LilyFrame.' },
  },
}

/** Fills an empty `<div class="site-bar" role="banner">` and an empty `<footer class="site-foot">`. `home`: the address of the home page's folder. */
export function bar(top, foot, { lang = 'en', home = '../home/' } = {}) {
  const t = strings[lang] || strings.en, start = `${home}?lang=${lang}`
  top.innerHTML = `<a class="logo" href="${start}" aria-label="${t.home}">${LOGO}<span class="name"><i>LilyFrame </i>Unbound</span><span class="version-badge" title="${t.stageNote}"><b>0.3.17</b>${t.stage}</span></a><button class="menu" type="button" aria-expanded="false" aria-controls="menu">${t.menu}</button><div class="panel" id="menu"><nav aria-label="${t.site}"><a href="#">${t.learn}</a><a href="#">${t.reference}</a><a href="#">${t.examples}</a><a href="${start}#studio">${t.studio}</a></nav>
<nav class="beside" aria-label="${t.beside}"><a href="?lang=${lang}" aria-current="page">${t.unbound}</a><a class="firms" href="#">${t.enterprise}</a></nav><label class="language"><span>${t.language}</span><select>${Object.entries(LANGUAGES).map(([key, name]) => `<option value="${key}" lang="${key}"${key === lang ? ' selected' : ''}>${name}</option>`).join('')}</select></label></div>`
  top.querySelector('select').addEventListener('change', (e) => { const to = new URL(location.href); to.searchParams.set('lang', e.target.value); location.href = to.href })
  // the menu of narrow screens
  const menu = top.querySelector('.menu'), open = (on) => { top.classList.toggle('open', on); menu.setAttribute('aria-expanded', on) }
  menu.addEventListener('click', () => open(!top.classList.contains('open')))
  top.addEventListener('click', (e) => e.target.closest('.panel a') && open(false))
  addEventListener('pointerdown', (e) => top.contains(e.target) || open(false))
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && top.classList.contains('open')) { open(false); menu.focus() } })
  // (a mark at the top of the page says when it has left the window: nothing is asked at each scroll)
  const mark = Object.assign(document.createElement('i'), { ariaHidden: 'true' }); mark.style.cssText = 'position:absolute;top:0;left:0;width:1px;height:24px;pointer-events:none'; document.body.prepend(mark)
  new IntersectionObserver((seen) => top.classList.toggle('follows', !seen.at(-1).isIntersecting)).observe(mark)

  const f = t.foot, to = { [f.around[1][0]]: `${start}#studio`, [f.around[1][1]]: `?lang=${lang}`, [f.around[1][2]]: `/${lang}/index.html`, [f.project[1][3]]: `/${lang}/ai.html` }
  const list = ([title, items]) => `<div><h3>${title}</h3><ul>${items.map((name) => `<li><a href="${to[name] ?? '#'}">${name}</a></li>`).join('')}</ul></div>`
  foot.innerHTML = `<div class="rows"><div><div class="logo">${LOGO}LilyFrame</div><p>${f.say}</p><p class="by">${f.by}</p></div>${[f.learn, f.around, f.project].map(list).join('')}</div><p class="last"><span>© 2026 Alexandre Taillet</span><span>${f.licence}</span><span>${f.made}</span></p>`
}

// What every page of the documentation shares. A page holds its text, once in each language; this adds the bar, the menu, the contents, the blocks and the foot.
import { parts } from './menu.js'
import { paint, lines } from './paint.js'
const root = document.documentElement, lang = root.lang, $ = (s, from = document) => from.querySelector(s), $$ = (s, from = document) => [...from.querySelectorAll(s)]
const make = (html) => { const t = document.createElement('template'); t.innerHTML = html.trim(); return t.content.firstElementChild }
const t = {
  en: {
    learn: 'Learn', reference: 'Reference', examples: 'Examples', studio: 'Studio', unbound: 'Unbound', enterprise: 'Enterprise', site: 'The site', beside: 'Beside it', menu: 'Menu', language: 'Language', stage: 'experimental', stageNote: 'LilyFrame still changes from one version to the next.',
    skip: 'Go to the text', pages: 'The pages', here: 'On this page', soon: 'Coming soon', state: 'LilyFrame is in development and cannot be installed yet.', yet: 'Not there yet.',
    copy: 'Copy', copied: 'Copied', code: 'Code', all: n => `Show all ${n} lines`, less: 'Show fewer lines', before: 'Before', next: 'Next', link: 'Link to this section',
    foot: { say: 'Interfaces in HTML and CSS, in your own programs.', by: 'Created by Alexandre Taillet', learn: ['Learn', ['The course', 'The guides', 'The examples', 'The reference']], around: ['Around it', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['The project', ['The measures', 'Enterprise', 'The licence']], licence: 'LilyFrame, Unbound and Scalpel · AGPLv3, Community or Enterprise.', made: 'This site is made with Froglet and LilyFrame.' },
  },
  fr: {
    learn: 'Apprendre', reference: 'Référence', examples: 'Exemples', studio: 'Studio', unbound: 'Unbound', enterprise: 'Entreprises', site: 'Le site', beside: 'À côté', menu: 'Menu', language: 'Langue', stage: 'expérimental', stageNote: 'LilyFrame change encore d’une version à l’autre.',
    skip: 'Aller au texte', pages: 'Les pages', here: 'Sur cette page', soon: 'Bientôt', state: 'LilyFrame est en développement et ne peut pas encore être installé.', yet: 'Pas encore.',
    copy: 'Copier', copied: 'Copié', code: 'Code', all: n => `Afficher les ${n} lignes`, less: 'Afficher moins de lignes', before: 'Avant', next: 'Ensuite', link: 'Lien vers cette partie',
    foot: { say: 'Des interfaces en HTML et CSS, dans vos programmes.', by: 'Créé par Alexandre Taillet', learn: ['Apprendre', ['Le cours', 'Les guides', 'Les exemples', 'La référence']], around: ['Autour', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['Le projet', ['Les mesures', 'Entreprises', 'La licence']], licence: 'LilyFrame, Unbound et Scalpel · AGPLv3, Community ou Enterprise.', made: 'Ce site est fait avec Froglet et LilyFrame.' },
  },
}[lang]
const PAD = '<path d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/>', LOGO = `<svg viewBox="0 0 20 20" width="30" height="30" aria-hidden="true"><g fill="#4FB36B">${PAD}</g><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg>`
const manual = `../../docs/${lang}/`
const home = `../../home/?lang=${lang}`, unbound = `../../computer/?lang=${lang}`, to = { [t.foot.project[1][1]]: manual + 'enterprise.html', [t.foot.project[1][2]]: manual + 'licence.html', [t.foot.around[1][0]]: home + '#studio', [t.foot.around[1][1]]: unbound, [t.foot.around[1][2]]: `/${lang}/index.html` }

// ---- the page's text, in the language asked for; the other one goes, so that each id is there once
$$('article').forEach(a => a.lang === lang || a.remove())
const article = $('article'), [folder, file] = location.pathname.replace(/\/$/, '/index.html').split('/').slice(-2).map(s => s.replace(/\.html$/, ''))
const pages = parts.flatMap(p => p.pages.map(g => ({ ...g, part: p, href: `../${p.folder}/${g.file}.html?lang=${lang}` }))), at = pages.findIndex(g => g.part.folder === folder && g.file === file), current = pages[at]
article.id = 'text'; document.title = `${$('h1', article).textContent}, LilyFrame`

// ---- the bar of the site, the same as on the first page, and its menu on narrow screens
const bar = make(`<header class="site-bar follows"><a class="skip" href="#text">${t.skip}</a><a class="logo" href="${home}">${LOGO}LilyFrame<span class="version-badge" title="${t.stageNote}"><b>0.1.0</b>${t.stage}</span></a><button class="menu" type="button" aria-expanded="false" aria-controls="menu">${t.menu}</button><div class="panel" id="menu"><nav aria-label="${t.site}"><a href="#">${t.learn}</a><a href="#">${t.reference}</a><a href="#">${t.examples}</a><a href="${home}#studio">${t.studio}</a></nav>
<nav class="beside" aria-label="${t.beside}"><a href="${unbound}">${t.unbound}</a><a href="${manual}enterprise.html">${t.enterprise}</a></nav><label class="language"><span>${t.language}</span><select><option value="en" lang="en">English</option><option value="fr" lang="fr">Français</option></select></label></div></header>`)
document.body.prepend(bar); $('select', bar).value = lang
$('select', bar).addEventListener('change', e => { const u = new URL(location.href); u.searchParams.set('lang', e.target.value); location.href = u.href })
const menu = $('.menu', bar), open = on => { bar.classList.toggle('open', on); menu.setAttribute('aria-expanded', on) }
menu.addEventListener('click', () => open(!bar.classList.contains('open')))
for (const leaves of ['pointerdown', 'focusin']) addEventListener(leaves, e => bar.contains(e.target) || open(false))
addEventListener('keydown', e => { if (e.key === 'Escape' && bar.classList.contains('open')) { open(false); menu.focus() } })

// ---- the pages, at the left; on narrow screens they fold under the name of the page one reads
const line = g => `<li><a href="${g.href}"${g === current ? ' aria-current="page"' : ''}>${g === current ? `<svg viewBox="0 0 20 20" aria-hidden="true">${PAD}</svg>` : ''}${g.title[lang]}${g.soon ? `<small>${t.soon}</small>` : ''}</a></li>`
const part = p => { const own = pages.filter(g => g.part === p); return parts.length === 1 ? `<h2>${p.title[lang]}</h2><ul>${own.map(line).join('')}</ul>` : `<details${p === current?.part ? ' open' : ''}><summary>${p.title[lang]}</summary><ul>${own.map(line).join('')}</ul></details>` }
const side = make(`<div class="side"><button type="button" aria-expanded="false" aria-controls="pages"><span>${current?.part.title[lang] ?? ''}</span>${current?.title[lang] ?? ''}</button><nav id="pages" aria-label="${t.pages}">${parts.map(part).join('')}</nav></div>`)
article.before(side)
const fold = $('button', side), unfold = on => { side.classList.toggle('open', on); fold.setAttribute('aria-expanded', on) }
fold.addEventListener('click', () => unfold(!side.classList.contains('open')))
for (const leaves of ['pointerdown', 'focusin']) addEventListener(leaves, e => side.contains(e.target) || unfold(false))
addEventListener('keydown', e => { if (e.key === 'Escape' && side.classList.contains('open')) { unfold(false); fold.focus() } })

// ---- under the title: what state LilyFrame is in; soon: the page speaks of something to come
$('.lead', article).insertAdjacentHTML('afterend', `<p class="state">${current?.soon ? `<b>${t.soon}</b>` : ''}${t.state}</p>`)

// ---- a short code may take two lines, on a narrow screen or in a table: between its words, or before the next .name, never after a hyphen
for (const code of $$(':is(p, li, td, dt, dd) code', article)) if (!code.children.length) code.innerHTML = code.innerHTML.split(/(\s+)/).map(word => word.includes('-') && word.length < 32 ? `<span class="unbroken">${word}</span>` : word.replace(/(?<=\))\.(?=\w)/g, '<wbr>.')).join('')

// ---- blocks: what one does stands above the line, what comes back lies under it
// a page that came neither by https nor from this computer has no clipboard to write in (a phone that opens it by the address of the Mac): then the old way, a field that one selects
const put = async text => { try { await navigator.clipboard.writeText(text); return true } catch { const field = Object.assign(document.createElement('textarea'), { value: text, readOnly: true, style: 'position:fixed;top:0;opacity:0' }); document.body.append(field); field.focus(); field.select(); field.setSelectionRange(0, text.length); const done = document.execCommand('copy'); field.remove(); return done } }
const copy = (button, text) => { let back; button.addEventListener('click', async () => { if (!await put(text)) return; button.focus({ preventScroll: true }); button.textContent = t.copied; clearTimeout(back); back = setTimeout(() => button.textContent = t.copy, 1600) }) }
// a file wider than its block scrolls sideways: only then is it a stop of the keyboard, under its name
const reach = new ResizeObserver(seen => { for (const { target: { parentElement: b } } of seen) { if (b.scrollWidth > b.clientWidth + 1) { b.tabIndex = 0; b.setAttribute('role', 'group'); b.setAttribute('aria-label', $('.head span', b.parentElement).textContent || t.code) } else ['tabindex', 'role', 'aria-label'].forEach(a => b.removeAttribute(a)) } })
for (const pre of $$('pre', article)) {
  const { file: name, type = 'text', from, fold: short, mark } = pre.dataset, typed = $('kbd', pre), change = pre.classList.contains('change'), asks = pre.classList.contains('ask')
  const command = typed?.textContent, text = (typed ? pre.textContent.slice(command.length) : pre.textContent).replace(/^\n/, '').trimEnd()
  const block = make(`<figure class="block"><figcaption class="head"><span></span><button type="button" class="copy">${t.copy}</button></figcaption></figure>`), head = $('span', block)
  if (typed) { block.classList.add(asks ? 'asks' : 'runs'); head.innerHTML = asks ? command.replace(/^(\w+)([\s\S]*)$/, (_, tool, rest) => `<b>${tool}</b>${paint(rest, 'json')}`) : lines(paint(command, 'sh')).map(l => `<i>${l}</i>`).join('\n') } else head.textContent = name ?? ''
  if (!name && !typed) block.classList.add('plain')
  if (text) {
    const signs = change ? text.split('\n').map(l => l[0]) : [], painted = lines(paint(change ? text.replace(/^./gm, '') : text, typed && !asks ? 'answer' : asks ? 'json' : type)).map(l => typed ? l.replace(/,(?=<|")/g, ',<wbr>') : l), marked = new Set((mark ?? '').split(',').map(Number))
    const body = make(`<pre class="body"><code>${painted.map((l, i) => `<span class="l${{ '-': ' out', '+': ' in' }[signs[i]] ?? ''}${marked.has(i + +(from ?? 1)) ? ' marked' : ''}"${typed ? ` style="--in:${text.split('\n')[i].search(/\S|$/) + 2}"` : ''}${from ? ` data-n="${i + +from}"` : change ? ` data-n="${signs[i]}"` : ''}>${l}\n</span>`).join('')}</code></pre>`)
    if (from || change) body.classList.add('numbered'); block.append(body); if (!typed) reach.observe(body.firstChild)
    if (short && painted.length > +short + 6) {
      const more = make(`<button type="button" class="more" aria-expanded="false">${t.all(painted.length)}</button>`), show = on => { block.classList.toggle('folded', !on); more.setAttribute('aria-expanded', on); more.textContent = on ? t.less : t.all(painted.length) }
      body.style.setProperty('--short', short); block.append(more); show(false); more.addEventListener('click', () => show(block.classList.contains('folded')))
    }
  }
  copy($('.copy', block), command ?? (change ? text.split('\n').filter(l => l[0] !== '-').map(l => l.slice(1)).join('\n') : text)); pre.replaceWith(block)
}

// ---- pictures of pages: each lights the water under it, and the water moves a little of what it shows
document.body.append(make(`<svg width="0" height="0" style="position:absolute" aria-hidden="true"><filter id="ripples" x="-4%" y="0" width="108%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".004 .1" numOctaves="2" seed="7" result="noise"/><feColorMatrix values="1 0 0 0 0  0 0 0 0 .5  0 0 0 0 0  0 0 0 0 1"/><feDisplacementMap in="SourceGraphic" scale="50" xChannelSelector="R" yChannelSelector="G" result="moved"/>
<feColorMatrix in="noise" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 5 0 0 -1.85" result="streaks"/><feComposite in="moved" in2="streaks" operator="in"/><feGaussianBlur stdDeviation="2 .6"/></filter></svg>`))
for (const img of $$('figure.shot > img, figure.shot > .on > img', article)) { const water = make('<span class="water" aria-hidden="true"></span>'); water.append(Object.assign(img.cloneNode(), { alt: '', loading: 'lazy' })); (img.closest('.on') ?? img).after(water) }

// ---- tables: on narrow screens a row becomes a small list, each value under the name of its column
for (const table of $$('table', article)) { const names = $$('thead th', table).map(h => h.textContent); for (const r of $$('tbody tr', table)) [...r.cells].forEach((c, i) => names[i] && (c.dataset.name = names[i])) }

// ---- "not there yet", said the same way everywhere
$$('.yet', article).forEach(y => { y.textContent ||= t.yet; y.insertAdjacentHTML('afterbegin', `<svg viewBox="0 0 20 20" aria-hidden="true">${PAD}</svg>`) })

// ---- the contents, at the right when there is room, else under the title; a float goes along with the reader
const heads = $$('h2[id]', article)
heads.forEach(h => h.insertAdjacentHTML('beforeend', `<a class="anchor" href="#${h.id}" aria-label="${t.link}"></a>`))
const items = heads.map(h => `<li><a href="#${h.id}">${h.firstChild.textContent}</a></li>`).join(''), contents = make(`<nav class="contents" aria-label="${t.here}"><h2>${t.here}</h2><ol>${items}</ol></nav>`)
article.after(contents); if (heads.length > 1) $('.state', article).after(make(`<details class="contents-here"><summary>${t.here}</summary><ol>${items}</ol></details>`))
const links = $$('a', contents), follow = () => {
  const line = innerHeight * .3, end = scrollY + innerHeight > root.scrollHeight - 80; let i = heads.findLastIndex(h => h.getBoundingClientRect().top < line); if (end && heads.at(-1)?.getBoundingClientRect().top < innerHeight) i = heads.length - 1
  links.forEach((a, k) => a.toggleAttribute('data-now', k === i)); const now = links[i]; contents.style.setProperty('--seen', now ? 1 : 0); if (now) contents.style.setProperty('--at', now.offsetTop + now.offsetHeight / 2 + 'px')
  const box = contents.getBoundingClientRect(); contents.classList.toggle('covered', $$('.wide', article).some(w => { const b = w.getBoundingClientRect(); return b.right > box.left && b.top < box.bottom + 16 && b.bottom > box.top - 16 }))
}
addEventListener('scroll', follow, { passive: true }); addEventListener('resize', follow)

// ---- the pages before and after, then the foot of the site
const beside = (g, word, side) => g ? `<a class="${side}" href="${g.href}"><span>${word}</span>${g.title[lang]}</a>` : ''
article.append(make(`<nav class="steps" aria-label="${t.before}, ${t.next}">${beside(pages[at - 1], t.before, 'previous')}${beside(pages[at + 1], t.next, 'next')}</nav>`))
const list = ([title, names]) => `<div><h3>${title}</h3><ul>${names.map(n => `<li><a href="${to[n] ?? '#'}">${n}</a></li>`).join('')}</ul></div>`
document.body.append(make(`<footer class="site-foot"><div class="rows"><div><div class="logo">${LOGO}LilyFrame</div><p>${t.foot.say}</p><p class="by">${t.foot.by}</p></div>${[t.foot.learn, t.foot.around, t.foot.project].map(list).join('')}</div><p class="last"><span>© 2026 Alexandre Taillet</span><span>${t.foot.licence}</span><span>${t.foot.made}</span></p></footer>`))

// ---- links inside the documentation keep the language; then the place asked for in the address, now that everything has its height
$$('a[href]', article).forEach(a => { const h = a.getAttribute('href'); if (/^[\w-]+\.html(#|$)/.test(h)) a.setAttribute('href', h.replace(/\.html/, `.html?lang=${lang}`)) })
root.classList.add('ready'); follow(); if (location.hash) $(`[id="${CSS.escape(location.hash.slice(1))}"]`)?.scrollIntoView()
window.page = { ready: true }

// The draft version, for the owner: everything under way, gathered in one site. This file keeps its links together and puts the small tag that says so.
// Never published: it goes when the last piece is live.
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', here = new URL('..', import.meta.url).href // …/lilyframe/
const words = { en: { tag: 'Work in progress', all: 'Every page', making: 'Being made' }, fr: { tag: 'Version en cours', all: 'Toutes les pages', making: 'En cours' } }[lang]

/** Where a link of the live pages goes in the draft. */
export function kept(href) {
  const u = new URL(href, document.baseURI); if (!u.href.startsWith(here)) return null
  const path = u.pathname.slice(new URL(here).pathname.length).replace(/index\.html$/, '')
  if (path === 'computer/') return `${here}all/unbound.html${u.search}${u.hash}`
  if (path === 'home/' && !u.searchParams.has('draft')) { u.searchParams.set('draft', ''); return u.href.replace('draft=', 'draft') }
  return null
}
for (const kind of ['click', 'auxclick']) addEventListener(kind, e => { const a = e.target.closest?.('a[href]'), to = a && !a.getAttribute('href').startsWith('#') && kept(a.href); if (to) a.href = to }, true)

export const sheet = href => new Promise((ok, no) => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href, onload: ok, onerror: () => no(new Error('no ' + href)) })))
/** The place of a piece that is not there yet: its title, its sentence, and that it is being made. */
export const waiting = (root, title, text) => { root.className = 'draft-waiting'; root.innerHTML = `<div><h2>${title}</h2><p>${text}</p><p class="draft-making">${words.making}</p></div>` }

export async function tag() {
  await sheet(here + 'all/draft.css')
  const a = Object.assign(document.createElement('a'), { className: 'draft-tag', href: here, innerHTML: `<b>${words.tag}</b><span>${words.all}</span>` }); document.body.append(a)
}

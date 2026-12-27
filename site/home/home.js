// LilyFrame's first page: one section after the other, each in its own folder. The words of the frame (bar, door, footer) are here.
import { perf } from '../computer/perf/perf.js'
import { HEIGHTS } from './heights.js'
const $ = s => document.querySelector(s), lang = document.documentElement.lang, LANGUAGES = { en: 'English', fr: 'Français' }
const t = {
  en: {
    learn: 'Learn', attempt: 'Try it', games: 'Games', weight: 'What it weighs', reference: 'Reference', studio: 'Studio', unbound: 'Unbound', enterprise: 'Enterprise', compare: 'Compare', site: 'The site', beside: 'Beside it', menu: 'Menu', language: 'Language', stage: 'experimental', stageNote: 'LilyFrame still changes from one version to the next.',
    door: { title: 'You already have an app?', text: 'Electron, Tauri, WebView2 or CEF: Unbound takes the app you have and draws its windows with LilyFrame. Your JavaScript stays as it is.', go: 'See Unbound', picture: 'An old computer on a wooden pier, at night. A web page is open on its screen and lights the water.' },
    foot: { say: 'Interfaces in HTML and CSS, in your own programs.', by: 'Created by Alexandre Taillet', learn: ['Learn', ['The course', 'The guides', 'The reference']], around: ['Around it', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['The project', ['The measures', 'Enterprise', 'The licence', 'Where I stand on AI']], licence: 'LilyFrame’s source will be available to read. The licence terms will be published with the first release.', made: 'This site is made with Froglet and LilyFrame.' },
  },
  fr: {
    learn: 'Apprendre', attempt: 'Essayer', games: 'Jeux', weight: 'Ce que ça pèse', reference: 'Référence', studio: 'Studio', unbound: 'Unbound', enterprise: 'Entreprises', compare: 'Comparer', site: 'Le site', beside: 'À côté', menu: 'Menu', language: 'Langue', stage: 'expérimental', stageNote: 'LilyFrame change encore d’une version à l’autre.',
    door: { title: 'Vous avez déjà une application ?', text: 'Electron, Tauri, WebView2 ou CEF : Unbound reprend votre application et dessine ses fenêtres avec LilyFrame. Votre JavaScript reste tel quel.', go: 'Voir Unbound', picture: 'Un vieil ordinateur sur un ponton en bois, la nuit. Une page web est ouverte sur son écran et éclaire l’eau.' },
    foot: { say: 'Des interfaces en HTML et CSS, dans vos programmes.', by: 'Créé par Alexandre Taillet', learn: ['Apprendre', ['Le cours', 'Les guides', 'La référence']], around: ['Autour', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['Le projet', ['Les mesures', 'Entreprises', 'La licence', 'Mon rapport à l’IA']], licence: 'Le code source de LilyFrame sera consultable. Les conditions de licence seront publiées avec la première version.', made: 'Ce site est fait avec Froglet et LilyFrame.' },
  },
}[lang]
// Whether the documentation is built beside this folder (../site). Until it is, the page has no link to it: the bar and the footer
// say what one can do here, and Enterprise writes to us.
const DOCS = false
document.documentElement.classList.toggle('no-docs', !DOCS)
const LOGO = '<svg viewBox="0 0 20 20" width="30" height="30" aria-hidden="true"><path fill="#4FB36B" d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg>', learn = DOCS ? `../site/${lang}/learn/index.html` : '#start', firms = DOCS ? `../site/${lang}/enterprise.html` : `../enterprise/?lang=${lang}`, to = { [t.foot.learn[1][2]]: `../site/${lang}/reference/index.html`, [t.foot.learn[1][0]]: learn, [t.foot.learn[1][1]]: `../site/${lang}/guides/index.html`, [t.foot.around[1][0]]: '#studio', [t.foot.around[1][1]]: `../computer/page/?lang=${lang}`, [t.foot.around[1][2]]: `/${lang}/index.html`, [t.foot.project[1][0]]: `../site/${lang}/measures.html`, [t.foot.project[1][1]]: firms, [t.foot.project[1][2]]: `../site/${lang}/licence.html`, [t.foot.project[1][3]]: `/${lang}/ai.html` }

// ---- the bar
$('.site-bar').innerHTML = `<a class="logo" href="#pond">${LOGO}LilyFrame<span class="version-badge" title="${t.stageNote}"><b>0.1.0</b>${t.stage}</span></a><button class="menu" type="button" aria-expanded="false" aria-controls="menu">${t.menu}</button><div class="panel" id="menu"><nav aria-label="${t.site}">${DOCS ? `<a href="${learn}">${t.learn}</a><a href="../site/${lang}/reference/index.html">${t.reference}</a>` : `<a href="#start">${t.attempt}</a>`}<a href="../games/?lang=${lang}">${t.games}</a><a class="firms" href="${firms}">${t.enterprise}</a><a href="../nano/?lang=${lang}">Nano</a><a href="../compare/?lang=${lang}">${t.compare}</a></nav>
<nav class="beside" aria-label="${t.beside}"><a href="../computer/page/?lang=${lang}">${t.unbound}</a><a href="../scalpel/?lang=${lang}">Scalpel</a></nav><label class="language"><span>${t.language}</span><select>${Object.entries(LANGUAGES).map(([k, n]) => `<option value="${k}" lang="${k}"${k === lang ? ' selected' : ''}>${n}</option>`).join('')}</select></label></div>`
$('.site-bar select').addEventListener('change', e => { const u = new URL(location.href); u.searchParams.set('lang', e.target.value); location.href = u.href })
// the menu of narrow screens
const bar = $('.site-bar'), menu = $('.site-bar .menu'), open = on => { bar.classList.toggle('open', on); menu.setAttribute('aria-expanded', on) }
menu.addEventListener('click', () => open(!bar.classList.contains('open')))
bar.addEventListener('click', e => e.target.closest('.panel a') && open(false))
addEventListener('pointerdown', e => bar.contains(e.target) || open(false))
addEventListener('keydown', e => { if (e.key === 'Escape' && bar.classList.contains('open')) { open(false); menu.focus() } })
const follow = () => $('.site-bar').classList.toggle('follows', scrollY > 24); addEventListener('scroll', follow, { passive: true }); follow()

// ---- the door to Unbound, the first page, the footer
$('#unbound').innerHTML = `<img src="door.webp" width="1760" height="900" alt="${t.door.picture}" loading="lazy" decoding="async"><div><h2>${t.door.title}</h2><p>${t.door.text}</p><p class="links"><a href="../computer/page/?lang=${lang}">${t.door.go}</a></p></div>`
const there = n => DOCS || /^(#|\.\.\/(computer|enterprise))/.test(to[n] ?? '')
if (!DOCS) { t.foot.learn[1] = [t.attempt, t.weight]; to[t.attempt] = '#start'; to[t.weight] = '#weights' }
const list = ([title, items]) => `<div><h3>${title}</h3><ul>${items.filter(there).map(n => `<li><a href="${to[n]}">${n}</a></li>`).join('')}</ul></div>`
$('.site-foot').innerHTML = `<div class="rows"><div><div class="logo">${LOGO}LilyFrame</div><p>${t.foot.say}</p><p class="by">${t.foot.by}</p></div>${[t.foot.learn, t.foot.around, t.foot.project].map(list).join('')}</div><p class="last"><span>© 2026 Alexandre Taillet</span><span>${t.foot.licence}</span><span>${t.foot.made}</span></p>`

// ---- the sections. The pond begins alone. Each of the others comes when one is less than two windows away from it: one at a time, the nearest
// first, between two movements of the page. Until then its place is kept (heights.js), so nothing jumps when it comes
const WHERE = { weights: 'weights/weights', compile: 'sections/compile/compile', race: 'sections/race/race', froglet: 'sections/froglet/froglet', game: 'sections/game/pc/trial-all/game', embed: 'sections/embed/live/embed', ai: 'sections/ai/ai', studio: 'sections/studio/studio', start: 'start' }
const page = window.page = {}, coming = {}, wanted = new Set(), wait = ms => new Promise(ok => setTimeout(ok, ms)), rest = () => new Promise(ok => window.requestIdleCallback ? requestIdleCallback(ok, { timeout: 400 }) : setTimeout(ok, 30))
// A file can get lost on the way: it is asked for twice more before the section gives up. (An address that failed is remembered by the
// browser as a failed module, so a second try of a script has an address of its own.)
const again = async f => { for (let i = 0; ; i++) try { return await f(i) } catch (e) { if (i > 1) throw e; await wait(500 + i * 1500) } }
const sheet = href => again(() => new Promise((ok, no) => { const l = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL(href, import.meta.url).href, onload: ok, onerror: () => { l.remove(); no(Error('no ' + href)) } }); document.head.append(l) })), script = href => again(i => import(href + (i ? '?' + i : '')))
// ?draft keeps the links inside the work under way (all/draft.js)
if (new URLSearchParams(location.search).has('draft')) { import('../all/draft.js').then(d => d.tag()); $('.site-bar nav a').href = '../all/docs.html'; for (const a of document.querySelectorAll('.site-foot ul a[href="#"]')) if (a.closest('div').querySelector('h3').textContent === t.foot.learn[0]) a.href = '../all/docs.html' }
let moved = 0; addEventListener('scroll', () => { moved = performance.now() }, { passive: true })

/** How tall a section will be at this width: between the two widths that were measured. */
const tall = id => { if (id === 'weights' && innerWidth > 860) return Math.max(640, Math.min(innerHeight - 62, 900)); const l = HEIGHTS[lang][id] ?? [], W = HEIGHTS.widths, w = innerWidth, i = W.findIndex(v => v >= w); return i < 0 ? l.at(-1) : !i ? l[0] : Math.round(l[i - 1] + (l[i] - l[i - 1]) * (w - W[i - 1]) / (W[i] - W[i - 1])) }
const keep = () => { for (const id in WHERE) if (!page[id]) $('#' + id).style.minHeight = (tall(id) ?? 900) + 'px' }; keep(); addEventListener('resize', keep)

/** Brings a section, once: its files, then, when the page is quiet, the section itself. One that cannot start leaves the rest of the page alone. */
const bring = id => coming[id] ??= (async () => {
  const root = $('#' + id), at = `./${WHERE[id]}`
  try {
    const [m] = await Promise.all([script(at + '.js'), sheet(at + '.css')]); if (distance(id) > innerHeight && id !== 'game') await rest()
    page[id] = await m[id](root, { lang }) ?? {}; root.style.minHeight = ''; turn()
  } catch (e) { root.hidden = true; console.warn(`${id}: not shown,`, e) }
})()
let busy = false; const distance = id => { const r = $('#' + id).getBoundingClientRect(); return Math.max(0, r.top - innerHeight, -r.bottom) }
async function next() { if (busy) return; busy = true; while (wanted.size) { const id = [...wanted].sort((a, b) => distance(a) - distance(b))[0]; wanted.delete(id); await bring(id) } busy = false }
page.bring = bring // (for the tests)

// Let the game start as soon as its canvas enters the window. Its own observer
// pauses it out of view. Other scenes still share a single turn.
const shown = new Map(), far = new Set(), sections = [...document.querySelectorAll('main>section')], idOf = e => e.id; let active = null
function turn() {
  const best = sections.reduce((a, e) => (shown.get(e) ?? 0) > (shown.get(a) ?? 0) ? e : a, sections[0])
  for (const e of sections) { const s = page[e.id], on = (e === best || e.id === 'game') && shown.get(e) > 0 && !document.hidden; if (s && s.runs !== on) { s.runs = on; s[on ? 'resume' : 'pause']?.() } } active = best
}
// Intersection ratios can stay at 1 when an empty placeholder grows into
// a full window. Compare the current visible heights together after layout.
let visibilityFrame = 0
const visibility = () => {
  if (visibilityFrame) return
  visibilityFrame = requestAnimationFrame(() => {
    visibilityFrame = 0
    for (const section of sections) {
      const r = section.getBoundingClientRect()
      shown.set(section, Math.max(0, Math.min(innerHeight, r.bottom) - Math.max(0, r.top)))
    }
    turn()
  })
}
const eye = new IntersectionObserver(visibility, { threshold: [0, .1, .25, .4, .55, .7, .85, 1] })
const sizes = new ResizeObserver(visibility)
for (const section of sections) { eye.observe(section); sizes.observe(section) }
// Keep the interactive DOM (including unsaved text), release expensive decorative layers far away.
const away = new IntersectionObserver(entries => {
  for (const {target: e, isIntersecting: near} of entries) {
    if (far.has(e) !== near) continue
    near ? far.delete(e) : far.add(e)
    e.classList.toggle('far-away', !near)
    page[e.id]?.[near ? 'back' : 'free']?.()
  }
}, { rootMargin: '170% 0px' })
away.observe($('#pond'))
document.addEventListener('visibilitychange', turn)

// ---- it begins. An address that names a section goes to it first
const aim = document.getElementById(location.hash.slice(1)); if (aim) aim.scrollIntoView()
// Start the game module in parallel, even while the pond is appearing.
// The stage's own observer decides when to allocate the WebGL buffers.
const earlyGame = new IntersectionObserver(events => {
  if (!events.some(e => e.isIntersecting)) return
  earlyGame.disconnect(); bring('game')
}, { rootMargin: '1800px 0px' }) // two screens ahead: not with the first view
earlyGame.observe($('#game'))
page.pond = await script('./pond/pond.js').then(m => m.pond($('#pond'), { lang, learn: '#start' })).catch(e => { $('#pond').hidden = true; console.warn('pond: not shown,', e) }); window.scene = page.pond; visibility()
if (!aim) await page.pond?.ready?.catch(e => console.warn('pond: a window is missing,', e)); await rest()
for (const id in WHERE) { const e = $('#' + id); away.observe(e); if (id !== 'game') perf.near(e, () => { wanted.add(id); next() }, '1100px 0px') }
if (aim && WHERE[aim.id]) { await bring(aim.id); if (performance.now() - moved > 300 || Math.abs(aim.getBoundingClientRect().top) < innerHeight) aim.scrollIntoView() }
page.ready = true

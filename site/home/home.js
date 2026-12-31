// LilyFrame's first page: one section after the other, each in its own folder. The words of the frame (door, footer) are here;
// the bar and the first screen are a Froglet app (top/).
import { perf } from '../computer/perf/perf.js'
import { HEIGHTS } from './heights.js'
import { keys } from './key.js'
import './depth/depth.js'
import '../design/rest/rest.js' // (with nobody there, what turns without end on the page stands still, as the first screen does)
import { names } from '../nav/names.js'
const $ = s => document.querySelector(s), lang = document.documentElement.lang
const t = {
  en: {
    attempt: 'Try it', weight: 'What it weighs',
    door: { title: 'You already have an app?', text: 'Electron, Tauri, WebView2 or CEF: Unbound takes the app you have and draws its windows with LilyFrame. Your JavaScript <b data-strong=leaf>stays as it is</b>.', go: 'See Unbound', picture: 'An old computer on a wooden pier, at night. A web page is open on its screen and lights the water.' },
    foot: { say: 'Interfaces in HTML and CSS, in your own programs.', by: 'Created by Alexandre Taillet', learn: ['Learn', ['The course', 'The guides', 'The reference']], around: ['Around it', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['The project', ['The measures', 'Enterprise', 'The licence', 'Where I stand on AI']], licence: 'LilyFrame, Unbound and Scalpel · AGPLv3, Community or Enterprise.', made: 'This site is made with Froglet and LilyFrame.' },
  },
  fr: {
    attempt: 'Essayer', weight: 'Ce que ça pèse',
    door: { title: 'Vous avez déjà une application ?', text: 'Electron, Tauri, WebView2 ou CEF : Unbound reprend votre application et dessine ses fenêtres avec LilyFrame. Votre JavaScript <b data-strong=leaf>reste tel quel</b>.', go: 'Voir Unbound', picture: 'Un vieil ordinateur sur un ponton en bois, la nuit. Une page web est ouverte sur son écran et éclaire l’eau.' },
    foot: { say: 'Des interfaces en HTML et CSS, dans vos programmes.', by: 'Créé par Alexandre Taillet', learn: ['Apprendre', ['Le cours', 'Les guides', 'La référence']], around: ['Autour', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['Le projet', ['Les mesures', 'Entreprises', 'La licence', 'Mon rapport à l’IA']], licence: 'LilyFrame, Unbound et Scalpel · AGPLv3, Community ou Enterprise.', made: 'Ce site est fait avec Froglet et LilyFrame.' },
  },
}[lang]
// Whether the documentation is built beside this folder (../site). Until it is, the page has no link to it: the bar and the footer
// say what one can do here, and Enterprise writes to us.
const DOCS = true
document.documentElement.classList.toggle('no-docs', !DOCS)
const LOGO = '<svg viewBox="0 0 20 20" width="30" height="30" aria-hidden="true"><path fill="#4FB36B" d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg>', learn = DOCS ? `../docs/${lang}/learn/index.html` : '#start', firms = DOCS ? `../docs/${lang}/enterprise.html` : `../enterprise/?lang=${lang}`, to = { [t.foot.learn[1][2]]: `../docs/${lang}/reference/index.html`, [t.foot.learn[1][0]]: learn, [t.foot.learn[1][1]]: `../docs/${lang}/guides/index.html`, [t.foot.around[1][0]]: '#studio', [t.foot.around[1][1]]: `../computer/page/?lang=${lang}`, [t.foot.around[1][2]]: `../froglet/?lang=${lang}`, [t.foot.project[1][0]]: `../docs/${lang}/measures.html`, [t.foot.project[1][1]]: firms, [t.foot.project[1][2]]: `../licence/?lang=${lang}`, [t.foot.project[1][3]]: `/${lang}/ai.html` }

// ---- the door to Unbound, the first page, the footer
$('#unbound').innerHTML = `<img src="${lang === 'fr' ? 'door-fr' : 'door'}.webp" width="1760" height="900" alt="${t.door.picture}" loading="lazy" decoding="async"><div><h2>${t.door.title}</h2><p>${t.door.text}</p><p class="links"><a href="../computer/page/?lang=${lang}">${t.door.go}</a></p></div>`; keys($('#unbound'))
// (the letter about AI has no page yet: its name comes back with it. Enterprise is the page of this site, the one that the bar opens)
to[t.foot.project[1][1]] = `../enterprise/?lang=${lang}`
const LETTER = false, there = n => (DOCS || /^(#|\.\.\/(computer|enterprise|licence|froglet))/.test(to[n] ?? '')) && (LETTER || !/\/ai\.html$/.test(to[n]))
if (!DOCS) { t.foot.learn[1] = [t.attempt, t.weight]; to[t.attempt] = '#start'; to[t.weight] = '#weights' }
const list = ([title, items]) => `<div><h3>${title}</h3><ul>${items.filter(there).map(n => `<li><a href="${to[n]}">${n}</a></li>`).join('')}</ul></div>`
$('.site-foot').innerHTML = `<div class="rows"><div><div class="logo">${LOGO}LilyFrame</div><p>${t.foot.say}</p><p class="by">${t.foot.by}</p></div>${[t.foot.learn, t.foot.around, t.foot.project].map(list).join('')}</div><p class="last"><span>© 2026 Alexandre Taillet</span><span>${t.foot.licence}</span><span>${t.foot.made}</span></p>`
names(lang)

// ---- the sections. The pond begins alone. Each of the others comes when one is less than two windows away from it: one at a time, the nearest
// first, between two movements of the page. Until then its place is kept (heights.js), so nothing jumps when it comes
const WHERE = { same: 'sections/same/same', weights: 'weights/weights', css: 'sections/css/css', compile: 'sections/compile/compile', race: 'sections/race/race', made: 'sections/made/made', embed: 'sections/embed/live/embed', ai: 'sections/ai/ai', studio: 'sections/studio/studio', multi: 'sections/multi/multi', help: 'sections/help/help', start: 'start' }
const page = window.page = {}, coming = {}, wanted = new Set(), wait = ms => new Promise(ok => setTimeout(ok, ms)), rest = () => new Promise(ok => window.requestIdleCallback ? requestIdleCallback(ok, { timeout: 400 }) : setTimeout(ok, 30))
// A file can get lost on the way: it is asked for twice more before the section gives up. (An address that failed is remembered by the
// browser as a failed module, so a second try of a script has an address of its own.)
const again = async f => { for (let i = 0; ; i++) try { return await f(i) } catch (e) { if (i > 1) throw e; await wait(500 + i * 1500) } }
const sheet = href => again(() => new Promise((ok, no) => { const l = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL(href, import.meta.url).href, onload: ok, onerror: () => { l.remove(); no(Error('no ' + href)) } }); document.head.append(l) })), script = href => again(i => import(href + (i ? '?' + i : '')))
// ?draft keeps the links inside the work under way (all/draft.js)
if (new URLSearchParams(location.search).has('draft')) { import('../all/draft.js').then(d => d.tag()); for (const a of document.querySelectorAll('.site-foot ul a[href="#"]')) if (a.closest('div').querySelector('h3').textContent === t.foot.learn[0]) a.href = '../all/docs.html' }
let moved = 0; addEventListener('scroll', () => { moved = performance.now() }, { passive: true })

/** How tall a section will be at this width: between the two widths that were measured. */
const tall = id => { if (id === 'weights' && innerWidth > 860) return Math.max(640, Math.min(innerHeight - 62, 900)); const l = HEIGHTS[lang][id] ?? [], W = HEIGHTS.widths, w = innerWidth, i = W.findIndex(v => v >= w); return i < 0 ? l.at(-1) : !i ? l[0] : Math.round(l[i - 1] + (l[i] - l[i - 1]) * (w - W[i - 1]) / (W[i] - W[i - 1])) }
const keep = () => { for (const id in WHERE) if (!page[id]) $('#' + id).style.minHeight = (tall(id) ?? 900) + 'px' }; keep(); addEventListener('resize', keep)
// A page that is loaded again goes back to where one was. The browser would do it before the places are kept, and Safari then ends at the foot of
// the page: so it is done here, once the page is as tall as it will be.
history.scrollRestoration = 'manual'
const PLACE = 'lilyframe-home-place', back = (() => { try { const y = +sessionStorage.getItem(PLACE); return ['reload', 'back_forward'].includes(performance.getEntriesByType('navigation')[0]?.type) ? y : 0 } catch { return 0 } })()
addEventListener('pagehide', () => { try { sessionStorage.setItem(PLACE, Math.round(scrollY)) } catch {} })
if (back > 0) scrollTo({ top: back, behavior: 'instant' })

/** Brings a section, once: its files, then, when the page is quiet, the section itself. One that cannot start leaves the rest of the page alone. */
const bring = id => coming[id] ??= (async () => {
  const root = $('#' + id), at = `./${WHERE[id]}`
  try {
    const [m] = await Promise.all([script(at + '.js'), sheet(at + '.css')]); if (distance(id) > innerHeight) await rest()
    page[id] = await m[id](root, { lang }) ?? {}; root.style.minHeight = ''; keys(root); turn()
  } catch (e) { root.hidden = true; console.warn(`${id}: not shown,`, e) }
})()
let busy = false; const distance = id => { const r = $('#' + id).getBoundingClientRect(); return Math.max(0, r.top - innerHeight, -r.bottom) }
async function next() { if (busy) return; busy = true; while (wanted.size) { const id = [...wanted].sort((a, b) => distance(a) - distance(b))[0]; wanted.delete(id); await bring(id) } busy = false }
page.bring = bring // (for the tests)

// The moving sections share a single turn: the one that shows the most.
const shown = new Map(), far = new Set(), sections = [...document.querySelectorAll('main>section')], idOf = e => e.id; let active = null
function turn() {
  const best = sections.reduce((a, e) => (shown.get(e) ?? 0) > (shown.get(a) ?? 0) ? e : a, sections[0])
  for (const e of sections) { const s = page[e.id], on = e === best && shown.get(e) > 0 && !document.hidden; if (s && s.runs !== on) { s.runs = on; s[on ? 'resume' : 'pause']?.() } } active = best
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
const aim = back > 0 ? null : document.getElementById(location.hash.slice(1)); if (aim) aim.scrollIntoView()
// (the machine is measured first, alone: twelve pictures. What it can do decides how the first screen begins, and how the sections below are drawn)
for (const t0 = performance.now(); perf.why === 'the beginning' && performance.now() - t0 < 900 && !document.hidden;) await new Promise(r => requestAnimationFrame(r))
// A link to the editor should not wait for the full illustration above it.
if (aim?.id === 'start') void bring('start')
page.pond = await script('./top/top.js').then(() => ({})).catch(e => { console.warn('top: the first screen stays still,', e); return {} }); visibility()
await rest()
for (const id in WHERE) { const e = $('#' + id); away.observe(e); perf.near(e, () => { wanted.add(id); next() }, '1100px 0px') }
if (aim && WHERE[aim.id]) { await bring(aim.id); if (performance.now() - moved > 300 || Math.abs(aim.getBoundingClientRect().top) < innerHeight) aim.scrollIntoView() }
page.ready = true

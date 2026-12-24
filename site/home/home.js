// LilyFrame's first page: one section after the other, each in its own folder. The words of the frame (bar, door, footer) are here.
import { start } from './start.js'
const $ = s => document.querySelector(s), lang = document.documentElement.lang, LANGUAGES = { en: 'English', fr: 'Français' }
const t = {
  en: {
    learn: 'Learn', reference: 'Reference', examples: 'Examples', studio: 'Studio', unbound: 'Unbound', enterprise: 'Enterprise', site: 'The site', beside: 'Beside it', menu: 'Menu', language: 'Language', stage: 'experimental', stageNote: 'LilyFrame still changes from one version to the next.',
    water: 'To choose', lit: 'Reflections and stems', calm: 'Calm water',
    door: { title: 'You already have an app?', text: 'Electron, Tauri, WebView2 or CEF: Unbound takes the app you have and draws its windows with LilyFrame. Your JavaScript stays as it is.', go: 'See Unbound', picture: 'An old computer on a wooden pier, at night. A web page is open on its screen and lights the water.' },
    foot: { say: 'Interfaces in HTML and CSS, in your own programs.', by: 'Created by Alexandre Taillet', learn: ['Learn', ['The course', 'The guides', 'The examples', 'The reference']], around: ['Around it', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['The project', ['The measures', 'Enterprise', 'The licence', 'Where I stand on AI']], licence: 'LilyFrame and Unbound · AGPLv3, Community or Enterprise.', made: 'This site is made with Froglet and LilyFrame.' },
  },
  fr: {
    learn: 'Apprendre', reference: 'Référence', examples: 'Exemples', studio: 'Studio', unbound: 'Unbound', enterprise: 'Entreprises', site: 'Le site', beside: 'À côté', menu: 'Menu', language: 'Langue', stage: 'expérimental', stageNote: 'LilyFrame change encore d’une version à l’autre.',
    water: 'Pour choisir', lit: 'Reflets et tiges', calm: 'Eau calme',
    door: { title: 'Vous avez déjà une application ?', text: 'Electron, Tauri, WebView2 ou CEF : Unbound reprend votre application et dessine ses fenêtres avec LilyFrame. Votre JavaScript reste tel quel.', go: 'Voir Unbound', picture: 'Un vieil ordinateur sur un ponton en bois, la nuit. Une page web est ouverte sur son écran et éclaire l’eau.' },
    foot: { say: 'Des interfaces en HTML et CSS, dans vos programmes.', by: 'Créé par Alexandre Taillet', learn: ['Apprendre', ['Le cours', 'Les guides', 'Les exemples', 'La référence']], around: ['Autour', ['LilyFrame Studio', 'Unbound', 'Froglet']], project: ['Le projet', ['Les mesures', 'Entreprises', 'La licence', 'Mon rapport à l’IA']], licence: 'LilyFrame et Unbound · AGPLv3, Community ou Enterprise.', made: 'Ce site est fait avec Froglet et LilyFrame.' },
  },
}[lang]
const LOGO = '<svg viewBox="0 0 20 20" width="30" height="30" aria-hidden="true"><path fill="#4FB36B" d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg>', to = { [t.foot.around[1][0]]: '#studio', [t.foot.around[1][1]]: `../computer/?lang=${lang}`, [t.foot.around[1][2]]: `/${lang}/index.html`, [t.foot.project[1][3]]: `/${lang}/ai.html` }

// ---- the bar
$('.site-bar').innerHTML = `<a class="logo" href="#pond">${LOGO}LilyFrame<span class="version-badge" title="${t.stageNote}"><b>0.1.0</b>${t.stage}</span></a><button class="menu" type="button" aria-expanded="false" aria-controls="menu">${t.menu}</button><div class="panel" id="menu"><nav aria-label="${t.site}"><a href="#">${t.learn}</a><a href="#">${t.reference}</a><a href="#">${t.examples}</a><a href="#studio">${t.studio}</a></nav>
<nav class="beside" aria-label="${t.beside}"><a href="../computer/?lang=${lang}">${t.unbound}</a><a class="firms" href="#">${t.enterprise}</a></nav><label class="language"><span>${t.language}</span><select>${Object.entries(LANGUAGES).map(([k, n]) => `<option value="${k}" lang="${k}"${k === lang ? ' selected' : ''}>${n}</option>`).join('')}</select></label></div>`
$('.site-bar select').addEventListener('change', e => { const u = new URL(location.href); u.searchParams.set('lang', e.target.value); location.href = u.href })
// the menu of narrow screens
const bar = $('.site-bar'), menu = $('.site-bar .menu'), open = on => { bar.classList.toggle('open', on); menu.setAttribute('aria-expanded', on) }
menu.addEventListener('click', () => open(!bar.classList.contains('open')))
bar.addEventListener('click', e => e.target.closest('.panel a') && open(false))
addEventListener('pointerdown', e => bar.contains(e.target) || open(false))
addEventListener('keydown', e => { if (e.key === 'Escape' && bar.classList.contains('open')) { open(false); menu.focus() } })
const follow = () => $('.site-bar').classList.toggle('follows', scrollY > 24); addEventListener('scroll', follow, { passive: true }); follow()

// ---- the door to Unbound, the first page, the footer
$('#unbound').innerHTML = `<img src="door.jpg" width="1760" height="900" alt="${t.door.picture}" loading="lazy"><div><h2>${t.door.title}</h2><p>${t.door.text}</p><p class="links"><a href="../computer/?lang=${lang}">${t.door.go}</a></p></div>`
start($('#start'), { lang })
const list = ([title, items]) => `<div><h3>${title}</h3><ul>${items.map(n => `<li><a href="${to[n] ?? '#'}">${n}</a></li>`).join('')}</ul></div>`
$('.site-foot').innerHTML = `<div class="rows"><div><div class="logo">${LOGO}LilyFrame</div><p>${t.foot.say}</p><p class="by">${t.foot.by}</p></div>${[t.foot.learn, t.foot.around, t.foot.project].map(list).join('')}</div><p class="last"><span>© 2026 Alexandre Taillet</span><span>${t.foot.licence}</span><span>${t.foot.made}</span></p>`

// ---- the sections. The first one begins alone; the others follow once it is quiet. One that cannot start leaves the rest of the page alone
const put = async (id, load) => { const root = $('#' + id); try { root.hidden = false; return await load(root) } catch (e) { root.hidden = true; console.warn(`${id}: not shown,`, e) } }
// ?draft shows the work under way: each section is taken from its folder of work when it loads there, from the live one otherwise. Its links stay in the draft (all/draft.js)
const draft = new URLSearchParams(location.search).has('draft')
if (draft) { import('../all/draft.js').then(d => d.tag()); $('.site-bar nav a').href = '../all/docs.html'; for (const a of document.querySelectorAll('.site-foot ul a[href="#"]')) if (a.closest('div').querySelector('h3').textContent === t.foot.learn[0]) a.href = '../all/docs.html' }
const DRAFT = { embed: './sections/embed/next/', game: './sections/game/pc/trial-all/', ai: './sections/ai/next/', froglet: './sections/froglet/next/' }
const sheetOf = href => new Promise((ok, no) => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL(href, import.meta.url).href, onload: ok, onerror: no })))
const section = async (id, live, css) => { if (draft && DRAFT[id]) try { const m = await import(`${DRAFT[id]}${id}.js`); await sheetOf(`${DRAFT[id]}${id}.css`); return m[id] } catch (e) { console.warn(`${id}: no draft,`, e) } if (css) await sheetOf(css); return (await import(live))[id] }
const pause = ms => new Promise(ok => setTimeout(ok, ms)), quiet = () => new Promise(ok => window.requestIdleCallback ? requestIdleCallback(ok, { timeout: 700 }) : setTimeout(ok, 60))
const page = window.page = {}
page.pond = await put('pond', async r => (await import('./pond/pond.js')).pond(r, { lang })); window.scene = page.pond
if (!location.hash) await pause(1200)
let water = new URLSearchParams(location.search).get('water') === 'calm' ? 'calm' : 'lit'
page.weights = await put('weights', async r => (await import('./weights/weights.js')).weights(r, { lang, water })); await quiet()
if (page.weights) { // both waters stay until the owner has chosen
  const c = document.createElement('div'); c.className = 'choose-water'; c.setAttribute('role', 'radiogroup'); c.setAttribute('aria-label', t.water); c.innerHTML = `<span>${t.water}</span>${['lit', 'calm'].map(w => `<button type="button" role="radio" data-w="${w}" aria-checked="${w === water}">${t[w]}</button>`).join('')}`; $('#weights').append(c)
  c.addEventListener('click', e => { const w = e.target.dataset.w; if (!w) return; page.weights.wear(w); for (const b of c.querySelectorAll('button')) b.setAttribute('aria-checked', b.dataset.w === w) })
}
page.froglet = await put('froglet', async r => (await section('froglet', './sections/froglet/froglet.js'))(r, { lang })); await quiet()
page.game = await put('game', async r => (await section('game', './sections/game/game.js', './sections/game/game.css'))(r, { lang })); await quiet()
page.embed = await put('embed', async r => (await section('embed', './sections/embed/live/embed.js', './sections/embed/live/embed.css'))(r, { lang })); await quiet()
page.ai = await put('ai', async r => (await section('ai', './sections/ai/ai.js'))(r, { lang })); await quiet()
page.studio = await put('studio', async r => (await import('./sections/studio/studio.js')).studio(r, { lang }))
page.ready = true
if (location.hash) $(location.hash)?.scrollIntoView()

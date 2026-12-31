// The page about AI. The bar and the first screen are a Froglet app (app/, made by build.sh); the two sections under it are the home page's own,
// as they are there: an assistant that writes an app, and LilyFrame Studio.
import { nav } from '../nav/nav.js'
import { dress } from '../nav/social.js'
import { host } from '../home/host.js'

const lang = document.documentElement.lang
nav({ lang, here: 'ai' })
const markup = await fetch(new URL('app/markup.html', import.meta.url)), templates = document.createElement('div')
templates.hidden = true; templates.innerHTML = await markup.text(); document.body.append(templates)
await import('./app/main.js').catch(e => console.warn('the first screen: not shown,', e)) // (the still words of the page stay, and the sections come all the same)
dress(document.querySelector('header[data-nav]'), { lang })

const SECTIONS = { ai: './sections/ai/ai', studio: './sections/studio/studio' }
const come = id => { const root = document.getElementById(id); return root.come ??= host(root, SECTIONS[id], id, { lang }).then(() => root.classList.add('there')).catch(e => { root.hidden = true; console.warn(`${id}: not shown,`, e) }) }
const near = new IntersectionObserver(l => { for (const e of l) if (e.isIntersecting) { near.unobserve(e.target); come(e.target.id) } }, { rootMargin: '1100px 0px' })
for (const id in SECTIONS) near.observe(document.getElementById(id))
// an address that names a section goes to it, once it is as tall as it will be
const aim = location.hash.slice(1); if (aim in SECTIONS) { for (const id in SECTIONS) { await come(id); if (id === aim) break }; document.getElementById(aim).scrollIntoView() }

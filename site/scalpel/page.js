// The page of Scalpel. The bar and the first screen are a Froglet app (app/, made by build.sh); under it, Scalpel's own window, that one can use here.
import { nav } from '../nav/nav.js'
import { paint } from './photos.js'
import { scalpel, strings } from './scalpel.js'

const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en'
nav({ lang, here: 'scalpel' })
const markup = await fetch(new URL('app/markup.html', import.meta.url)), templates = document.createElement('div')
templates.hidden = true; templates.innerHTML = await markup.text(); document.body.append(templates)
await import('./app/main.js').catch(e => console.warn('the first screen: not shown,', e)) // (the still words of the page stay, and the tool comes all the same)
// the photos that the first screen opens are those of the chat under it
const album = document.querySelector('[data-pictures]'); if (album) paint(album, () => {})()

// under the first screen, the tool has words of its own
Object.assign(strings.en, { title: 'Look for the leak yourself.', lead: 'This is Scalpel’s own window, beside the chat it measures. Mark a moment, open the photos, close them: it tells you what has not been given back, and where it is.' })
Object.assign(strings.fr, { title: 'Cherchez la fuite vous-même.', lead: 'C’est la vraie fenêtre de Scalpel, à côté de la messagerie qu’il mesure. Posez un repère, ouvrez les photos, fermez-les : il vous dit ce qui n’a pas été rendu, et où.' })
scalpel(document.getElementById('try'), { lang })
if (location.hash === '#try') document.getElementById('try').scrollIntoView()

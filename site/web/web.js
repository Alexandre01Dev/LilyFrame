// LilyFrame Web: the same project as an app and as a page. The app shown is a real one, written in Froglet and compiled by frog (app/).
import { bar } from '../home/bar.js'
import { edge } from '../design/edge/edge.js'
import { more } from './more.js'
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', main = document.querySelector('main')
const t = {
  en: { page: 'LilyFrame Web', title: 'The same app, in the browser too.', lead: 'You write one project. LilyFrame makes an app of it, which it draws itself, or a web page, which your visitor’s browser draws.', code: 'See the code', size: 'Compare the sizes', app: 'As an app, LilyFrame draws it', web: 'On the web, the browser draws it', address: 'your-site.com', name: 'Counter', pick: 'The same app, in a window and in a browser', note: 'A real Froglet app, compiled for the web: the counter we weighed below, dressed for this page. Here your browser draws both sides, only the frame changes.' },
  fr: { page: 'LilyFrame Web', title: 'La même app, aussi dans le navigateur.', lead: 'Vous écrivez un seul projet. LilyFrame en fait une app, qu’il dessine lui-même, ou une page web, que le navigateur de votre visiteur dessine.', code: 'Voir le code', size: 'Comparer les tailles', app: 'En app, LilyFrame la dessine', web: 'Sur le web, le navigateur la dessine', address: 'votre-site.fr', name: 'Compteur', pick: 'La même app, dans une fenêtre et dans un navigateur', note: 'Une vraie app en Froglet, compilée pour le web : le compteur pesé plus bas, habillé pour cette page. Ici, votre navigateur dessine les deux côtés, seul le cadre change.' },
}[lang]
document.title = t.page; bar(document.querySelector('.site-bar'), document.querySelector('.site-foot'), { lang, here: 'web' }); main.className = 'web'
main.innerHTML = `<section class="web-top"><div><h1>${t.title}</h1><p class="lead">${t.lead}</p><p class="ways"><a class="button main" href="#code">${t.code}</a><a class="link" href="#size">${t.size}</a></p></div>
<figure><div class="split web-both" style="--cut:50%"><div class="before" aria-labelledby="as-app"><div class="web-window"><p><i></i><i></i><i></i>${t.name}</p></div></div><div class="after" aria-labelledby="as-page"><div class="web-browser"><p class="tab">${t.name}</p><p class="field"><span>${t.address}</span></p></div></div><iframe src="app/?lang=${lang}" title="${t.name}"></iframe><input class="slide" type="range" min="0" max="100" value="50" aria-label="${t.pick}"><div class="edge" aria-hidden="true"><i></i></div></div>
<p class="ages"><span id="as-app">${t.app}</span><span id="as-page">${t.web}</span></p><figcaption>${t.note}</figcaption></figure></section>`
edge(main.querySelector('.split')); more(main, { lang, calm: matchMedia('(prefers-reduced-motion: reduce)').matches })

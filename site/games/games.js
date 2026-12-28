// The game to play (games/play/): the small game of the home page, then the engines. The page that presents LilyFrame for games is design/gaming/.
import { nav } from '../nav/nav.js'
import { host } from '../home/host.js'
import { MAIL, mail } from '../enterprise/words.js'
import { strings } from './words.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main')
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
nav({ lang, here: 'games', root: document.documentElement.dataset.root })
main.innerHTML = `<h1 class="aloud">${t.title}</h1><section id="game"></section>
<section class="where"><h2>${t.where}</h2><div><dl>${t.rows.map(([a, b]) => `<div><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl><p>${t.write} <a href="${mail(t.subject)}">${MAIL}</a></p></div></section>`
host(main.querySelector('#game'), './sections/game/pc/trial-all/game', 'game', { lang }).catch(e => { main.querySelector('#game').hidden = true; console.warn('game: not shown,', e) })

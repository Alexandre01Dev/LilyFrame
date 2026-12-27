// LilyFrame for games: the small game of the home page, then the engines.
import { bar } from '../home/bar.js'
import { host } from '../home/host.js'
import { MAIL, mail } from '../enterprise/words.js'
import { strings } from './words.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main')
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
bar(document.querySelector('.site-bar'), document.querySelector('.site-foot'), { lang, here: 'games' })
main.innerHTML = `<h1 class="aloud">${t.title}</h1><section id="game"></section>
<section class="where"><h2>${t.where}</h2><div><dl>${t.rows.map(([a, b]) => `<div><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl><p>${t.write} <a href="${mail(t.subject)}">${MAIL}</a></p></div></section>`
host(main.querySelector('#game'), './sections/game/pc/trial-all/game', 'game', { lang }).catch(e => { main.querySelector('#game').hidden = true; console.warn('game: not shown,', e) })

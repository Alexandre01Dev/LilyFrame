// The page of Unbound: its words, and the browser that runs on the screen of the machine.
import { computer } from './computer.js'
import { browser } from '../unbound/embed.js'
import { strings } from './strings.js'

const $ = s => document.querySelector(s), query = new URLSearchParams(location.search), lang = query.get('lang') === 'fr' ? 'fr' : 'en', t = strings[lang], screen = $('#screen'), other = $('.other')
document.documentElement.lang = lang
$('h1').textContent = t.title; $('.sentence').textContent = t.sentence; $('.state').textContent = t.state; $('.note').textContent = t.note; screen.title = t.frame; $('.logo').setAttribute('aria-label', t.home)
other.textContent = t.other; other.lang = lang === 'fr' ? 'en' : 'fr'; query.set('lang', other.lang); other.href = '?' + query

const unbound = browser(screen, { lang }) // (compiled from its Froglet sources, in the language of this page)
window.pc = computer({ canvas: $('#night'), screen, place: $('.machine'), lang, drawn: unbound.ready, tape: query.has('vhs') ? 1 : 0 })

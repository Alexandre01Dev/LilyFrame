// The page of Unbound: its words, and the browser that runs on the screen of the machine.
import { machine } from './machine.js'
import { strings } from './strings.js'

const $ = s => document.querySelector(s), query = new URLSearchParams(location.search), lang = query.get('lang') === 'fr' ? 'fr' : 'en', t = strings[lang], other = $('.other')
$('h1').textContent = t.title; $('.sentence').textContent = t.sentence; $('.state').textContent = t.state; $('.note').textContent = t.note; $('.machine img').alt = t.picture; $('.logo').setAttribute('aria-label', t.home); $('.logo').href = '../home/?lang=' + lang
other.textContent = t.other; other.lang = lang === 'fr' ? 'en' : 'fr'; query.set('lang', other.lang); other.href = '?' + query

// (an iPhone brings a small field nearer when one writes in it, and leaves the page so: here the whole machine stays in view)
if (/iPhone|iPod/.test(navigator.userAgent)) $('meta[name=viewport]').content += ',maximum-scale=1'

window.machine = machine($('.pond'), { lang, words: t })

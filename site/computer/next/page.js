// The page of Unbound: its words, its two buttons, and the browser that stands in the machine.
import { computer } from './computer.js'
import { browser } from '../../unbound/embed.js'
import { strings } from './strings.js'

const $ = s => document.querySelector(s), query = new URLSearchParams(location.search), lang = query.get('lang') === 'fr' ? 'fr' : 'en', t = strings[lang]
const frame = $('#screen'), enter = $('.enter'), leave = $('.leave'), other = $('.other')
document.documentElement.lang = lang
$('h1').textContent = t.title; $('.sentence').textContent = t.sentence; $('.state').textContent = t.state
enter.textContent = t.enter; leave.textContent = t.leave; frame.title = t.frame; $('.logo').setAttribute('aria-label', t.home)
other.textContent = t.other; other.lang = lang === 'fr' ? 'en' : 'fr'; query.set('lang', other.lang); other.href = '?' + query

// The living browser, compiled from its Froglet sources, in the language of this page. What it has open (a menu, the relief, all the pages at once) takes the first Escape.
const unbound = browser(frame, { lang })
const pc = window.pc = computer({
  canvas: $('#night'), screen: frame, words: $('#words'), lang, drawn: unbound.ready, tape: query.has('vhs') ? 1 : 0,
  keeps: e => e.defaultPrevented || unbound.busy,
  onGo(to) { leave.hidden = !to },
  onOut() { if (document.activeElement === document.body) enter.focus({ preventScroll: true }) },
})
enter.addEventListener('click', pc.enter); leave.addEventListener('click', pc.leave)
enter.addEventListener('pointerenter', () => pc.lean(true)); enter.addEventListener('pointerleave', () => pc.lean(false))

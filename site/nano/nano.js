// LilyFrame Nano, in three scenes: a thermostat one turns, drawn by the chip's own program; the way of its picture, from the computer to the
// board; one house on three sizes of screen.
import { nav } from '../nav/nav.js'
import { MAIL, mail } from '../enterprise/words.js'
import { chip } from './chip.js'
import { house } from './house.js'
import { strings } from './words.js'
import { thing } from './thing.js'
import { travel } from './travel.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
nav({ lang, here: 'nano' })
main.innerHTML = `<section class="top"><div class="words"><h1>${t.title}</h1><p class="badge">${t.stage}</p><p class="lead">${t.lead}</p>
  <dl class="facts">${t.facts.map(([a, b]) => `<div><dd>${a}</dd><dt>${b}</dt></div>`).join('')}<div><dd class="sent"></dd><dt>${t.sent}</dt></div></dl><p class="true">${t.true} <button type="button" class="again">${t.again}</button></p></div><div class="show"></div></section>
<section class="drawn"><div class="say"><h2>${t.drawn.title}</h2><p>${t.drawn.text}</p></div><div class="show"></div><p class="proof">${t.drawn.proof}</p></section>
<section class="sizes"><h2>${t.sizes.title}</h2><div class="show"></div><ul>${t.sizes.rows.map(([a, b, c]) => `<li><h3>${a}</h3><p>${b}</p><p class="state">${c}</p></li>`).join('')}</ul><p class="note">${t.house.note}</p></section>
<section class="next"><h2>${t.next.title}</h2><p>${t.next.text}</p><p class="write"><a href="${mail(t.next.subject)}">${MAIL}</a></p></section>`

const $ = s => main.querySelector(s), sent = $('.sent'), wide = () => innerWidth > 900, home = house($('.sizes .show'), { t, calm })
try {
  const own = thing($('.top .show'), { t, calm, chip: await chip(lang), changed: v => home.set(v), sent: n => { sent.textContent = t.bytes(n) },
    place: (W, H) => wide() ? { x: W * .725, foot: H - 58, c: Math.min((H - 150) / 392, W * .4 / 372, 1.5) } : { x: W / 2, foot: H - 26, c: Math.min((H - 44) / 392, (W - 20) / 372) } })
  $('.again').addEventListener('click', () => own.again())
  travel($('.drawn .show'), { t, lang, calm, chip: await chip(lang) })
} catch (e) { sent.textContent = t.failed; console.warn('nano:', e) }

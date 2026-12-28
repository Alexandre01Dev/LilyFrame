// LilyFrame for companies: a wind farm and the desk that runs it; four screens to try; how to write to us. Whoever comes here has seen the home page:
// nothing here says again what LilyFrame is. (Changing one screen of a program one has: embed/.)
import { nav } from '../nav/nav.js'
import { field } from './field/field.js'
import { screens } from './screens/screens.js'
import { MAIL, mail, strings } from './words.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main')
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
nav({ lang, here: 'enterprise' })

main.innerHTML = `<section class="field"><div class="words"><h1>${t.title}</h1><p class="lead">${t.lead}</p><p class="ways"><a class="first" href="${mail(t.show)}">${t.show}</a><a href="#lab">${t.try}</a></p></div></section>
<section class="four" id="lab"><h2>${t.lab}</h2><p class="about">${t.labText}</p></section>
<section class="partner" id="partner"><div><h2>${t.partner.title}</h2>${t.partner.text.map(p => `<p>${p}</p>`).join('')}<p class="ways"><a class="first" href="${mail(t.subject)}">${t.partner.write}</a><a href="${mail(t.subject)}">${MAIL}</a></p></div><div><h3>${t.partner.bring}</h3><ul>${t.partner.list.map(l => `<li>${l}</li>`).join('')}</ul></div><div class="licence"><h3>${t.licence.title}</h3><p>${t.licence.text}</p></div></section>`
// the wind farm and its desk
field(main.querySelector('.field'), { lang, calm, note: t.drawn })
// the four sectors, on one table
screens(main.querySelector('.four'), { lang, t, calm })

// LilyFrame for companies that want to replace a program: an office that wakes up and shows three cases, a program made in-house, an Electron app,
// a program one sells (pcs/), what a page takes in memory (memory/), how to write to us, then the other screens (screens/). Whoever comes here has
// seen the home page: nothing here says again what LilyFrame is.
// (Changing one screen of a program one has: embed/. The wind farm of field/ is no longer shown here.)
import { PAGES } from '../nav/pages.js'
import { nav } from '../nav/nav.js'
import { memory } from './memory/memory.js'
import { pcs } from './pcs/pcs.js'
import { screens } from './screens/screens.js'
import { MAIL, mail, strings } from './words.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main')
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
nav({ lang, here: 'enterprise' })

main.innerHTML = `<section class="pcs"><div class="words"><h1><span>${t.keep} <span class="turns">${t.cases.map(c => `<b>${c.keep}</b>`).join('')}</span></span> <span>${t.change[0]} <b>${t.change[1]}</b></span></h1><div class="leads">${t.cases.map(c => `<p class="lead">${c.lead}</p>`).join('')}</div><p class="ways"><a class="first" href="${mail(t.subject)}">${t.show}</a><a href="#memory">${t.see}</a></p></div></section>
<section class="memory" id="memory"><h2>${t.memory.title}</h2><p>${t.memory.text}</p><div class="show"></div><p class="note">${t.memory.note}</p></section>
<section class="partner" id="partner"><div><h2>${t.partner.title}</h2>${t.partner.text.map(p => `<p>${p}</p>`).join('')}<p class="ways"><a class="first" href="${mail(t.subject)}">${t.partner.write}</a><a href="${mail(t.subject)}">${MAIL}</a></p></div><div><h3>${t.partner.bring}</h3><ul>${t.partner.list.map(l => `<li>${l}</li>`).join('')}</ul></div><div class="licence"><h3>${t.licence.title}</h3><p>${t.licence.text}</p><p><a href="../docs/${lang}/licence.html">${t.licence.link}</a></p></div></section>
<section class="four" id="lab"><h2>${t.lab}</h2><p class="about">${t.labText}</p></section>
${PAGES.nano.ready ? `<section class="smaller"><p>${t.nano.text} <a href="../nano/?lang=${lang}">${t.nano.link}</a></p></section>` : ''}`
pcs(main.querySelector('.pcs'), { lang, calm, t })
memory(main.querySelector('.memory'), { t: t.memory, lang, calm })
// the other screens, one after the other on one table
screens(main.querySelector('.four'), { lang, t, calm })

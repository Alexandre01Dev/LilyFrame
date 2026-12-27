// LilyFrame for companies: one screen of a program, before and after, on the same data; four screens to try; how to write to us.
import { bar } from '../home/bar.js'
import { MAIL, mail, strings } from './words.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, s = t.till, main = document.querySelector('main')
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
bar(document.querySelector('.site-bar'), document.querySelector('.site-foot'), { lang, here: 'enterprise' })

const old = () => `<div class="old"><p class="name">${s.name}</p><table><thead><tr>${s.head.map(h => `<th scope="col">${h}</th>`).join('')}<th></th></tr></thead><tbody>${s.rows.map(([ref, name, n]) => `<tr data-ref="${ref}"><td>${ref}</td><td>${name.toUpperCase()}</td><td>${n}</td><td></td></tr>`).join('')}</tbody></table><button type="button" class="order">F5 ${s.order.toUpperCase()}</button></div>`
const fresh = () => `<div class="new"><p class="name">${s.title}</p><ul>${s.rows.map(([ref, name, n]) => `<li data-ref="${ref}"><span><b>${name}</b><small>${ref}</small></span><i style="--full:${Math.min(1, n / 60)}"></i><output>${n}</output><em></em></li>`).join('')}</ul><button type="button" class="order">${s.order}</button></div>`
main.innerHTML = `<section class="top"><div class="words"><h1>${t.title}</h1><p class="lead">${t.lead}</p><p class="state">${t.state}</p><p class="ways"><a class="first" href="${mail(t.show)}">${t.show}</a><a href="#lab">${t.try}</a></p></div>
<figure><div class="screen" style="--cut:46%" role="group" aria-label="${s.picture}">${old()}${fresh()}<div class="edge" aria-hidden="true"></div></div>
<div class="wipe"><span>${s.new}</span><input type="range" min="0" max="100" value="46" aria-label="${s.pick}" aria-valuetext="${s.pick}"><span>${s.old}</span></div><figcaption>${s.note}</figcaption></figure></section>
<section class="four" id="lab"><h2>${t.lab}</h2><p>${t.labText}</p><div class="lab" data-lab data-base="../"></div></section>
<section class="partner"><div><h2>${t.partner.title}</h2>${t.partner.text.map(p => `<p>${p}</p>`).join('')}<p class="write"><a href="${mail(t.subject)}">${MAIL}</a></p></div><div><h3>${t.partner.bring}</h3><ul>${t.partner.list.map(l => `<li>${l}</li>`).join('')}</ul><h3>${t.licence.title}</h3><p>${t.licence.text}</p></div></section>`

// the wipe: one screen, two ages; the same stock behind both
const screen = main.querySelector('.screen'), wipe = main.querySelector('.wipe input'), parts = [screen.querySelector('.old'), screen.querySelector('.new')]
const cut = () => { const v = +wipe.value; screen.style.setProperty('--cut', v + '%'); parts[0].inert = v < 30; parts[1].inert = v > 70; wipe.setAttribute('aria-valuetext', v < 30 ? s.new : v > 70 ? s.old : s.pick) }
wipe.addEventListener('input', cut)
let ordered = false
const show = () => { for (const [ref, , n] of s.rows) { const low = n < 10, say = low ? ordered ? s.ordered : s.low : s.ok; for (const e of screen.querySelectorAll(`[data-ref="${ref}"]`)) { e.lastElementChild.textContent = e.localName === 'tr' ? (low ? ordered ? '*' : '!' : '') : say; e.classList.toggle('low', low && !ordered); e.classList.toggle('sent', low && ordered) } } }
for (const b of screen.querySelectorAll('.order')) b.addEventListener('click', () => { ordered = !ordered; show() })
cut(); show()
// the four scenarios of the documentation, as they are
await import('../documentation/enterprise/page.js')

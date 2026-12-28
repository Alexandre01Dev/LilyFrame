// "In your software": one screen of a program, before and after, on the same stock; then a page inside a program, in the language one has.
// The second part is the section of the home page (home/sections/embed/live).
import { nav } from '../nav/nav.js'
import { embed } from '../home/sections/embed/live/embed.js'
import { mail, strings } from './words.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, s = t.till, main = document.querySelector('main')
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
nav({ lang, here: 'embed' })

const old = () => `<div class="old"><p class="name">${s.name}</p><table><thead><tr>${s.head.map(h => `<th scope="col">${h}</th>`).join('')}<th></th></tr></thead><tbody>${s.rows.map(([ref, name, n]) => `<tr data-ref="${ref}"><td>${ref}</td><td>${name.toUpperCase()}</td><td>${n}</td><td></td></tr>`).join('')}</tbody></table><button type="button" class="order">F5 ${s.order.toUpperCase()}</button></div>`
const fresh = () => `<div class="new"><p class="name">${s.title}</p><ul>${s.rows.map(([ref, name, n]) => `<li data-ref="${ref}"><i style="--full:${Math.min(1, n / 60)}"></i><span><b>${name}</b><small>${ref}</small></span><output>${n}</output><em></em></li>`).join('')}</ul><button type="button" class="order">${s.order}</button></div>`
main.innerHTML = `<section class="top"><div class="words"><h1>${t.title}</h1><p class="lead">${t.lead}</p><p class="state">${t.state}</p><p class="ways"><a class="first" href="#code">${t.see}</a><a href="${mail(t.subject)}">${t.show}</a></p></div>
<figure><div class="screen" style="--cut:46%" role="group" aria-label="${s.picture}">${old()}${fresh()}<input class="slide" type="range" min="0" max="100" value="${calm ? 46 : 70}" aria-label="${s.pick}" aria-valuetext="${s.pick}"><div class="edge" aria-hidden="true"><i></i></div></div>
<p class="ages"><span>${s.old}</span><span>${s.new}</span></p><p class="aloud" aria-live="polite"></p><figcaption>${s.note}</figcaption></figure></section>
<section id="code" class="inside"></section>`

// the wipe: one screen, two ages; the same stock behind both
const screen = main.querySelector('.screen'), wipe = main.querySelector('.slide'), edge = main.querySelector('.edge'), parts = [screen.querySelector('.old'), screen.querySelector('.new')]
const cut = () => { const v = +wipe.value; screen.style.setProperty('--cut', v + '%'); parts[0].inert = v < 30; parts[1].inert = v > 70; wipe.setAttribute('aria-valuetext', v < 30 ? s.new : v > 70 ? s.old : s.pick) }
wipe.addEventListener('input', cut)
const pull = e => { const r = screen.getBoundingClientRect(); wipe.value = Math.max(2, Math.min(98, (e.clientX - r.left) / r.width * 100)); cut() }
edge.addEventListener('pointerdown', e => { if (e.button) return; e.preventDefault(); edge.setPointerCapture(e.pointerId); edge.classList.add('held') }); edge.addEventListener('pointermove', e => { if (edge.hasPointerCapture(e.pointerId)) pull(e) }); edge.addEventListener('lostpointercapture', () => edge.classList.remove('held'))
let ordered = false
const show = () => { for (const [ref, , n] of s.rows) { const low = n < 10, say = low ? ordered ? s.ordered : s.low : s.ok; for (const e of screen.querySelectorAll(`[data-ref="${ref}"]`)) { e.lastElementChild.textContent = e.localName === 'tr' ? (low ? ordered ? '*' : '!' : '') : say; e.classList.toggle('low', low && !ordered); e.classList.toggle('sent', low && ordered) } }
  const [a, b] = screen.querySelectorAll('.order'), say = ordered ? s.cancel : s.order; a.textContent = `F5 ${say.toUpperCase()}`; b.textContent = say }
for (const b of screen.querySelectorAll('.order')) b.addEventListener('click', () => { ordered = !ordered; show(); main.querySelector('.top .aloud').textContent = s.said[+ordered] })
cut(); show()
// on arrival the line glides once, to say that it moves; the first touch stops it
if (!calm) { let from = 0, mine = false; for (const n of ['pointerdown', 'keydown']) main.addEventListener(n, () => { mine = true }, { once: true, capture: true })
  requestAnimationFrame(function glide(now) { if (mine) return; from ||= now + 500; const k = Math.max(0, Math.min(1, (now - from) / 900)); wipe.value = 46 + 24 * (1 - k) ** 4; cut(); if (k < 1) requestAnimationFrame(glide) }) }
// the page inside a program, when one comes near it
const inside = main.querySelector('.inside'); let page = null
new IntersectionObserver(async (l, o) => { if (!l.at(-1).isIntersecting) return; o.disconnect(); page = await embed(inside, { lang }); new IntersectionObserver(k => page[k.at(-1).isIntersecting ? 'resume' : 'pause']()).observe(inside) }, { rootMargin: '700px' }).observe(inside)

// LilyFrame{work}, the whole page. One app all along, a running diary written in Froglet, and one pink line: it cuts the app in two frames, it arrives with the
// files a visitor receives, it ties each line of code to what it makes, and at the end the app opens along it: a window on one side, a page on the other.
import { nav } from '../../nav/nav.js'
import { WEB } from '../../compare/data.js'
import { words } from './words.js'
import { APP, frame, follow, cut, window_, browser_ } from './frame.js'
import { steps } from './steps.js'
import { server } from './server.js'
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', t = words[lang], calm = matchMedia('(prefers-reduced-motion: reduce)').matches, main = document.querySelector('main'), $ = s => main.querySelector(s), { format } = new Intl.NumberFormat(lang === 'fr' ? 'fr-FR' : 'en-GB')
const END = 70000, TIME = 4200
// two addresses open this page: web/, and design/web/ in the workshop. The way to the root is the page's to say; its app is found from here
const ROOT = document.documentElement.dataset.root ?? '../../'
document.title = 'LilyFramework'; nav({ lang, here: 'web', root: ROOT })
let n = 0; const all = t.all.replace(/<a>/g, () => `<a href="#code" data-step="${n++}">`)
main.innerHTML = `<section class="web-top"><div><h1 class="web-name" aria-label="LilyFramework"><span aria-hidden="true">LilyFrame{<b>work</b>}</span></h1><p class="web-says">${t.title}</p><p class="lead">${t.lead} <a href="#server">${t.toServer}</a></p><p class="ways"><a class="button main" href="#code">${t.code}</a><a class="link" href="#size">${t.size}</a></p></div>
<figure>${frame(t, lang, 'top')}<p class="ages"><span id="top-app">${t.app}</span><span id="top-page">${t.web}</span></p><figcaption>${t.note}</figcaption></figure></section>
<section class="web-size" id="size"><div class="say"><h2 id="size-name">${t.sizes}</h2><p class="lead">${t.sizesLead}</p></div>
<div class="race" style="--end:${END}"><ul aria-labelledby="size-name">${Object.entries(WEB).map(([k, v]) => `<li class="${k}" style="--v:${v}"><span class="name">${t.names[k][0]}<small>${t.names[k][1]}</small></span><span class="lane"><i></i><b>0<small>+</small></b></span><strong>${format(v)} ${t.bytes}</strong></li>`).join('')}</ul><u aria-hidden="true"><i></i></u></div>
<p class="rank">${t.rank}</p><p class="measured">${t.how}</p></section>
<section class="web-code" id="code"><div class="web-pin"><div class="say"><h2>${t.full}</h2><p class="lead">${t.fullLead}</p><p class="web-all">${all}</p><div class="deck">${t.steps.map((s, i) => `<div class="step"><p>${s}</p><div class="files"></div>${i ? '' : `<div class="call"><code>${t.call[0]}</code><code>${t.call[1]}</code><p><span>error FLET1216: Argument for parameter 'far' expects 'Float', but received 'String'.</span><span>${t.built}</span></p></div>`}</div>`).join('')}</div></div>
<figure>${frame(t, lang, 'code')}<p class="ages"><span id="code-app">${t.app}</span><span id="code-page">${t.web}</span></p></figure><svg class="threads" aria-hidden="true"></svg><svg class="hand" viewBox="0 0 24 28" width="26" height="30" aria-hidden="true"><path d="M3 2v20l5.2-4.6 3.5 8 3.9-1.7-3.5-7.9H19z" fill="#fff" stroke="#07181D" stroke-width="1.6" stroke-linejoin="round"/></svg></div></section>
<section class="web-two" id="change"><div class="say"><h2>${t.two}</h2><p class="lead">${t.twoLead}</p></div><div class="halves">${t.ways.map(([name, says], i) => `<figure><div class="half">${i ? browser_(t) : window_(t)}<iframe src="${APP}?lang=${lang}" title="${t.name}" tabindex="-1" loading="lazy"></iframe></div><figcaption><h3>${name}</h3><p>${says}</p></figcaption></figure>`).join('')}</div><p class="ways"><a class="link" href="${ROOT}docs/${lang}/learn/index.html">${t.learn}</a><a class="link" href="${ROOT}compare/?lang=${lang}">${t.compare}</a></p></section>`

for (const s of ['.web-top', '.web-code']) { cut($(`${s} .split`)); follow($(s), t) } main.querySelectorAll('.half').forEach(e => follow(e, t))
steps($('.web-code'), t, calm).then(s => { window.steps = s }, e => { console.error(e); $('.web-code').classList.add('lost') }).finally(() => { window.done = true })

// The line comes with the files: the same speed for the four pages, and each counter is there when its last byte is.
const race = $('.race'), rows = [...race.querySelectorAll('li')]
const run = () => { race.classList.add('go'); const start = performance.now(), step = now => { const at = Math.min(1, (now - start) / TIME); race.style.setProperty('--at', at.toFixed(4)); rows.forEach((r, i) => r.classList.toggle('here', at * END >= Object.values(WEB)[i])); if (at < 1) requestAnimationFrame(step); else race.classList.add('over') }; requestAnimationFrame(step) }
if (calm) { race.style.setProperty('--at', 1); race.classList.add('over'); rows.forEach(r => r.classList.add('here')) } else new IntersectionObserver((l, eye) => { if (l.some(e => e.isIntersecting)) { eye.disconnect(); setTimeout(run, 350) } }, { threshold: .6 }).observe(race)

// Then the four counters count, all together.
let count = 0; const counts = rows.map(r => r.querySelector('b').firstChild); if (!calm) { let near = false; new IntersectionObserver(l => { near = l.at(-1).isIntersecting }).observe(race); setInterval(() => { if (near && !document.hidden && race.classList.contains('over')) { count = count % 9 + 1; for (const c of counts) c.data = count } }, 1200) }

// The app opens along the line.
const halves = $('.halves'); if (calm) halves.classList.add('open'); else new IntersectionObserver((l, eye) => { if (l.some(e => e.isIntersecting)) { eye.disconnect(); setTimeout(() => halves.classList.add('open'), 700) } }, { threshold: .55 }).observe(halves)
const goTo = () => { if (/^#(size|code|change|server|roles|rest)$/.test(location.hash)) $(location.hash)?.scrollIntoView({ behavior: 'instant' }) }; goTo()
server(main, t, lang, calm).then(goTo, e => console.error(e))

// The name: what stands between braces is a value. It takes the three things one project gives, once, and becomes the name.
const word = $('.web-name b'); if (!calm) document.fonts.ready.then(async () => {
  const wait = ms => new Promise(r => setTimeout(r, ms)), own = word.textContent, wide = w => { word.textContent = w; word.style.width = ''; return word.getBoundingClientRect().width }, all = [...t.values, own], sizes = all.map(wide); word.textContent = own; word.style.width = sizes.at(-1) + 'px'; await wait(500)
  for (const [i, w] of all.entries()) { word.classList.add('turns'); await wait(150); word.textContent = w; word.style.width = sizes[i] + 'px'; await wait(270); word.classList.remove('turns'); await wait(680) } word.style.width = ''
})

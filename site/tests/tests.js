// "Test your app": LilyFrame's own test driver, shown on a shop that it really tested (make/make.mjs). First the test at work on three screens,
// then two pictures that are compared, then what else such pictures are good for.
import { nav } from '../nav/nav.js'
import { play } from './play.js'
import { sheets } from './sheets.js'
import { wall } from './wall.js'
import { RESULTS, strings } from './words.js'
const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches, ask = lang === 'en' ? '' : '?lang=' + lang
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
nav({ lang, here: 'tests' })
const pick = (cls, name, l) => `<div class="choice ${cls}" role="radiogroup" aria-label="${name}">${l.map(([v, w], i) => `<button type="button" role="radio" data-v="${v}" aria-checked="${!i}">${w}</button>`).join('')}</div>`, c = t.changes, w = t.wall, e = t.end
main.innerHTML = `<section class="play"><div class="table" role="img" aria-label="${t.scene}"></div><div class="tags" aria-hidden="true"></div>
<div class="words"><h1>${t.title}</h1><p class="lead">${t.lead}</p><div class="written">${pick('kinds', t.write, [['flet', 'Froglet'], ['ts', 'TypeScript']])}<span>${t.names}</span></div><pre class="code" tabindex="-1"></pre></div>
${pick('states', t.state, [['good', t.good], ['bug', t.bug]])}<p class="slow">${t.slow}</p><p class="aloud" aria-live="polite"></p></section>
<section class="changes" id="changes"><div><h2>${c.title}</h2><p class="lead">${c.lead}</p>${pick('', c.pick, Object.entries(c.kinds).map(([k, [n]]) => [k, n]))}<p class="found"></p></div>
<div class="over" role="slider" tabindex="0" aria-label="${c.slide}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0"><p class="one">${c.before}</p><p class="two">${c.after}</p><div class="light"><img class="sheet first" alt="${c.before}" draggable="false"><img class="sheet second" alt="${c.after}" draggable="false"><div class="lit" aria-hidden="true"></div></div></div></section>
<section class="wall" id="uses"><h2>${w.title}</h2>${pick('', w.pick, Object.entries(w.kinds).map(([k, [n]]) => [k, n]))}<p class="say"></p><div class="prints" role="img"></div><p class="slow">${w.note}</p></section>
<section class="end"><div><h2>${e.title}</h2><p class="lead">${e.lead}</p></div><p class="ways"><a class="first" href="../docs/${lang}/learn/16-tests.html">${e.start}</a><a href="../ai/${ask}">${e.ai}</a><a href="../invisible/${ask}">${e.web}</a></p></section>`
play(main.querySelector('.play'), { lang, calm, t }); sheets(main.querySelector('.changes'), { lang, calm, t: c, changed: RESULTS[lang].changed }); wall(main.querySelector('.wall'), { lang, calm, t: w })

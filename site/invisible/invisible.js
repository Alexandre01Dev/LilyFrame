// The invisible browser: a laptop on which somebody works, and behind it the windows nobody has to look at; then what the engine really read,
// the kinds of work, the agent that waits for a yes, and where to go from here.
import { nav } from '../nav/nav.js'
import { PAGES } from '../nav/pages.js'
import { choice } from '../design/choice/choice.js'
import { seen } from '../design/stage/stage.js'
import { agent } from '../computer/page/agent/agent.js'
import { strings } from './words.js'
import { REQUESTS } from './pages.js'
import { desk } from './desk.js'
import { code } from './code.js'
import { work } from './work.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches, to = (url, more = '') => `../${url}?lang=${lang}${more}`
document.title = t.page; document.querySelector('meta[name=description]').content = t.about; nav({ lang, here: PAGES.invisible ? 'invisible' : 'unbound' })
const docs = `../docs/${lang}/embed/web-pages.html`, asks = REQUESTS[lang]
main.innerHTML = `<section class="hero"><div class="say"><h1>${t.title}</h1><p>${t.lead}</p><p class="ways"><a class="first" href="#today">${t.ways[0]}</a><a href="#work">${t.ways[1]}</a></p><p class="note">${t.note}</p></div>
  <div class="choice" role="radiogroup" aria-label="${t.ask}">${asks.map(r => `<button type="button" role="radio" data-v="${r.id}">${r.ask}</button>`).join('')}</div><div class="scene"></div><button type="button" class="hold" aria-label="${t.stop}"><svg viewBox="0 0 20 20" aria-hidden="true"><path class="two" d="M6 4h3v12H6zM11 4h3v12h-3z"/><path class="one" d="M6 3.500v13l10-6.500z"/></svg></button><p class="aloud" role="status"></p></section>
<section class="today" id="today"></section><section class="work" id="work"></section>
<section class="agree"><div class="say"><h2>${t.agree.title}</h2><p>${t.agree.text}</p><small>${t.agree.soon}</small></div><div class="ask"></div></section>
<section class="end"><h2>${t.end.title}</h2><p class="ways"><a class="first" href="${docs}">${t.end.docs}</a><a href="${to('tests/')}">${t.end.tests}</a><a href="${to('computer/page/browser.html')}">${t.end.browser}</a></p></section>`
const $ = q => main.querySelector(q)

// ---- the first scene: a request after the other, until somebody chooses one
const group = $('.hero .choice'), aloud = $('.aloud'), hold = $('.hold'), d = desk($('.scene'), { lang, calm, words: t.desk }); let now = 0, mine = false, stopped = false, run = 0, near = false, told = 0, over = false // (over: the list is full, and nothing moves)
async function play() { const me = ++run, i = now; over = false; await d.play(i); if (me !== run) return; over = true; told++; if (mine) { aloud.textContent = `${asks[i].title}. ${asks[i].end.replace(/<[^>]+>/g, '')}`; return } if (calm) return; await d.time.wait(4600); if (me !== run || mine) return; now = (i + 1) % asks.length; choice(group, pick, asks[now].id); play() }
const pick = v => { mine = true; now = asks.findIndex(r => r.id === v); aloud.textContent = ''; if (stopped) halt(false); play() }
const halt = v => { stopped = v; hold.classList.toggle('off', v); hold.setAttribute('aria-label', v ? t.go : t.stop); if (near) d.resume(v) }
choice(group, pick, asks[0].id); hold.addEventListener('click', () => halt(!stopped)); if (calm) hold.hidden = true
// a touch stops it, another lets it go on; a pull turns the table
let from = null; const scene = $('.scene'); scene.addEventListener('pointerdown', e => { from = e.button ? null : [e.clientX, e.clientY] }); scene.addEventListener('click', e => { if (!calm && from && Math.hypot(e.clientX - from[0], e.clientY - from[1]) < 6) halt(!stopped) })
seen(scene, v => { near = v; v ? d.resume(stopped) : d.pause() }, '0px', () => stopped || over && (mine || told >= asks.length)); play()

const watch = (q, make) => { const e = $(q); let live = null; seen(e, v => { if (v) (live ??= make(e)).resume(); else live?.pause() }, '-15% 0px', () => !live || live.over) }
const real = code($('.today'), { lang, calm, words: { ...t.code, docs } }), jobs = work($('.work'), { lang, calm, words: t.work })
{ const there = new Set(); for (const q of ['.real', '.lines']) seen($(q), v => { v ? there.add(q) : there.delete(q); there.size ? real.resume() : real.pause() }, '-15% 0px', () => real.over) } watch('.bench', () => jobs)
const ask = agent($('.ask'), { lang, calm, scene: 'support' }); seen($('.ask'), v => v ? ask.resume() : ask.pause(), '0px', () => !['work', 'note', 'yours'].includes($('.ask').dataset.phase)) // (not begun, or it waits for a yes, or it is over)

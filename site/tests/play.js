// The first screen: one test, three screens, and nobody's hand. The shop is the page that LilyFrame tested, live; the light that touches it goes
// where the test goes, line after line. Then a bug slips in, and the last line finds it.
import { choice } from '../design/choice/choice.js'
import { gadget } from '../design/ecrans/gadgets.js'
import { seen, stage as table } from '../design/stage/stage.js'
import { css, html, options, start, test, WORDS } from './shop.js'
import { RESULTS } from './results.js'
const { min } = Math, KINDS = { laptop: 'mac', tablet: 'tablet', phone: 'iphone' }, BOX = { laptop: [760, 475, 0, 7], tablet: [176, 235, 0, 9], phone: [132, 276, 0, 20] }, PAGE = { laptop: [760, 475], tablet: [480, 640], phone: [300, 627] }
const LINES = [900, 1500, 1250, 1250, 1500] // how long each line is looked at
export function play(root, { lang, calm, t }) {
  const w = WORDS[lang], R = RESULTS[lang], code = root.querySelector('.code'), stage = table(root.querySelector('.table'), { calm }), tags = root.querySelector('.tags'), aloud = root.querySelector('.aloud'), rule = document.createElement('style')
  rule.textContent = css('@container shop '); document.head.append(rule)
  root.querySelector('.table').append(tags)
  let kind = 'flet', bug = false, mine = false, line = -1, over = false, timer = 0, live = false, told = 0
  const screens = Object.keys(KINDS).map(id => {
    const el = document.createElement('section'), tag = document.createElement('p'); el.className = 'holds'; el.inert = true; el.setAttribute('aria-hidden', 'true'); tag.innerHTML = '<b></b>'; tags.append(tag)
    const g = gadget(KINDS[id], BOX[id]), s = { id, el, tag, dev: { ...g, page: PAGE[id] } }
    s.fresh = () => { el.innerHTML = `<div class="shop">${html(lang, id)}</div><i class="touch"></i>`; s.shop = el.firstChild; s.touch = el.lastChild; start(s.shop, options(lang, bug)); s.touch.style.transform = `translate(${PAGE[id][0] * .5}px,${PAGE[id][1] * .72}px)` }
    s.fresh(); return s
  })
  const at = (s, e) => { let x = e.offsetWidth / 2, y = e.offsetHeight / 2; for (let p = e; p && p !== s.el; p = p.offsetParent) { x += p.offsetLeft; y += p.offsetTop } return [x, y] }
  const wait = (ms, f) => { clearTimeout(timer); timer = setTimeout(f, ms) }
  const every = f => screens.forEach(f), hit = (q, then, k = 0) => every((s, i) => { const e = [...s.shop.querySelectorAll(q)].find(x => x.offsetParent); if (!e) return; if (calm) return then(s, e); const [x, y] = at(s, e); s.touch.classList.add('on'); s.touch.style.transform = `translate(${x + (k ? -e.offsetWidth / 2 + 26 : 0)}px,${y}px)`; setTimeout(() => { if (!s.el.contains(e)) return; s.touch.classList.remove('press'); void s.touch.offsetWidth; s.touch.classList.add('press'); then(s, e) }, 620 + i * 70) })
  const type = (s, e) => { const word = w.word; if (calm) { e.value = word; return e.dispatchEvent(new Event('input', { bubbles: true })) } [...word].forEach((_, i) => setTimeout(() => { if (!s.el.contains(e)) return; e.value = word.slice(0, i + 1); e.dispatchEvent(new Event('input', { bubbles: true })); stage.wake() }, i * 95)); s.shop.classList.add('typing') }
  const DO = [() => {}, () => hit('header input', type, 1), () => { every(s => s.shop.classList.remove('typing')); hit('li:not(.gone) button', (s, e) => e.click()) }, () => hit('.more', (s, e) => e.click()), () => every(s => { s.touch.classList.remove('on') })]
  const mark = () => { [...code.children].forEach((e, i) => { e.classList.toggle('now', i === line && !over); e.classList.toggle('past', i > 0 && i < 5 && (i < line || over) && !(over && bug && i === 4)); e.classList.toggle('miss', over && bug && i === 4) }); root.classList.toggle('over', over); root.classList.toggle('bug', bug) }
  const write = () => { code.innerHTML = test(lang, kind).map((x, i) => `<code>${x.trimStart().replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/(["'])(.*?)\1/g, '<q>$1$2$1</q>').replace(/\b(await|async|test|expect)\b/g, '<em>$1</em>')}${i === 4 ? `<small>${t.miss}</small>` : ''}</code>`).join(''); mark() }
  const end = () => { over = true; told++; every(s => { s.el.classList.toggle('good', !bug); s.el.classList.toggle('bad', bug); s.tag.firstChild.textContent = bug ? t.got : t.done(R[kind][s.id]) }); mark(); if (mine) aloud.textContent = t.said[+bug]; stage.wake(3) }
  const again = () => { over = false; line = -1; every(s => { s.el.classList.remove('good', 'bad'); s.fresh() }); mark(); stage.wake(3); if (calm) { for (const f of DO.slice(1, 4)) f(); wait(120, end) } else if (live) wait(700, next) }
  const next = () => { if (!live) return; if (over) { if (!mine) { bug = !bug; choice(states, change, bug ? 'bug' : 'good') } return again() } line++; if (line > 4) line = 4; mark(); DO[line](); stage.wake(3); if (line === 4) wait(900, () => { end(); wait(mine ? 6500 : 5200, next) }); else wait(LINES[line], next) }
  const states = root.querySelector('.states'), change = v => { mine = true; bug = v === 'bug'; clearTimeout(timer); again() }
  choice(states, change, 'good'); choice(root.querySelector('.kinds'), v => { kind = v; write(); if (over && !bug) every(s => { s.tag.firstChild.textContent = t.done(R[kind][s.id]) }) }, 'flet')
  // where the three stand: the computer behind, the tablet and the phone in front of it, on either side
  const narrow = W => W < 900, c = (W, H) => narrow(W) ? min((W - 20) / 740, (H - 74) / 778) : min((W * .53) / 900, (H - 190) / 520, .96), mid = W => narrow(W) ? W / 2 : W * .701
  const put = { laptop: (W, H) => ({ x: mid(W), foot: H - (narrow(W) ? 268 * c(W, H) + 40 : 112), c: c(W, H) * (narrow(W) ? 1 : .92) }), tablet: (W, H) => ({ x: mid(W) - (narrow(W) ? 172 : 347) * c(W, H), foot: H - (narrow(W) ? 50 : 72), c: c(W, H) * (narrow(W) ? 1 : .81) }), phone: (W, H) => ({ x: mid(W) + (narrow(W) ? 196 : 388) * c(W, H), foot: H - (narrow(W) ? 46 : 62), c: c(W, H) * (narrow(W) ? .86 : .78) }) }, YAW = { laptop: -.05, tablet: .3, phone: -.26 }
  stage.set(screens.map(s => ({ dev: s.dev, el: s.el, yaw: YAW[s.id], swing: s.id === 'laptop' ? .5 : .8, at: put[s.id], glow: () => over ? bug ? '#FF8F78' : '#5FD08A' : '#A9D6D2', placed: (spot, k) => { const [x] = spot(0, 0, 0), T = root.querySelector('.table'), small = narrow(T.clientWidth), y = small && s.id === 'laptop' ? spot(0, 440, 0)[1] - 34 : put[s.id](T.clientWidth, T.clientHeight).foot + (s.id === 'laptop' ? 24 : 12) * Math.min(1, k * 1.4); s.tag.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)` } })))
  write(); if (calm) again()
  seen(root.querySelector('.table'), v => { if (calm) return stage.resume(); live = v; stage[v ? 'resume' : 'pause'](); if (v) wait(over ? 2500 : 500, next); else clearTimeout(timer) }, '-15% 0px', () => over && (mine || told > 1))
}

// The licence page. The pond at the top: three sheets, one for each licence. One clicks on a sheet: it shines, the bar of the revenue comes above, and the answer below.
// Then what sharing means (crossing.js draws it), the 90 days after one million euros, the support, the three side by side, and how to help (home/sections/help).
import { nav } from '../nav/nav.js'
import { keys } from '../home/key.js'
import { help } from '../home/sections/help/help.js'
import { crossing } from './crossing.js'
import { words } from './words.js'

// the spaces that must not break: before the French signs, and inside a number
const tied = v => typeof v === 'string' ? v.replace(/ (?=[?!:;»€])/g, '\u00a0').replace(/(?<=\d) (?=\d{3})/g, '\u00a0') : Array.isArray(v) ? v.map(tied) : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, tied(x)]))
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', t = tied(words[lang]), main = document.querySelector('main'), KINDS = ['agpl', 'community', 'enterprise']
const write = subject => `mailto:ata@taillet.net?subject=${encodeURIComponent(subject)}`, mail = write(t.subject), legal = '../docs/legal/'
const TO = { agpl: legal + 'AGPL-3.0-only.txt', community: legal + 'Community.txt', enterprise: legal + 'Enterprise.txt', docs: `../docs/${lang}/licence.html`, mail, ask: write('LilyFrame') }
document.title = t.title

// ---- what the pond is made of
const PAD = '<svg class="pad" viewBox="0 0 300 74" aria-hidden="true"><path class="edge" d="M146 41L40 15C70 6 108 2 150 2c82 0 148 16 148 36s-66 34-148 34S2 58 2 38c0-7 7-13 19-18z"/><path class="top" d="M146 36L40 10C70 1 108-3 150-3c82 0 148 16 148 36s-66 34-148 34S2 53 2 33c0-7 7-13 19-18z"/><g class="veins"><path d="M150 34L270 14M150 34l134 14M150 34l70 30M150 34l-6 32M150 34L60 58M150 34L14 36M150 34l20-34"/></g></svg>'
const petals = [-78, -52, -27, 0, 27, 52, 78], LOTUS = `<svg class="lotus" viewBox="-50 -52 100 60" aria-hidden="true">${petals.map((a, i) => `<path transform="rotate(${a})" fill="${i % 2 ? '#F78BB6' : '#E85F98'}" d="M0 2C-13-10-12-32 0-46 12-32 13-10 0 2z"/>`).join('')}${[-38, -13, 13, 38].map(a => `<path transform="rotate(${a}) scale(.72)" fill="#FFB3D0" d="M0 2C-13-10-12-32 0-46 12-32 13-10 0 2z"/>`).join('')}<circle r="5" cy="-3" fill="#FFCF5C"/></svg>`
const TICK = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3 8.500 3.400 3.300L13 4.600"/></svg>'
const sheet = k => `<article class="sheet" data-kind="${k}"><div class="paper"><p class="state">${t.cards[k].you}</p><h2 id="is-${k}">${t.names[k]}</h2><p class="price">${t.cards[k].price}</p><p class="who" id="who-${k}">${t.cards[k].who}</p><ul>${t.cards[k].gives.map(g => `<li>${TICK}${g}</li>`).join('')}</ul></div>${PAD}${LOTUS}<button type="button" role="radio" data-v="${k}" aria-checked="false" aria-labelledby="is-${k}" aria-describedby="who-${k}"><i>${TICK}</i></button></article>`

// ---- the money. The slider goes by steps, close together where people begin; the threshold is one of them
const STEPS = [0, 10e3, 20e3, 40e3, 80e3, 150e3, 300e3, 500e3, 700e3, 900e3, 1e6, 1.5e6, 2.5e6, 4e6, 7e6, 10e6], AT = STEPS.indexOf(1e6), START = 4
// (the narrow space of the French numbers is not in our font: the ordinary one is)
const money = v => new Intl.NumberFormat(lang === 'fr' ? 'fr-FR' : 'en-IE', { style: 'currency', currency: 'EUR', maximumFractionDigits: 0 }).format(v).replace(/\u202f/g, '\u00a0') + (v === STEPS.at(-1) ? ` ${t.more}` : '')

main.innerHTML = `
<section class="choose" data-kind="none">
  <header><h1>${t.h1}</h1><p class="lead">${t.lead}</p></header>
  <div class="ask">
    <p class="first">${t.first}<svg viewBox="0 0 24 30" aria-hidden="true"><path d="M12 3v23M3 17l9 9 9-9"/></svg></p>
    <div class="money"><label for="money">${t.money}</label><output for="money"></output><input id="money" type="range" min="0" max="${STEPS.length - 1}" step="1" value="${START}" style="--limit:${AT / (STEPS.length - 1)}"><span class="limit" style="--limit:${AT / (STEPS.length - 1)}">${t.limit}</span></div>
    <div class="open"><p></p><i></i></div>
  </div>
  <div class="pond" role="radiogroup" aria-label="${t.pick}">${KINDS.map(sheet).join('')}<div class="water" aria-hidden="true"></div></div>
  <div class="answer"><p aria-live="polite"></p><div><a class="go"></a><a class="more"></a></div></div>
</section>
<section class="sharing" id="sharing">
  <header><h2>${t.sharing.title}</h2><p>${t.sharing.text}</p></header>
  <div class="tale" data-case="0">${crossing(t.sharing.picture)}<div class="cases" role="radiogroup" aria-label="${t.sharing.title}">${t.sharing.cases.map(([h, p], i) => `<button type="button" role="radio" data-v="${i}" aria-checked="${!i}"><b>${h}</b><span>${p}</span></button>`).join('')}</div></div>
</section>
<section class="grow" id="grow"><header><h2>${t.grow.title}</h2><p>${t.grow.text}</p></header>
  <div class="time"><ol>${t.grow.bar.map(b => `<li>${b}</li>`).join('')}</ol><p class="marks">${t.grow.marks.map(m => `<span>${m}</span>`).join('')}</p></div>
  <p class="example">${t.grow.example}</p><ul>${t.grow.notes.map(n => `<li>${n.replace('{mail}', mail)}</li>`).join('')}</ul></section>
<section class="care" id="care"><div class="box"><div class="promise"><h2>${t.care.title}</h2><p>${t.care.text}</p><a class="go" href="${mail}">${t.care.go}</a></div>
  <figure><figcaption>${t.care.example}</figcaption>${t.care.talk.map((m, i) => `<p class="${i ? 'me' : 'you'}">${m}</p>`).join('')}</figure>
  <ul>${t.care.gives.map(([h, p]) => `<li><h3>${h}</h3><p>${p}</p></li>`).join('')}</ul></div><div class="other">${t.care.other.map(p => `<p>${p.replace('{mail}', mail)}</p>`).join('')}</div></section>
<section class="table" id="table"><h2>${t.table.title}</h2>
  <table><thead><tr><td></td>${KINDS.map(k => `<th scope="col" data-kind="${k}">${t.names[k]}</th>`).join('')}</tr></thead><tbody>${t.table.rows.map(([name, ...cells]) => `<tr><th scope="row">${name}</th>${cells.map((c, i) => `<td data-name="${t.names[KINDS[i]]}" data-kind="${KINDS[i]}">${c}</td>`).join('')}</tr>`).join('')}</tbody></table>
</section>
<section class="own"><h2>${t.small.title}</h2><div><p>${t.small.text}</p><p>${t.small.last}</p><p class="links">${t.small.links.map(([name, to]) => `<a href="${TO[to]}">${name}</a>`).join('')}</p></div></section>
<section id="help"></section>`

// ---- a group where one thing is chosen: a click, or the arrows of the keyboard. pick(null) leaves all free
function group(root, change) {
  const all = [...root.querySelectorAll('[role=radio]')]
  const pick = v => all.forEach((b, i) => { const on = b.dataset.v === v; b.setAttribute('aria-checked', on); b.tabIndex = on || v == null && !i ? 0 : -1 })
  for (const b of all) b.addEventListener('click', () => change(b.dataset.v))
  root.addEventListener('keydown', e => { const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key], i = all.indexOf(e.target); if (!step || i < 0) return; e.preventDefault(); const to = all[(i + step + all.length) % all.length]; to.focus({ preventScroll: true }); change(to.dataset.v) })
  return pick
}

// ---- the choice. The bar of the revenue is there for Community, the only one that has a limit: past one million it passes the hand to Enterprise, and takes it back below.
// Who clicks on Enterprise has no bar to pass: it is open to every size
const box = main.querySelector('.choose'), input = box.querySelector('input'), out = box.querySelector('output'), answer = box.querySelector('.answer'); let kind = null, wished = null, said = ''
const mark = group(box.querySelector('.pond'), k => { if (k === kind) return; kind = wished = k; if (k === 'community' && input.value >= AT) input.value = START; settle() })
function settle() {
  const v = STEPS[input.value], over = v >= 1e6; if (wished === 'community') kind = over ? 'enterprise' : 'community'; const passed = wished === 'community' && over
  box.dataset.kind = kind ?? 'none'; box.dataset.bar = !kind ? 'first' : wished === 'community' ? 'money' : 'open'; if (t.open[wished]) box.querySelector('.open p').textContent = t.open[wished]; mark(kind); out.textContent = money(v); input.setAttribute('aria-valuetext', money(v)); input.dataset.over = over
  for (const k of KINDS) { const e = box.querySelector(`.sheet[data-kind=${k}]`), no = k === 'community' && passed; e.dataset.state = no ? 'no' : k === kind ? 'yes' : 'free'; e.querySelector('.state').textContent = no ? t.over : t.cards[k].you }
  const which = !kind ? 'none' : passed ? 'over' : kind; if (which === said) return; said = which
  const [text, name, to, more, where] = t.says[which], [go, next] = answer.querySelectorAll('a'); answer.querySelector('p').innerHTML = text; Object.assign(go, { textContent: name, href: TO[to] }); next.hidden = !more; if (more) Object.assign(next, { textContent: more, href: where }); keys(answer)
}
input.addEventListener('input', settle); settle()

// ---- sharing: three stories, one picture. On a narrow screen the two banks come closer
const tale = main.querySelector('.tale'), svg = tale.querySelector('svg'), narrow = matchMedia('(max-width:700px)'), frame = () => svg.setAttribute('viewBox', narrow.matches ? '226 40 730 400' : '0 0 1200 440')
const tell = group(tale.querySelector('.cases'), i => { tell(i); tale.dataset.case = i }); tell('0'); frame(); narrow.addEventListener('change', frame)
new IntersectionObserver(([e], o) => { if (e.isIntersecting) { tale.classList.add('seen'); o.disconnect() } }, { threshold: .35 }).observe(svg)

help(main.querySelector('#help'), { lang, root: '../' })
nav({ lang, here: 'licence' })
if (location.hash) document.querySelector(location.hash)?.scrollIntoView()

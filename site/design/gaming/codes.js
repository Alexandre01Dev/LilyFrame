// The key C, while one plays: beside each piece of the interface, its own lines. They are read in the page at that very moment, so they change as one plays,
// and the CSS is what huds.css says of it (peek.js reads both; nothing is written by hand here). The game goes on, and C again puts them away.
import { html, css, rules, sheet, reader, written } from './peek.js'

const { min, max } = Math
/** The pieces that have a card: `at` is the card's name in gaming.css, where its place is; the rest is said as in peek.js. `keep`: a class that says something of the piece, and is read too. */
const CARDS = [
  { at: 'task', on: '.task', wide: 38, fold: { '.tide': 'b', div: 'b' }, css: [['.task li.lit', ['background']]] },
  { at: 'life', on: '.life', wide: 38, fold: { div: 'b', span: '' }, css: [['.life i', ['background', 'border-radius']]] },
  { at: 'sky', on: '.compass', wide: 29, one: ['i'], fold: { div: '', i: '' }, keep: 'lit', css: [['.compass i.lit', ['background']]] },
  { at: 'things', on: '.bag', wide: 38, fold: { li: 'small' }, keep: 'held', css: [['.bag .held', ['background']]] },
]
/** What is small says its first line only. */
const TAGS = ['.leave', '.pocket', '.prompt', '.letters li']
const first = e => [['', '<'], ['b', e.localName], ['', ' class='], ['q', `"${[...e.classList].filter(c => /^(leave|pocket|prompt|message|lamp|water|wisp)$/.test(c))[0] ?? ''}"`], ['', '>']]
/** A screen that one holds, or sits at: it is a page in a frame. */
const framed = f => [[['', '<'], ['b', 'iframe']], [['', '  title='], ['q', `"${f.title.length > 25 ? f.title.slice(0, 24).trimEnd() + '…' : f.title}"`]], [['', '  src='], ['q', `"…/${f.src.split('/').pop()}"`], ['', '>']], [['', '</'], ['b', 'iframe'], ['', '>']]]

/** `e`: the interface that one plays with; `words`: [the button, what it does]. `frame()`: the page of the screen that one looks at, or null. */
export const codes = ({ e, words, frame }) => {
  e.insertAdjacentHTML('beforeend', `<button type="button" class="code" aria-pressed="false" aria-label="${words[1]}"><kbd>C</kbd><span>${words[0]}</span></button>`)
  const button = e.querySelector('.code'), all = []; let on = false, count = 0, said = null, big = 0
  const card = at => { const c = document.createElement('div'); c.className = `card for-${at}`; c.setAttribute('aria-hidden', 'true'); c.innerHTML = '<pre></pre><pre></pre>'; e.append(c); return { c, tags: reader(c.firstChild), sheet: c.lastChild } }
  const lines = (pre, list) => { pre.innerHTML = list.map(l => `<span>${l.map(k => written(k)).join('')}</span>`).join('') }
  const make = async () => {
    const text = await sheet(); if (all.length || !text) return; const ask = rules(text, false)
    for (const how of CARDS) { const made = card(how.at); lines(made.sheet, css(how.css, ask, how.wide)); all.push({ ...made, how, on: e.querySelector(how.on) }) }
    const made = card('screen'); lines(made.sheet, css([['.world iframe', ['width', 'height', 'border']]], ask, 38)); said = made; read()
  }
  /** Again what is written in the page. */
  const read = () => {
    for (const { tags, how, on } of all) tags(html(on, how)); const f = frame(); if (said) { said.c.classList.toggle('here', !!f); if (f) said.tags(framed(f)) }
    // (the small ones carry their own line: it goes where they go)
    for (const q of TAGS) for (const n of e.querySelectorAll(q)) if (!n.lastElementChild?.matches('.own')) { const t = document.createElement('code'); t.className = 'own'; t.setAttribute('aria-hidden', 'true'); t.innerHTML = first(n).map(k => written(k)).join(''); n.append(t) }
  }
  const self = {
    get on() { return on },
    set(v) { if (on === v) return; on = v; e.classList.toggle('coded', v); button.setAttribute('aria-pressed', String(v)); if (v) make().then(() => { if (on) read() }) },
    toggle() { self.set(!on) },
    step(W, H) { const letter = max(12.2, min(16, 12.2 * min(W / 980, H / 612))); if (letter !== big) e.style.setProperty('--letter', (big = letter).toFixed(2) + 'px'); if (on && all.length && ++count % 6 === 0) read() },
  }
  button.addEventListener('click', self.toggle); return self
}

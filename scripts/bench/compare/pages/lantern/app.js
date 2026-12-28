// Lantern: a team's rooms, in plain JavaScript. A room's messages are data; the page holds a window of them, as a chat
// that has to stay quick does: sixty at first, more as one scrolls, never more than a hundred and sixty.
const $ = id => document.getElementById(id)
const make = (tag, props = {}, ...children) => { const e = document.createElement(tag); for (const [k, v] of Object.entries(props)) k in e ? e[k] = v : e.setAttribute(k, v); e.append(...children); return e }
const START = 60, STEP = 40, MOST = 160
const talks = new Map(), prefs = { small: false, clock: true, sound: true }
let room = rooms[0], shown = [], from = 0, to = 0, query = ''

const face = p => { const f = make('span', { className: 'face' }, p.name.slice(0, 1)); f.style.setProperty('--c', p.colour); return f }
const talk = r => { if (!talks.has(r.id)) talks.set(r.id, talkOf(r)); return talks.get(r.id) }
const clock = minutes => { const h = Math.floor(minutes / 60) % 24, m = String(minutes % 60).padStart(2, '0'); return prefs.clock ? `${String(h).padStart(2, '0')}:${m}` : `${h % 12 || 12}:${m} ${h < 12 ? 'am' : 'pm'}` }
const dayOf = m => Math.floor(m.minutes / 1440)

function words(text) {
  if (!query) return [text]
  const out = [], low = text.toLowerCase(); let at = 0
  for (let i = low.indexOf(query); i >= 0; i = low.indexOf(query, at)) { out.push(text.slice(at, i), make('mark', {}, text.slice(i, i + query.length))); at = i + query.length }
  return [...out, text.slice(at)]
}
function row(m, before) {
  const who = m.who < 0 ? { name: 'You', colour: '#C2562D' } : people[m.who], items = []
  if (!before || dayOf(before) !== dayOf(m)) items.push(make('li', { className: 'day' }, `Day ${dayOf(m) + 1}`))
  const body = make('div', {}, make('div', { className: 'who' }, make('b', {}, who.name), make('time', {}, clock(m.minutes))), make('p', {}, ...words(m.text)))
  if (m.picture >= 0) body.append(make('img', { src: pictures[m.picture].file, alt: pictures[m.picture].name }))
  const marks = make('div', { className: 'marks' })
  reactions.forEach((name, i) => { if (m.marks[i]) marks.append(mark(m, i, name)) })
  if (marks.childElementCount) body.append(marks)
  items.push(make('li', { className: m.who < 0 ? 'message mine' : 'message' }, face(who), body))
  return items
}
function mark(m, i, name) {
  const b = make('button', { type: 'button' }), draw = () => { b.textContent = `${name} ${m.marks[i]}`; b.setAttribute('aria-pressed', String(m.mine[i])) }
  b.addEventListener('click', () => { m.mine[i] = !m.mine[i]; m.marks[i] += m.mine[i] ? 1 : -1; draw() }); draw(); return b
}
const rowsOf = (a, b) => shown.slice(a, b).flatMap((m, i) => row(m, shown[a + i - 1]))
function draw(atEnd = true) {
  to = shown.length; from = Math.max(0, to - START)
  $('messages').replaceChildren(...rowsOf(from, to)); if (atEnd) $('scroller').scrollTop = $('scroller').scrollHeight
}
/** What is on the screen stays where it is while rows come above it or go. */
function keep(change) {
  const s = $('scroller'), top = s.getBoundingClientRect().top, seen = [...$('messages').children].find(e => e.getBoundingClientRect().bottom > top), was = seen?.getBoundingClientRect().top
  change(); if (seen?.isConnected) s.scrollTop += seen.getBoundingClientRect().top - was
}
function more() {
  const s = $('scroller'), list = $('messages')
  if (s.scrollTop < 600 && from > 0) keep(() => { const a = Math.max(0, from - STEP); list.prepend(...rowsOf(a, from)); from = a; if (to - from > MOST) { to = from + MOST; cut(list, 'last') } })
  else if (s.scrollHeight - s.scrollTop - s.clientHeight < 600 && to < shown.length) keep(() => { const b = Math.min(shown.length, to + STEP); list.append(...rowsOf(to, b)); to = b; if (to - from > MOST) { from = to - MOST; cut(list, 'first') } })
}
function cut(list, side) {
  let left = list.querySelectorAll('.message').length - (to - from)
  while (left > 0) { const e = side === 'last' ? list.lastElementChild : list.firstElementChild; if (e.classList.contains('message')) left--; e.remove() }
}
function search(text) {
  query = text.trim().toLowerCase(); shown = query ? talk(room).filter(m => m.text.toLowerCase().includes(query)) : talk(room)
  $('found').hidden = !query; $('found').textContent = shown.length === 1 ? 'One message' : `${shown.length} messages`; draw()
}
function enter(r) {
  room = r; r.seen = true; $('room-name').textContent = r.name; $('room-about').textContent = r.about; $('text').placeholder = `Write to ${r.name}`; $('search').value = ''
  $('rooms').replaceChildren(...rooms.map((x, i) => { const b = make('button', { type: 'button' }, x.name); b.setAttribute('aria-current', String(x === r)); if (!x.seen) b.append(make('i', {}, String(2 + i))); b.addEventListener('click', () => enter(x)); return make('li', {}, b) })); search('')
}

// Tickets: a new minute every second, the last forty drawn.
const sales = Array.from({ length: 40 }, (_, i) => 9 + Math.round(5 * Math.sin(i / 4) + 3 * Math.sin(i / 1.7))); let sold = 1284, minute = 40
function chart() {
  const top = Math.max(...sales, 20), at = sales.map((v, i) => `${(i * 240 / 39).toFixed(1)} ${(86 - v * 76 / top).toFixed(1)}`)
  $('line').setAttribute('d', `M${at.join('L')}`); $('area').setAttribute('d', `M0 90L${at.join('L')}L240 90Z`); $('sold').textContent = sold.toLocaleString('en-US'); $('rate').textContent = `${sales[39]} in the last minute`
}
setInterval(() => { minute++; const v = Math.max(1, 9 + Math.round(5 * Math.sin(minute / 4) + 3 * Math.sin(minute / 1.7))); sales.push(v); sales.shift(); sold += v; chart() }, 1000)

const picture = (p, big) => { const b = make('button', { type: 'button' }, make('img', { src: p.file, alt: p.name })); if (big) b.append(make('span', {}, p.name)); else b.addEventListener('click', () => gallery(true)); return b }
function gallery(open) { $('gallery').hidden = !open; $('pictures').replaceChildren(...(open ? pictures.map(p => picture(p, true)) : [])) }
function theme(name = document.body.dataset.theme === 'dark' ? 'light' : 'dark') { document.body.dataset.theme = name; const box = $('dark'); if (box) box.checked = name === 'dark' }
function choice(id, title, about, on, change) { const box = make('input', { type: 'checkbox', id, checked: on }); box.addEventListener('change', () => change(box.checked)); return make('label', {}, make('div', {}, title, make('small', {}, about)), box) }

$('people').append(...people.map(p => make('li', { className: 'person' }, face(p), p.name)))
$('recent').append(...pictures.slice(0, 4).map(p => picture(p, false)))
$('choices').append(
  choice('dark', 'Dark theme', 'Easier on the eyes at night', false, on => theme(on ? 'dark' : 'light')),
  choice('small', 'Compact messages', 'More of the conversation at once', false, on => { prefs.small = on; document.body.dataset.small = String(on) }),
  choice('clock', '24-hour clock', 'Turn it off for am and pm', true, on => { prefs.clock = on; draw() }))
$('scroller').addEventListener('scroll', more)
$('search').addEventListener('input', e => search(e.target.value))
$('theme').addEventListener('click', () => theme())
$('open-gallery').addEventListener('click', () => gallery(true))
$('open-settings').addEventListener('click', () => { $('settings').hidden = false })
for (const b of document.querySelectorAll('[data-close]')) b.addEventListener('click', () => { gallery(false); $('settings').hidden = true })
document.addEventListener('keydown', e => { if (e.key === 'Escape') { gallery(false); $('settings').hidden = true } })
/** A message said now, by someone or by you: shown at once when the end of the conversation is on the page. */
function receive({ who, text }) {
  const list = talk(room), before = list.at(-1), m = { id: list.length, who, minutes: before.minutes + 1, text, picture: -1, marks: [0, 0, 0], mine: [false, false, false] }
  list.push(m); if (query || to < shown.length - 1) return
  const s = $('scroller'), low = s.scrollHeight - s.scrollTop - s.clientHeight < 80
  $('messages').append(...row(m, before)); to = shown.length; if (to - from > MOST && low) { from = to - MOST; cut($('messages'), 'first') }
  if (low || who < 0) s.scrollTop = s.scrollHeight
}
$('write').addEventListener('submit', e => {
  e.preventDefault(); const text = $('text').value.trim(); if (!text) return
  $('text').value = ''; if (query) $('search').value = ''; if (query || to < shown.length) search(''); receive({ who: -1, text })
})
rooms[0].seen = true; enter(rooms[0]); chart()

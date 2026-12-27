// LilyFrame Studio's section. Assistants propose changes on a real page, seen on a computer and on a phone, and the visitor keeps
// them or not. There is one state, `app`, and all that shows is drawn from it: the page, the pins, the list, the lines of the
// files, the revisions. So they always speak of the same change at the same moment.
import { openFile, performAll, colours, contrast, elementOf, phoneOnly, History } from './project.js'
import { PREPARED, understand, useful, nameOf } from './requests.js'
import { strings, fill, decimal } from './words.js'
import { Page, keyed } from './page.js'
import { Clock, Cursor, ARROW } from './cursors.js'
import { marksOver } from './marks.js'
import { assistants } from './work.js'
import { hands, YOU } from './hands.js'
import { review } from './review.js'
import { timeline } from './revisions.js'
export { strings }

const { max, min, abs } = Math, NAMES = ['home.fletx', 'shared.fletx', 'site.moss'], GLIDE = 300, BAR = 62 // how long a change of size takes; the height of the site's bar
const icon = d => `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${d}"/></svg>`
const UNDO = icon('M5.5 3L2.5 6l3 3M3 6h6.5a3.5 3.5 0 0 1 0 7H7'), REDO = icon('M10.5 3l3 3-3 3M13 6H6.5a3.5 3.5 0 0 0 0 7H9'), CHECK = icon('M3 8.4l3.2 3.2L13 4.6')
const DROP = '<svg class="drop" width="14" height="14" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 1.2C10.6 4.4 13 7 13 10A5 5 0 0 1 3 10C3 7 5.4 4.4 8 1.2Z"/></svg>'

const skeleton = t => `
<header><div class="title"><h2>${t.title}</h2><p class="soon">${t.soon}</p></div><p class="lead">${t.lead}</p></header>
<div class="bench">
  <div class="canvas">
    <p class="caption desk"><b>${t.desk}</b> 1200</p><p class="caption phone"><b>${t.phone}</b> 390</p>
    <div class="which" role="group"><button type="button" data-view="phone"><b>${t.phone}</b> 390</button><button type="button" data-view="desk"><b>${t.desk}</b> 1200</button></div>
    ${['desk', 'phone'].map(f => `<div class="frame ${f}" tabindex="0" role="group" aria-label="${fill(t.page, t[f].toLowerCase())}"><div class="sheet" id="studio-sheet-${f}"></div><div class="marks"></div><div class="rest" role="scrollbar" tabindex="0" aria-controls="studio-sheet-${f}" aria-orientation="vertical" aria-valuemin="0" aria-valuemax="100" aria-label="${t.rest}" hidden><i></i></div></div>`).join('')}
    <div class="agents" aria-hidden="true"></div>
  </div>
  <div class="side">
    <form class="ask" autocomplete="off"><input name="wish" aria-label="${t.ask}" placeholder="${t.ask}" maxlength="120" enterkeyhint="send"><span class="about"></span><button>${t.send}</button></form>
    <div class="answer"></div>
    <div class="decide">
      <button type="button" class="keep"></button><button type="button" class="refuse">${t.refuse}</button><button type="button" class="hold">${t.before}</button>
      <button type="button" class="leave">${t.done}</button><p class="said" role="status"></p><button type="button" class="skip">${t.skip}</button>
    </div>
    <div class="files" role="region" aria-label="${t.files}"></div>
  </div>
  <div class="time">
    <div class="tools"><h3>${t.revisions}</h3><button type="button" class="undo">${UNDO}<span>${t.undo}</span></button><button type="button" class="redo">${REDO}<span>${t.redo}</span></button><button type="button" class="compare"></button><button type="button" class="again">${t.again}</button></div>
    <div class="strip"></div>
  </div>
</div>
<p class="heard" aria-live="polite"></p>`

/** Fills an empty <section>. `calm`: nothing moves by itself, everything is there at once (it follows the system's setting). */
export function studio(root, { lang = 'en', calm = matchMedia('(prefers-reduced-motion: reduce)').matches } = {}) {
  const t = strings[lang] ?? strings.en, $ = s => root.querySelector(s); root.classList.add('studio-section'); root.classList.toggle('calm', calm); root.innerHTML = skeleton(t)
  const frame = name => { const el = $(`.frame.${name}`), page = new Page(name === 'phone'), sheet = el.firstChild; sheet.append(page.host); return { name, phone: name === 'phone', el, sheet, page, older: null, scale: .5, pan: 0 } }

  // ---- The state. Nothing else is remembered anywhere.
  const app = {
    t, lang, calm, canvas: $('.canvas'), frames: [frame('desk'), frame('phone')], agents: Object.fromEntries(['layout', 'words', 'contrast'].map(who => [who, new Cursor(who, t.who[who], t.ai)])),
    history: null, open: null, dropped: null, // the revisions, the proposal being decided, the last one set aside
    hand: null, chosen: null, over: null, // what is being pulled or typed, the element chosen, the one under the pointer
    range: null, held: false, lit: null, // two revisions compared, "before" held, the piece pointed at
    said: '', help: '', hint: false, invited: false, started: false, narrow: false, view: 'phone', room: 550,
    base: () => app.history.now.files, // the files as they are kept
    proposed: () => (app.open?.pieces ?? []).filter(p => p.kept && p.now).reduce((files, p) => performAll(files, p.now, p), app.base()),
    files: () => app.hand ? performAll(app.proposed(), app.hand.ops, YOU) : app.proposed(), // the files as they are shown
    styleOf: e => { while (e && !e.style) e = e.up; return e?.style }, shown: () => app.frames.find(f => f.name === app.view), endText: () => {},
  }
  const { frames, agents } = app, [desk, phone] = frames, visible = f => !app.narrow || f === app.shown(); for (const c of Object.values(agents)) $('.agents').append(c.el)
  const clock = app.clock = new Clock(() => marks()), crew = assistants(app, { show, card, bring }), hand = hands(app, { show, card, marks, bring })
  for (const f of frames) f.draw = marksOver(app, f, { toggle, light, pull: hand.pull, nudge: hand.nudge })
  const panel = review($('.files'), t, { light, toggle }), line = timeline($('.strip'), t, { go, compare })

  // ---- Drawing. With `ms`, what changes size on the page takes that long to do it.
  function marks() { if (!app.history) return; const edge = app.canvas.clientWidth + (app.narrow ? 8 : 34); for (const c of Object.values(agents)) c.draw(edge); for (const f of frames) if (visible(f)) { f.draw(); rest(f) } }
  let thrown = '' // the light the pages throw around them
  function show(ms = 0) {
    const focus = document.activeElement, { history: h, open, range, held } = app, files = app.files(), page = range ? range.b.files : held ? app.base() : files; let moves = false
    for (const f of frames) if (visible(f)) { moves = f.page.show(page, calm ? 0 : ms) || moves; if (f.pan) slideTo(f, min(f.pan, below(f))); if (range) { if (!f.older) { f.older = new Page(f.phone); f.older.host.classList.add('older'); f.sheet.append(f.older.host) } f.older.show(range.a.files) } }
    const paper = colours(page, 'page').ground, band = colours(page, 'hero').ground; if (thrown !== paper + band) { thrown = paper + band; root.style.setProperty('--paper', paper); root.style.setProperty('--band', band) }
    root.classList.toggle('before', held); root.classList.toggle('compared', !!range)
    panel.draw({ a: range ? range.a.files : open || app.hand ? app.base() : (h.now.from ?? h.now).files, b: range ? range.b.files : files, open: range ? null : open, lit: app.lit, first: h.first.files })
    card(null); revisions(files); follow(focus); marks(); if (moves && ms && !calm) clock.run(ms + 30)
  }
  /** A control that goes away while it has the focus gives it to what comes next, so that the keyboard never starts again from the top of the site. */
  function follow(focus) {
    if (!focus || focus === document.body || focus.isConnected && !focus.disabled && focus.getClientRects().length) return
    [...['.keep', '.skip'].map($), line.element(app.history.now)?.firstChild].find(el => el && !el.disabled && el.getClientRects().length)?.focus({ preventScroll: true })
  }

  // ---- The list: what can be asked, then what is proposed, each piece with its box to keep it or not.
  const rows = keyed($('.answer'), x => {
    if (x.why) return Object.assign(document.createElement('p'), { className: 'why', textContent: x.why })
    if (x.checks) return Object.assign(document.createElement('p'), { className: 'remark', innerHTML: `<span class="says"></span><span class="by">${t.who.contrast} <i>${t.ai}</i></span>` })
    const el = document.createElement(x.piece ? 'label' : 'button'); el.className = x.piece ? 'piece' : 'request'
    if (!x.piece) { el.type = 'button'; el.innerHTML = `${DROP}<span>${x.words}</span>`; el.onclick = () => send(x.words); return el }
    el.innerHTML = `<i class="pin">${x.n}</i><span class="what"></span><span class="by">${t.who[x.piece.who]} <i>${t.ai}</i></span><input type="checkbox">${CHECK}`; const box = el.children[3]
    el.onpointerenter = box.onfocus = () => light(el.piece); el.onpointerleave = box.onblur = () => light(null); box.onchange = () => toggle(el.piece); return el
  }, (el, x) => {
    if (x.checks) { if (el.firstChild.textContent !== x.says) el.firstChild.textContent = x.says; el.classList.toggle('bad', x.bad); return void el.classList.toggle('done', x.done) }
    if (!x.piece) return void (x.words && el.classList.toggle('used', !!x.used))
    const p = el.piece = x.piece, [, what, , box] = el.children; el.className = `piece${p.done ? ' done' : p.frame ? ' doing' : ''}${p.kept ? '' : ' off'}${p === app.lit ? ' lit' : ''}`; box.checked = p.kept; box.disabled = !p.done
    const read = p.done && p.kept && p.reads ? min(...[false, true].filter(phone => p.ops.some(o => !o.at || o.at === (phone ? '@mobile' : '@desktop'))).map(phone => contrast(app.files(), p.reads, phone))) : 9, html = p.title[lang] + (read < 4.5 ? ` <em>${fill(t.contrast, decimal(read, lang))}</em>` : ''); if (what.innerHTML !== html) what.innerHTML = html // too pale to be read: it says so
  })
  const waits = refused => app.dropped?.base === app.history.now && !!app.dropped.refused === refused // a proposal set aside can come back: refused, by undoing; undone, by redoing
  function card(focus = document.activeElement) {
    const { history: h, open, range, chosen, held } = app, working = open?.working, n = open?.pieces.filter(p => p.kept).length, all = open?.pieces.length, ready = open && !working && !range, base = app.base()
    rows(open ? [...open.pieces.map((piece, i) => ({ key: `${open.id}/${i}`, piece, n: i + 1 })), ...(open.checks ? [{ key: `${open.id}/remark`, checks: true, says: open.remark ?? (open.reading ? t.reading : t.check), done: !!open.remark, bad: !!open.bad }] : [])] : app.help ? [app.help, ...t.examples].map((words, i) => ({ key: words, [i ? 'words' : 'why']: words })) : PREPARED.map(p => ({ key: p.id, words: p.words[lang], used: !useful(base, p.pieces(base)).length })))
    const on = { keep: ready, refuse: ready, hold: ready, leave: range, skip: working && !range }; for (const name in on) $(`.decide .${name}`).hidden = !on[name]
    $('.keep').textContent = n === all ? t.keepAll : fill(t.keep, n, all); $('.keep').disabled = !n; $('.hold').setAttribute('aria-pressed', held)
    const busy = Object.values(agents).filter(c => c.awake && open?.pieces.some(p => p.who === c.who)).map(c => t.who[c.who]) // "Words and Layout at work"
    say('.said', range ? fill(t.between, range.a.n, range.b.n) : working ? busy.length ? fill(t.works, busy.join(t.and)) : '' : open ? '' : app.said || t.note)
    say('.heard', ready ? fill(t.proposed, all) : !open && app.help || ''); say('.about', chosen && !open ? nameOf(app.styleOf(chosen.e), lang) : ''); say('.compare', range ? t.done : t.compare)
    $('.undo').disabled = !(open || range || waits(true) || h.now.from || h.older); $('.redo').disabled = !!open || !(waits(false) || h.now.next); $('.again').disabled = h.list.length < 2 && !open; $('.compare').disabled = h.list.length < 2; follow(focus)
  }
  const say = (where, text) => { const el = $(where); if (el.textContent !== text) el.textContent = text }

  // ---- The revisions, and the one being made: it is there while it is made, and it can be compared like the others.
  const pending = { get n() { return app.history.list.length + 1 }, get files() { return app.files() }, get from() { return app.history.now } }
  const who = names => names.map(n => t.who[n]).join(', '), lower = s => s[0].toLowerCase() + s.slice(1)
  const what = titles => titles.length > 2 ? fill(t.more, titles[0], titles.length - 1) : titles.map((s, i) => i ? lower(s) : s).join(', ')
  function revisions(files) {
    const { history: h, open, hand, range } = app, still = !open && !hand && !range
    const items = h.list.map((r, i) => ({
      key: r.n, of: r, files: r.files, up: i ? r.from.n - 1 : -1, now: still && r === h.now, by: !i ? 'first' : r.changes[0].who === 'you' ? 'by-you' : 'by-ai', who: i ? who([...new Set(r.changes.map(c => c.who))]) : t.opened,
      what: i ? what(r.changes.map(c => c.title)) : '', on: r.changes.flatMap(c => c.on), phone: i > 0 && r.changes.every(c => phoneOnly(c.ops)),
    }))
    const next = { key: h.list.length + 1, of: pending, files, up: h.now.n - 1, now: !range }
    if (open) items.push({ ...next, waiting: true, by: 'by-ai', who: t.waiting, what: open.working ? '' : t.yours, on: open.pieces.filter(p => p.done && p.kept).flatMap(p => p.on), phone: open.pieces.every(p => p.phone) })
    else if (hand) items.push({ ...next, by: 'by-you', who: t.who.you, what: hand.title, on: hand.on, phone: phoneOnly(hand.ops) })
    const at = r => items.findIndex(x => x.of === r); if (range) items[at(range.a)].end = items[at(range.b)].end = true
    line.show(items, range && { from: at(range.a), to: at(range.b), start: at(range.start) })
  }

  // ---- Asking. A new request takes the place of the one that waits: nothing stays unless it was kept.
  let asked = 0; const field = text => { $('.ask input').value = text; $('.ask').classList.remove('typed') }
  function send(text) {
    text = text.trim(); if (!text || !app.history) return; app.started = true; app.endText()
    const ready = PREPARED.find(p => p.words[lang] === text), answer = ready ? null : understand(text, app.base(), app.chosen && app.styleOf(app.chosen.e)), prepared = ready ?? PREPARED.find(p => p.id === answer.prepared)
    const pieces = prepared ? useful(app.base(), prepared.pieces(app.base())) : answer.pieces.slice(0, 6); crew.stop(); field(text)
    const set = !pieces.length && app.open ? Object.assign(app.open, { refused: true }) : null // no answer: the proposal that waited is one "Undo" away
    Object.assign(app, { open: null, dropped: set, range: null, held: false, lit: null, hint: false, help: pieces.length || prepared || answer.already ? '' : answer.which ? t.which : t.nothing, said: !pieces.length && (prepared || answer.already) ? t.already : '' })
    if (pieces.length) {
      app.chosen = null; app.open = { id: ++asked, asked: text, base: app.history.now, working: true, checks: !pieces.some(p => p.who === 'contrast' || phoneOnly(p.ops)), pieces: pieces.map(p => { let finish; const finished = new Promise(r => finish = r); return { ...p, phone: phoneOnly(p.ops), kept: true, now: null, frame: false, done: false, finished, finish } }) }
      if (app.narrow && app.open.pieces.some(p => p.phone)) { app.view = 'phone'; fit() }
    }
    show(GLIDE); if (app.open) crew.work(app.open)
  }

  // ---- Deciding, one by one or all. Pointing at a piece lights its frames, its line in the list and its lines in the files.
  function light(p) { if (p === app.lit || p && !p.done) return; app.lit = p; show(); if (p) { panel.follow(p); bring(elementOf(app.files(), p.on[0]).key) } }
  function toggle(p) { if (p.done) { p.kept = !p.kept; show(GLIDE) } }
  function close(said = '') { crew.stop(); Object.assign(app, { open: null, lit: null, held: false, said }); field('') }
  /** Once, after the first decision: the button is chosen, and its tag says that it can be pulled. */
  function invite() { if (!app.invited) Object.assign(app, { invited: true, hint: true, chosen: { f: app.narrow ? app.shown() : desk, e: elementOf(app.base(), 'action') } }) }
  function decide(kept) {
    const pins = kept && !calm ? [...root.querySelectorAll('.mark.ai:not(.off) .pin:not([hidden])')].map(b => ({ n: b.textContent, at: b.getBoundingClientRect() })) : []
    if (kept) { const pieces = app.open.pieces.filter(p => p.kept); app.history.add(app.proposed(), pieces.map(p => ({ who: p.who, title: p.title[lang], on: p.on, ops: p.ops }))); close(fill(t.kept, pieces.length)) }
    else { app.dropped = Object.assign(app.open, { refused: true }); close(t.refused) }
    invite(); show(GLIDE); fly(pins, line.element(app.history.now).querySelector('.shot').getBoundingClientRect())
  }
  /** The pins leave the page and settle on the revision they made. */
  function fly(pins, to) {
    const o = root.getBoundingClientRect(); pins.forEach(({ n, at: a }, i) => {
      const el = Object.assign(document.createElement('i'), { className: 'pin flying', textContent: n }), x = a.left - o.left, y = a.top - o.top, dx = to.left + to.width / 2 - a.left - 10, dy = to.top + to.height / 2 - a.top - 10; root.append(el)
      el.animate([{ transform: `translate(${x}px,${y}px)` }, { transform: `translate(${x + dx * .35}px,${y + dy * .2 - 26}px)`, offset: .35 }, { transform: `translate(${x + dx}px,${y + dy}px) scale(.5)`, opacity: .2 }], { duration: 520, delay: i * 45, easing: 'cubic-bezier(.4,.1,.3,1)', fill: 'both' }).onfinish = () => el.remove()
    })
  }

  // ---- Going back, comparing, starting again. Nothing is ever lost: even starting again can be undone.
  const setAside = () => { if (app.open) { app.dropped = app.open; close() } }
  function reopen() { app.open = Object.assign(app.dropped, { working: false, refused: false }); for (const p of app.open.pieces) { p.now = p.ops; p.done = p.frame = true } Object.assign(app, { dropped: null, chosen: null, hint: false }); field(app.open.asked) }
  function step(act) { app.endText(); if (app.range) return leave(); act(); app.said = ''; show(GLIDE) }
  const undo = () => step(() => { const h = app.history; if (app.open) setAside(); else if (waits(true)) reopen(); else if (h.now.from) h.undo(); else if (h.older) app.history = h.older })
  const redo = () => step(() => { if (waits(false)) reopen(); else if (!app.open) app.history.redo() })
  function go(r) { app.endText(); app.range = null; app.said = ''; if (r !== pending) { setAside(); app.history.go(r) } show(GLIDE) }
  function compare(a, b) { if (a === b) return; app.endText(); Object.assign(app, { hint: false, over: null, range: { a: a.n < b.n ? a : b, b: a.n < b.n ? b : a, start: a, at: app.range?.at ?? .5 } }); show(); const on = (app.range.b.changes ?? app.open?.pieces)?.[0]?.on[0], e = on && elementOf(app.range.b.files, on); if (e) bring(e.key) } // on the place that changed
  function leave() { app.range = null; show() }
  function again() { app.endText(); close(); const older = app.history; app.history = Object.assign(new History(older.first.files), { older }); Object.assign(app, { dropped: null, range: null, chosen: null, help: '' }); for (const f of frames) slideTo(f, 0); show(GLIDE) }

  $('.ask').onsubmit = e => { e.preventDefault(); send($('.ask input').value) }; $('.ask input').oninput = e => { app.started = true; $('.ask').classList.toggle('typed', !!e.target.value.trim()) }
  $('.keep').onclick = () => decide(true); $('.refuse').onclick = () => decide(false); $('.skip').onclick = () => clock.finish(); $('.leave').onclick = leave; $('.undo').onclick = undo; $('.redo').onclick = redo; $('.again').onclick = again
  $('.compare').onclick = () => { const { now, list, first } = app.history; app.range ? leave() : compare(now.from ?? first, now.from ? now : list.at(-1)) }
  // "before" shows as long as the button is pressed; after a quick tap, for a short moment
  const hold = $('.hold'), before = yes => { clearTimeout(before.end); if (app.open && app.held !== yes) { app.held = yes; before.at = performance.now(); show() } }, release = () => { if (app.held) before.end = setTimeout(before, performance.now() - before.at < 260 ? 1100 : 0, false) }
  hold.onpointerdown = e => { hold.setPointerCapture(e.pointerId); before(true) }; hold.onpointerup = hold.onpointercancel = hold.onblur = hold.onkeyup = release; hold.oncontextmenu = e => e.preventDefault()
  hold.onkeydown = e => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); before(true) } }
  root.addEventListener('keydown', e => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z' && !e.target.matches('.ask input')) { e.preventDefault(); e.shiftKey ? redo() : undo() }
    if (e.key === 'Escape') { if (app.range) leave(); else if (app.chosen) { app.chosen = null; app.hint = false; show() } }
  })
  for (const f of frames) f.el.onpointerdown = e => { // the line between two revisions is drawn from anywhere on the page
    if (!app.range || e.target.closest('.rest') || e.button) return; e.preventDefault(); f.el.setPointerCapture(e.pointerId); const slide = m => { const r = f.el.getBoundingClientRect(); app.range.at = max(0, min(1, (m.clientX - r.left) / r.width)); marks() }; slide(e)
    f.el.addEventListener('pointermove', slide); f.el.onpointerup = f.el.onpointercancel = () => { f.el.removeEventListener('pointermove', slide); f.el.onpointerup = f.el.onpointercancel = null }
  }

  // ---- Sizes. Side by side, the pages are as large as they can be with the revisions still in sight; on a phone, one at a time.
  let tall = 1243, high // the height of the computer's page when it is opened, measured again if it is seen; the height of the window
  function fit() {
    high = innerHeight
    const bench = $('.bench'), wide = bench.clientWidth, GAP = 34, two = wide >= 1040, narrow = app.narrow = wide < 700
    if (narrow) { phone.scale = min(1, wide / 390); // never from the height of the window: on a phone it changes while one scrolls
      desk.scale = wide / 1200; app.room = app.view === 'desk' ? tall * desk.scale : min(500, wide * 1.26) }
    else { desk.scale = phone.scale = max(.4, min(((two ? wide - 444 : wide) - GAP) / 1590, max(.44, (innerHeight - BAR - (two ? 290 : 60)) / tall))); app.room = tall * desk.scale }
    bench.dataset.shape = narrow ? 'narrow' : two ? 'two' : 'one'; bench.dataset.view = app.view; bench.style.setProperty('--pages', `${narrow ? wide : 1590 * desk.scale + GAP}px`); for (const b of root.querySelectorAll('.which button')) b.setAttribute('aria-pressed', b.dataset.view === app.view)
    for (const f of frames) { f.el.style.width = `${f.page.width * f.scale}px`; f.el.style.height = `${app.room}px`; f.el.style.setProperty('--s', f.scale); if (!narrow) slideTo(f, 0) }
    const o = app.canvas.getBoundingClientRect(), d = (narrow ? app.shown() : desk).el.getBoundingClientRect(); let x = d.right - o.left // at rest, the assistants wait in a row above the page
    for (const c of Object.values(agents).reverse()) { x -= narrow ? min(27, wide * .07) : c.el.offsetWidth + 10; const seat = { x, y: d.top - o.top - (narrow ? 33 : 46) }, resting = c.hold === c.seat; c.seat = () => seat; if (resting) c.hold = c.seat }
  }
  const slideTo = (f, pan) => { f.pan = pan; f.sheet.style.setProperty('--pan', `${pan}px`) }, below = f => max(0, max(f.page.host.offsetHeight, app.range && f.older ? f.older.host.offsetHeight : 0) * f.scale - app.room) // what the frame does not show
  const glide = (f, to, from = f.pan) => clock.run(420, u => slideTo(f, from + (to - from) * (1 - (1 - u) ** 3)))
  /** The pages slide in their frames to show the place being worked on, when it is out of sight. */
  function bring(key) { return Promise.all(frames.filter(visible).map(f => {
    const b = f.page.box(key), from = f.pan, { room } = app, out = b.y - from < min(20, b.y) || b.y + min(b.h, room * .6) - from > room - 24, to = out ? max(0, min(below(f), b.y - room * .3)) : from
    return abs(to - from) > 2 && glide(f, to)
  })) }
  /** The handle beside a frame, when the page is longer than it: how much is shown, and where. It is pulled, or moved with the keys. */
  function rest(f) {
    const el = f.el.lastChild, more = below(f), all = app.room + more; el.hidden = more < 12; if (el.hidden) return
    el.style.setProperty('--part', app.room / all); el.style.setProperty('--from', f.pan / all); el.setAttribute('aria-valuenow', Math.round(100 * f.pan / more))
  }
  for (const f of frames) {
    const el = f.el.lastChild, to = pan => { slideTo(f, max(0, min(below(f), pan))); marks() }, all = () => (app.room + below(f)) / app.room
    el.onpointerdown = e => {
      if (e.button) return; e.preventDefault(); e.stopPropagation(); app.started = true; el.setPointerCapture(e.pointerId); el.classList.add('held'); const y = e.clientY - el.getBoundingClientRect().top
      if (y < f.pan / all() || y > (f.pan + app.room) / all()) to(y * all() - app.room / 2); const first = f.pan; el.onpointermove = m => to(first + (m.clientY - e.clientY) * all()) // beside the handle, the page comes there at once
      el.onpointerup = el.onpointercancel = () => { el.classList.remove('held'); el.onpointermove = el.onpointerup = el.onpointercancel = null }
    }
    el.onclick = e => e.stopPropagation(); el.onkeydown = e => { const { room } = app, by = { ArrowDown: 60, ArrowUp: -60, PageDown: room * .8, PageUp: -room * .8, Home: -1e5, End: 1e5 }[e.key]; if (by) { e.preventDefault(); e.stopPropagation(); to(f.pan + by) } }
  }
  for (const b of root.querySelectorAll('.which button')) b.onclick = () => { app.view = b.dataset.view; fit(); show() }

  // ---- Over the page, the visitor's cursor is one of them: the same arrow in the other colour. The browser moves it, so it never lags.
  function pointer() {
    const style = getComputedStyle(root), font = `600 12.5px ${style.fontFamily}`, picture = s => {
      const c = document.createElement('canvas'), g = c.getContext('2d'), p = new Path2D(ARROW); g.font = font; const w = g.measureText(t.who.you).width; c.width = (w + 32) * s; c.height = 38 * s; g.scale(s, s)
      Object.assign(g, { font, lineJoin: 'round', lineWidth: 2.4, strokeStyle: '#fff', textBaseline: 'middle' }); g.stroke(p); g.fillStyle = style.getPropertyValue('--mark-you'); g.fill(p); g.beginPath(); g.roundRect(13, 13, w + 15, 21, 4); g.fill(); g.fillStyle = '#fff'; g.fillText(t.who.you, 20.5, 24); return `url(${c.toDataURL()})`
    }
    const one = picture(1), sharp = `image-set(${one} 1x, ${picture(2)} 2x) 1 1, default`; app.canvas.style.setProperty('--pointer', CSS.supports('cursor', sharp) ? sharp : `${one} 1 1, default`)
  }

  // ---- Opening the files, then waiting for eyes: the first request types itself, once, when the pages can be seen.
  let seen = false, wanted = true; const run = () => seen && wanted && !document.hidden ? clock.resume() : clock.pause()
  async function begin() {
    if (app.started) return; app.started = true; const words = PREPARED[0].words[lang], input = $('.ask input'); await clock.run(600)
    for (let i = 0; i <= words.length; i++) { // it stops as soon as the visitor does something else
      if (input.value !== words.slice(0, i) || app.open) return; if (app.chosen) return field(''); if (i === words.length) break
      input.value = words.slice(0, i + 1); await clock.run(i === words.length - 1 ? 300 : 26)
    }
    send(words)
  }
  const files = NAMES.map(n => fetch(new URL(`alder-mill/${n}`, import.meta.url)).then(r => r.text())), faces = ['500 18px Fira', '400 18px Inter', '700 18px Inter', '13px JB'].map(f => document.fonts.load(f).catch(() => {}))
  Promise.all([...files, ...faces]).then(texts => {
    app.history = new History(Object.fromEntries(NAMES.map((n, i) => [n, openFile(n, texts[i])]))); clock.hurry = calm; fit(); show(); tall = desk.page.host.offsetHeight || tall; fit(); show(); pointer()
    new ResizeObserver(() => { fit(); show() }).observe($('header')); addEventListener('resize', () => { if (!app.narrow && high !== innerHeight) { fit(); show() } }); document.addEventListener('visibilitychange', run)
    new IntersectionObserver(list => { const e = list.at(-1); seen = e.isIntersecting; run(); if (e.intersectionRatio > .5) begin() }, { threshold: [0, .1, .51] }).observe(app.canvas)
  })
  return { pause() { wanted = false; run() }, resume() { wanted = true; run() }, /** the text of each file, as it stands */ get files() { return Object.fromEntries(NAMES.map(n => [n, app.files()[n].map(l => l.t).join('\n')])) } }
}

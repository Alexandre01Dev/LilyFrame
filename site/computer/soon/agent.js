// The small program that plays the agent. It knows what was asked and nothing of the way: at each step it reads the page as it is now, as a list of
// roles and names, and decides from that list alone. Nothing is recorded: change the page under it, and it goes on from what it finds.
import { browser } from './browser.js'

const { min } = Math, tidy = s => s.replace(/\s+/g, ' ').trim(), escape = s => s.replace(/[&<>"]/g, c => `&#${c.charCodeAt()};`), has = (s, part) => s.toLowerCase().includes(part.toLowerCase())
const ROLES = { A: 'link', BUTTON: 'button', H1: 'heading', H2: 'heading', P: 'paragraph' }

/** The page as a list of roles and names, from top to bottom. `short` is the name one says aloud, `word` the text that holds it. */
export function readPage(doc) {
  return [...doc.querySelectorAll('a[href], button, h1, h2, input, p')].filter(e => e.checkVisibility() && !e.closest('[inert]') && !(e.tagName === 'P' && e.querySelector('a, input'))).map(e => {
    const text = e.labels?.[0] ?? e, word = (text.querySelector('b') ?? text).firstChild
    return { e, role: ROLES[e.tagName] ?? (e.type === 'radio' ? 'radio' : 'textbox'), name: tidy(text.textContent), short: tidy(word?.data ?? ''), word, value: e.type === 'text' ? e.value : '', checked: e.checked, disabled: e.disabled }
  }).filter(n => n.name)
}

/** What to do next: an act on a thing of the page, with the line that says it; or { over } when there is nothing to do any more. `seen`: the games that did not suit. */
export function decide(page, goal, seen, t) {
  const all = role => page.filter(n => n.role === role), by = (role, words) => page.find(n => n.role === role && words.test(n.name)), quote = s => `'${s.replace(/'/g, '\\\'')}'`
  const press = (on, say) => ({ act: 'press', on, line: `page.getByRole('${on.role}', { name: ${quote(on.short)} })`, end: '.click()', say }), fill = (on, value) => ({ act: 'fill', on, value, line: `page.getByLabel(${quote(on.short)})`, end: `.fill(${quote(value)})`, say: t.says.fill(value) })
  const suits = s => { const m = t.page.fits.exec(s); return !!m && goal.number >= m[1] && goal.number <= (m[2] ?? m[1]) }
  const only = list => list.length === 1 ? list[0] : undefined, title = all('heading')[0], leave = why => { const way = by('link', t.page.back) ?? all('link')[0]; seen.add(title?.name); return way ? press(way, t.says.leave(why)) : { over: t.stuck } }

  // is it done? the page itself says so, for this day and this many people
  const said = all('heading').find(n => has(n.name, t.page.booked(goal.day))), many = all('paragraph').some(n => n.name.includes(`${goal.number} ${t.page.table}`))
  if (said && many) return { act: 'check', on: said, line: `expect(page.getByText(${quote(said.short)}))`, end: '.toBeVisible()', say: t.says.check }

  // a form with days in it: a game. The day may have another name now: then it is the one with its number, or the only one with a new name
  const days = all('radio')
  if (days.length) {
    const facts = all('paragraph').find(n => t.page.fits.test(n.name)), day = days.find(n => has(n.name, goal.day)) ?? days.find(n => /\d/.test(goal.day) && n.name.includes(/\d+/.exec(goal.day)[0])) ?? only(days.filter(n => !t.page.days.some(d => has(n.name, d))))
    if (!day) return { over: t.stuck }
    goal.day = day.short
    if (facts && !suits(facts.name)) return leave(facts.name)
    if (day.disabled) return leave(day.name)
    if (!day.checked) return { act: 'press', on: day, line: `page.getByText(${quote(day.short)})`, end: '.click()', say: t.says.tick(day.short) }
    const count = by('textbox', t.page.players) ?? all('textbox')[0], book = by('button', t.page.book) ?? all('button')[0]
    if (count && count.value !== `${goal.number}`) return fill(count, `${goal.number}`)
    return book ? press(book, t.says.press(book.short)) : { over: t.stuck }
  }

  // a list: is one already booked for that day? If not, search, then open the first game that suits and was not seen yet
  const mine = all('link').find(n => has(n.name, t.page.booked(goal.day)) && !seen.has(n.short)); if (mine) return press(mine, t.says.open(mine.short))
  const search = by('textbox', t.page.search) ?? all('textbox')[0], query = t.page.query(goal.number)
  if (!search) return leave('')
  if (search.value !== query) return fill(search, query)
  const game = all('link').find(n => suits(n.name) && !has(n.name, t.page.booked('')) && !seen.has(n.short))
  return game ? press(game, t.says.open(game.short)) : { over: t.none(t.numbers[goal.number], goal.word) }
}

export function agent(root, t, lang, still) {
  const pick = (k, all, on, name) => `<label class="pick"><b></b><select data-k="${k}" aria-label="${name}">${Object.entries(all).map(([v, s]) => `<option value="${v}"${v === on ? ' selected' : ''}>${s}</option>`).join('')}</select></label>`
  root.innerHTML = `
<div class="told"><h2>${t.title} <span class="version-badge">${t.soon}</span></h2><p>${t.lead}</p></div>
<p class="ask">${t.ask[0]}${pick('number', t.numbers, '5', t.number)}${t.ask[1]}${pick('day', { ...t.days }, '1', t.day)}${t.ask[2]}</p>
<div class="window"></div>
<div class="below"><button type="button" class="hand"></button><b role="status"></b><span>${t.small}</span></div>
<details class="mind"><summary>${t.tree}</summary><h3>${t.tree}</h3><p>${t.change}</p><ul class="tree"></ul><h3>${t.steps}</h3><ol class="steps"></ol></details>`
  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)], tree = $('.tree'), steps = $('.steps'), hand = $('.hand')
  const goal = {}, seen = new Set()
  let win, page = [], read, held = null, life = null, timer = 0, state = 'new' // new, going, yours (the visitor has the hand) or over

  // ---- over the page: what it reads, what it is about to touch, its pointer. A hand on the page stops it at once; a finger only when it taps, for it may be scrolling
  const view = browser($('.window'), t, lang, {
    ready(w) { win = w; for (const what of ['pointerdown', 'click', 'keydown']) win.addEventListener(what, e => { if (e.isTrusted && !(what === 'pointerdown' && e.pointerType === 'touch')) yours() }, true); win.addEventListener('scroll', () => around(...boxed)); look(); if (wanted) scene.met() },
    touched: () => yours(), changed() { look(); if (state !== 'going') around(null) },
  })
  view.over.innerHTML = `<i class="around"></i><div class="pointer"><div><svg viewBox="0 0 30 34"><path d="M3 2.5 L25.5 18.6 L15.4 20.2 L21 30.6 L16.3 33 L10.8 22.6 L3.6 29.6 Z"/></svg><b>${t.label}</b></div></div>`
  const box = $('.around'), pointer = $('.pointer')
  let boxed = [null]
  const place = ({ e, role }) => { const { left, top, right, bottom } = e.getBoundingClientRect(); return { left, top, width: (role === 'radio' ? e.labels[0].getBoundingClientRect().right : right) - left, height: bottom - top } }
  const cover = (e, r, by) => Object.assign(e.style, { left: r.left - by + 'px', top: r.top - by + 'px', width: r.width + 2 * by + 'px', height: r.height + 2 * by + 'px' })
  function around(n, kind = 'on') { boxed = [n, kind]; box.className = `around ${n ? kind : ''}`; if (n) cover(box, place(n), 6) }
  function point(n) { // across and down at two paces: the pointer does not go straight, no hand does
    const { top, height } = place(n), h = win.innerHeight; if (top < 0 || top + height > h) win.scrollBy(0, top + height / 2 - h / 2)
    const r = place(n); pointer.style.transform = `translateX(${r.left + (n.role === 'radio' ? r.width + 6 : ['textbox', 'heading'].includes(n.role) ? r.width - 28 : min(r.width * .5, 190))}px)`; pointer.firstChild.style.transform = `translateY(${r.top + r.height * .62}px)`; around(n)
  }
  function rest() { pointer.style.transform = pointer.firstChild.style.transform = '' } // aside, at the edge of the page
  function scan() { for (const e of $$('.read')) e.remove(); if (!still) view.over.append(...page.map((n, i) => { const s = document.createElement('s'); s.className = 'read'; s.style.animationDelay = i * 26 + 'ms'; cover(s, place(n), 3); s.onanimationend = () => s.remove(); return s })) }

  // ---- beside the page: the list, and the lines. A name one is writing in is left alone
  function look() {
    if (!win) return
    page = readPage(win.document); if (document.activeElement?.closest?.('.tree') === tree) return
    tree.innerHTML = page.slice(0, 12).map((n, i) => `<li data-i="${i}"><i>${n.role}</i> ${n.role === 'paragraph' ? escape(n.short) : `<span contenteditable="plaintext-only" role="textbox" spellcheck="false" aria-label="${escape(t.rename(n.short))}">${escape(n.short)}</span>`}${n.name === n.short ? '' : `<em>${escape(n.name.slice(n.short.length))}</em>`}${n.value ? `<u>${escape(n.value)}</u>` : ''}${n.checked ? '<u>\u2713</u>' : ''}</li>`).join('') + (page.length > 12 ? `<li class="more">${t.more(page.length - 12)}</li>` : '')
    mark()
  }
  const find = () => page.find(n => n.role === held.on.role && has(n.name, held.name)), say = s => { $('.below b').textContent = s }
  function mark() { const i = held ? page.indexOf(find()) : -1; $$('.tree li').forEach((li, j) => li.classList.toggle('on', j === i)) }
  const whole = s => escape(s).replace(/(\{.*\}|'(?:[^'\\]|\\.)*')\)*/g, '<span>$&</span>') // a line that is too long is cut between two of its parts, not inside one
  function put({ line, end }) { const li = document.createElement('li'); li.innerHTML = `await ${whole(line)}<wbr>${whole(end)}`; steps.append(li); while (steps.children.length > 7) steps.firstChild.remove(); return li }

  // ---- its life, step after step. Each `yield` is a moment to wait: whoever stops it takes the clock away, and nothing else has to know
  function* live() {
    const lost = function* () { say(t.lost(held.name)); held.li.className = 'lost'; held = null; yield 1900 }
    if (held) { look(); if (find()) { held.li.remove(); held = null } else yield* lost() } // it was stopped just before a line: is what it was going to touch still there?
    for (let n = 0; n < 40; n++) {
      look(); around(null); say(t.says.read); if (win.shelf.path !== read) { read = win.shelf.path; scan(); yield 460 }
      yield 340
      look(); const next = decide(page, goal, seen, t)
      if (next.over) { rest(); return say(next.over) }
      held = { ...next, name: next.on.short, li: put(next) }; mark(); say(held.say); point(held.on); yield 640
      look(); const now = find(), { act, value, li } = held; if (!now) { yield* lost(); continue }
      const { e } = now
      if (act === 'fill') { e.value = ''; for (const c of value) { e.value += c; e.dispatchEvent(new Event('input', { bubbles: true })); yield 70 } }
      if (act === 'press') { around(now, 'press'); yield 150; held = null; e.click() } // not its label: that would take the focus from where the visitor has it
      li.className = 'done'; held = null; mark()
      if (act === 'check') { around(now, 'good'); return say(t.done) }
      yield 430
      if (still) yield 'next'
    }
    say(t.stuck)
  }
  const LABELS = { new: 'start', going: 'stop', yours: 'resume', over: 'again' }
  function turn(now) { state = now; root.dataset.state = now; hand.textContent = t[still && now !== 'over' ? 'next' : LABELS[now]] }
  function tick() { const { value, done } = life.next(); if (done) { life = null; turn('over') } else if (value !== 'next') timer = setTimeout(tick, still ? 0 : value) }
  function go() { clearTimeout(timer); life ??= live(); turn('going'); tick() }
  /** The visitor takes the hand: the program lets go at once, and keeps in mind only the line it was about to play. */
  function yours() { if (state !== 'going' || still) return; clearTimeout(timer); life = null; around(null); turn('yours'); say(t.yours) }
  function fresh() { clearTimeout(timer); seen.clear(); held = life = null; steps.textContent = '' }
  hand.onclick = () => { if (!win) return; if (state === 'going' && !still) return yours(); if (state === 'over') { fresh(); read = undefined; win.shelf.reset() } go() }

  // ---- what is asked can be changed: it begins again, from the page as it is
  const ask = () => { for (const s of $$('select')) { const o = s.selectedOptions[0]; s.previousSibling.textContent = o.textContent; if (s.dataset.k === 'number') goal.number = +s.value; else Object.assign(goal, { word: o.textContent, day: t.page.days[s.value] }) } }
  $('.ask').onchange = () => { ask(); fresh(); if (win && state !== 'new') go() }
  ask()

  // ---- a name can be changed in the list, and it changes in the page; pointing at a line shows its thing
  const node = e => page[e.target.closest?.('li')?.dataset.i] ?? null
  tree.addEventListener('focusin', () => yours()); tree.addEventListener('focusout', () => setTimeout(look))
  tree.oninput = e => { const n = node(e), now = tidy(e.target.textContent); if (n && now) { win.shelf.rename(n.short, now); n.word.data = n.word.data.replace(n.short, now); n.name = n.name.replace(n.short, now); n.short = now; around(n) } }
  tree.onkeydown = e => { if (e.key === 'Enter' || e.key === 'Escape') { e.preventDefault(); e.target.blur() } }
  tree.onpointerover = e => { if (state !== 'going') around(node(e)) }; tree.onpointerleave = () => { if (state !== 'going') around(null) }

  const wide = matchMedia('(min-width: 720px)'), fold = () => { $('.mind').open = wide.matches }; wide.addEventListener('change', fold); fold(); turn('new')
  let met = false, wanted = false
  const scene = {
    /** The first time one really sees it, it begins by itself. */
    met() { if (met || still) return; wanted = !win; if (win) { met = true; if (state === 'new') go() } },
    pause() { wanted = false; clearTimeout(timer) }, resume() { if (state === 'going' && life && !still) { clearTimeout(timer); timer = setTimeout(tick, 300) } },
    get state() { return state },
  }
  return scene
}

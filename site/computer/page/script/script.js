// "Your JavaScript, as it is": a few lines of ordinary JavaScript, the page they move, and the light that goes from one to the other by
// V8 and LilyFrame. One presses in the page and sees which lines answer; one changes a line and the page follows.
// script(root, { lang }) fills an empty section and answers { pause(), resume() }.
import { strings } from './words.js'
import { colour } from './colours.js'
import { light } from './light.js'
import * as frame from './frame.js'
import * as engine from './engine.js'
import { perf } from '../../perf/perf.js'
import { ENDLESS } from './guard.js'

const here = import.meta.url, GOOD = 'delivered', BAD = 'sunk', NOWHERE = { x: 0, y: 0, width: 0, height: 0 }, wait = (time) => new Promise((then) => setTimeout(then, time))
const PAD = 'M58 2C90 2 114 10 114 21S90 40 58 40 2 32 2 21 26 2 58 2Z'
const pad = (name, [title, does, note], flower) => `<div class="station ${name}"><p><b>${title}</b> <span>${does}</span> <small>${note}</small></p><svg viewBox="0 0 116 48" aria-hidden="true"><ellipse class="ring" cx="58" cy="22" rx="56" ry="20"/><path class="under" d="${PAD}" transform="translate(0 4)"/><path class="leaf" d="M58 21 98 6.500C109 10 114 15 114 21 114 32 90 40 58 40S2 32 2 21 26 2 58 2C68 2 77 2.800 85 4.300Z"/><path class="veins" d="M58 21 14 13M58 21 20 32M58 21 58 38M58 21 100 31M58 21 40 4"/>${flower}</svg></div>`
const FLOWER = '<g class="flower"><path d="M34 22c-9-2-14-8-14-15 8 1 14 6 16 13zM42 22c9-2 14-8 14-15-8 1-14 6-16 13z"/><path d="M37 23c-6-6-8-12-6-19 6 4 9 10 8 18zM39 23c6-6 8-12 6-19-6 4-9 10-8 18z"/><path d="M38 24c-5-7-5-15 0-22 5 7 5 15 0 22z"/></g>'
const LAMP = '<g class="lamp"><path d="M31 8h14l2 13c-3 2.500-15 2.500-18 0z"/><path d="M33 8c0-6 10-6 10 0"/></g>'

export function script(root, { lang = 'en' } = {}) {
  const t = strings[lang] || strings.en, $ = (what) => root.querySelector(what)
  root.classList.add('script')
  root.innerHTML = `<div class="head"><h2>${t.title}</h2><p>${t.lead}</p></div>
<div class="bench">
  <div class="sheet"><p class="name"><code>order.html</code><span>${t.press}</span></p><div class="stage"></div></div>
  <div class="way">${pad('v8', t.v8, LAMP)}${pad('lily', [t.lily[0], t.lily[1], ''], FLOWER)}</div>
  <div class="lines"><p class="name"><code>order.js</code><span>${t.change}</span></p>
    <div class="paper"><ol aria-hidden="true"></ol><textarea aria-label="${t.editor}" spellcheck="false" autocapitalize="off" autocomplete="off" autocorrect="off" wrap="soft"></textarea><button class="attempt" type="button">${t.attempt}</button>
      <p class="foot"><span class="said"></span><button class="again" type="button" hidden>${t.back}</button></p></div></div>
  <button type="button" class="see-order" hidden>${lang === 'fr' ? 'Voir le résultat' : 'See the result'}</button>
  <p class="heard" role="status"></p>
</div>
<p class="behind">${t.behind}</p><p class="quiet">${t.quiet}</p>`

  const stage = $('.stage'), list = $('ol'), field = $('textarea'), attempt = $('.attempt'), pads = [...root.querySelectorAll('.station svg')], bench = $('.bench')
  const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches, way = light(bench, { ends, pads })
  let code = t.code, page = null, over = null, able = engine.possible()   // the page, LilyFrame's drawing over it, whether to ask for one
  let done = [], turn = 0, quiet = true, fault = null                     // the gestures made on it, which run is the last, whether to listen
  let near = false, touched = false, shown = false, paused = false, failed = 0, pace = 2.1, last = 0, playing = false, waiting = [], lit = []

  // ---- Where things are ----
  /** The two ends of a link: a line of the script, an element of the page (or the edge of the page nearest to it). */
  function ends({ line, box }) {
    const from = bench.getBoundingClientRect(), at = (element) => { const { left, top, right, bottom, width, height } = element.getBoundingClientRect(); return { left: left - from.left, top: top - from.top, right: right - from.left, bottom: bottom - from.top, x: left - from.left + width / 2, y: top - from.top + height * .44 } }
    const sheet = at(stage), paper = at($('.paper')), row = list.children[line - 1] && at(list.children[line - 1]), v8 = at(pads[0]), lily = at(pads[1]), stacked = paper.top > sheet.bottom
    const middle = (from, size, low, high) => Math.min(high, Math.max(low, from + size / 2))
    return { stacked, v8: [v8.x, v8.y], lily: [lily.x, lily.y],
      from: stacked ? [v8.x, paper.top] : [paper.right, row ? row.top + (row.bottom - row.top) / 2 : paper.y],
      to: stacked ? [middle(sheet.left + box.x, box.width, sheet.left + 24, sheet.right - 24), sheet.bottom] : [sheet.left, middle(sheet.top + box.y, box.height, sheet.top + 24, sheet.bottom - 24)] }
  }
  function placed() {
    const row = [...list.children].find((one) => one.textContent.includes(`'${GOOD}'`))
    attempt.hidden = !row
    if (row) attempt.style.top = row.offsetTop + 'px'
    way.size()
  }
  /** A light around an element of the page: for a moment, or for as long as it has the keys. */
  function ring(number, name = 'touched') {
    const box = page?.box(number)
    if (!box) return null
    const one = Object.assign(document.createElement('i'), { className: name }), { round } = box
    one.style.cssText = `left:${box.x - 6}px;top:${box.y - 6}px;width:${box.width + 12}px;height:${box.height + 12}px;border-radius:${/%/.test(round) ? round : `${(parseFloat(round) || 8) + 6}px`}`
    stage.append(one)
    if (name === 'touched') setTimeout(() => one.remove(), 1100)
    return one
  }

  // ---- The script, as one reads and writes it ----
  function write(text) {
    if (field.value !== text) field.value = text
    list.innerHTML = colour(text).map((line) => `<li><span>${line || ' '}</span></li>`).join('')
    lit.forEach((line) => list.children[line - 1]?.classList.add('on'))
    $('.again').hidden = text === t.code
    $('.see-order').hidden = text === t.code
    placed()
  }
  function say(text = '', wrong = false) { $('.said').textContent = text || t.yours; $('.foot').classList.toggle('wrong', wrong) }
  const blame = () => say(t.fault(fault.line, fault.text === ENDLESS ? t.endless : fault.text), true)
  function show(line) { if (!lit.includes(line)) lit.push(line); list.children[line - 1]?.classList.add('on') }
  function dark() { lit = []; for (const row of list.children) row.classList.remove('on'); way.clear(); pads.forEach((pad) => pad.classList.remove('lit')) }

  // ---- What the page and its script say ----
  /** Somebody pressed: the light leaves the page and goes to the line that listens; the script runs when it is there. */
  async function pressed(number, line, x, y) {
    touched = true
    const quick = performance.now() - last < 700; last = performance.now()
    waiting = []; dark(); ring(number)
    await way.out({ line, box: page.box(number) || NOWHERE }, quick ? 0 : 230 * pace)
    show(line); done.push(number)
    over?.press(number, x, y); page.press(number, x, y)
  }
  /** The script did something: its line lights up, and the light goes back to what it changed. */
  function stepped({ line, what, number }) {
    if (quiet || what === 'listen' || waiting.length > 7 || waiting.some((one) => one.line === line && one.number === number)) return
    waiting.push({ line, number })
    if (!playing) answer()
  }
  async function answer() {
    playing = true
    await 0
    while (waiting.length) {
      const { line, number } = waiting.shift(), box = number >= 0 && page.box(number)
      show(line)
      if (box) way.back({ line, box }, 300 * pace).then(() => ring(number))
      await wait(85 * pace)
    }
    playing = false; pace = Math.max(1, pace - .7)
    $('.heard').textContent = t.answered([...lit].sort((a, b) => a - b))
  }

  // ---- The page, run again with the script as it is now ----
  /** The browser's page, new, and LilyFrame's drawing over it: with it when it is quick, a moment later when it is not. `also`: a gesture
   *  to make then, in the light. */
  async function run(also) {
    const mine = ++turn, made = done.length, before = done.filter((one) => one !== also), first = !page
    let keys = null
    fault = null
    const next = await frame.open({ place: stage, address: address(), title: t.page, code, heard: {
      press: pressed, step: (step) => mine === turn && !over && stepped(step), fault(what) { if (mine !== turn) return; fault = what; if (!quiet) blame() },
      move: (x, y) => over?.move(x, y), focus(number) { keys?.remove(); keys = over && ring(number, 'keys') },
    } })
    if (mine !== turn || fault?.syntax) { if (mine === turn) blame(); return next.close() }
    quiet = true
    next.still(true); before.forEach((number) => next.press(number))
    const drawing = first ? null : draw(before), drawn = await Promise.race([drawing, wait(400)])
    if (before.length) await wait(60)
    if (mine !== turn) { drawing?.then((one) => one?.close()); return next.close() }
    page?.close(); over?.close()
    if (field === document.activeElement) setTimeout(() => frame.ready(stage, address(), t.page), 500)
    page = next; page.show(); over = drawn || null; over?.show(); named()
    if (fault) blame(); else say()
    way.rest({ line: 6, box: page.box(page.find('.pick + .pick')) || NOWHERE })
    const since = done.slice(made); done = [...before, ...since]
    for (const number of since) { page.press(number); over?.press(number) }   // (pressed on the page before, while this one came)
    await new Promise((then) => requestAnimationFrame(() => requestAnimationFrame(then)))
    next.still(false); quiet = false
    if (first) { cover(); begin() } else if (!drawn && drawing) cover(drawing, before.length)
    if (also !== undefined) press(also)
  }
  /** LilyFrame's drawing of this page and script, with these gestures done. None when this browser cannot, when nobody is near, or when
   *  the script asks the engine for something that it does not do yet. */
  async function draw(presses) {
    if (!able || !near) return null
    const mine = turn
    let drawn = null, follows = true
    const heard = { stopped, step: (step) => mine === turn && over && stepped(step), fault() { if (mine !== turn || fault) return; follows = false; if (over && over === drawn) lifted() } }
    try { drawn = await engine.open({ place: stage, address: address(), code, presses, heard }); failed = 0 } catch (error) {
      if (mine !== turn) return null
      if (!failed++) return draw(presses)                             // (a machine that was too busy: once more)
      stopped(); console.info('Drawn by the browser.', error); return null
    }
    if (!near) engine.leave(stage)
    else if (drawn && !follows) drawn.close()
    else return drawn
    return null
  }
  /** It comes over the page that runs already, with what was done there since it was asked for (it knows the first `known` gestures). */
  async function cover(drawing = draw([...done]), known = done.length) {
    const mine = turn, drawn = await drawing
    if (!drawn) return
    done.slice(known).forEach((number) => drawn.press(number)); if (done.length > known) await wait(150)
    if (mine !== turn || !near || over) return drawn.close()
    over = drawn; over.show(); named()
  }
  /** The browser's page is seen again: the engine stopped, one is far, or the script asks for something it does not do yet. */
  function lifted() { over?.close(); over = null; named() }
  function stopped() { able = false; lifted(); engine.leave(stage) }
  const address = () => new URL(`order/order.${lang}.html`, here).href, named = () => { $('.lily small').textContent = t.lily[2][over ? 'engine' : 'frame'] }
  /** A gesture made for the visitor. */
  const press = (number) => { const line = page.line(number); return line ? pressed(number, line) : page.press(number) }

  // ---- The visitor writes ----
  let later = 0
  field.addEventListener('focus', () => frame.ready(stage, address(), t.page), { once: true })
  field.addEventListener('input', () => { touched = true; code = field.value; lit = []; write(code); clearTimeout(later); later = setTimeout(() => { dark(); run() }, 420) })
  /** The word is changed under one's eyes, then the order is given again. */
  $('.see-order').addEventListener('click', () => {
    const sheet = $('.sheet')
    sheet.tabIndex = -1
    sheet.focus({ preventScroll: true })
    sheet.scrollIntoView({ block: 'center' })
  })
  attempt.addEventListener('click', async () => {
    const at = code.indexOf(`'${GOOD}'`) + 1, before = code.slice(0, at), after = code.slice(at + GOOD.length), letters = [...GOOD].map((_, i) => GOOD.slice(0, -1 - i)).concat([...BAD].map((_, i) => BAD.slice(0, i + 1)))
    const had = document.activeElement === attempt
    touched = true; clearTimeout(later); dark()
    for (const word of still() ? [BAD] : letters) { write(code = before + word + after); await wait(still() ? 0 : 42) }
    if (had) $('.again').focus({ preventScroll: true })               // (this button goes with the word it changes)
    run(page.find('.order'))
  })
  $('.again').addEventListener('click', () => { code = t.code; done = []; clearTimeout(later); dark(); write(code); run(); attempt.focus({ preventScroll: true }) })

  // ---- It opens when it is near, and shows itself once if nobody has touched it ----
  write(code); say(); named()
  new ResizeObserver(placed).observe(bench)
  new IntersectionObserver(([{ isIntersecting }]) => {
    if (isIntersecting && !page && !turn) run()
  }, { rootMargin: '400px' }).observe(root)
  // LilyFrame's drawing only where the machine has shown that it has the room; its memory goes when one is far.
  const drawing = perf.scene(stage, { from: 'light', keepMotion: true, load() { near = true; if (page && !over) return cover() }, draw: () => false, free() { near = false; lifted(); engine.leave(stage) } })
  const parts = new Map(), seen = new IntersectionObserver((all) => { for (const { target, intersectionRatio } of all) parts.set(target, intersectionRatio); begin() }, { threshold: [.45, .75] })
  /** Once, a flower is asked for for the visitor: when the page and the lines that will answer are both in view. */
  async function begin() {
    const now = () => page && !touched && !shown && !paused && parts.get(stage) >= .75 && parts.get(list) >= .45
    if (!now()) return
    await wait(700)
    if (now()) { shown = true; seen.disconnect(); press(page.find('.pick + .pick')) }
  }
  seen.observe(stage); seen.observe(list)
  return { pause() { paused = true }, resume() { paused = false; begin() }, get drawn() { return over ? 'engine' : 'frame' } }
}

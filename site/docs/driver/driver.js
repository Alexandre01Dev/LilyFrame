// A test one can change, and the page it is played on. The hand of an assistant takes the words of each line, carries them to the page, and uses them there or
// holds them against what the page says (show.js). This file holds the pieces together: the two files, one run at a time, what the tool says, what to do next.
//   const d = driver(root, { lang, example, examples }); await d.run(); d.pause(); d.resume(); d.stop(); d.mend(); d.show('list'); d.text; d.destroy()
import { read, aim, Unreadable } from './reader.js'
import { play, FRAME } from './play.js'
import { time, Stopped } from './time.js'
import { hand as drawn } from './hand.js'
import { editor, safe } from './code.js'
import { pageWindow } from './window.js'
import { showing } from './show.js'
import { EXAMPLES, T } from './strings.js'

const layout = (t, examples) => `
<div class="asks" role="group" aria-label="${t.which}">${examples.map(e => `<button type="button" data-ask="${e}"><b>${t.ask[e]}</b></button>`).join('')}</div>
<div class="stage">
  <div class="test">
    <div class="bar"><div class="files" role="group" aria-label="${t.files}"><button type="button" data-file="test"></button><button type="button" data-file="page"></button></div><button type="button" class="go"></button></div>
    <div class="edit"></div>
    <p class="cmd"></p>
    <div class="out"><div class="lines" role="log" aria-live="polite"></div><div class="shots"></div></div>
    <div class="next"></div>
  </div>
  <div class="window"><header><i></i><i></i><i></i><b></b><span></span></header><div class="sheet"><iframe title="${t.window}"></iframe><iframe title="${t.window}"></iframe><div class="marks"></div><div class="flash"></div></div></div>
</div>
<p class="aside">${t.note}</p>
<div class="air" aria-hidden="true"></div>`

/** Where there is less room, a line of more than `most` letters goes on at the next one: before its last call, then before its braces. */
const folded = (text, most) => [[/^(\s*)(.*\))\.(\w+\(.*\);)$/, '$1$2\n$1  .$3'], [/^(\s*)(.*,) (\{.*)$/, '$1$2\n$1    $3']].reduce((s, [cut, into]) => s.replace(/^.*$/gm, l => l.length <= most ? l : l.replace(cut, into)), text)
/** Where line n begins. */
const begins = (text, n) => text.split('\n').slice(0, n - 1).reduce((at, l) => at + l.length + 1, 0)

export function driver(root, { lang = document.documentElement.lang, example = 'words', examples = Object.keys(EXAMPLES), speed = 1 } = {}) {
  const tongue = T[lang?.slice(0, 2)] ? lang.slice(0, 2) : 'en', t = T[tongue], calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  root.classList.add('driver'); root.innerHTML = layout(t, examples); if (examples.length < 2) root.querySelector('.asks').remove()
  const $ = s => root.querySelector(s), go = $('.go'), lines = $('.lines'), shelf = $('.shots'), next = $('.next'), clock = time()
  const hand = drawn($('.air'), clock, { name: t.ai, calm }), view = pageWindow($('.window'), $('.air'), { calm, clock, words: t })
  const code = editor($('.edit'), { typed, moved: look, left: () => playing() || clean() })
  const show = showing({ clock, hand, code, view, calm, words: t, say, file, shelf })

  let now = example, shown = 'test', base = '' // the example, which of its two files is open, where its page comes from
  const text = { test: '', page: '' }, right = { test: '', page: '' } // the files as they are written now, and as they make everything pass
  let state = '', asked = 0, job = Promise.resolve(), loaded = job, runs = 0, wrong = null, looked = 0, later = 0, gone = false
  const playing = () => state === 'run' || state === 'mend'
  function file() { return `${EXAMPLES[now].file}.test.flet` }

  // ---- what the tool prints, in its own words. It has no times here: ours are slow on purpose
  function say(line, kind = '') { // a long line goes on under its own beginning, cut where a reader would
    const words = safe(line.trim()).replace(/(\.to[A-Z])|( : got )|(?<=:\d+: )/g, '<wbr>$&')
    lines.insertAdjacentHTML('beforeend', `<p class="${kind}" style="--deep:${line.search(/\S/)}ch">${words}</p>`); lines.scrollTop = lines.scrollHeight
  }
  function command() { lines.replaceChildren(); shelf.replaceChildren(); $('.cmd').textContent = `froglight --site . --page ${EXAMPLES[now].file}.html --test ${file()}` }

  // ---- one thing at a time: a run, a correction, another example. The one before is stopped first; `still()` ends this one if another was asked for meanwhile
  async function begin(what, f) {
    const mine = ++asked, before = job, still = () => { if (mine !== asked || gone) throw new Stopped() }; let end
    job = new Promise(done => { end = done }); clock.free('pause'); clock.stop(); await before
    try { still(); set(what); return await f(still) }
    catch (e) { if (!(e instanceof Stopped)) throw e; return { passed: 0, failed: 0, total: 0, stopped: true, results: [] } }
    finally { if (playing()) { show.empty(); view.clean(); code.light() } set(''); if (mine === asked && !gone) home(); end() }
  }
  function set(what) { state = root.dataset.state = what; go.textContent = !playing() ? t.run : clock.held('pause') ? t.on : t.pause }
  const rest = () => { const s = view.sheet.getBoundingClientRect(); return view.at(s.right - Math.min(72, s.width * .16), s.bottom - (Math.min(s.width, s.height) < 480 ? 38 : 60)) }, home = () => { clock.speed = speed; hand.go(rest()).catch(() => {}) }

  /** One moment. While a line waits, the page's time goes slowly at first, then faster than ours: five seconds are long to look at. */
  async function beat(page, spent) { const ms = await clock.run(1), its = spent === undefined ? FRAME : ms * (spent < 420 ? .55 : 3.2); page.pass(its); return its }

  const run = async () => { await loaded; return begin('run', async still => {
    turn('test'); code.clear(); next.replaceChildren(); command(); wrong = null; let tests
    try { tests = read(text.test) } catch (e) {
      if (!(e instanceof Unreadable)) throw e
      say(`froglight: ${file()}: ${e.message}`, 'bad'); if (e.line) { code.mark(e.line, 'bad'); code.show(begins(text.test, e.line)) }
      offer(true); return { passed: 0, failed: 0, total: 0, stopped: false, results: [], unreadable: e.message }
    }
    say(`froglight test: ${file()} (${tests.length} tests)`, 'soft'); clock.speed = speed * (runs++ ? 1.25 : 1) // what was seen once can go a little faster
    const results = await play(tests, { fresh: () => view.fresh(text.page, base, still), beat, show }).finally(() => view.page.free())
    const passed = results.filter(r => r.ok).length, failed = results.length - passed, first = results.findIndex(r => !r.ok)
    say(`froglight test: ${passed} passed, ${failed} failed, ${results.length} in all`, failed ? 'bad' : 'ok')
    if (failed) { wrong = tests[first]; const s = wrong.body.find(s => s.line === results[first].line); code.show(s.from, s.to) }
    offer(failed); return { passed, failed, total: results.length, stopped: false, results }
  }) }

  // ---- after a run: something to change when all is well; when something is not, the correction that was prepared
  /** The lines to put right: those of the test that were changed (in the failing test first), else those of the page. Null when the lines no longer face each other. */
  function repairs() {
    for (const f of ['test', 'page']) {
      const a = text[f].split('\n'), b = right[f].split('\n'); if (a.length !== b.length) return null
      const all = a.flatMap((l, i) => l === b[i] ? [] : [i + 1]), its = f === 'test' && wrong ? all.filter(n => n >= wrong.line && n <= code.line(wrong.to)) : []
      if (all.length) return (its.length ? its : all).map(n => ({ f, from: begins(text[f], n), to: begins(text[f], n) + a[n - 1].length, by: b[n - 1] }))
    }
    return null
  }
  function offer(bad) {
    const put = (html, f) => { next.innerHTML = html; next.querySelector('button').addEventListener('click', () => { go.focus({ preventScroll: true }); f() }) }
    const [a, b] = EXAMPLES[now].change[tongue], n = text.test.indexOf(a)
    if (bad && repairs()) put(`<button type="button" class="second">${t.mend}</button><p>${t.prepared}</p>`, me.mend)
    else if (bad && (text.test !== right.test || text.page !== right.page)) put(`<button type="button" class="second">${t.back}</button>`, () => { me.text = right.test; text.page = right.page; run() })
    else if (!bad && n >= 0 && text.test === right.test) put(`<button type="button" class="try">${safe(t.change(a, b, code.line(n)))}</button>`, async () => { if (await write([{ f: 'test', from: n, to: n + a.length, by: b }]) === true) run() })
  }
  /** The hand writes in a file, letter by letter. */
  const write = all => begin('mend', async () => {
    next.replaceChildren(); code.clear()
    for (const { f, from, to, by } of all) {
      turn(f); code.show(from, to); code.reach(to); const r = code.rect(from, to), p = view.at(r.right, r.bottom); await hand.go({ x: p.x + 4, y: p.y - 2 })
      await code.write(from, to, by, async c => { text[f] = code.text; const q = view.at(c.right, c.bottom); hand.put({ x: q.x + 4, y: q.y - 1 }); if (!calm) await clock.run(34) }); await clock.run(calm ? 60 : 360)
    }
    return true
  })

  // ---- the two files, and the visitor who reads and writes them
  function turn(f) {
    if (shown !== f) { shown = f; code.open(text[f], f, t[f]) }
    for (const b of root.querySelectorAll('[data-file]')) { b.setAttribute('aria-pressed', b.dataset.file === f); b.textContent = b.dataset.file === 'test' ? file() : `${EXAMPLES[now].file}.html` }
  }
  function clean() { view.clean(); if (looked) code.note(looked); looked = 0 }
  function look() { // what the line under the caret looks for is outlined on the page
    if (state || shown !== 'test' || document.activeElement !== code.area) return
    clean(); const at = code.area.selectionStart; let tests
    try { tests = read(text.test) } catch (e) { if (e.line) { looked = Math.min(e.line, code.line(text.test.length)); code.note(looked, safe(e.message.replace(/^line \d+: /, '')), { kind: 'soft' }) } return }
    const s = tests.flatMap(x => x.body).find(s => at >= s.from && at <= s.to), a = s && aim(s); if (!a) return
    const nodes = view.page.find(a.locator); view.outline(nodes, 'seen', nodes.length > 1); looked = code.line(s.to); code.note(looked, t.found(nodes.length), { kind: 'soft' })
  }
  function typed() { // what is written is what will run; a page that was changed is opened again
    if (playing()) me.stop(); text[shown] = code.text; next.replaceChildren(); clearTimeout(later)
    later = setTimeout(() => { if (gone || state) return; if (shown === 'page') begin('load', fresh); else look() }, 350)
  }
  const fresh = async still => { await view.fresh(text.page, base, still); view.page.free() }

  const me = {
    run, mend: async () => { const all = repairs(), done = !all || await write(all); return done === true ? run() : done },
    pause() { if (playing()) { clock.hold('pause'); set(state) } }, resume() { clock.free('pause'); set(state) }, stop() { asked++; clock.free('pause'); clock.stop() },
    show: e => loaded = begin('load', async still => {
      now = e; const { file: name, fault, light } = EXAMPLES[e], get = async x => { const r = await fetch(new URL(`pages/${tongue}/${name}.${x}`, import.meta.url)); if (!r.ok) throw new Error(`${name}.${x}: ${r.status}`); return r.text() }
      for (const b of root.querySelectorAll('[data-ask]')) b.setAttribute('aria-pressed', b.dataset.ask === e)
      const [test, page] = await Promise.all([get('test.flet'), get('html')]); still()
      base = new URL(`pages/${tongue}/${name}.html`, import.meta.url).href; text.page = page; right.page = fault ? page.replace(...fault) : page
      text.test = right.test = folded(root.clientWidth < 620 ? test.replace(/^ {4}/gm, '  ') : test, code.room()).trimEnd()
      shown = ''; turn('test'); $('.edit').style.setProperty('--rows', text.test.split('\n').length); code.clear(); next.replaceChildren(); command(); lines.innerHTML = `<p class="hint">${t.hint}</p>`; $('.window').style.setProperty('--light', light); await fresh(still)
    }),
    get text() { return text.test }, set text(v) { text.test = v; if (shown === 'test') code.text = v; code.clear(); next.replaceChildren() },
    destroy() { gone = true; me.stop(); clearTimeout(later); seen.disconnect(); sized.disconnect(); document.removeEventListener('visibilitychange', hidden); root.replaceChildren(); root.classList.remove('driver'); delete root.dataset.state },
  }

  // ---- buttons and keys; everything waits while one cannot see it
  go.addEventListener('click', () => !playing() ? run() : clock.held('pause') ? me.resume() : me.pause())
  root.addEventListener('click', e => { const b = e.target.closest('[data-ask],[data-file]')?.dataset; if (b?.ask) me.show(b.ask); else if (b?.file && !playing()) { code.clear(); clean(); turn(b.file) } })
  root.addEventListener('keydown', e => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); run() } else if (e.key === 'Escape' && playing()) me.stop() })
  code.area.addEventListener('pointerdown', () => { if (playing()) me.stop() })
  const seen = new IntersectionObserver(([e]) => e.isIntersecting ? clock.free('away') : clock.hold('away')), hidden = () => document.hidden ? clock.hold('hidden') : clock.free('hidden')
  let size = ''; const sized = new ResizeObserver(() => { const s = `${view.w} ${view.h}`; if (s === size) return; size = s; view.title(); if (!playing()) { clean(); hand.put(rest()) } })
  seen.observe(root); sized.observe(root); document.addEventListener('visibilitychange', hidden); hidden()
  set(''); me.ready = me.show(example)
  return me
}

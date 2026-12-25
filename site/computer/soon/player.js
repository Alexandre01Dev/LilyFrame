// The film, its ruler and its lines. The film is a page of its own (film/), shown in a frame: 150 pictures, 30 a second.
// Its animations are all held still, and to show a picture is to set their clocks: so a number is always the same drawing, forwards or backwards.
import { main, words } from './film/film.js'

const COUNT = 150, RATE = 30, FINE = 84, BEATS = [36, 54, 72, 90], HOUR = 108 // FINE: the picture one sees when nothing may move
const CLOTHS = ['#2355C4', '#0A6A3E', '#5B2A86', '#D9437E', '#14235F']
const { min, max, abs, round, floor } = Math, escape = s => s.replace(/[&<>"]/g, c => `&#${c.charCodeAt()};`)

// ---- the lines, in two forms. ~word~ can be changed; the second thing of a line is what the picture changes in it
const FORMS = {
  'HTML, CSS': [
    ['<main style="background: ~cloth~">'], ['  <p>~day~</p>', 'p'], ['  <h1>~hour~</h1>', 'h1'], ['  <div class="pizza">'],
    ...BEATS.map((n, i) => [`    <b style="--at: ${n / RATE}s">~${i}~</b>`, i]), [''],
    ['.pizza { animation: turn 5s var(--slow) }', 'turn'], ['b { animation: pop .6s var(--at) both }']],
  Remotion: [
    ['const frame = useCurrentFrame() // from 0', 'frame'], ['const turn = interpolate('], ['  frame, [0, 150], [480, 0], { easing: slow })', 'turn'], [''],
    ["<AbsoluteFill style={{ background: '~cloth~' }}>"], ['  <h1>~day~<br />~hour~</h1>'], ['  <Pizza style={{ rotate: `${turn}deg` }}>'],
    ...BEATS.map((n, i) => [`    <Name from={${n}}>~${i}~</Name>`, i])],
}
const PAINT = /(\/\/.*)|("[^"]*"|'[^']*'|`[^`]*`)|(<\/?\w+|\s?\/?>)|\b(const)\b|([\w-]+)(?=\()|([\w-]+)(?=:|=[^=])|(\d*\.?\d+s?\b)|(\.?[a-z]+)(?= \{)/g, KINDS = ['', 'co', 'st', 'tg', 'kw', 'fn', 'at', 'nu', 'tg']
const paint = s => { let out = '', last = 0; for (const m of s.matchAll(PAINT)) { out += escape(s.slice(last, m.index)) + `<i class="${KINDS[m.findIndex((g, i) => i && g !== undefined)]}">${escape(m[0])}</i>`; last = m.index + m[0].length } return out + escape(s.slice(last)) }

export function player(root, t, lang, still) {
  const film = { ...words[lang], names: [...words[lang].names] }
  const line = () => `<svg viewBox="0 0 ${COUNT} 1" preserveAspectRatio="none" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="${Array.from({ length: COUNT }, (_, i) => `M${i + .5} 0V${[...BEATS, HOUR].includes(i) ? 1 : .5}`).join('')}"/></svg>`
  root.innerHTML = `
<div class="told"><h2>${t.title} <span class="version-badge">${t.soon}</span></h2><p>${t.lead}</p></div>
<div class="screen">
  <div class="picture"><iframe title="${t.ruler}" src="${new URL('film/stage.html', import.meta.url)}" tabindex="-1" inert></iframe><div class="grip"></div></div>
  <div class="ruler" role="slider" tabindex="0" aria-label="${t.ruler}" aria-valuemin="1" aria-valuemax="${COUNT}">${line()}${line()}<p aria-hidden="true">${[...BEATS, HOUR].map(n => `<span style="left:${(n + .5) / COUNT * 100}%"></span>`).join('')}</p><i></i></div>
  <p class="below"><button type="button" class="play"></button><b></b><span>${t.here}</span></p>
</div>
<details class="lines"><summary>${t.lines}</summary>
  <div class="tabs" role="tablist" aria-label="${t.lines}">${Object.keys(FORMS).map(k => `<button type="button" role="tab">${k}</button>`).join('')}</div>
  <ol role="tabpanel"></ol>
  <p class="change"><span>${t.change}</span><span class="cloths" role="radiogroup" aria-label="${t.cloth}">${CLOTHS.map((c, i) => `<button type="button" role="radio" style="--c:${c}" aria-label="${t.cloths[i]}"></button>`).join('')}</span></p>
</details>`
  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)], frame = $('iframe'), picture = $('.picture'), ruler = $('.ruler'), code = $('.lines ol'), button = $('.play')
  let stage, moves = [], at = still ? FINE : 0, form = 'HTML, CSS', shown = []

  // ---- one picture
  /** Puts the film at a moment. Its own CSS says where each thing is then; that is read, written on the thing, and the animation is taken off it:
   *  nothing waits on the graphics card, and one number is one drawing, whichever way one came. */
  function set(ms) {
    for (const { clock, e, keys } of moves) { for (const k of keys) e.style[k] = ''; clock.effect.target = e; clock.currentTime = ms }
    const found = moves.map(({ e, keys }) => { const s = frame.contentWindow.getComputedStyle(e); return keys.map(k => s[k]) })
    moves.forEach(({ clock, e, keys }, i) => { clock.effect.target = null; keys.forEach((k, j) => { e.style[k] = found[i][j] }) })
  }
  function show(n) {
    at = max(0, min(COUNT - 1, n))
    if (stage) set(at * 1000 / RATE)
    ruler.style.setProperty('--at', (at + .5) / COUNT); $('.below b').textContent = t.at(at + 1)
    ruler.setAttribute('aria-valuenow', at + 1); ruler.setAttribute('aria-valuetext', t.at(at + 1))
    if (stage) values()
  }
  /** Writes the film again from its words, and holds it still. */
  function write() {
    if (!stage) return
    stage.innerHTML = main(film); stage.style.background = film.cloth; picture.style.setProperty('--cloth', film.cloth)
    moves = stage.getAnimations({ subtree: true }).map(clock => { clock.pause(); const { offset, computedOffset, easing, composite, ...what } = Object.assign({}, ...clock.effect.getKeyframes()); return { clock, e: clock.effect.target, keys: Object.keys(what) } })
    $$('.ruler span').forEach((s, i) => { s.textContent = film.names[i] ?? film.hour }); $$('.cloths button').forEach((b, i) => { const on = CLOTHS[i] === film.cloth.toUpperCase(); b.setAttribute('aria-checked', on); b.tabIndex = on || (!i && !CLOTHS.includes(film.cloth.toUpperCase())) ? 0 : -1 })
    show(at)
  }

  // ---- the lines, and what this picture changes in them: read in the film itself
  const read = { frame: () => ['', at, true], turn: s => { const a = parseFloat(s('.pizza').rotate) || 0; return form === 'Remotion' ? ['', a.toFixed(1), a > .05] : ['rotate', a.toFixed(1) + 'deg', a > .05] } }
  for (const tag of ['p', 'h1']) read[tag] = s => { const y = parseFloat(s(tag).translate.split(' ')[1]) || 0; return ['translate', y.toFixed(0) + '%', y > 0 && y < 105] }
  BEATS.forEach((_, i) => { read[i] = (s, all) => { const k = s(all[i]).scale, v = k === 'none' ? 1 : +k; return ['scale', +v.toFixed(2), v > 0 && v !== 1] } })
  function values() {
    const names = stage.querySelectorAll('b'), style = e => frame.contentWindow.getComputedStyle(e.nodeType ? e : stage.querySelector(e))
    for (const [what, out] of shown) { const [name, value, moves] = read[what](style, names), [first, last] = out.childNodes; first.textContent = name; last.data = ` ${value}`; out.parentNode.classList.toggle('moves', moves) }
  }
  const word = k => /\d/.test(k) ? film.names[k] : film[k]
  function lines() {
    const keys = []
    code.innerHTML = FORMS[form].map(([s, what]) => `<li><code>${paint(s.replace(/~(\w+)~/g, (_, k) => String.fromCharCode(0xe000 + keys.push(k) - 1))).replace(/[\ue000-\ue0ff]/g, c => { const k = keys[c.charCodeAt() - 0xe000]; return `<span contenteditable="plaintext-only" role="textbox" spellcheck="false" aria-label="${t.edit[k] ?? t.edit.name}" data-word="${k}">${escape(word(k))}</span>` })}</code>${what === undefined ? '' : `<samp data-what="${what}"><span></span> </samp>`}</li>`).join('')
    shown = $$('.lines samp').map(o => [o.dataset.what, o]); $$('.tabs button').forEach(b => { const on = b.textContent === form; b.setAttribute('aria-selected', on); b.tabIndex = on ? 0 : -1 })
    if (stage) values()
  }
  code.oninput = ({ target }) => {
    const k = target.dataset.word, v = target.textContent.trim().slice(0, 18)
    if (k === 'cloth' ? !CSS.supports('color', v) : !v) return
    if (/\d/.test(k)) { film.names[k] = v; if (k === '0') film.place = t.place(v) } else film[k] = v
    halt(); if (at < (/\d/.test(k) ? BEATS[k] + 18 : k === 'cloth' ? 0 : HOUR + 14)) at = COUNT - 1
    write()
  }
  code.onkeydown = e => { if (e.key === 'Enter' || e.key === 'Escape') { e.preventDefault(); e.target.blur() } }
  code.addEventListener('focusout', ({ target }) => { if (target.dataset.word) target.textContent = word(target.dataset.word) })
  const walk = (list, pick) => list.forEach((b, i) => { b.onclick = () => pick(i); b.onkeydown = e => { const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (by) { e.preventDefault(); const j = (i + by + list.length) % list.length; pick(j); list[j].focus() } } })
  walk($$('.tabs button'), i => { form = Object.keys(FORMS)[i]; lines() })
  walk($$('.cloths button'), i => { film.cloth = CLOTHS[i]; write(); const s = $('[data-word=cloth]'); s.textContent = film.cloth })

  // ---- time: it plays at its own pace, or it follows the hand
  let going = 0, plays = false // plays: by itself, not let go by a hand
  const icon = () => { button.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${going ? 'M8 6v12M16 6v12' : 'M8 5.5v13L18.5 12Z'}"/></svg>`; button.setAttribute('aria-label', going ? t.stop : t.play) }
  function halt() { cancelAnimationFrame(going); going = 0; plays = false; icon() }
  /** Shows picture after picture: `where(ms)` says which, until it says none. */
  function run(where) { halt(); const from = performance.now(), step = now => { const n = where(max(0, now - from)); if (n === undefined || n < 0 || n >= COUNT) { show(n < 0 ? 0 : n >= COUNT ? COUNT - 1 : at); return halt() } if (n !== at) show(n); going = requestAnimationFrame(step) }; going = requestAnimationFrame(step); icon() }
  function play() { const from = at === COUNT - 1 ? 0 : at; run(ms => from + floor(ms * RATE / 1000)); plays = true }
  button.onclick = () => going ? halt() : play()

  /** The ruler goes to the picture under the finger; the film itself is pulled from where it is, and let go while moving it goes on a little. */
  function hold(e, far) {
    if (e.button) return
    const el = e.currentTarget, wide = ruler.clientWidth, left = ruler.getBoundingClientRect().left, x0 = e.clientX, n0 = at, was = going, go = x => show(far ? n0 + round((x - x0) / wide * COUNT) : floor((x - left) / wide * COUNT))
    let moved = false, past = [[e.timeStamp, x0]], x = x0, due = 0
    el.setPointerCapture(e.pointerId); halt(); if (!far) go(x0)
    el.onpointermove = e => { x = e.clientX; past.push([e.timeStamp, x]); if (!moved && abs(x - x0) < 4) return; moved = true; due ||= requestAnimationFrame(() => { due = 0; go(x) }) }
    el.onpointerup = el.onpointercancel = e => {
      el.onpointermove = el.onpointerup = el.onpointercancel = null
      if (due) { cancelAnimationFrame(due); go(x) }
      if (far && !moved && e.type === 'pointerup') return was ? 0 : play()
      const [t1, x1] = past.findLast(([when]) => when < e.timeStamp - 60) ?? past[0], speed = (x - x1) / wide * COUNT / max(1, e.timeStamp - t1) // pictures in a thousandth of a second
      if (far && moved && !still && abs(speed) > .02 && e.type === 'pointerup') { const from = at; run(ms => ms > 1200 ? undefined : from + round(speed * 300 * (1 - Math.exp(-ms / 300)))) }
    }
  }
  ruler.onpointerdown = e => hold(e, false); $('.grip').onpointerdown = e => hold(e, true)
  ruler.onkeydown = e => {
    const n = { ArrowRight: at + 1, ArrowUp: at + 1, ArrowLeft: at - 1, ArrowDown: at - 1, PageUp: at + 18, PageDown: at - 18, Home: 0, End: COUNT - 1 }[e.key]
    if (n !== undefined) { e.preventDefault(); halt(); show(n) } else if (e.key === ' ') { e.preventDefault(); button.click() }
  }

  // ---- its place in the page
  const wide = matchMedia('(min-width: 720px)'), fold = () => { $('.lines').open = wide.matches }; wide.addEventListener('change', fold); fold()
  let met = false, wanted = false, left = false // left: it was playing when one went away
  frame.onload = () => { stage = frame.contentDocument.querySelector('main'); write(); if (wanted) scene.met() }
  lines(); icon(); show(at)
  const scene = {
    /** The first time one really sees it, it plays once. */
    met() { if (met || still) return; wanted = !stage; if (stage) { met = true; if (!going && at === 0) play() } },
    pause() { wanted = false; if (going) { left = plays; halt() } }, resume() { if (left) { left = false; play() } }, show: n => { halt(); show(n) }, get at() { return at },
  }
  return scene
}

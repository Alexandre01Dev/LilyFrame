// flat.js: the page that turns, without WebGL: one still picture, and a small film of it going round, whose pictures the hand goes through (source/still.mjs makes them).
// Only opacity and transform change; the films are read by the browser beside the page. The rest: ../page/NOTES.md, "The cake".
//   flat(empty, { … }) → what turn.js uses. Lengths are those of the page that turns; `k`: how many points one of them takes here.
import { yaw as YAW, names as NAMES, top as TOP, boxes } from './set/places.js'
import { perf } from '../perf/perf.js'
const PICTURES = 180, RATE = 24, STEP = 360 / PICTURES, D = Math.PI / 180, SHEET = [-1500, -800, 2260, 1170], ROOM = [-420, -600, 840, 924], SIDES = [110, 250], LAST = 4
const { abs, cos, min, max, round } = Math, mod = (v, n) => ((v % n) + n) % n

export function flat(root, { lang, box, still, named, found, played }) {
  const file = name => new URL('set/' + name, import.meta.url).href
  root.innerHTML = '<img alt="" decoding="async"><video muted playsinline preload="none" disablepictureinpicture tabindex="-1"></video><video muted playsinline preload="none" disablepictureinpicture tabindex="-1"></video><div class="turn-side"></div>'
  const [ground, side] = [root.firstChild, root.lastChild], clips = [...root.querySelectorAll('video')], [whole, bare] = clips; let k = 1, ax = 0, ay = 0, narrow = false, high = 0
  let by = 0, stage = 'turn', hand = null, open = false, gone = 0, at = -1, going = false, wanted = -1, touched = false, met = false, quiet = 0, tug = 0, swing = 0, told = 0, on = true
  for (const c of clips) c.muted = true
  const yaw = () => YAW + by, facing = () => cos(yaw() * D), slow = () => navigator.connection?.saveData || /(^|-)(2g|3g)$/.test(navigator.connection?.effectiveType ?? '')

  // ---- The film: the picture under the hand, and the next one only when that one is there.
  const clip = () => stage === 'turn' ? whole : bare, bring = (c = clip()) => { if (!c.src) { c.src = file(`${c === whole ? 'whole' : 'bare'}-${lang}.mp4`); c.load() } }
  const seek = () => { const c = clip(); if (wanted < 0 || !c.readyState || c.seeking || going) return; const to = (wanted + .5) / RATE; wanted = -1; if (abs(c.currentTime - to) < .001) return seen(c); c.currentTime = to }
  const seen = c => { for (const one of clips) one.classList.toggle('on', one === c && (stage === 'bare' || stage === 'turn' && !(mod(round(by / STEP), PICTURES) === 0 && !going))) }
  for (const c of clips) { c.addEventListener('loadeddata', () => { if (c === clip()) seek() }); c.addEventListener('seeked', () => { if (c === clip()) { seen(c); seek() } }); c.addEventListener('playing', () => c === clip() && seen(c)) }
  whole.addEventListener('ended', () => { if (going) { going = false; by = 0; seen(whole); named(true); played() } })
  function show() { named(by === 0 && stage === 'turn' && !going); wanted = mod(round(by / STEP), PICTURES); if (stage === 'turn' && !wanted) { wanted = -1; seen(whole); return } bring(); seek() }
  function play(yes) {
    if (stage !== 'turn') return again(); if (yes === going) return; if (!yes) { going = false; whole.pause(); by = round(whole.currentTime * RATE) * STEP; played(); return show() }
    going = true; leave(); bring(); named(false); const from = (mod(round(by / STEP), PICTURES) + .5) / RATE, go = () => { if (!going) return; if (abs(whole.currentTime - from) > .03) whole.currentTime = from; whole.play().then(() => seen(whole), () => { going = false; played(); show() }) }; whole.readyState ? go() : whole.addEventListener('loadeddata', go, { once: true }); played()
  }

  // ---- The rest.
  const shots = () => side.children, put = (which, i) => { const one = Object.assign(new Image(), { alt: '', src: file(`${lang}-${which}${i}.webp`) }); side.append(one); return one }
  function near() { const a = mod(yaw(), 360), s = SIDES.findIndex(v => abs(a - v) < 17); if (!open || gone > LAST || s < 0) return leave(); if (s !== at) stand(s) }
  function stand(s) {
    at = s; side.replaceChildren(); for (let i = 1; i <= 5; i++) put(`${s}b`, i); for (let i = 0; i <= 4; i++) put(`${s}c`, i)
    const all = [...shots()]; Promise.all(all.map(one => one.decode().catch(() => {}))).then(() => { if (at === s) { lay(); side.classList.add('on') } })
  }
  function leave() { if (at < 0 || gone) return; at = -1; side.classList.remove('on') }
  /** What is under, and the one over it. */
  function lay() { [...shots()].forEach((one, i) => { one.classList.toggle('on', i < 5 ? i === min(gone, 4) : i - 5 === LAST - gone); one.style.transform = '' }) }
  const cut = i => shots()[5 + i], way = () => at ? -1 : 1
  function hit(x, y, by) { if (at < 0 || !side.classList.contains('on')) return -1; const u = (x - ax) / k, v = (y - ay) / k, m = by / k; for (let i = LAST - gone; i >= 0; i--) { const [a, b, c, d] = boxes[at][i]; if (u > a - m && u < c + m && v > b - m && v < d + m) return i } return -1 }
  const need = () => narrow ? 62 : 130
  function pull(along) { const { i } = hand; if (i !== LAST - gone) { if (abs(along) > 6 && !hand.shook) { hand.shook = true; const one = cut(i); one.classList.add('on'); one.animate([0, -4, 4, -3, 2, 0].map(v => ({ transform: `translateX(${v}px)` })), 420).finished.then(() => i === LAST - gone || one.classList.remove('on')) } return } if (along >= need()) hand.free = true; cut(i).style.transform = `translateX(${(way() * max(-3, hand.free ? along : along * .4)).toFixed(1)}px)` }
  function off(i) {
    const one = cut(i), from = one.style.transform || 'none', far = `translate(${way() * 260}px,${high * .5}px)`; gone++
    one.animate(still.matches ? [{ opacity: 1 }, { opacity: 0 }] : [{ transform: from, opacity: 1 }, { transform: far, opacity: 0 }], { duration: still.matches ? 250 : 620, easing: 'cubic-bezier(.4,0,.8,.5)', fill: 'forwards' }).finished.then(a => { if (gone <= LAST) lay(); a.cancel() })
    if (gone > LAST) { by = SIDES[at] - YAW; stage = 'bare'; swing = 0; bring(bare); show(); setTimeout(() => side.classList.remove('on'), 700) }
  }
  function back(i) { const one = cut(i), from = one.style.transform; if (!from) return; one.style.transform = ''; one.animate([{ transform: from }, { transform: `translateX(${way() * -3}px)`, offset: .7 }, { transform: 'none' }], 320) }
  function again() { clearTimeout(quiet); if (tug) clearTimeout(tug); tug = 0; found(''); root.classList.add('turn-over'); setTimeout(() => { stage = 'turn'; gone = 0; at = -1; open = false; by = 0; told = 0; wanted = -1; side.classList.remove('on'); side.replaceChildren(); bare.removeAttribute('src'); bare.load(); show(); root.classList.remove('turn-over') }, 240) }
  const rest = () => { clearTimeout(quiet); if (open || stage !== 'turn') quiet = setTimeout(again, 15000) }
  function turned(d) {
    by += d; touched = true; if (gone && stage === 'turn') { by -= d; return } if (stage === 'turn' && !open && abs(by) > 60 && facing() < -.64) open = true
    if (stage === 'turn') near(); if (stage === 'bare' && (swing += abs(d)) > 45 && facing() < -.85) return last(); if (at < 0 || stage === 'bare') show(); rest()
  }
  /** It stops facing away. */
  async function last() {
    stage = 'told'; told = performance.now(); hand = null; clearTimeout(quiet); const to = round((180 - mod(yaw(), 360)) / STEP), from = by; for (let i = 1; i <= abs(to); i++) { by = from + Math.sign(to) * i * STEP; bare.currentTime = (mod(round(by / STEP), PICTURES) + .5) / RATE; await new Promise(r => { bare.addEventListener('seeked', r, { once: true }); setTimeout(r, 120) }) }
    const one = new Image(); one.alt = ''; one.src = file(`${lang}-last.webp`); await one.decode().catch(() => {}); if (stage !== 'told') return; side.replaceChildren(one); await new Promise(r => setTimeout(r, 700)); side.classList.add('late'); one.classList.add('on'); requestAnimationFrame(() => side.classList.add('on')); found((await import('./last.js')).said); setTimeout(() => side.classList.remove('late'), 1800); quiet = setTimeout(again, 14000)
  }

  new IntersectionObserver(entries => {
    if (entries.at(-1).isIntersecting) ground.src = file(`page-${lang}.webp`)
    else ground.removeAttribute('src')
  }, { rootMargin: '100% 0px' }).observe(box)
  return {
    get touched() { return touched }, get going() { return going }, get yaw() { return yaw() }, get stage() { return stage }, get gone() { return gone },
    fit(w, h) {
      narrow = w < 900; high = h; k = h / (narrow ? max(930, 760 * h / w) : max(900, 1180 * h / w)); ax = w / 2 * (narrow ? 1 : 1.33); ay = h / 2 * (narrow ? 1.36 : 1.37)
      for (const [one, [x, y, l, t]] of [[ground, SHEET], [whole, ROOM], [bare, ROOM], [side, ROOM]]) Object.assign(one.style, { left: (ax + x * k).toFixed(1) + 'px', top: (ay + y * k).toFixed(1) + 'px', width: (l * k).toFixed(1) + 'px', height: (t * k).toFixed(1) + 'px' }); if (at < 0) named(by === 0 && stage === 'turn' && !going)
    },
    names: slim => NAMES.map(([x, y], i) => [ax + x * k, ay + y * k, max(20, (y - TOP) * k + (slim ? 16 + (4 - i) * 18 : i % 2 ? 26 : 58))]),
    play,
    /** One sees it: it goes round once by itself. */
    meet() { on = true; if (met || still.matches || slow() || perf.level !== 'light') return; met = true; setTimeout(() => { if (on && !touched && !going && by === 0 && !root.closest('.ready')) play(true) }, 900) },
    pause() {
      on = false
      if (going) { play(false); by = 0; show() }
      // When the poster alone is showing, the video decoder can give its frames back.
      if (stage === 'turn' && !by && !hand && whole.hasAttribute('src')) {
        whole.removeAttribute('src'); whole.load()
      }
    },
    /** The scene takes its place, or gives it back. */
    stop() { going = false; clearTimeout(quiet); for (const c of clips) { c.pause(); c.removeAttribute('src'); c.load(); c.classList.remove('on') } side.replaceChildren(); side.classList.remove('on'); named(false) },
    show() { stage = 'turn'; by = gone = 0; at = -1; open = false; touched = false; named(true) },
    down(x, y, by) { if (going) play(false); if (stage === 'told') { if (performance.now() - told > 2600) again(); return } const i = hit(x, y, by); hand = { x, x0: x, i }; bring(); rest() },
    move(x) { if (!hand) return; if (hand.i >= 0) return pull((x - hand.x0) * way()); const d = (x - hand.x) * .34; hand.x = x; if (d) turned(d) },
    up() { if (!hand) return; const { i, free } = hand; hand = null; if (i >= 0 && i === LAST - gone) free ? off(i) : back(i); rest() },
    key(name, down, way) {
      if (way) { if (going) play(false); if (stage === 'told') again(); else turned(way * 9); return true } if (name !== 'ArrowUp') return false
      if (!down) { clearTimeout(tug); tug = 0; return false } if (at < 0 || stage !== 'turn') return false; if (!tug) { const i = LAST - gone; rest(); cut(i).animate([{ transform: 'none' }, { transform: `translateX(${need() * way0()}px)` }], 900); tug = setTimeout(() => { tug = 0; cut(i).style.transform = `translateX(${need() * way0()}px)`; off(i) }, 900) } return true
    },
  }
  function way0() { return way() }
}

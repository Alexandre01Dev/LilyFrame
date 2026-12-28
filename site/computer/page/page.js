// Unbound's page under the computer: its pieces, one after the other, each mounted by its own interface when one comes near it. Only one
// of those that draw with WebGL runs at a time, the one that is most in view; nothing runs when nothing is seen.
// under(root, { lang, first }) fills an empty element. `first`: the computer, or anything with pause() and resume(), and `firstPlace`, where it stands.
import { script } from './script/script.js'
import { cases } from '../cases/cases.js'
import { mount, PIECES, options } from './pieces.js'

export function under(root, { lang = 'en', first = null, firstPlace = null } = {}) {
  root.innerHTML = `<section id="cases"></section><section id="motion"></section><section id="script"></section><section id="scalpel"></section>
<section id="depth"></section><section id="browser"></section><section id="soon" hidden></section><section id="begin"></section>`
  const $ = (id) => root.querySelector('#' + id), all = new Map()

  // ---- One at a time: each piece says how much of the window it takes, the largest runs ----
  const rooms = new Map(); let running = null
  document.addEventListener('visibilitychange', () => choose())
  const choose = () => {
    if (document.hidden) { running?.pause?.(); running = null; return }
    let best = null, most = 0
    for (const [piece, room] of rooms) if (room > most) { best = piece; most = room }
    if (best === running) return
    running?.pause?.(); best?.resume?.(); running = best
  }
  const watch = new IntersectionObserver((seen) => { for (const { target, isIntersecting, intersectionRect } of seen) rooms.set(all.get(target), isIntersecting ? intersectionRect.height : 0); choose() }, { threshold: [0, .05, .1, .2, .3, .4, .5, .6, .7, .8, .9, 1] })
  const enters = (place, piece) => { if (!piece) return; all.set(place, piece); piece.pause?.(); watch.observe(place) }

  // ---- When one comes near ----
  const near = (id, then) => new IntersectionObserver(([{ isIntersecting }], one) => { if (isIntersecting) { one.disconnect(); then($(id)) } }, { rootMargin: '900px' }).observe($(id))
  if (first && firstPlace) { all.set(firstPlace, first); watch.observe(firstPlace); running = first }
  const pieces = { cases: cases($('cases'), { lang }), script: script($('script'), { lang }) }
  enters($('script'), pieces.script)
  /** Back to the computer, for the eyes and for the keyboard. */
  const back = () => { const top = firstPlace ?? $('script'), title = top.querySelector('h1,h2'); scrollTo({ top: 0, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' }); if (title) { title.tabIndex = -1; title.focus({ preventScroll: true }) } }
  const also = options(lang, back)
  // The anchors and the observer share the same in-flight import and mount.
  const next = new Map()
  function bring(id) {
    if (pieces[id]) return Promise.resolve(pieces[id])
    if (!next.has(id)) {
      const place = $(id)
      next.set(id, mount(id, place, lang, also[id]).then(piece => {
        enters(place, piece); pieces[id] = piece
        return piece
      }).catch(error => {
        place.hidden = true
        console.warn(id, 'is not shown.', error)
      }))
    }
    return next.get(id)
  }
  for (const id of ['scalpel', 'depth', 'browser', 'motion', 'begin']) near(id, () => bring(id))
  near('browser', () => bring('soon'))

  // A direct jump can arrive before the preceding sections have their
  // final heights. Follow layout changes until the reader takes over.
  let stop = () => {}
  const go = async () => {
    stop()
    const id = location.hash.slice(1)
    if (!Object.hasOwn(PIECES, id) && !['script', 'cases'].includes(id)) return
    const target = $(id), listeners = new AbortController()
    const align = () => {
      if (!listeners.signal.aborted && location.hash.slice(1) === id && !target.hidden) target.scrollIntoView({ block: 'start', behavior: 'instant' })
    }
    const size = new ResizeObserver(align)
    const timer = setTimeout(() => cancel(), 3000)
    const cancel = stop = () => { clearTimeout(timer); listeners.abort(); size.disconnect() }
    for (const name of ['wheel', 'touchstart', 'pointerdown', 'keydown'])
      addEventListener(name, cancel, { signal: listeners.signal, once: true, passive: true, capture: true })
    await bring(id)
    if (listeners.signal.aborted) return
    for (const section of root.children) {
      size.observe(section)
      if (section === target) break
    }
    if (firstPlace) size.observe(firstPlace)
    align()
  }
  addEventListener('hashchange', go); go()

  return { pieces, pause() { watch.disconnect(); running?.pause?.(); running = null }, resume() { for (const place of all.keys()) watch.observe(place) } }
}

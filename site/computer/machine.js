// machine.js: the old computer of Unbound's page, and the browser on its screen, at the three levels of perf/perf.js.
//   still          a picture of the machine, made beforehand from the machine itself (page/source/machine.mjs) and laid by the style alone (style.css): it is there with the
//                  first words. The same browser starts automatically, even without WebGL.
//   light, high    the machine itself (computer.js), and its browser. It is made under the picture and takes its place once its light is ready: nobody sees a change.
//   machine(pond, { lang, words }) → { pause(), resume(), pc }
// `pond` holds `.words`, `.machine` with its picture, and `.under`.
import { perf } from './perf/perf.js'
import { square } from './night/sums.js'

export const UPRIGHT = '(max-aspect-ratio: 13/20) and (min-height: 580px)' // the machine for a phone (the same words stand in the pages, for the picture)
// On the plane of the glass, in centimetres from its middle: what the picture holds (left, up, width), and the four corners of the glass (../page/source/machine.mjs gives them).
const WIDE = { left: 58, up: 19, wide: 100, glass: [[-16.838, 10.343], [17.861, 10.623], [17.745, -10.9], [-17.111, -10.177]], ratio: 21 / 36, fill: .985 }
const TALL = { left: 17, up: 21, wide: 34, glass: [[-10.557, 12.541], [10.811, 12.621], [10.764, -12.786], [-10.71, -12.503]], ratio: 25.2 / 21.6, fill: .985 }

export function machine(pond, { lang = 'en', words: t }) {
  const place = pond.querySelector('.machine'), picture = place.querySelector('img'), upright = matchMedia(UPRIGHT)
  let making = false; const busy = on => { if (on !== making) perf.busy(making = on) } // (the first pictures of the machine take longer: they are not judged)
  let frame = null, screen = null, unbound = null, used = false, pc = null, awake = true
  // The embedded browser loads in parallel with the graphics probe.
  // Keep the poster visible until the page can actually receive input.
  let nearby = false
  /** The browser, in its frame. */
  function bring() {
    if (unbound) return unbound
    screen = Object.assign(document.createElement('div'), { id: 'screen' }); frame = Object.assign(document.createElement('iframe'), { id: 'page', title: t.frame }); screen.append(frame); screen.style.visibility = 'hidden'; place.after(screen)
    const current = frame
    const here = unbound = { ready: null, loaded: false, pause() {}, resume() {} }
    here.ready = import('../unbound/embed.js').then(({ browser }) => {
      if (current !== frame) return
      const b = browser(current, { lang })
      here.pause = b.pause; here.resume = b.resume
      if (!awake) b.pause()
      return b.ready
    }).then(() => {
      if (current !== frame) return
      here.loaded = true
      if (!nearby && !used && !making && !pc) away()
      else stand(true)
    })
    addEventListener('blur', hold)
    return here
  }
  /** Somebody uses it: it stays, even when the machine is given back. */
  function hold() { if (document.activeElement === frame) used = true }
  function away() { if (!unbound?.loaded) return; removeEventListener('blur', hold); screen?.remove(); screen = frame = unbound = null }

  // ---- Without the machine: the browser stands on the glass of the picture.
  function stand(first) {
    if (!unbound?.loaded || pc || making) return; const m = upright.matches ? TALL : WIDE, r = picture.getBoundingClientRect(), p = pond.getBoundingClientRect(), k = r.width / m.wide, x = r.left - p.left + m.left * k, y = r.top - p.top + m.up * k
    const least = upright.matches ? 390 : innerWidth < 1200 ? 720 : Math.min(880, Math.max(800, innerWidth * .6)), w = Math.round(Math.min(1280, Math.max(least, (upright.matches ? 21.6 : 36) * k * 1.12))), h = Math.round(w * m.ratio)
    const q = square(m.glass.map(([a, b]) => [x + a * m.fill * k, y - b * m.fill * k])).from
    Object.assign(screen.style, { width: w + 'px', height: h + 'px', transform: `matrix3d(${[q[0] / w, q[1] / w, 0, q[2] / w, q[3] / h, q[4] / h, 0, q[5] / h, 0, 0, 1, 0, q[6], q[7], 0, 1].map(v => +v.toFixed(9)).join()})`, visibility: '' }); frame.style.cssText = ''; screen.className = 'plain'
    if (first && !matchMedia('(prefers-reduced-motion: reduce)').matches) screen.animate([{ opacity: 0 }, { opacity: 1 }], 250)
  }
  new ResizeObserver(() => stand()).observe(place)
  new IntersectionObserver(entries => {
    nearby = entries.at(-1).isIntersecting
    if (nearby) bring()
    else if (!used && !making && !pc) away()
  }, { rootMargin: '70% 0px' }).observe(pond)

  // ---- The machine itself.
  const scene = perf.scene(pond, {
    from: 'light', keepMotion: true,
    async load() {
      const { computer } = await import('./computer.js'), canvas = Object.assign(document.createElement('canvas'), { id: 'night' }); canvas.ariaHidden = 'true'; busy(true); const b = bring(); screen.className = ''; screen.after(canvas)
      const made = computer({ canvas, screen, place, lang, tall: upright.matches, drawn: b.ready, ask: () => scene.ask(), other: () => scene.drop(), shown() { busy(false); pond.classList.add('ready'); setTimeout(() => pc === made && picture.classList.add('behind'), 1300) } })
      if (!await made.ready) { busy(false); made.free(); canvas.remove(); stand(); throw Error('no WebGL 2') } pc = made
    },
    draw: (past, now) => pc?.draw(past, now) ?? false,
    free() { const gone = pc; pc = null; busy(false); picture.classList.remove('behind'); pond.classList.remove('ready'); gone?.free(); pond.querySelector('#night')?.remove(); if (used || nearby) stand(); else away() },
  })
  upright.addEventListener('change', () => { if (pc) scene.drop(); stand() })
  return { pause() { awake = false; scene.hold(); unbound?.pause() }, resume() { awake = true; scene.release(); unbound?.resume() }, get pc() { return pc }, scene }
}

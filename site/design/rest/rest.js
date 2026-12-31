// Nobody there: no hand, no key and no scroll for half a minute. What goes round by itself then stands still, and goes on at the first of them, from where it was.
//   rest(on, fine)  `on(true)`: stand still; `on(false)`: go on. `fine()`: may it stop now? It has gone round once whole, nothing that somebody asked for is
//                   still going, and what is seen is worth looking at. Asked again and again until it says yes.
// The endless movements of the page's style sheets stop with the others, each at the end of a round.
const STAY = 30000, all = new Set, { min } = Math; let last = performance.now(), place = '', still = false, asks = 0, held = []

/** The movements of the style sheets that never end: each stops as it began, at the end of its round, and later starts again as long after the first one as it stopped. */
const hold = () => {
  const now = performance.now(); held = document.getAnimations().filter(a => a.playState === 'running' && a.timeline === document.timeline && a.effect?.getComputedTiming().iterations === Infinity).map(a => {
    const { duration, delay, direction } = a.effect.getComputedTiming(), round = duration * (/alternate/.test(direction) ? 2 : 1), at = a.currentTime - delay, left = at < 0 ? -at : round - at % round, one = { a, at: now + left, to: a.currentTime + left }; one.timer = setTimeout(() => { a.pause(); a.currentTime = one.to; one.held = true }, left); return one
  })
}
const loose = () => { const first = min(...held.filter(o => o.held).map(o => o.at)); for (const o of held) { clearTimeout(o.timer); if (o.held) o.timer = setTimeout(() => o.a.play(), o.at - first) } held = [] }

const look = () => {
  const left = last + STAY - performance.now(); clearTimeout(asks); asks = 0; if (left > 0) { asks = setTimeout(look, left + 20); return }
  if (document.hidden) return; for (const one of all) if (!one.still && one.fine()) { one.still = true; one.on(true) }
  if ([...all].every(o => o.still)) { if (!still) { still = true; document.documentElement.dataset.rest = ''; hold() } } else asks = setTimeout(look, 150)
}
const hand = () => {
  last = performance.now(); if (still) { still = false; delete document.documentElement.dataset.rest; loose() }
  for (const one of all) if (one.still) { one.still = false; one.on(false) } if (!asks) look()
}
// (the browser says that the pointer moves when it is the page that moved under it: only another place on the screen is a hand)
const moved = e => { const at = e.screenX + ' ' + e.screenY; if (at === place) return; place = at; hand() }
/** Hands in `w` count: this page, or a page within it that the pointer may enter. */
export const hear = w => {
  for (const n of ['pointerdown', 'pointerup', 'keydown', 'wheel', 'touchstart', 'touchmove', 'input']) w.addEventListener(n, e => { if (e.isTrusted) hand() }, { passive: true, capture: true })
  w.addEventListener('pointermove', e => { if (e.isTrusted) moved(e) }, { passive: true, capture: true })
}
hear(window); addEventListener('scroll', hand, { passive: true }); addEventListener('resize', hand); addEventListener('focus', hand); addEventListener('hashchange', hand); document.addEventListener('visibilitychange', () => { if (!document.hidden) hand() }); look()

export const rest = (on, fine = () => true) => { const one = { on, fine, still: false }; all.add(one); return () => all.delete(one) }

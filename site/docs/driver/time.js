// The time of the show. Everything that moves asks for it here, so that a pause holds it all where it is, and a stop ends it at once.
export class Stopped extends Error {}

export function time() {
  const moves = new Set(), holds = new Set(); let asked = 0, last = 0
  const ask = () => { if (!moves.size || holds.size) last = 0; else asked ||= requestAnimationFrame(tick) }
  const tick = now => { asked = 0; const ms = last ? Math.min(50, Math.max(0, now - last)) : 16; last = now; for (const m of [...moves]) m.step(ms * clock.speed); ask() }
  const clock = {
    speed: 1,
    /** Calls f with how far it is, from 0 to 1, at each image during so many milliseconds. */
    run: (ms, f = () => {}) => new Promise((done, stop) => {
      let t = 0; const m = { stop, step(d) { t += d; const far = t < ms ? t / ms : 1; f(far, d); if (far === 1) { moves.delete(m); done(d) } } }
      moves.add(m); ask()
    }),
    hold(why) { holds.add(why); cancelAnimationFrame(asked); asked = 0; last = 0 }, free(why) { holds.delete(why); ask() }, held: why => holds.has(why),
    stop() { const all = [...moves]; moves.clear(); for (const m of all) m.stop(new Stopped()) },
  }
  return clock
}

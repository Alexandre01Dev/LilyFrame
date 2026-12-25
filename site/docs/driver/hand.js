// The hand, and the strip of paper it carries from the test to the page. It lives over both: places are in pixels from the corner of `air`, and the hand is where its finger points.
const DRAWING = name => `<path class="skin" d="M15 43V9.500C15 1 27.500 1 27.500 9.500V31C28 25 38 25 38.300 31.500V33.500C39 28 48.500 28.500 48.800 34.500V37C49.500 32 58 32.500 58 39V54C58 62 53.500 66 52 73H24.500C22 65 12.500 61 6.500 51.500C2.500 45 9 40 13 44.500L15 47Z"/>
<path class="dim" d="M56.700 45V54C56.700 61 52.500 65 51 71.700H42C48 64 53 58 56.700 45Z"/><path class="fold" d="M27.500 31V42M38.300 34V43.500M48.800 37.500V45M15 43V50"/>
<path class="nail" d="M18 9.500C18 4.800 24.500 4.800 24.500 9.500V12C24.500 14 18 14 18 12Z"/><path class="cuff" d="M21.500 73H55.500V90H21.500Z"/><text x="38.500" y="86" text-anchor="middle">${name}</text>`
const FLAT = 'M15 47V9.500C15 1 27.500 1 27.500 9.500V31C28 25 38 25 38.300 31.500C39 28 48.500 28.500 48.800 34.500C49.500 32 58 32.500 58 39V54C58 62 53.500 66 52 73H55.500V90H21.500V73H24.500C22 65 12.500 61 6.500 51.500C2.500 45 9 40 13 44.500Z'

const smooth = t => t * t * t * (10 - 15 * t + 6 * t * t) // as an arm goes: slow, quick, slow
const LEAN = -27

export function hand(air, clock, { name, calm }) {
  air.insertAdjacentHTML('beforeend', `<svg class="shade" viewBox="0 0 64 92"><path d="${FLAT}"/></svg><b class="strip" hidden></b><svg class="hand" viewBox="0 0 64 92">${DRAWING(name)}</svg>`)
  const [shade, strip, body] = [...air.children].slice(-3); let x = 0, y = 0, up = 0, push = 0, swing = 0, held = null
  function draw() {
    const s = 1 - .09 * push
    body.style.transform = `translate(${x}px,${y}px) rotate(${LEAN + swing * .35}deg) scale(${s})`
    shade.style.transform = `translate(${x + 2 + 10 * up}px,${y + 4 + 20 * up - 3 * push}px) rotate(${LEAN}deg) scale(${s})`; shade.style.opacity = .42 - .2 * up
    if (held) strip.style.transform = `translate(${x - held.x}px,${y - held.y}px) rotate(${swing}deg) scale(${1 + .1 * up})`
  }
  const me = {
    get x() { return x }, get y() { return y }, strip,
    put(to) { ({ x, y } = to); up = push = swing = 0; draw() },
    /** Goes there, a little curved, the farther the longer. */
    async go(to, { ms, lift = 1 } = {}) {
      const a = x, b = y, dx = to.x - x, dy = to.y - y, far = Math.hypot(dx, dy); if (far < 1) return
      if (calm) { me.put(to); return void await clock.run(90) }
      const bend = Math.min(46, far * .1), height = Math.min(1, far / 160) * lift; let was = x
      await clock.run(ms ?? 230 + 17 * Math.sqrt(far), (k, d) => {
        const s = smooth(k), arc = Math.sin(Math.PI * s) * bend
        x = a + dx * s - dy / far * arc * .4; y = b + dy * s - arc; up = height * Math.sin(Math.PI * k)
        swing += (Math.max(-9, Math.min(9, (was - x) / Math.max(d, 1) * 5)) - swing) * Math.min(1, d / 90); if (k === 1) swing = 0; was = x; draw()
      })
    },
    /** The finger goes down, or up again. */
    async press(on) { if (calm) return; const from = push; await clock.run(on ? 90 : 120, k => { push = from + ((on ? 1 : 0) - from) * k; draw() }) },
    /** Takes a strip with these words on it, where they are written: `at` is the corner of the words, `font` their letters. */
    take(words, at, font, state = '') {
      Object.assign(strip, { textContent: words, hidden: false, className: `strip ${state}` }); strip.style.font = font
      held = { x: x - at.x, y: y - at.y }; strip.style.transformOrigin = `${held.x}px ${held.y}px`; draw()
    },
    /** Where the finger is when the corner of the words it holds is at p. */
    holding: p => ({ x: p.x + (held?.x ?? 0), y: p.y + (held?.y ?? 0) }),
    /** Moves the strip under the finger (from its corner), or leaves it at a place. */
    hold(dx, dy) { held = { x: dx, y: dy }; strip.style.transformOrigin = `${dx}px ${dy}px`; draw() },
    lay(at) { held = null; strip.style.transform = `translate(${at.x}px,${at.y}px)` },
    drop() { held = null; strip.hidden = true },
  }
  return me
}

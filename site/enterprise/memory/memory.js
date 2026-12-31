// Two sticks of memory, as in any PC, and what one small page lights on each: LilyFrame on the left, Electron on the right. A chip is worth ten
// megabytes; the last one is lit in part. The figures are those of docs/app-size-vs-electron.md.
import { near, seen, stage as table } from '../../design/stage/stage.js'
import { slab, join, move } from '../../home/pond/solid.js'
const { min, max } = Math, CHIPS = 16, EACH = 10, WIDE = 640, HIGH = 168, OFF = [.010, .013, .015], linear = c => [1, 3, 5].map(i => (parseInt(c.slice(i, i + 2), 16) / 255) ** 2.2)
const BOARD = { colour: '#1C6E58', skin: [.42, .1, .5, .05] }, GOLD = { colour: '#F2C65E', skin: [.4, .35, .3, .12] }, GREY = { colour: '#9AA5A6', skin: [.4, .7, .1, 0] }
const pins = join(Array.from({ length: 52 }, (_, i) => [slab(7.5, 24, 3, 1.5, .5, 2), move((i - 25.5) * 11.6 + (i > 29 ? 5 : -5), 0, 0)])), small = join(Array.from({ length: 22 }, (_, i) => [slab(9, 5, 4, 1, .5, 2), move((i - 10.5) * 27, 0, 0)]))
function stick(colour) {
  const lights = Array.from({ length: CHIPS }, (_, i) => ({ mesh: slab(62, 48, 9, 4, 2), base: [...OFF], skin: [.42, .1, .35, 0], at: move((i % 8 - 3.5) * 75, (i < 8 ? 30 : -30) + HIGH / 2 + 14, 8) })), on = linear(colour)
  return {
    /** v: how many chips are lit. */
    fill(v) { lights.forEach((l, i) => { const k = max(0, min(1, v - i)); l.base = OFF.map((o, j) => o + (on[j] - o) * k); l.skin[3] = k * .75 }) },
    dev: { page: [10, 10], tall: HIGH, wide: WIDE, lens: 2400, eye: 210, screen: { w: 10, h: 10, r: 1, y: HIGH / 2, z: -30, lean: 0 }, body: [],
      around: [{ mesh: slab(WIDE, HIGH, 7, 6, 1.5), ...BOARD, at: move(0, HIGH / 2 + 3, 0) }, { mesh: pins, ...GOLD, at: move(0, 16, 4) }, { mesh: small, ...GREY, at: move(0, HIGH / 2 + 14, 5) }, { mesh: slab(14, 16, 12, 7, 1), colour: '#0A171C', skin: [.9, 0, 0, 0], at: move(56, 8, 0) }, ...lights] },
  }
}
export function memory(root, { t, lang, calm }) {
  const show = root.querySelector('.show'), stage = table(show, { calm }), figure = v => v.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + '\u00a0' + t.unit
  const sides = t.sides.map(([name, value, colour]) => { const s = stick(colour), tag = document.createElement('p'); tag.className = 'mem-tag'; tag.style.setProperty('--own', colour); tag.innerHTML = `<b>${name}</b><strong></strong>`; show.append(tag); return { ...s, value, colour, tag, v: 0, el: document.createElement('i') } })
  let go = false, said = ''
  const put = () => { for (const s of sides) { s.fill(s.v / EACH); const text = figure(s.v); if (s.said !== text) s.tag.lastElementChild.textContent = s.said = text } }
  const small = W => W < 760, k = (W, H) => small(W) ? min((W - 30) / 660, .9) : min((W - 80) / 1370, (H - 150) / 200, 1.15)
  stage.set(sides.map((s, i) => ({ dev: s.dev, el: s.el, yaw: i ? -.2 : .2, swing: .9, glow: () => s.colour, always: () => sides.some(s => go && s.v < s.value), tick: i ? undefined : h => { if (!go) return; for (const s of sides) s.v = s.v > s.value - .05 ? s.value : min(s.value, s.v + max(9, (s.value - s.v) * 1.5) * h * 2.2); put() },
    at: (W, H) => small(W) ? { x: W / 2, foot: H * (i ? 1 : .5) - 34, c: k(W, H) } : { x: W / 2 + (i ? 1 : -1) * 345 * k(W, H), foot: H - 48, c: k(W, H) }, placed: (spot, c) => { const [x, y] = spot(-WIDE / 2, HIGH + 8, 0); s.tag.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px) translateY(-100%)` } })))
  if (calm) for (const s of sides) s.v = s.value; put(); stage.draw()
  // the chips light when one sees them, and again each time one comes back
  seen(show, (v, rests) => { if (rests) return v ? stage.resume() : stage.pause(); if (!v) { stage.pause(); go = false; return } if (!calm) { for (const s of sides) s.v = 0; put(); go = true } stage.resume() }, '-90px', () => sides.every(s => s.v === s.value))
}

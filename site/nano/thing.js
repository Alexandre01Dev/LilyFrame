// The thermostat: a ring of steel around a round screen, and on that screen what the chip draws. One turns the ring, or presses − and +.
import { THINGS } from '../design/ecrans/things.js'
import { near, stage as table, twist, seen } from '../design/stage/stage.js'
import { SIZE, FROM, STEP, COUNT, START } from './chip.js'
const NOTCH = 2 * Math.PI * .75 / (COUNT - 1), GLOW = ['#5FA8E8', '#E8B25F', '#FF7A45'], tint = k => { const [a, b, t] = k < .5 ? [GLOW[0], GLOW[1], k * 2] : [GLOW[1], GLOW[2], k * 2 - 1]; return '#' + [1, 3, 5].map(i => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b.slice(i, i + 2), 16) * t).toString(16).padStart(2, '0')).join('') }
export function thing(root, { t, calm, chip, changed, sent, place }) {
  const hand = { angle: 0 }, dev = { ...THINGS.heat.device(hand), page: [SIZE, SIZE] }, stage = table(root, { calm }), el = document.createElement('div'), over = document.createElement('div')
  el.className = 'face'; el.innerHTML = `<canvas width="${SIZE}" height="${SIZE}" role="img" aria-label="${t.device}"></canvas><button type="button" class="less" aria-label="${t.less}"></button><button type="button" class="more" aria-label="${t.more}"></button>`
  over.className = 'ring'; over.innerHTML = `<svg viewBox="-180 -180 360 360"><circle r="153" role="slider" tabindex="0" data-hold aria-label="${t.ring}" aria-valuemin="${FROM}" aria-valuemax="${FROM + (COUNT - 1) * STEP}"/></svg>`
  const screen = el.querySelector('canvas'), g = screen.getContext('2d'), ring = over.querySelector('circle'); let value = START, angle = START * NOTCH, pulled = START, mine = false, queue = [], late = 0, slow = false, wait = 1.6, turn = 0, last = null; const PLAN = [15, 8, 11]
  hand.angle = angle; let painted = 0; const put = b => { painted++; g.putImageData(b.picture, b.x, b.y) }
  const say = r => { ring.setAttribute('aria-valuenow', FROM + r.value * STEP); ring.setAttribute('aria-valuetext', t.degrees(FROM + r.value * STEP)); value = r.value; changed?.(FROM + r.value * STEP, r) }
  const show = r => { if (last) put(last); last = null; queue.forEach(put); queue = []; slow = false; r.bands.forEach(put); say(r); if (r.bytes) sent(r.bytes, mine); stage.wake() }
  /** Eight rows at a time, as a board would. */
  const slowly = r => { g.fillStyle = '#000'; if (calm) return show(r); painted++; g.fillRect(0, 0, SIZE, SIZE); queue = [...r.bands]; slow = true; late = 0; say(r); sent(r.bytes, mine) }
  const to = v => { v = Math.max(0, Math.min(COUNT - 1, v)); if (v !== value) show(chip.set(v)); if (calm) { hand.angle = angle = value * NOTCH; stage.draw() } }
  twist(ring, (d, first) => { mine = true; if (first) pulled = value; pulled = Math.max(-.4, Math.min(COUNT - .6, pulled + d / NOTCH)); to(Math.round(pulled)) }, () => { pulled = value })
  ring.addEventListener('keydown', e => { const d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 4, PageDown: -4 }[e.key], v = e.key === 'Home' ? 0 : e.key === 'End' ? COUNT - 1 : d && value + d; if (v === undefined) return; e.preventDefault(); mine = true; to(v) })
  for (const [name, x] of [['less', 92], ['more', 148]]) { const b = el.querySelector('.' + name), down = () => { mine = true; show(chip.press(x, 193, true)) }, up = () => { show(chip.press(x, 193, false)); if (calm) to(value) }
    b.addEventListener('pointerdown', e => { b.setPointerCapture(e.pointerId); down() }); b.addEventListener('pointerup', up); b.addEventListener('pointercancel', () => show(chip.press(0, 0, false)))
    b.addEventListener('keydown', e => { if ((e.key === 'Enter' || e.key === ' ') && !e.repeat) { e.preventDefault(); down() } }); b.addEventListener('keyup', e => { if (e.key === 'Enter' || e.key === ' ') up() }) }
  stage.set([{ dev, el, at: place, yaw: -.16, always: true, picture: () => screen, stamp: () => painted, glow: () => tint(value / (COUNT - 1)),
    tick(h) {
      if (slow && (late -= h) < 0) { late = .045; if (last) put(last); last = queue.shift() ?? null; if (last) { put(last); g.fillStyle = '#F78BB666'; g.fillRect(last.x, last.y, last.w, last.h) } else slow = false }
      if (!slow && !mine && (wait -= h) < 0) { const goal = PLAN[turn % PLAN.length]; if (value === goal) { turn++; wait = 2.4 } else { to(value + Math.sign(goal - value)); wait = .13 } }
      const was = angle; angle = near(angle, (mine ? pulled : value) * NOTCH, 14, h); hand.angle = angle
    },
    placed(spot, c) { const [x, y] = spot(0, 208, 6), r = 180 * c; over.style.cssText = `left:${(x - r).toFixed(1)}px;top:${(y - r).toFixed(1)}px;width:${(2 * r).toFixed(1)}px` } }])
  root.append(over); slowly(chip.start()); seen(root, v => v ? stage.resume() : stage.pause(), '0px', () => !slow && (mine || turn >= PLAN.length && wait > .5 && wait < 2)); if (calm) stage.draw()
  return { again() { mine = true; slowly(chip.start()); pulled = value }, get value() { return value } }
}

// The top of the Enterprise page: a wind farm at sea, and the desk from which it is run. One example, invented, on three real things: the screen of the
// control room, the technician's tablet, the phone of whoever is on duty. A gearbox gets too hot, someone takes it, the turbine is slowed down; behind
// the desk that very turbine turns slower. It plays by itself until someone touches it, then it waits for them.
import { gadget } from '../../design/ecrans/gadgets.js'
import { near, seen, stage as table } from '../../design/stage/stage.js'
import { choice } from '../../design/choice/choice.js'
import { slab, move, turnX, mul } from '../../home/pond/solid.js'
import { LIMIT, pages } from './pages.js'
import { view } from './view.js'
const { min, max, sin, round } = Math, part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box })
const BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, GREY = { colour: '#79858B', skin: [.3, .9, .1, 0] }, DARK = { colour: '#262E33', skin: [.42, .5, .2, 0] }
const monitor = () => ({ page: [1000, 500], tall: 470, wide: 800, lens: 3000, screen: { w: 760, h: 380, r: 6, y: 268, z: 0, lean: .03 }, body: [part(slab(774, 394, 8, 11, 3), BLACK, [0, 0, -5], [774, 394]), part(slab(784, 404, 20, 15, 7), GREY, [0, 0, -16], [784, 404]), part(slab(300, 200, 26, 18, 8), DARK, [0, 0, -36])], around: [{ mesh: slab(96, 250, 14, 6, 5), ...GREY, at: mul(move(0, 126, -62), turnX(-.06)) }, { mesh: slab(280, 190, 9, 12, 4), ...GREY, at: mul(move(0, 6, -50), turnX(-Math.PI / 2)) }] })
const slate = () => { const d = gadget('tablet', [176, 235, 0, 9]); return { ...d, page: [480, 640], lens: 2100, body: d.body.slice(0, 2), screen: { ...d.screen, y: d.screen.y + 14, lean: .16 }, around: [{ mesh: slab(170, 18, 104, 9, 5), ...DARK, at: move(0, 9, -34) }, { mesh: slab(120, 150, 12, 10, 5), ...GREY, at: mul(move(0, 86, -68), turnX(.2)) }] } }
const hand = () => { const d = gadget('iphone', [132, 276, 0, 20]); return { ...d, page: [300, 627], lens: 1700, body: d.body.slice(0, 2).map((p, i) => i ? { ...p, colour: '#5A666D' } : p), screen: { ...d.screen, y: d.screen.y + 12, lean: .14 }, around: [{ mesh: slab(130, 16, 96, 8, 5), ...DARK, at: move(0, 8, -32) }, { mesh: slab(76, 190, 12, 10, 5), ...GREY, at: mul(move(0, 100, -66), turnX(.18)) }] } }
// the turbines one sees: number, place from the middle of the view (in heights of it), how near (pixels for a metre, for a view 750 high)
const SEEN = [[7, .47, 1.06], [3, .16, .6], [10, .83, .66], [6, -.02, .4], [2, .3, .37], [11, .66, .4], [8, -.2, .3], [4, .1, .24], [12, .98, .3], [1, -.33, .2]]
const mill = n => `<div class="mill" data-n="${n}"><svg class="mast" viewBox="-10 -4 20 114" aria-hidden="true"><path d="M-1.100 0H1.100L2.600 96H-2.600Z" fill="url(#mast)"/><path d="M-2.900 96H2.900L3.200 110H-3.200Z" fill="#D9A33C"/><rect x="-2.500" y="-3" width="5" height="4.600" rx="1.400" fill="#C9D3D6"/></svg><svg class="rotor" viewBox="-80 -80 160 160" aria-hidden="true">${[0, 120, 240].map(a => `<path transform="rotate(${a})" d="M-1.100 0C-3 -14 -2.600 -26 -1.500 -44L-.35 -79H.35C.7 -60 1.300 -30 1.100 0Z" fill="#E4EAEB"/>`).join('')}<circle r="2.600" fill="#DCE4E6"/></svg><i class="lamp"></i></div>`

export function field(root, { lang, calm, note }) {
  root.insertAdjacentHTML('beforeend', `<canvas class="field-view" aria-hidden="true"></canvas><div class="field-mills" aria-hidden="true"><svg width="0" height="0"><linearGradient id="mast"><stop stop-color="#8FA3AA"/><stop offset=".62" stop-color="#E9EDEC"/><stop offset="1" stop-color="#F6D9B8"/></linearGradient></svg>${SEEN.map(s => mill(s[0])).join('')}<p class="field-tag"></p></div><div class="field-desk" aria-hidden="true"></div><div class="field-things"></div><p class="field-note">${note}</p><p class="field-said" aria-live="polite"></p>`)
  const $ = q => root.querySelector(q), small = () => root.clientWidth < 900, p = pages(lang), tag = $('.field-tag'), stage = table($('.field-things'), { calm }), mills = [...root.querySelectorAll('.mill')], rotors = mills.map(m => m.querySelector('.rotor'))
  // the farm
  const park = Array.from({ length: 12 }, (_, i) => ({ limit: 1, load: 1, own: 60 + (i * 7) % 6, heat: 60 + (i * 7) % 6, wind: .86 + (i * 5 % 12) / 100, power: 7, turns: 7, angle: i * 41, past: Array(60).fill(60 + (i * 7) % 6) })), QUEUE = [6, 2, 9]
  let sel = 6, bad = null, hot = null, taken = false, turnOf = 0, clock = 2.4, wait = 'heat', mine = false, chosen = false, time = 0, mark = 0, then = 0, run = 0, live = false, dirty = true
  const tell = k => { $('.field-said').textContent = mine ? p.w.said[k](k === 'mine' ? bad + 1 : sel + 1) : '' }
  const take = () => { if (bad == null || taken) return; tell('mine'); taken = true; dirty = true; if (!mine) { wait = 'less'; clock = 2.2 } }
  const slow = () => { const t = park[sel]; t.limit = t.limit < 1 ? 1 : .6; tell(t.limit < 1 ? 'less' : 'full'); if (sel === bad) taken = true; dirty = true; if (calm) settle() }
  const press = b => { b.classList.add('pressed'); setTimeout(() => { b.classList.remove('pressed'); if (!mine) b.click() }, 260) }
  // from the first gesture on, the page presses nothing by itself; without movement, what a gesture changes is drawn at once
  const theirs = () => { mine = true; if (wait !== 'heat') wait = '' }, still = () => { if (!calm) return; const w = wait; wait = ''; dirty = true; live_on(.001); wait = w; paint(); stage.draw() }
  const pick = (v, own) => { sel = +v; if (own) chosen = true; choice(p.els[0].querySelector('.spots'), change, String(sel)); p.plot(park[sel].past); dirty = true }, change = v => { theirs(); pick(v, true); still() }
  for (const e of p.els) e.addEventListener('click', v => { if (v.isTrusted) theirs(); if (v.target.closest('.act')) slow(); else if (v.target.closest('.take')) { take(); if (bad != null) pick(bad); still() } })
  const goal = (t, i) => t.own + sin(time * .23 + i) * 1.2 + (i === hot ? t.limit < 1 ? 0 : 19 : 0)
  const next = what => {
    wait = ''; if (what === 'heat') { for (const t of park) t.limit = 1; hot = QUEUE[turnOf++ % 3]; if (!mine || !chosen) pick(hot) }
    else if (what === 'take') press(p.at.take[0]); else if (what === 'less' && bad != null) { pick(bad); press(p.at.act[turnOf % 2]) }
  }
  const live_on = h => {
    time += h; if (wait && (clock -= h) < 0) next(wait)
    park.forEach((t, i) => { t.load = near(t.load, t.limit, 1.1, h); t.heat = near(t.heat, goal(t, i), i === hot && t.limit < 1 ? .4 : .6, h); t.power = 8 * t.wind * t.load * (1 + sin(time * .5 + i * 2) * .012); t.turns = 7.8 * t.wind * (.42 + .58 * t.load); t.angle += t.turns * 6 * h * .95 })
    if (hot != null && bad == null && park[hot].heat > LIMIT) { bad = hot; taken = false; if (!mine) { wait = 'take'; clock = 2.4 } dirty = true }
    if (hot != null && bad == null && park[hot].limit < 1) { hot = null; wait = 'heat'; clock = 14 }
    if (bad != null && park[bad].limit < 1 && park[bad].heat < 67) { bad = hot = null; wait = 'heat'; clock = mine ? 14 : 7; dirty = true }
    if ((mark -= h) < 0) { mark = .2; for (const t of park) { t.past.push(t.heat); t.past.shift() } p.plot(park[sel].past); dirty = true }
    if (dirty) { dirty = false; p.show({ park, sel, bad, taken, sum: park.reduce((a, t) => a + t.power, 0) }) }
  }
  /** Without movement: the state a click leads to, at once. */
  const settle = () => { for (let i = 0; i < 160; i++) { const w = wait; wait = ''; live_on(.1); wait = w } paint(); stage.draw() }
  // the view: the horizon, and the turbines before it
  const W = () => root.clientWidth, H = () => root.clientHeight, line = () => small() ? spotY / H() : .4, sun = () => (small() ? .62 : .74) * W() / H(); let spotY = 300
  const sky = view($('.field-view'), () => ({ line: line(), sun: sun() }))
  const lay = () => {
    const w = W(), h = H(); if (!w) return; if (small()) spotY = $('.field-things').offsetTop + 150; sky.size(w, h)
    const y0 = line() * h, u = small() ? .82 : h / 750, x0 = small() ? w * .12 : w * .5, wide = small() ? w * .9 : h
    SEEN.forEach(([, x, s], i) => { const k = s * u, m = mills[i]; m.style.transform = `translate(${(x0 + x * wide).toFixed(1)}px,${(y0 - k * 82).toFixed(1)}px)`; m.style.setProperty('--m', k.toFixed(3) + 'px'); m.style.setProperty('--haze', min(1, .34 + s * .72).toFixed(2)) })
    paint(); stage.wake()
  }
  const paint = () => {
    sky.draw(time); mills.forEach((m, i) => { const t = park[SEEN[i][0] - 1]; rotors[i].style.rotate = (t.angle % 360).toFixed(2) + 'deg' })
    const i = SEEN.findIndex(s => s[0] - 1 === bad), on = i >= 0; tag.classList.toggle('on', on); mills.forEach((m, j) => m.classList.toggle('warns', j === i && park[bad].limit === 1))
    if (on) { tag.style.transform = mills[i].style.transform; tag.style.setProperty('--m', mills[i].style.getPropertyValue('--m')); const say = `${p.w.one(bad + 1)}, ${round(park[bad].heat)}\u00a0°C`; if (tag.textContent !== say) tag.innerHTML = `<b>${say}</b>`; tag.dataset.look = park[bad].limit < 1 ? 'cools' : 'warns' }
  }
  const step = now => { run = live ? requestAnimationFrame(step) : 0; const h = min(.05, (now - then) / 1000 || .016); then = now; live_on(h); paint() }
  // the desk
  const edge = w => max(min(60, max(18, w * .04)), w / 2 - 780), k = (w, h) => min((w - 2 * edge(w)) / 1325, h / 750, 1.18)
  const place = [
    (w, h) => small() ? { x: w / 2, foot: h * .6, c: min((w - 24) / 800, .72) } : { x: w - edge(w) - 506 * k(w, h), foot: h - 62, c: k(w, h) * .925 },
    (w, h) => small() ? { x: w * .36, foot: h - 34, c: min(w * .56 / 330, h * .5 / 440, .9) } : { x: w - edge(w) - 74 * k(w, h), foot: h - 36, c: k(w, h) * .6 },
    (w, h) => small() ? { x: w * .815, foot: h - 26, c: min(w * .3 / 262, h * .46 / 540, .66) } : { x: w - edge(w) - 878 * k(w, h), foot: h - 32, c: k(w, h) * .46 }]
  const things = [monitor(), slate(), hand()].map((dev, i) => ({ dev, el: p.els[i], yaw: [.02, -.2, .26][i], swing: [.55, .9, 1][i], at: place[i], glow: () => '#A9C4CE' }))
  pick(6); live_on(.001); stage.set(things); new ResizeObserver(lay).observe(root); lay()
  if (calm) { hot = 6; settle() }
  seen(root, v => { if (calm) { stage.draw(); return } live = v; if (v) { then = performance.now(); run ||= requestAnimationFrame(step); stage.resume() } else { cancelAnimationFrame(run); run = 0; stage.pause() } })
}

// The pond that moves: the water of the graphics card, the devices as solids, the way from a window to its device. It takes the windows
// that pond.js has laid out, and gives them back. It is only loaded on a machine that has proved it has the room (computer/perf/perf.js).
import { pond as light } from './water.js'
import { print, mirror } from './print.js'
import { morph, look } from './morph.js'
import { bench } from './solid.js'
import { stand, ease } from './stand.js'
import { DEVICES } from './devices.js'
const { PI, sin, min, max, abs, hypot, exp, sqrt, round } = Math, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t

const LAMPS = [[.045, 9, .9, .9], [.118, 15, .75, .5], [.332, 7, 1, .75], [.655, 11, .2, .55], [.742, 8, .95, 1], [.872, 13, .85, .6], [.958, 7, .1, .5]] // along the far shore: where, how high, how warm, how strong
const spring = (v, stiff = 46, slow = 2 * sqrt(stiff)) => ({ v, to: v, d: 0, step(h) { this.d += ((this.to - this.v) * stiff - this.d * slow) * h; this.v += this.d * h }, set(x) { this.v = this.to = x; this.d = 0 } })
const light3 = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255)

/** `p`: what pond.js holds (its elements and its windows); `perf`: how many dots this machine can take. */
export async function alive(p, perf) {
  const { root, words, plants, wins, lang, dark } = p, gone = new AbortController(), on = (e, name, f, more) => e.addEventListener(name, f, { signal: gone.signal, ...more }), sheet = name => Object.assign(document.createElement('canvas'), { className: name, ariaHidden: 'true' }), water = sheet('pond-light'), solid = sheet('pond-solid')
  const view = await light(water); if (!view) throw Error('no water'); root.querySelector('.pond-still').after(water); root.querySelector('.pond-flora').after(solid)
  let W = 0, H = 0, S = 1, Y = 0, foot = 0, T = 40, need = 3, open = -1, rowed = 0, density = 1, printed = 0, narrow = false, tool, area = null, idle = 0
  const cam = spring(0, 20), steer = spring(0, 16), tools = () => { clearTimeout(idle); return tool ??= bench(solid) ?? false } // the hand moves the eye a little, and turns the open device

  // ---- the windows
  for (const w of wins) Object.assign(w, { m: morph(w.s), gx: spring(0, 34), gy: spring(0, 34), f: spring(1, 34), o: spring(0, 27), up: spring(0, 90, 7), lit: w.handle ? 1 : 0, on: w.handle ? 1 : 0, stale: true, printed: 0, cost: 0, picture: document.createElement('canvas') })
  const device = w => { if (w.dev) return w.dev; w.dev = DEVICES[w.app.device](); const u = tools(); if (u) u.warm([...w.dev.body, ...w.dev.around]); return w.dev }
  const dress = (w, mode) => { const [a, b] = mode === 'small' ? w.app.small : w.dev.page, { s, e } = w; for (const m of ['small', 'device']) s.classList.toggle(m, m === mode); for (const n of [s, e]) { n.style.width = a + 'px'; n.style.height = b + 'px' } } // the layout alone
  const wear = (w, mode) => { w.mode = mode; dress(w, mode); w.s.inert = mode === 'small'; w.b.hidden = mode !== 'small'; w.handle?.shape?.(mode); w.stale = true; w.printed = 0 }
  const flat = (w, read) => { const { transform, clipPath } = w.e.style; w.e.style.transform = w.e.style.clipPath = 'none'; try { return read() } finally { w.e.style.transform = transform; w.e.style.clipPath = clipPath } }
  const grow = w => flat(w, () => { const a = look(w.s); wear(w, 'device'); w.m.link(a, look(w.s), S * w.f.v / w.k0); w.s.classList.add('moves') })
  const shrink = w => flat(w, () => { if (w.m.linked) return; const b = look(w.s), rolled = [...w.s.querySelectorAll('*')].filter(n => n.scrollTop || n.scrollLeft).map(n => [n, n.scrollTop, n.scrollLeft]); dress(w, 'small'); const a = look(w.s); dress(w, w.mode); for (const [n, y, x] of rolled) { n.scrollTop = y; n.scrollLeft = x } w.m.link(a, b, S * w.f.to / w.k0); w.s.classList.add('moves') })
  const ringAt = (w, strength) => { const r = w.now; for (const s of [.12, .88]) view.ring(r.left + r.width * s, r.foot + 3, T, strength) }
  const choose = (i, focus = true) => {
    if (i === open || i >= 0 && !wins[i].handle) return; const was = wins[open], w = wins[i]; if (w) device(w); open = i; spread()
    if (was) { shrink(was); was.o.to = 0; was.e.classList.remove('front'); was.s.inert = true; if (!w && focus) { was.b.hidden = false; was.b.focus({ preventScroll: true }) } }
    if (w) { if (w.mode === 'small') grow(w); w.s.inert = false; w.o.to = 1; w.e.classList.add('front'); ringAt(w, 1); if (focus) w.s.focus({ preventScroll: true }); for (const o of wins) if (o !== w) o.up.d -= 5 + 60 / (1 + abs(o.i - i) * 3) } // the wave that it makes lifts the others
    need = 3; wake()
  }

  // ---- the place: the row keeps the room that the words leave; on a tall and narrow screen it stands in two rows
  let wordTop = 0
  const place = () => {
    ({ W, H, S, Y, foot, rowed, narrow } = p.measure()); wordTop = words.offsetTop; area = null
    spread(); for (const w of wins) { w.gx.set(w.gx.to); w.gy.set(w.gy.to); w.f.set(w.f.to); if (w.m.linked) w.m.end(); w.s.classList.remove('moves'); if (w.mode !== 'small' && w.o.to === 0) { w.o.set(0); wear(w, 'small') } else { if (w.mode !== 'small') w.o.set(1); wear(w, w.mode) } }
    dots(); garden(); need = 3; wake()
  }
  const dots = () => { density = min(1.5, perf.dots(W, H)); view.size(W, H, density) }
  /** Where each one goes: in the row, or beside the device that is open, smaller and farther on the water. On a telephone they stand before it, in a small row. */
  const spread = () => {
    const w = wins[open]; for (const o of wins) { o.gx.to = o.x; o.gy.to = o.foot; o.f.to = 1 } if (!w) return
    const d = w.dev, top = narrow ? 66 : 82, low = wordTop - (narrow ? 12 : 56), all = wins.filter(o => o !== w).sort((a, b) => a.x - b.x), sum = l => l.reduce((a, o) => a + o.app.small[0] * S, 0), tallOf = l => max(...l.map(w => w.app.small[1]))
    if (narrow) {
      const f = min(.7, (W - 20 - 4 * 8) / sum(all)), floor = low - tallOf(all) * S * f - 16; let x = (W - sum(all) * f - 32) / 2; for (const o of all) { const a = o.app.small[0] * S * f; o.gx.to = x + a / 2; o.gy.to = low; o.f.to = f; x += a + 8 }
      w.c = min(d.most, (floor - top) / d.tall, (W - 10) / d.wide); w.ox = W / 2; w.oy = floor - max(0, floor - top - d.tall * w.c) * .4
    } else {
      w.c = min(d.most * clamp(S, .8, 1.35), (low - top) / d.tall, W * .62 / d.wide); const wide = d.wide * w.c, g = 10 * S, f = min(1, (W - 16 - wide - 5 * g) / sum(all)), L = all.filter(o => o.x < w.x).reverse(), R = all.filter(o => o.x >= w.x), room = l => sum(l) * f + g * l.length
      w.ox = clamp(w.x, 8 + room(L) + wide / 2, W - 8 - room(R) - wide / 2); for (const [l, s] of [[L, -1], [R, 1]]) { let e = w.ox + s * (wide / 2 + g); for (const o of l) { const a = o.app.small[0] * S * f / 2; o.gx.to = s < 0 ? min(o.x, e - a) : max(o.x, e + a); e = o.gx.to + s * (a + g); o.gy.to = Y + (o.foot - Y) * f; o.f.to = f } }
      const high = d.tall * w.c; w.oy = clamp(max(w.foot - w.app.small[1] * S / 2 + high / 2, top + high), w.foot, low)
    }
    w.K = w.c * d.screen.w / d.page[0]; w.k0 = max(w.K, w.app.small[0] * S / d.page[0], w.app.small[1] * S / d.page[1])
  }

  // ---- leaves and flower, on the same water: a device that comes near pushes them aside
  const garden = () => { for (const p of plants) p.away ??= spring(0, 16) }
  // Move neighbouring leaves together. Independent displacements used
  // to drive them through one another or detach the flower from its leaf.
  const beds = [[0, 1, 4], [2, 3]]
  const part = () => {
    const w = wins[open]
    for (const bed of beds) {
      let shift = 0
      if (w) {
        const half = w.dev.wide * w.c / 2
        for (const i of bed) {
          const p = plants[i], [x, y, k] = p.at, radius = p.wide * k * 1.06
          if (w.oy <= y - radius * .5) continue
          shift = Math.max(shift, half + radius + 5 + (bed[0] === 0 ? w.ox - x : x - w.ox))
        }
      }
      for (const i of bed) plants[i].away.to = bed[0] === 0 ? shift : -shift
    }
  }

  // ---- the picture
  const show = (now, h) => {
    T += h; cam.step(h); steer.step(h); part()
    for (const w of wins) {
      for (const k of [w.o, w.up, w.gx, w.gy, w.f]) k.step(h); w.lit += (w.on - w.lit) * (1 - exp(-h * 6)); if (w.mode !== 'small' && w.o.to === 0 && w.o.v < .003) { w.o.set(0); w.m.end(); w.s.classList.remove('moves'); wear(w, 'small') }
      if (w.m.linked && w.o.to === 1 && w.o.v > .9985) { w.o.set(1); w.m.end(); w.s.classList.remove('moves'); w.handle?.grow?.(1, ...w.dev.page); w.stale = true }
      const o = clamp(w.o.v, 0, 1), q = S * w.f.v, a = w.app.small[0] * q, b = w.app.small[1] * q, x = w.gx.v + cam.v * (w.near ? 1 : .6) * w.f.v, sink = max(1.5, ((dark ? 0 : sin(T * .8 + w.i * 1.9) * 1.5) - w.up.v) * (1 - o) + 5) * q
      if (w.mode === 'small') { w.e.style.transform = `translate(${(x - a / 2).toFixed(2)}px,${(w.gy.v + sink - b).toFixed(2)}px) scale(${q.toFixed(4)})`; w.e.style.clipPath = `inset(-60px -60px ${(sink / q).toFixed(2)}px -60px)`; w.cut = { x: 0, x2: 0, y: 0, y2: 0 }; w.now = { left: x - a / 2, foot: w.gy.v, width: a, height: b, sink, middle: w.gy.v - (b - sink) / 2, tall: b - sink }; w.p = null; continue }
      const d = w.dev, base = mix(w.gy.v, w.oy, o), side = w.ox > W * .5 ? -1 : 1, p = w.p = stand(d, { o, x: mix(x, w.ox, o), foot: base, eye: base - Y, sink: sink * (1 - o), a, b, k0: w.k0, K: w.K, c: w.c, yaw: side * (d.yaw * ease(0, 1, o) + d.swing * sin(PI * o ** .8)) + steer.v * o }), [pw, ph] = d.page
      const r = w.m.linked ? w.m.at(o, p.w, p.h) : null; if (r) { w.handle?.grow?.(o, p.w, p.h); w.stale = true } const low = p.under > .5 ? 0 : mix(0, d.screen.r * w.c / w.K, ease(.3, 1, o)), R = d.screen.r * w.c / w.K, round4 = v => r ? r[v] + R * o : R
      w.e.style.transform = p.css; w.e.style.clipPath = `inset(0 ${(pw - p.w).toFixed(2)}px ${(ph - p.h + p.under).toFixed(2)}px 0 round ${[round4(0), round4(1), low, low].map(v => v.toFixed(1) + 'px').join(' ')})`; w.e.style.willChange = o === 1 ? 'auto' : 'transform'
      w.now = { left: mix(x - a / 2, w.ox - d.wide * w.c / 2, o), foot: base, width: mix(a, d.wide * w.c, o), height: p.H, sink: 0, middle: p.middle, tall: p.H }
    }
    plants.forEach((p, i) => { p.away.step(h); p.style.translate = `${p.away.v.toFixed(2)}px ${((dark ? 0 : 1) * sin(T * .7 + (i === 4 ? 0 : i) * 2.1) * 1.4 * p.at[2]).toFixed(2)}px` })
    const worst = wins.filter(w => w.stale && w.handle && now - w.printed > (w.mode === 'small' ? 220 : w.m.linked ? 60 : 160) + w.cost * 14).sort((a, b) => a.printed - b.printed)[0]; if (view && worst && now - printed > 34) { worst.printed = printed = now; worst.stale = false; const a = performance.now(); paint(worst); worst.cost = performance.now() - a }
    const deep = wins.filter(w => w.p).sort((a, b) => a.o.to - b.o.to); if (view) reflect(deep); solids(deep); if (!view) return
    const boxes = [], glows = []; for (const w of wins) { const r = w.now; boxes.push(r.left + r.width / 2, r.middle, (w.p?.W ?? r.width) / 2, r.tall / 2); glows.push(...light3(w.handle?.glow ?? w.app.glow), w.lit) } const at = deep.at(-1)
    view.draw({ time: T, horizon: Y, scale: S, end: H + 2, near: rowed, words: max(.42, (wordTop - Y - rowed) / 430 * 1.22), front: at ? [at.now.left, at.now.left + at.now.width, at.now.foot - Y, clamp(at.o.v, 0, 1)] : [0, 0, 0, 0], win: boxes, glow: glows, lamp: LAMPS.flatMap(([X, y, warm, k]) => [X * W + cam.v * .3, y * S, warm, dark > 1 ? 0 : k]) })
  }
  const paint = w => print(w.e, w.picture, clamp((w.mode === 'small' ? S : w.K) * view.q * 1.25, .3, .9)), glowOf = w => light3(w.handle?.glow ?? w.app.glow).map(v => v ** 2.2 * w.lit)
  /** What the water sees: the windows upside down, and the devices drawn once more from under the water. */
  const reflect = deep => {
    const x = view.map, q = view.q; x.setTransform(1, 0, 0, 1, 0, 0); x.globalAlpha = 1; x.clearRect(0, 0, x.canvas.width, x.canvas.height); for (const w of [...wins].sort((a, b) => a.near - b.near)) if (!w.p && w.picture.width > 1 && w.lit > .01) mirror(x, q, w.picture, w.now, w.cut, w.lit)
    if (!deep.length || !tools()) return; const R = frame(deep), top = min(...deep.map(w => w.now.foot)) - 60, tall = min(H - top, R.h), w_ = round(R.w * q), h_ = round(tall * q); if (tall < 2) return; tool.size(solid.width, solid.height)
    deep.forEach((w, i) => { tool.page(w.i, w.picture, w.printed); tool.draw(w.p.parts, { ...w.p.view({ x: R.x, y: top, w: R.w, h: tall }, true), glow: glowOf(w), dim: .84 }, [0, 0, w_, h_], !i) }); x.setTransform(1, 0, 0, 1, 0, 0); x.drawImage(solid, 0, solid.height - h_, w_, h_, R.x * q, top * q, w_, h_)
  }
  /** The part of the picture where there are devices: the canvas is no larger. */
  const frame = deep => {
    const b = deep.map(w => w.p.box), x = max(0, min(...b.map(r => r.x))), y = max(0, min(...b.map(r => r.y))), R = { x, y, w: min(W, max(...b.map(r => r.x + r.w))) - x, h: min(H, max(...b.map(r => r.y + r.h))) - y }
    if (!area || R.x < area.x || R.y < area.y || R.x + R.w > area.x + area.w || R.y + R.h > area.y + area.h || area.of !== deep.length) { const k = min(2, devicePixelRatio || 1) * (density < 1 ? .75 : 1), g = 24, X = max(0, Math.floor(R.x - g)), y0 = max(0, Math.floor(R.y - g)); area = { x: X, y: y0, w: min(W, Math.ceil(R.x + R.w + g)) - X, h: min(H, Math.ceil(R.y + R.h + g)) - y0, of: deep.length, k }; solid.style.cssText = `display:block;left:${area.x}px;top:${area.y}px;width:${area.w}px;height:${area.h}px`; solid.width = round(area.w * k); solid.height = round(area.h * k) }
    return area
  }
  const solids = deep => { if (!deep.length) { if (area) { area = null; solid.style.display = 'none'; solid.width = solid.height = 1; clearTimeout(idle); idle = setTimeout(drop, 12000) } return } if (!tools()) return; const R = frame(deep); deep.forEach((w, i) => tool.draw(w.p.parts, { ...w.p.view(R), glow: glowOf(w) }, [0, 0, solid.width, solid.height], !i)) }
  /** No device for a while: its solids and its canvas are given back. */
  const drop = () => { if (open >= 0 || !tool) return; tool.free(); tool = undefined }
  const settle = () => { for (const w of wins) { for (const k of [w.o, w.gx, w.gy, w.f]) k.set(k.to); w.lit = w.on } }
  const wake = () => p.ask?.()

  // ---- the hand
  let was = [0, 0, 0]; const spot = e => { const r = root.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] }
  /** Is this place on the body of the open device, outside its screen? */
  const body = e => { const deep = wins.filter(w => w.p); if (!deep.length || !tool) return false; const [x, y] = spot(e); solids(deep); return x > area.x && y > area.y && x < area.x + area.w && y < area.y + area.h && tool.solid(round((x - area.x) * area.k), round((y - area.y) * area.k)) }
  on(root, 'pointermove', e => { if (e.pointerType === 'touch') return; const [x, y] = spot(e), inside = !!e.target.closest('.pond-win.front'); cam.to = open < 0 ? -(x / W - .5) * 14 * S : 0; if (open >= 0 && !inside && !e.buttons) steer.to = clamp((x - wins[open].ox) / W, -.5, .5) * .26; if (y > foot + 8 && !e.target.closest('.pond-win,a,button') && hypot(x - was[0], y - was[1]) > 26 && T - was[2] > .11) { view?.ring(x, y, T, .5); was = [x, y, T] } wake() })
  on(root, 'pointerdown', e => { const w = wins.find(w => w.e.contains(e.target)); if (w) { if (w.i !== open) { w.up.d -= 9; ringAt(w, .6) } } else if (!e.target.closest('a,button')) { const [x, y] = spot(e); if (y > foot) view?.ring(x, y, T, 1) } wake() })
  for (const w of wins) { for (const [k, v] of [['pointerenter', 5], ['focus', 5], ['pointerleave', 0], ['blur', 0]]) on(w.b, k, () => { w.up.to = v; if (v) { ringAt(w, .5); if (w.handle) device(w) } wake() }) }

  // ---- it begins where the still pond stands, and gives everything back
  for (const w of wins) { w.now = { left: 0, foot: 0, width: 1, height: 1, sink: 1, middle: 0, tall: 1 }; w.cut = { x: 0, x2: 0, y: 0, y2: 0 } } place()
  const eye = new ResizeObserver(() => { if (root.clientWidth !== W || root.clientHeight !== H || words.offsetTop !== wordTop) place() }); eye.observe(root); eye.observe(words)
  return {
    choose, place, dots, body, get open() { return open }, get view() { return view },
    /** A window has painted something new; a window has just come. */
    stir: w => { w.stale = true }, lit(w) { w.on = 1; w.stale = true; w.up.d += 12; ringAt(w, .6) },
    /** One picture, `h` seconds later. True while something goes to its place. */
    draw(h, now) { if (need > 0) need--; show(now, min(.034, h)); return need > 0 || open >= 0 && wins[open].o.v < .999 || wins.some(w => w.mode !== 'small' && w.i !== open || abs(w.lit - w.on) > .01) ? true : 'idle' },
    free() { gone.abort(); eye.disconnect(); clearTimeout(idle); tool?.free(); view.free(); water.remove(); solid.remove(); for (const p of plants) p.style.translate = ''; for (const w of wins) { if (w.m.linked) w.m.end(); w.s.classList.remove('moves'); w.e.classList.remove('front'); w.e.style.willChange = ''; w.picture.width = w.picture.height = 0; if (w.mode !== 'small') wear(w, 'small'); delete w.p } },
    /** For the tests and the still pictures (source/bake.mjs): lives some seconds at once. */
    advance(s) { const n = round(s * 60); for (let i = 0; i < n - 1; i++) { for (const w of wins) for (const k of [w.o, w.up, w.gx, w.gy, w.f]) k.step(1 / 60); part(); for (const p of plants) p.away.step(1 / 60) } for (const w of wins) { w.lit = w.on; w.stale = true; w.printed = 0 } show(performance.now(), 1 / 60); for (const w of wins) if (w.handle) { paint(w); w.printed = performance.now() } show(performance.now(), 1 / 600) },
    bake: { water, solid, settle, at: () => ({ W, H, S, Y, density, area }), time(v) { T = v } },
  }
}

// hands.js: what a hand can do with the page, beyond turning it. How, and why: ../page/NOTES.md, "The cake".
import { PAGE, LAYERS } from './cake.js'
const { min, max, abs, cos, sin, exp, hypot, PI } = Math, D = PI / 180, clamp = (v, a = 0, b = 1) => min(b, max(a, v)), mix = (a, b, k) => a + (b - a) * k
const REST = 15, WIDE = [160, 160, 157, 166, 88], SMALL = .32

/** `view`: { scene(), yaw(), narrow(), stopped(), fade(act), found(yes), back() }: what turn.js gives. */
export function hands(page, view) {
  const layers = LAYERS.map((_, k) => { const mine = page.things.filter(thing => thing.layer === k); return { low: min(...mine.map(t => t.on)), high: max(...mine.map(t => t.on + t.t)), far: mine[0].far, z: 0, off: 0, speed: 0, shake: 0, fly: 0, gone: false, come: 9 } })
  const last = page.things[page.names.last[0]], plate = page.names.plate.map(i => page.things[i])
  let phase = 'away', own = 0, quiet = 0, rest = 0, tell = 0, start = 0, swing = 0, when = 0, grab = null, tug = 0, ring = [0, 0, 0]
  const facing = () => cos(view.yaw() * D), top = () => layers.findLastIndex(one => !one.gone && !one.fly), gap = () => view.narrow() ? [.25, 26] : [.5, 40]
  const lifted = one => { const [far, stand] = gap(); return one.far * (view.narrow() ? .72 : 1) * far + stand + one.off + (one === layers[4] ? stand * .9 : 0) }

  // ---- which layer is there, for somebody who stands behind the sheet
  function under(x, y, near) {
    const { where } = view.scene(), [cx, cy] = [0, 22], corners = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([a, b]) => where(a * PAGE.w / 2, b * PAGE.h / 2, 0))
    const side = corners.map(([ax, ay], i) => { const [bx, by] = corners[(i + 1) % 4]; return (bx - ax) * (y - ay) - (by - ay) * (x - ax) }); if (side.every(v => v > 0) || side.every(v => v < 0)) return -1
    let best = -1
    for (let k = 0; k < layers.length; k++) {
      const one = layers[k], r = WIDE[k]; if (one.gone || one.fly) continue; let out = 1e9
      for (let j = 0; j < 5; j++) { const z = mix(one.low, one.high, j / 4) + lifted(one), c = where(cx, cy, z), h = abs(where(cx, cy + r, z)[1] - c[1]), w = abs(where(cx + r, cy, z)[0] - c[0]), v = abs(y - c[1]) / h; out = min(out, v < 1 ? abs(x - c[0]) - w * Math.sqrt(1 - v * v) : 1e9) }
      if (out <= 0) return k; if (out < near) { near = out; best = k }
    }
    return best
  }
  /** How far it has to be pulled, in pixels, and where to. */
  function way(x) { const { where } = view.scene(), a = where(0, 22, 0), b = where(0, 22, 100), l = hypot(b[0] - a[0], b[1] - a[1]) || 1, to = [(b[0] - a[0]) / l, (b[1] - a[1]) / l]; return { to, each: l / 100, need: min(view.narrow() ? 62 : 130, max(40, (to[0] > 0 ? view.wide() - x : x) * .72)) } }
  function pulled(along) {
    const one = layers[grab.k]
    if (grab.k !== top()) { one.off = 7 * (1 - exp(-max(0, along) / 50)); if (!view.stopped()) one.shake = max(one.shake, min(1, abs(along) / 40)); return }
    if (along >= grab.need) grab.free = true
    one.off = max(-3, grab.free ? along / grab.each : along / grab.each * .4)
  }
  function release() {
    if (!grab) return; const one = layers[grab.k], free = grab.free; grab = null; quiet = 0
    if (free) { if (view.stopped()) view.fade(() => { one.gone = true; one.off = 0; left() }); else { one.fly = 1e-3; one.speed = 260 } }
    else if (view.stopped()) one.off = 0
  }
  /** Something is no longer there. */
  function left() { if (layers.every(one => one.gone)) { phase = 'bare'; start = view.yaw(); swing = 0; if (view.stopped()) rest = 1 } }
  function again() {
    view.found(false); grab = null; quiet = 0
    if (view.stopped()) return view.fade(() => { for (const one of layers) Object.assign(one, { gone: false, fly: 0, off: 0 }); rest = tell = own = 0; phase = 'away'; view.back(true) })
    phase = 'again'; let late = 0; for (const one of layers) if (one.gone) { one.gone = false; one.come = -late; late += SMALL }; view.back()
  }
  function close() { phase = 'away'; if (view.stopped()) view.fade(() => { own = 0; view.back() }); else view.back() }

  return {
    under,
    /** It has just been turned by hand, by `all` degrees in all. */
    turned(all) {
      quiet = 0; const f = facing()
      if (phase === 'away' && abs(all) > 60 && f < -.64) { phase = 'open'; if (view.stopped()) view.fade(() => { own = 1 }) }
      else if (phase === 'bare' && (swing = max(swing, abs(view.yaw() - start))) > 45 && f < -.85) { phase = 'told'; when = performance.now(); tell = view.stopped() ? 99 : 0; view.found(true) }
    },
    /** A finger or the mouse comes down: whether it holds a layer. */
    down(x, y, near) {
      quiet = 0
      if (phase === 'told') { if (performance.now() - when < 2600) return false; again(); return false }
      const k = phase === 'open' && facing() < -.03 ? under(x, y, near) : -1; if (k < 0) return false
      grab = { k, x, y, ...way(x) }; return true
    },
    move(x, y) { quiet = 0; if (grab) pulled((x - grab.x) * grab.to[0] + (y - grab.y) * grab.to[1]) },
    up: release,
    /** The same from the keyboard: held long enough. */
    key(down, now) {
      if (phase !== 'open' || facing() > -.03) return false; quiet = 0
      if (down) { if (!tug && top() >= 0) { tug = now; grab = { k: top(), ...way(view.wide() / 2), keys: true } } } else if (tug) { if (view.stopped() && grab && now - tug > 900) grab.free = true; tug = 0; if (grab?.keys) release() }
      return true
    },
    /** `past`: what moves; `timed`: what is only waited for. */
    step(past, timed, now) {
      own += ((phase === 'away' ? 0 : 1) - own) * (1 - exp(-4.5 * past)); if (own < .002) own = 0
      quiet += grab ? 0 : timed; if (ring[2]) { ring[2] += past; if (ring[2] > 3) ring[2] = 0 }
      if (tug && grab && past) { pulled((now - tug) / 950 * grab.need); if (grab.free) release() }
      for (const one of layers) {
        one.shake *= exp(-past * 5); one.come += past
        if (one.fly) { const before = one.y; one.fly += past; one.off += one.speed * past; one.y = 1050 * one.fly * one.fly; const [x, y, z] = view.scene().there(0, 22 - one.y, (one.low + one.high) / 2 + lifted(one)); if (!ring[2] && y - 90 < view.level && past) ring = [x, z, 1e-3]; if (one.y > 1500 && before) { one.fly = 0; one.gone = true; one.off = one.y = 0; left() } }
        else if (!grab || layers[grab.k] !== one) { one.speed += (-210 * one.off - 9 * one.speed) * past; one.off += one.speed * past; if (abs(one.off) + abs(one.speed) < .05) one.off = one.speed = 0 }
        else one.speed = 0
      }
      const bare = phase === 'bare' || phase === 'told'; rest = clamp(rest + (bare ? 1 : -1) * past * 1.6)
      if (phase === 'told') { tell += timed; if (tell > 15) again() } else if (tell) tell = max(0, min(tell, 3) - past * 4)
      if (phase === 'again' && layers.every(one => one.come > .8)) close()
      if (phase === 'open' && !grab && layers.every(one => !one.gone && !one.fly) && (quiet > REST || facing() > .25)) close()
      else if ((phase === 'open' || phase === 'bare') && quiet > REST) again()
    },
    /** Puts a thing where it is, between its own place at this moment, `put`, and what was done with it. */
    place(thing, put, now) {
      const one = layers[thing.layer]; if (thing.crumb) { put[4] = one || !layers[0].gone && !layers[0].fly ? 0 : 1; return }
      if (thing === last) { put[5] = 1 - clamp((tell - 1.3) / 1.7); put[4] = tell > 1.3 ? 1 : 0; return }
      if (!own) return
      let z = thing.on + thing.far * .2, s = 1 - rest, y = thing.at[1], a = thing.turn ?? 0
      if (one) { const k = clamp(one.come / .78), fall = k < .64 ? 1 - (k / .64) ** 1.8 : 0; z = thing.on + lifted(one) + 340 * fall + sin(now * 34) * 3 * one.shake; y -= one.y ?? 0; s = one.gone ? 0 : clamp(k * 3); a += sin(now * 31) * .05 * one.shake }
      else if (!thing.when) { z = thing.on; s = 1; if (thing.own) put[5] = rest }
      if (thing === plate[0] || thing === plate[1]) s = 1
      put[1] = mix(put[1], y, own); put[2] = mix(put[2], z, own); put[3] = mix(put[3], a, own); put[4] = mix(put[4], s, own)
    },
    /** (for ../turn/source/still.mjs) */
    set(what) { own = what.own ?? 0; rest = what.rest ?? 0; tell = what.tell ?? 0; layers.forEach((one, k) => { one.gone = k >= layers.length - (what.gone ?? 0); one.come = 9 }) },
    get away() { return phase === 'away' }, get own() { return own }, get phase() { return phase }, get held() { return !!grab }, get ring() { return ring }, get told() { return phase === 'told' },
  }
}

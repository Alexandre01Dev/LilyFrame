// What the water does where a window stands in it, and when one goes down or comes up. The pond's own water does the work: its waves break the
// reflections, its rings leave the place. Here is only what it does not draw, and all of it is quiet:
//   lights   in the map of the reflections, so that the waves break it too: the light of a screen that is under the surface
//   behind   a soft shade where a window meets the water, from which one reads how far away it stands
//   before   the edge of the water on the glass, and the thin film that leaves the glass when it comes up
const { sin, min, max } = Math, clamp = (v, a, b) => max(a, min(b, v)), soft = t => { t = clamp(t, 0, 1); return t * t * (3 - 2 * t) }
const ink = (c, a) => `rgba(${c.map(v => Math.round(v * 255)).join()},${a.toFixed(3)})`

export function wet(back, front) {
  const B = back.getContext('2d'), F = front.getContext('2d'); let W = 1, H = 1, Y = 1, S = 1
  /** How flat a circle on the water looks: flatter far away than near us. */
  const flat = foot => .05 + (foot - Y) / H * .44
  /** A round spot of `colour`, flattened on the water. */
  const spot = (x, cx, cy, r, f, stops) => { const g = x.createRadialGradient(0, 0, 0, 0, 0, r); for (const [at, c] of stops) g.addColorStop(at, c); x.save(); x.translate(cx, cy); x.scale(1, f); x.fillStyle = g; x.fillRect(-r, -r, 2 * r, 2 * r); x.restore() }
  return {
    size(w, h, dots) { W = w; H = h; for (const c of [back, front]) { c.width = w * dots; c.height = h * dots; c.getContext('2d').setTransform(dots, 0, 0, dots, 0, 0) } }, set(y, s) { Y = y; S = s },
    /** `x`: the map of the reflections, `q` its scale. To call before the reflections, which come over it. */
    lights(x, q, list) {
      x.setTransform(q, 0, 0, q, 0, 0); for (const { left, width, foot, glow, omen } of list) if (omen > .01) { const deep = 1 - omen; spot(x, left + width / 2, foot + (7 + 22 * deep) * S, width * (.62 + .1 * deep), flat(foot) * 2.1, [[0, ink(glow, .5 * omen)], [.45, ink(glow, .27 * omen)], [1, ink(glow, 0)]]) }
    },
    draw(time, list) {
      B.clearRect(0, 0, W, H); F.clearRect(0, 0, W, H); B.save(); B.beginPath(); B.rect(0, Y + 1, W, H); B.clip()
      for (const { left, width, foot, out, thin } of list) { const seen = soft(out * 3) * (thin ? .7 : 1); if (seen > .01) spot(B, left + width / 2, foot + width * flat(foot) * .1, width * .66, flat(foot) * 1.5, [[0, ink(DARK, .56 * seen)], [.66, ink(DARK, .44 * seen)], [.8, ink(DARK, .17 * seen)], [1, ink(DARK, 0)]]) }
      B.restore()
      for (const { left, width, height, foot, out, drip, seed, round, thin } of list) {
        if (thin || out < .002) continue; const up = height * out, cx = left + width / 2
        // near the water, the glass gives back the dark of the water
        const low = min(up, 34 * S), shade = F.createLinearGradient(0, foot - low, 0, foot); shade.addColorStop(0, ink(DARK, 0)); shade.addColorStop(1, ink(DARK, .34)); F.fillStyle = shade; F.fillRect(left, foot - low, width, low)
        // the film of water that leaves the glass, once, from the top down
        if (drip > .01) { const t = 1 - drip, g = F.createLinearGradient(0, foot - up, 0, foot), at = clamp(t * 1.25 - .1, .001, .8); g.addColorStop(0, 'rgba(214,244,242,0)'); g.addColorStop(at, `rgba(214,244,242,${.03 * drip})`); g.addColorStop(at + .1, `rgba(214,244,242,${.13 * drip})`); g.addColorStop(at + .19, `rgba(214,244,242,${.05 * drip})`); F.fillStyle = g; F.beginPath(); F.roundRect(left, foot - up, width, up, [round, round, 0, 0]); F.fill() }
        // the edge of the water: a thin line that is never quite still, and that closes over the window when it is gone
        const open = soft(up / (26 * S)), half = width / 2 * (.35 + .65 * open) + 1, line = u => foot + (sin(u * 11 + time * 1.3 + seed) * .55 + sin(u * 27 - time * 1.9 + seed) * .3) * S
        F.beginPath(); for (let i = 0; i <= 28; i++) { const u = i / 28; F[i ? 'lineTo' : 'moveTo'](cx + half * (2 * u - 1), line(u)) } const g = F.createLinearGradient(cx - half, 0, cx + half, 0), a = .42 * open; for (const [at, k] of [[0, 0], [.04, .8], [.3, 1], [.62, .7], [.96, .9], [1, 0]]) g.addColorStop(at, `rgba(205,236,236,${(a * k).toFixed(3)})`); F.strokeStyle = g; F.lineWidth = 1.15 * S; F.stroke()
      }
    },
  }
}
const DARK = [.010, .052, .066]

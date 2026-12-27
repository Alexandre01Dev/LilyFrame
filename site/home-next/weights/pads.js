// Lay out the plants in the free water at rest. Each slot is a leaf or
// the flower (negative radius). There is no stem without a plant.
export function plants(width, narrow, windowWidth = narrow ? 172 : 264) {
  const stems = new Float32Array(8 * 3), leaves = []
  let flower, scale, count = 0
  function group(left, right, radii, limit = 1) {
    if (!radii.length) return
    const sum = radii.reduce((n, r) => n + 2 * Math.abs(r), 0)
    const k = Math.min(limit, (right - left) / (sum + (radii.length + 1) * 13))
    const gap = (right - left - sum * k) / (radii.length + 1)
    let edge = left
    for (const radius of radii) {
      const r = Math.abs(radius) * k, x = edge + gap + r
      edge = x + r
      if (radius < 0) { flower = x; scale = k }
      else leaves.push([x, r])
      stems.set([x, r, 1.6 + (count * 7 % 5) * .42], count * 3)
      count++
    }
  }
  if (narrow) {
    // At phone widths the windows occupy the full waterline. The plants
    // are in the foreground, with the flower between the two windows.
    const half = width / 2, k = Math.min(.60, width / 970)
    group(0, half - 72 * k, [58, 34, 52, 26], .62)
    group(half - 85 * k, half + 85 * k, [-72], k)
    group(half + 72 * k, width, [44, 40, 50], .62)
  } else {
    const a = width * .572, b = width * .815, edge = windowWidth / 2 + 7
    const between = b - a - 2 * edge, left = [58, -72, 44, 34, 52]
    const middle = between >= 76 ? [40, 26] : between >= 32 ? [26] : []
    if (middle.length < 2) left.push(40)
    if (!middle.length) left.push(26)
    const right = width - b - edge >= 48 ? [50] : []
    if (!right.length) left.push(50)
    group(0, a - edge, left)
    group(a + edge, b - edge, middle)
    group(b + edge, width, right)
  }
  return { leaves, stems, flower, scale }
}

// Bend the rim over the same six-pixel columns as the light on the water.
// On a crest, a straight rotated ellipse would hover or cut through the wave.
export function drawLeaves(ctx, leaves, at, step) {
  for (const [x, r] of leaves) {
    const y = at(x), depth = Math.max(2, r * .115)
    const g = ctx.createLinearGradient(0, y - depth, 0, y + depth)
    g.addColorStop(0, '#5FAE6E')
    g.addColorStop(.4, '#2F7A4B')
    g.addColorStop(1, '#0F3B2A')
    const left = x - r, right = x + r
    const first = Math.floor(left / step) + 1, last = Math.ceil(right / step) - 1
    const rim = new Path2D()
    rim.moveTo(left, at(left))
    for (let i = first; i <= last; i++) {
      const u = i * step, t = Math.abs(u - x) / r
      rim.lineTo(u, at(u) - depth * (1 - t * t) * (.86 + .58 * t))
    }
    rim.lineTo(right, at(right))
    const leaf = new Path2D(rim)
    for (let i = last; i >= first; i--) {
      const u = i * step, t = (u - x) / r
      leaf.lineTo(u, at(u) + depth * (1 - t * t))
    }
    leaf.closePath()
    ctx.fillStyle = g
    ctx.fill(leaf)
    ctx.strokeStyle = '#A6E3A8A0'
    ctx.lineWidth = 1.1
    ctx.stroke(rim)
  }
}

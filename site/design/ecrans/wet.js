// What tells how far away a device stands, and what the water does when one goes through it. Two sheets, one behind the windows and one before them:
//   behind   the shadow at its foot, the part of it that goes on under the water, the small waves that leave it, its light while it is still below
//   before   the line of the water against it, the foam, the drops it throws, and the water that runs down its screen when it comes out
const { PI, sin, min, max, abs, random, exp } = Math, clamp = (v, a, b) => max(a, min(b, v)), chance = n => { const v = sin(n * 127.1) * 43758.5453; return v - Math.floor(v) }
const ink = (c, a) => `rgba(${c.map(v => Math.round(v * 255)).join()},${a.toFixed(3)})`, PALE = [.87, .97, .96], NIGHT = [.008, .05, .062]

export function wet(back, front) {
  const B = back.getContext('2d'), F = front.getContext('2d'); let W = 1, H = 1, Y = 1, S = 1, drops = [], foam = [], waves = [], mist = []
  /** How flat a circle on the water looks: flatter far away than near us. */
  const flat = foot => .05 + (foot - Y) / H * .44
  return {
    size(w, h, dots) { W = w; H = h; for (const c of [back, front]) { c.width = w * dots; c.height = h * dots; c.getContext('2d').setTransform(dots, 0, 0, dots, 0, 0) } }, set(y, s) { Y = y; S = s },
    /** Something breaks the surface: drops, foam, a wave that leaves. */
    burst(n, force) {
      const { left, width, foot, glow } = n, many = Math.round(clamp(width / 9, 12, 42) * force)
      for (let i = 0; i < many; i++) { const u = i % 3 ? random() : +(random() > .5) + (random() - .5) * .08, side = u - .5; drops.push({ x: left + width * u, y: foot, vx: (side * 210 + (random() - .5) * 90) * S * force, vy: -(110 + 330 * random() ** 1.6) * S * force ** .6, r: (1 + 2.1 * random() ** 2) * S, foot: foot + (random() * 16 - 3) * S, glow }) }
      for (let i = 0; i < 3; i++) waves.push({ x: left + width / 2, foot, half: width / 2, age: -i * .16, life: 1.5 + i * .3, power: force * (1 - i * .24) })
      for (let i = 0; i < 6; i++) mist.push({ x: left + width * (i + .5) / 6, y: foot - 4 * S, r: width * .11, age: 0, life: .5 + random() * .35, power: force })
    },
    draw(s, time, list) {
      B.clearRect(0, 0, W, H); F.clearRect(0, 0, W, H)
      B.save(); B.beginPath(); B.rect(0, Y + 1, W, H); B.clip()
      for (const n of list) {
        const { left, width, height, foot, under, out, picture, glow, near, omen = 0, seed } = n, cx = left + width / 2, half = width / 2, f = flat(foot), seen = clamp(out * 7, 0, 1), dark = n.thin ? .5 : 1
        // its light, before it comes out and after it has gone down
        if (omen > .01) { B.save(); B.globalCompositeOperation = 'lighter'; B.translate(cx, foot + (8 + 26 * (1 - omen)) * S); B.scale(1, f * 2.4); const g = B.createRadialGradient(0, 0, 0, 0, 0, half * 1.25); g.addColorStop(0, ink(glow, .62 * omen)); g.addColorStop(.55, ink(glow, .26 * omen)); g.addColorStop(1, ink(glow, 0)); B.fillStyle = g; B.fillRect(-half * 1.3, -half * 1.3, half * 2.6, half * 2.6); B.restore() }
        if (seen > 0) {
          // the shadow it puts on the water: strongest where it touches
          B.save(); B.translate(cx, foot + half * f * .3); B.scale(1, f * 1.75); const r = half * 1.34, g = B.createRadialGradient(0, 0, half * .3, 0, 0, r); g.addColorStop(0, ink(NIGHT, .86 * seen * dark)); g.addColorStop(.62, ink(NIGHT, .62 * seen * dark)); g.addColorStop(.8, ink(NIGHT, .26 * seen * dark)); g.addColorStop(1, ink(NIGHT, 0)); B.fillStyle = g; B.fillRect(-r, -r, r * 2, r * 2); B.restore()
          // what is under the water: the same device, foreshortened, that trembles and is lost in the dark
          if (picture?.width > 1) {
            const deep = (13 + 9 * near) * S + min(under, height) * .42, cut = height - under, step = 1.5
            for (let y = 0; y < deep; y += step) { const t = y / deep, sy = clamp((cut + y * 2.1) / height, 0, .985) * picture.height, a = sin(y * .34 / S - time * 3.1 + seed) * (.5 + 3.4 * t) * S; B.globalAlpha = seen * .74 * (1 - t) ** 1.35; B.drawImage(picture, 0, sy, picture.width, 1, left + a + half * .02 * t, foot + y, width * (1 - .02 * t), step + .7) } B.globalAlpha = 1
            const g = B.createLinearGradient(0, foot, 0, foot + deep); g.addColorStop(0, `rgba(5,34,41,${.5 * seen})`); g.addColorStop(1, 'rgba(5,34,41,0)'); B.fillStyle = g; B.fillRect(left, foot, width, deep)
          }
          // the small waves that leave it, all the time
          for (let i = 0; i < 3; i++) { const k = (time * .17 + i / 3 + seed * .13) % 1, r = half * (1.02 + k * .42) + 3 * S; B.strokeStyle = ink(PALE.map((v, j) => v * .55 + glow[j] * .45), .4 * seen * (1 - k) ** 2 * min(1, k * 9)); B.lineWidth = (1.6 - k * .7) * S; B.beginPath(); B.ellipse(cx, foot, r, r * f * 1.12 + 2 * S, 0, 0, 2 * PI); B.stroke() }
        }
      }
      waves = waves.filter(v => (v.age += s) < v.life); for (const v of waves) { if (v.age < 0) continue; const k = v.age / v.life, r = v.half * 1.02 + (1 - (1 - k) ** 2.2) * (v.half * .9 + 46 * S), f = flat(v.foot); B.strokeStyle = ink(PALE, .62 * v.power * (1 - k) ** 1.7); B.lineWidth = (3.2 * (1 - k) + .6) * S; B.beginPath(); B.ellipse(v.x, v.foot + 2 * S, r, r * f * 1.15, 0, 0, 2 * PI); B.stroke() }
      B.restore()

      for (const n of list) {
        const { left, width, height, foot, out, speed, glow, drip = 0, seed, round = 0, thin = 0 } = n; if (out < .012) continue; const half = width / 2, cx = left + half, f = flat(foot), busy = clamp(abs(speed) / (520 * S), 0, 1), up = height * out
        // the water that runs down its screen
        if (drip > .01) {
          F.save(); F.beginPath(); F.roundRect(left, foot - up, width, up, [round, round, 0, 0]); F.clip(); const age = 1 - drip, film = F.createLinearGradient(0, foot - up, 0, foot); film.addColorStop(0, `rgba(226,250,248,${.05 * drip})`); film.addColorStop(clamp(age * 1.7, .01, .98), `rgba(226,250,248,${.34 * drip})`); film.addColorStop(clamp(age * 1.7 + .16, .02, 1), `rgba(226,250,248,${.04 * drip})`); F.fillStyle = film; F.fillRect(left, foot - up, width, up)
          for (let i = 0; i < 15; i++) { const a = chance(i + seed * 31), b = chance(i * 3.7 + seed * 17), x = left + width * (i + a) / 15, y = foot - up + ((b * .5 + age * (1.1 + 1.5 * a)) % 1.25) * up, l = (26 + 60 * b) * S, g = F.createLinearGradient(0, y - l, 0, y); g.addColorStop(0, 'rgba(232,252,250,0)'); g.addColorStop(1, `rgba(232,252,250,${.62 * drip})`); F.strokeStyle = g; F.lineWidth = (1.1 + 1.7 * a) * S; F.lineCap = 'round'; F.beginPath(); F.moveTo(x, y - l); F.lineTo(x + sin(y * .05 + i) * 1.4, y); F.stroke() } F.restore()
        }
        // the water against it
        const lap = sin(time * 1.7 + seed) * .5 + .5; F.lineCap = 'round'
        if (!thin) { F.strokeStyle = ink(PALE, .5 + .3 * busy); F.lineWidth = (1.1 + .5 * lap + 2.4 * busy) * S; F.beginPath(); for (let i = 0; i <= 24; i++) { const u = i / 24, y = foot + (sin(u * 19 + time * 2.3 + seed) * .5 + sin(u * 43 - time * 3.1) * .35) * (.7 + 2.6 * busy) * S; i ? F.lineTo(left - 1 + (width + 2) * u, y) : F.moveTo(left - 1, y) } F.stroke() }
        F.strokeStyle = ink(PALE.map((v, j) => v * .7 + glow[j] * .3), .26 + .3 * busy); F.lineWidth = (1 + 1.6 * busy) * S; F.beginPath(); F.ellipse(cx, foot, half * 1.012 + 2 * S, half * f * .62 + (1.5 + lap) * S, 0, .02, PI - .02); F.stroke()
        for (let i = busy * width * s * 1.15; i > random(); i--) { const u = random(), e = random() < .3; if (random() < .6) foam.push({ x: left + width * u, y: foot + (random() * 7 - 1.5) * S, r: (1.4 + 3.6 * random()) * S, vx: (u - .5) * 60 * S, age: 0, life: .45 + .7 * random() }); else drops.push({ x: left + (e ? (u > .5 ? width : 0) : width * u), y: foot, vx: ((u - .5) * 150 + (random() - .5) * 70) * S, vy: -(60 + 210 * random()) * S * (.4 + busy * .6), r: (.8 + 1.5 * random()) * S, foot: foot + random() * 12 * S, glow }) }
      }
      mist = mist.filter(m => (m.age += s) < m.life); for (const m of mist) { const k = m.age / m.life, r = m.r * (1 + k * 1.3), g = F.createRadialGradient(m.x, m.y - k * 20 * S, 0, m.x, m.y - k * 20 * S, r); g.addColorStop(0, ink(PALE, .2 * m.power * (1 - k))); g.addColorStop(1, ink(PALE, 0)); F.fillStyle = g; F.fillRect(m.x - r, m.y - k * 20 * S - r, r * 2, r * 2) }
      foam = foam.filter(p => (p.age += s) < p.life); for (const p of foam) { const k = p.age / p.life; p.x += p.vx * s; F.fillStyle = ink(PALE, .6 * (1 - k)); F.beginPath(); F.ellipse(p.x, p.y, p.r * (1 + k * .8), p.r * .42 * (1 + k * .5), 0, 0, 2 * PI); F.fill() }
      drops = drops.filter(p => { p.vy += 980 * S * s; p.x += p.vx * s; p.y += p.vy * s; if (p.y < p.foot || p.vy < 0) return true; if (p.r > 1.3 * S) waves.push({ x: p.x, foot: p.foot, half: p.r, age: 0, life: .5, power: .34 }); return false })
      for (const p of drops) { const l = min(.028, .012 + abs(p.vy) / 30000); F.strokeStyle = ink(PALE.map((v, j) => v * .82 + p.glow[j] * .18), .84); F.lineWidth = p.r; F.beginPath(); F.moveTo(p.x - p.vx * l, p.y - p.vy * l); F.lineTo(p.x, p.y); F.stroke() }
      if (drops.length > 420) drops.splice(0, drops.length - 420)
    },
  }
}

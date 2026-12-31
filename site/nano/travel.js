// The way of the picture: LilyFrame draws the page on the laptop, then the prepared picture is copied to the board, and the round screen fills band after
// band, eight rows at a time, in the order in which the chip's program sends them.
import { gadget } from '../design/ecrans/gadgets.js'
import { seen, stage as table } from '../design/stage/stage.js'
import { slab, lathe, join, move, turnX, mul } from '../home/pond/solid.js'
import { SIZE } from './chip.js'
const { min, max, PI, sin } = Math, part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box }), BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, BOARD = { colour: '#1C6B4A', skin: [.42, 0, .3, 0] }, GOLD = { colour: '#E8C35A', skin: [.3, 1, 0, 0] }, STEEL = { colour: '#D8D2C8', skin: [.27, 1, 0, 0] }, INK = { colour: '#16191C', skin: [.5, 0, .25, 0] }
const pins = (n, w, y, l = 9) => join(Array.from({ length: n }, (_, i) => [slab(3, l, 3, 1, .5, 2), move((i - (n - 1) / 2) * w, y, 0)]))
// the board: a green card with a round screen above, the chip under it, its legs, its gold holes, on a small steel foot
const board = () => ({ page: [SIZE, SIZE], tall: 420, wide: 300, lens: 1700, screen: { w: 206, h: 206, r: 103, y: 290, z: 0, lean: .1 },
  body: [part(slab(216, 216, 8, 108, 3, 24), BLACK, [0, 0, -5], [216, 216]), part(slab(250, 382, 10, 20, 3), BOARD, [0, -64, -16], [250, 382]), part(slab(74, 74, 11, 5, 2), INK, [0, -168, -8]), part(join([[pins(9, 7.4, 40), move(0, 0, 0)], [pins(9, 7.4, -40), move(0, 0, 0)]]), STEEL, [0, -168, -9]), part(slab(9, 9, 3, 4.5, 1), { colour: '#8A949C', skin: [.4, 0, .2, 0] }, [-24, -144, -2]),
    part(join(Array.from({ length: 12 }, (_, i) => [lathe([[3, 1], [6.5, 1], [6.5, 0]], 20), move(i < 6 ? -112 : 112, -114 - i % 6 * 21, 0)])), GOLD, [0, 0, -10.6]), part(slab(28, 14, 10, 3, 1.5), STEEL, [72, -150, -8]), part(slab(28, 14, 8, 3, 1.5), INK, [72, -186, -8]), part(slab(20, 34, 9, 3, 1.5), { colour: '#C9A46A', skin: [.5, 0, .2, 0] }, [-72, -168, -8])],
  around: [{ mesh: slab(190, 22, 92, 11, 6), ...STEEL, at: move(0, 11, -26) }] })
const CODE = [['&lt;<b>div</b> class="<i>room</i>"&gt;', 'R', '&lt;/<b>div</b>&gt;'], ['&lt;<b>div</b> class="<i>value</i>"&gt;', '{{target}}°', '&lt;/<b>div</b>&gt;'], ['&lt;<b>button</b> class="<i>less</i>"&gt;'], ['&lt;<b>button</b> class="<i>more</i>"&gt;'], [''], ['<b>.value</b> {'], ['  font-size: <i>66px</i>;'], ['  font-weight: <i>600</i>;'], ['}'], ['<b>body</b> {'], ['  background: <i>radial-gradient</i>(…);'], ['}']]
export function travel(root, { t, lang, calm, chip }) {
  const stage = table(root, { calm }), page = document.createElement('div'), face = document.createElement('div'), sky = document.createElement('canvas'), x = sky.getContext('2d'); sky.className = 'bands'; sky.setAttribute('aria-hidden', 'true')
  const canvas = `<canvas width="${SIZE}" height="${SIZE}"></canvas>`; page.className = 'desk'; page.setAttribute('role', 'img'); page.setAttribute('aria-label', t.drawn.laptop); face.className = 'face'; face.setAttribute('role', 'img'); face.setAttribute('aria-label', t.drawn.board)
  page.innerHTML = `<p>thermostat.html</p><pre>${CODE.map(l => l.join('').replace('R', t.house.rooms[0])).join('\n')}</pre><div>${canvas}</div>`; face.innerHTML = canvas
  const [whole, own] = [page, face].map(e => e.querySelector('canvas').getContext('2d')), bands = chip.start().bands.map(b => { const c = document.createElement('canvas'); c.width = b.w; c.height = b.h; c.getContext('2d').putImageData(b.picture, 0, 0); return { ...b, c } }); for (const b of bands) whole.drawImage(b.c, b.x, b.y)
  let from = null, to = null, time = 0, painted = 0, rounds = 0; const EACH = .085, FLY = .95, REST = 3.4, LONG = bands.length * EACH + FLY + REST, soft = k => k * k * k * (k * (6 * k - 15) + 10)
  const corners = spot => [spot(-103, 393, 0), spot(103, 393, 0), spot(-103, 187, 0)], desk = { ...gadget('mac', [760, 475, 0, 7]) }, K = 624 / 760
  if (calm) for (const b of bands) own.drawImage(b.c, b.x, b.y)
  const paint = () => {
    const W = root.clientWidth, H = root.clientHeight, k = min(2, devicePixelRatio || 1); if (sky.width !== Math.round(W * k)) { sky.width = Math.round(W * k); sky.height = Math.round(H * k) } x.setTransform(k, 0, 0, k, 0, 0); x.clearRect(0, 0, W, H); if (calm || !from || !to) return
    bands.forEach((b, i) => {
      const u = (time - i * EACH) / FLY; if (u >= 1) { if (!b.there) { b.there = true; painted++; own.drawImage(b.c, b.x, b.y) } return } if (u <= 0) return
      const e = soft(u), at = (p, q) => { const f = l => [l[0][0] + (l[1][0] - l[0][0]) * p + (l[2][0] - l[0][0]) * q, l[0][1] + (l[1][1] - l[0][1]) * p + (l[2][1] - l[0][1]) * q], a = f(from), z = f(to); return [a[0] + (z[0] - a[0]) * e, a[1] + (z[1] - a[1]) * e - sin(PI * e) * (W < 760 ? 0 : 46 + (i % 5) * 9)] }
      const q = b.y / SIZE, [X, Y] = at(0, q), [X1, Y1] = at(1, q), [X2, Y2] = at(0, q + b.h / SIZE), half = Math.sqrt(max(0, 1 - ((b.y + b.h / 2) / 120 - 1) ** 2)) * 120
      x.save(); x.transform((X1 - X) / b.w, (Y1 - Y) / b.w, (X2 - X) / b.h, (Y2 - Y) / b.h, X, Y); x.shadowColor = '#0008'; x.shadowBlur = 14 * k * sin(PI * e); x.shadowOffsetY = 8 * k * sin(PI * e); x.beginPath(); x.roundRect(120 - half, 0, 2 * half, b.h, 3); x.clip(); x.drawImage(b.c, 0, 0); x.restore()
      x.save(); x.transform((X1 - X) / b.w, (Y1 - Y) / b.w, (X2 - X) / b.h, (Y2 - Y) / b.h, X, Y); x.globalAlpha = sin(PI * e) * .9; x.strokeStyle = '#F78BB6'; x.lineWidth = 1.2; x.beginPath(); x.roundRect(120 - half, 0, 2 * half, b.h, 3); x.stroke(); x.restore()
    })
  }
  const narrow = W => W < 760, c = (W, H) => narrow(W) ? min((W - 34) / 800, H * .54 / 500) : min((W * .62) / 800, (H - 60) / 505, 1.05)
  stage.set([
    { dev: desk, el: page, yaw: narrow(root.clientWidth) ? .1 : .16, swing: .7, at: (W, H) => ({ x: narrow(W) ? W / 2 - 8 : W * .33, foot: narrow(W) ? H * .55 : H - 42, c: c(W, H) }), glow: () => '#E2A98A',
      placed(spot) { const s = (px, py) => spot((px / 760 - .5) * 624, 16 + 212 * Math.cos(.2) + (.5 - py / 475) * 390 * Math.cos(.2), (.5 - py / 475) * -390 * Math.sin(.2) - 212 * Math.sin(.2)); from = [s(444, 118), s(724, 118), s(444, 398)] } },
    { dev: board(), el: face, yaw: -.24, at: (W, H) => ({ x: narrow(W) ? W * .5 : W * .79, foot: narrow(W) ? H - 20 : H - 34, c: narrow(W) ? min(.62, H * .4 / 420) : c(W, H) * 1.02 }), glow: () => '#C8653F', picture: () => face.firstChild, stamp: () => painted, always: () => time < LONG - REST + .4,
      placed(spot) { to = corners(spot); paint() },
      tick(h) { time += h; if (time > LONG) { time = 0; rounds++; painted++; own.fillStyle = '#05080A'; own.fillRect(0, 0, SIZE, SIZE); for (const b of bands) b.there = false } if (time < LONG - REST) stage.wake(1) } },
  ])
  own.fillStyle = '#05080A'; if (!calm) own.fillRect(0, 0, SIZE, SIZE); root.append(sky); seen(root, v => v ? stage.resume() : stage.pause(), '0px', () => rounds > 0 && time > LONG - REST + .6); if (calm) stage.draw()
}

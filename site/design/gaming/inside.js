// One page, two places. Laid over the finished picture, it stays where it is while the camera moves. Then it goes on the glass of a computer that
// stands in the scene: the game's own code (home/sections/game, screen.js) makes a texture of it, and its colours light the table.
import { Screen } from '../../home/sections/game/pc/frogs/screen.js'
import { SCREEN, caps } from '../../home/sections/game/pc/frogs/computer.js'
import { clamp, mix, soft } from './flights.js'
import { hear } from '../rest/rest.js'
const CORAL = [255, 142, 114], SUN = [255, 207, 92], SKY = [122, 176, 255], BACK = [CORAL, SUN, SKY, CORAL, SUN, SKY]
/** A round of it, in seconds: over the picture, into the scene, out again. And when the pointer presses which lamp. */
const ROUND = 16, IN = 5.6, OUT = 14.4, WAY = 1.3, PRESS = [[1.5, 0], [2.9, 3], [4.3, 1], [8.6, 2], [10, 4]]

/** What brings a page of w by h on four points, from its top left corner, the way of a clock. */
const onto = (w, h, [[a, b], [c, d], [e, f], [g, i]]) => {
  const p = c - e, q = g - e, r = d - f, s = i - f, X = a - c + e - g, Y = b - d + f - i, n = p * s - q * r, u = (X * s - q * Y) / n, v = (p * Y - X * r) / n
  return `matrix3d(${[(c - a + u * c) / w, (d - b + u * d) / w, 0, u / w, (g - a + v * g) / h, (i - b + v * i) / h, 0, v / h, 0, 0, 1, 0, a, b, 0, 1].map(x => +x.toFixed(9)).join()})`
}

export function inside(world, t, lang, calm) {
  const { picture } = world, desk = new Screen({ ...SCREEN, picture, canvas: picture.canvas, src: `${new URL('sheet.html', import.meta.url).href}?lang=${lang}&title=${encodeURIComponent(t.inside.sheet)}&names=${encodeURIComponent(t.names.join())}`, title: t.inside.sheet, letters: caps(lang), calm }), { sheet, frame, shade, at, half } = desk
  picture.extras.push(desk); frame.tabIndex = -1; frame.setAttribute('aria-hidden', 'true'); frame.style.cssText += ';border:0;width:100%;height:100%;pointer-events:none'; sheet.style.borderRadius = '2.6%/4.4%'; sheet.style.overflow = 'hidden'; sheet.style.background = 'none'; frame.style.background = 'none'; shade.remove()
  const corner = (i, j) => at.o.map((v, n) => v + at.X[n] * half[0] * i + at.Y[n] * half[1] * j), lamps = [0, 0, 0, 0, 0]
  let clock = OUT - 3, round = 0, rest = 0, spots = null, from = [.5, .5], was = -1, k = 1, back = CORAL
  /** While the page lies flat over the game, the pointer may take it: what it passes over answers, a click lights a lamp or puts it out. */
  const press = i => { if (k < .02) lamps[i] = 1 - lamps[i] }
  return {
    desk, lamps, off() { sheet.style.visibility = 'hidden'; sheet.inert = true; frame.style.pointerEvents = 'none' }, get k() { return k }, /** A whole round is told, and the page is on the glass with nothing left to press. */ get fine() { return round > 0 && k === 1 && clock > 10.8 && clock < OUT - .4 },
    /** Back to the start of a round, on the glass. */
    begin() { clock = OUT - 3.2; round = 0; was = -1; lamps.fill(0); back = BACK[0] },
    /** `here`: the view is this one. Else the computer stands in the world as it is, and shows the lamps that burn. */
    step(s, here, burn, W, H, narrow, gap = 0) {
      const page = frame.contentWindow, ready = desk.known && page.show; desk.fit(); sheet.style.clipPath = 'none'; if (!ready) { desk.lit = 0; return }
      if (!spots) { hear(page); spots = [0, 1, 2, 3, 4].map(i => page.spot(i)) }
      if (here && !calm) {
        const flat = k < .02; if (flat === sheet.inert) { sheet.inert = !flat; frame.style.pointerEvents = flat ? 'auto' : 'none' } page.press ??= press; if (!(flat && page.hand && clock < IN)) clock += s; if (clock >= ROUND) { clock -= ROUND; round++; was = -1 } k = clock < IN + WAY ? soft((clock - IN) / WAY) : 1 - soft((clock - OUT) / WAY)
        let n = -1; while (n < 4 && clock >= PRESS[n + 1][0]) n++; const lit = +(round % 2 === 0); if (n !== was && clock < OUT) { for (let i = 0; i <= n; i++) lamps[PRESS[i][1]] = lit; was = n }
        const next = PRESS[Math.min(n + 1, 4)], prev = n < 0 ? [.62, .3] : spots[PRESS[n][1]], go = n < 4 ? soft((clock - next[0] + .95) / .85) : 0, goal = BACK[(round + +(n === 4)) % 6], ease = 1 - Math.exp(-s * 5); back = back.map((v, i) => Math.abs(goal[i] - v) < 1 ? goal[i] : mix(v, goal[i], ease))
        const full = clamp((k - .08) / .5, 0, 1), ink = [[255, 243, 214], [42, 20, 32]] /* over the picture the page has no ground of its own: the game shows through it */
        page.show(lamps, `rgba(${back.map(Math.round)},${full.toFixed(2)})`, `rgb(${[0, 1, 2].map(i => Math.round(mix(ink[0][i], ink[1][i], clamp(full * 2.4 - .5, 0, 1))))})`, mix(prev[0], spots[next[1]][0], go), mix(prev[1], spots[next[1]][1], go))
      } else { k = 1; page.show(burn.map(v => +(v > .5)), `rgb(${CORAL})`, '#2A1420', .62, .3) }
      // the picture of the page, for the scene: made again when it has changed
      rest -= s; if (desk.job) desk.work(3); else if (desk.dirty && rest <= 0 && (k > 0 || !desk.sheet2d)) { desk.begin(); rest = here ? .03 : .5 }
      desk.lit = desk.sheet2d ? clamp((k - .93) / .07, 0, 1) : 0
      // the page itself, laid flat or on its way
      const show = k < 1; sheet.style.visibility = show ? 'visible' : 'hidden'; sheet.style.opacity = show ? clamp((1 - k) / .035, 0, 1) : 0; if (!show) return
      const w = W * (narrow ? .88 : .72), h = w * desk.page[1] / desk.page[0], x = (W - w) / 2, y = H * .5 - h / 2, flat = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]], glass = [[-1, 1], [1, 1], [1, -1], [-1, -1]].map(([i, j]) => world.spot(corner(i, j)))
      if (glass.some(p => !p)) return; sheet.style.transform = `translateZ(${(gap * (1 - k)).toFixed(1)}px) ` + onto(...desk.page, flat.map((p, i) => [mix(p[0], glass[i][0] * W, k), mix(p[1], glass[i][1] * H, k)]))
    },
  }
}

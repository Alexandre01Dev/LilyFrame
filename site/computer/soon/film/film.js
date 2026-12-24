// Saturday's invitation: a film of five seconds, written as a page. `main(words)` gives its <main>; all that moves is in film.css.
// The pizza is a clock. A hand goes round, each friend takes the slices it has passed, and what stays between the two hands is yours.
const { sin, cos, min, max, hypot, round, PI } = Math, RAD = PI / 180
const f = n => round(n * 10) / 10, safe = s => s.replace(/[&<>"]/g, c => `&#${c.charCodeAt()};`)
const at = (angle, r) => [sin(angle * RAD) * r, -cos(angle * RAD) * r] // angles as on a clock: 0 is up, 90 is on the right

// ---- the drawing: a margherita seen from above, its middle at 0 0, its crust at 367. Every shape is a colour and a list of points
const RIM = '#E0913A', CRUST = '#F5B14A', BAKED = '#CF7A2B', DOUGH = '#F9DDA9', FLOUR = '#FFEFCF', SAUCE = '#E8412F', DEEP = '#C9301F', CHEESE = '#FFEBB5', GOLD = '#FFD276', OIL = '#F58A3C', LEAF = '#0E8F55', VEIN = '#0A6A3E', INK = '#14235F'
const around = (n, r) => Array.from({ length: n }, (_, i) => at(i * 360 / n, r(i * 2 * PI / n)))
const turn = (points, angle, [x, y] = [0, 0]) => { const c = cos(angle * RAD), s = sin(angle * RAD); return points.map(([a, b]) => [x + a * c - b * s, y + a * s + b * c]) }
const curve = (a, b, c, d) => Array.from({ length: 9 }, (_, i) => { const t = i / 9, u = 1 - t; return [0, 1].map(j => u ** 3 * a[j] + 3 * u * u * t * b[j] + 3 * u * t * t * c[j] + t ** 3 * d[j]) })
const disc = (r, k) => around(150, a => r + 3.4 * sin(3 * a + k) + 2.6 * sin(5 * a + 2 * k) + 1.8 * sin(11 * a + 3 * k)) // round as a hand makes it
const blob = (r, k) => around(26, a => r * (1 + .15 * sin(2 * a + 7 * k) + .1 * sin(3 * a + 11 * k) + .04 * sin(5 * a + 5 * k)))
const melt = ([a, r, size, k]) => { const o = at(a, r), put = (color, big, k, [x, y] = [0, 0]) => [color, turn(blob(size * big, k), 0, [o[0] + x, o[1] + y])]; return [put(OIL, 1.13, k), put(CHEESE, 1, k), put(GOLD, .3, k, at(k * 97, size * .36)), put(GOLD, .15, k + 1, at(k * 97 + 200, size * .5))] }
const [TIP, END, HIGH, LOW, FOLD] = [[-1, 0], [1.04, -.08], [[-.6, -.68], [.4, -.72]], [[.48, .6], [-.56, .64]], [[-.32, -.08], [.4, -.14]]]
const leaf = ([a, r, size, k]) => { const put = (color, ...sides) => [color, turn(sides.flatMap(s => curve(...s)).map(p => p.map(v => v * size)), k, at(a, r))], under = [END, ...LOW, TIP]; return [put(LEAF, [TIP, ...HIGH, END], under), put(VEIN, [TIP, ...FOLD, END], under)] }
const spot = ([a, w]) => [BAKED, turn(around(14, () => 1).map(([x, y]) => [x * w / 2, y * (4 + w / 9)]), a, at(a, 341 + 5 * sin(a)))]
// where things lie: angle, distance from the middle, size, then which shape (cheese) or which way (basil); on the crust: angle, length
const MELTS = [[203, 262, 47, 1], [187, 150, 30, 2], [246, 232, 52, 3], [258, 112, 34, 4], [289, 262, 45, 5], [310, 150, 46, 6], [333, 272, 50, 7], [4, 178, 48, 8], [26, 282, 42, 9], [48, 178, 47, 10], [70, 272, 48, 11], [88, 130, 38, 12], [108, 252, 53, 13], [135, 150, 44, 14], [140, 286, 43, 15], [165, 246, 45, 16], [20, 46, 36, 17]]
const LEAVES = [[212, 172, 46, 20], [272, 190, 44, 100], [317, 248, 40, 200], [350, 92, 40, 60], [15, 238, 42, 150], [62, 92, 36, 300], [84, 212, 46, 30], [122, 198, 44, 120], [152, 222, 38, 250], [180, 296, 34, 80]]
const SPOTS = [[12, 34], [41, 20], [63, 30], [97, 38], [121, 18], [149, 32], [176, 24], [196, 36], [219, 20], [251, 34], [279, 22], [301, 40], [334, 26]]
const DUST = [[30, 210], [95, 260], [150, 120], [205, 280], [262, 170], [318, 250], [0, 60]]
const baked = [[RIM, disc(367, 1)], [CRUST, disc(357, 1)], ...SPOTS.map(spot)], sauce = [[DEEP, disc(318, 2)], [SAUCE, disc(310, 2)]], cheese = MELTS.map(melt), basil = LEAVES.map(leaf), pizza = [...baked, ...sauce, ...cheese.flat(), ...basil.flat()]
const dough = [['#EBC27E', disc(367, 1)], [DOUGH, disc(354, 1)], ...DUST.map(([a, r], i) => [FLOUR, turn(blob(24 + 5 * (i % 3), i), 0, at(a, r))])]

const box = ([x, y, w, h]) => `left:${f((x + 400) / 8)}%;top:${f((y + 400) / 8)}%;width:${f(w / 8)}%;height:${f(h / 8)}%`, ALL = [-400, -400, 800, 800]
const svg = (frame, inside, more = '') => `<svg viewBox="${frame.map(f).join(' ')}"${more}>${inside}</svg>`
const draw = shapes => shapes.map(([color, points]) => `<path fill="${color}" d="M${points.map(p => p.map(f).join(' ')).join('L')}Z"/>`).join('')
const drop = (start, step) => (shapes, i) => { const xy = shapes[0][1], [x, y, X, Y] = [min(...xy.map(p => p[0])), min(...xy.map(p => p[1])), max(...xy.map(p => p[0])), max(...xy.map(p => p[1]))], frame = [x, y, X - x, Y - y]; return `<i class="drop" style="--at:${round(start + i * step)}ms;${box(frame)}">${svg(frame, draw(shapes))}</i>` }

/** One slice, its point down and its crust up: the whole pizza turned, and cut by a knife on either side, 3 away from the line. */
function slice(from, wide) {
  const half = wide / 2, w = at(min(half, 90), 376)[0], low = half < 90 ? 0 : at(half, 376)[1], frame = [-w, -376, 2 * w, 376 + low], [s, c] = [sin(half * RAD), cos(half * RAD)]
  const knife = (points, nx, ny) => points.flatMap((p, i) => { const q = points[(i + 1) % points.length], a = p[0] * nx + p[1] * ny - 3, b = q[0] * nx + q[1] * ny - 3, k = a / (a - b), at = [p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k]; return a < 0 ? b < 0 ? [] : [at] : b < 0 ? [p, at] : [p] })
  return [frame, svg(frame, draw(pizza.map(([color, points]) => [color, knife(knife(turn(points, -from - half), c, -s), -c, -s)]).filter(([, points]) => points.length)))]
}

// ---- the hour: where the two hands stand, and what they hold between them (the smaller side)
export function hands(hour) {
  const [, h = 19, m = 0] = /(\d{1,2})\D*(\d{0,2})/.exec(hour) ?? [], long = m % 60 * 6, short = (h % 12 + m / 60) * 30
  let from = long, wide = (short - long + 720) % 360; if (wide > 180) { from = short; wide = 360 - wide }
  return { first: long === from ? 'long' : 'short', from, wide: max(wide, 7) }
}
const width = s => [...s].reduce((n, c) => n + (/[mwMW@%]/.test(c) ? .84 : /[iljtfrI.,:;'’ \u00a0]/.test(c) ? .3 : /[A-ZÀ-Þ]/.test(c) ? .62 : .55), 0) // of a line, about, for a letter size of 1

// ---- the film. A beat is .6 of a second, 18 pictures. The first friend takes one slice, the next three take two each
export function main({ day, names, hour, place, yours }) {
  const { first, from, wide } = hands(hour), one = (360 - wide) / 7, cuts = [0, 1, 3, 5, 7].map(n => from + wide + n * one), beat = i => 1.2 + .6 * i, other = { long: 'short', short: 'long' }[first]
  const pieces = [[from, wide], ...names.flatMap((_, i) => (i ? [0, 1] : [0]).map(k => [cuts[i] + k * one, one, beat(i) + .06 + .1 * k]))]
  const threads = [[], [-1, 1], [], [1], [], [1], [], [1]] // on which side the cheese holds on to the slice that is still there
  const line = (text, tag, big, room = 40) => `<div style="font-size:${f(min(big, room / width(text)))}vw"><${tag}>${safe(text)}</${tag}></div>`
  return `
<div class="words">
  ${line(day, 'p', 6)}
  ${line(hour, 'h1', 18, 46)}
  ${line(place, 'p', 6)}
  ${yours.map(s => line(s, 'p', 4.6)).join('\n  ')}
</div>
<div class="table">
  <div class="plate">${svg(ALL, `<circle r="400" fill="#FFFFFF"/><circle r="373" fill="#E9EFFF"/><path stroke="${INK}" stroke-width="5" d="${Array.from({ length: 12 }, (_, i) => `M${at(30 * i, 393).map(f).join(' ')}L${at(30 * i, i % 3 ? 380 : 374).map(f).join(' ')}`).join('')}"/>`)}</div>
  <div class="day" style="font-size:${f(min(9, 36 / width(day)))}vw">${safe(day)}</div>
  <div class="pizza">
    <div class="whole">
      <i class="dough">${svg(ALL, draw(dough))}</i>
      <i class="baked">${svg(ALL, draw(baked))}</i>
      <i class="sauce">${svg(ALL, draw(sauce))}</i>
      ${cheese.map(drop(560, 20)).join('')}
      ${basil.map(drop(840, 20)).join('')}
    </div>
    <div class="slices">${pieces.map(([a, w, when = 0], i) => {
      const [frame, drawing] = slice(a, w), h = w / 2 * RAD
      return `
      <div class="seat" style="rotate:${f(a + w / 2)}deg;--at:${f(when * 100) / 100}s"><i class="${i ? 'slice' : 'yours'}" style="${box(frame)}">${drawing}</i>${threads[i].flatMap(side => [112, 196, 282].map((r, k) => `<u style="left:${f((400 + side * sin(h) * r) / 8)}%;bottom:${f((400 + cos(h) * r) / 8)}%;--thin:${[.27, .33, .22][(k + i) % 3]}s"><u>${svg([-10, 0, 20, 100], `<path fill="${GOLD}" d="M-8 0C-4 14-3.5 30-3.5 50S-4 86-8 100H8C4 86 3.5 70 3.5 50S4 14 8 0Z"/>`, ' preserveAspectRatio="none"')}</u></u>`)).join('')}</div>`
    }).join('')}
    </div>
    ${names.map((name, i) => { // as large as the round that fits in the place that is free, and upright; the first one a little away from the hand that stays beside it
      const half = i ? one : one / 2, s = sin(min(half, 90) * RAD), [x, y] = at(cuts[i] + half * (i ? 1 : 1.05), 380 / (1 + s))
      return `<div class="place" style="left:${f((x + 400) / 8)}%;top:${f((y + 400) / 8)}%;font-size:${f(min(88, 2 * 370 * s / (1 + s) * .84 / hypot(width(name), .72)) / 16)}vw"><b style="--at: ${f(beat(i))}s">${safe(name)}</b></div>`
    }).join('\n    ')}
    <div class="arm moves" style="${cuts.map((c, i) => `--${i}:${f(c)}deg`).join(';')}"><i class="${first}"></i></div><div class="arm" style="rotate:${f(from + wide)}deg"><i class="${other}"></i></div><i class="pin"></i>
  </div>
</div>`
}

export const words = {
  en: { day: 'Saturday', names: ['Nour', 'Basile', 'Inès', 'Théo'], hour: '19:30', place: 'at Nour’s', yours: ['The last slice', 'is yours.'], cloth: '#2355C4' },
  fr: { day: 'Samedi', names: ['Nour', 'Basile', 'Inès', 'Théo'], hour: '19\u00a0h\u00a030', place: 'chez Nour', yours: ['La dernière part', 'est pour vous.'], cloth: '#2355C4' },
}

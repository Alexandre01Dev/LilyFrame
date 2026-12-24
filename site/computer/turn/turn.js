// A page that turns by itself, above still water: its elements come one after the other and lie on each other, it faces the reader and is an ordinary page,
// then its layers stand apart, it goes round, and its back shows its source. Nobody has anything to do; a hand can turn it too.
//   turn(emptySection, { lang }) → { pause(), resume(), at(seconds) }
import { strings } from './words.js'
import { slabs } from './slabs.js'
import { pizza, PAGE } from './pizza.js'

const LOOP = 26, clamp = (v, a, b) => Math.min(b, Math.max(a, v)), ease = (a, b, t) => { const k = clamp((t - a) / (b - a), 0, 1); return k * k * (3 - 2 * k) }
/** A line through points [second, value], without overshoot; `round`: what is added at each loop, so that the end goes on into the beginning. */
function track(points, turn = 0) {
  const n = points.length, last = points[n - 1][0], slope = i => { const [a, b] = [points[i], points[i + 1]]; return (b[1] - a[1]) / (b[0] - a[0]) }
  const lean = points.map((_, i) => { const before = i ? slope(i - 1) : slope(n - 2), after = i < n - 1 ? slope(i) : slope(0); return before * after <= 0 ? 0 : 2 * before * after / (before + after) })
  return t => { let i = 0; while (i < n - 2 && t > points[i + 1][0]) i++; const [t0, a] = points[i], [t1, b] = points[i + 1], h = t1 - t0, k = clamp((t - t0) / h, 0, 1), k2 = k * k, k3 = k2 * k; return (2 * k3 - 3 * k2 + 1) * a + (k3 - 2 * k2 + k) * h * lean[i] + (3 * k2 - 2 * k3) * b + (k3 - k2) * h * lean[i + 1] }
}
const yaw = track([[0, -78], [3, -48], [5.8, -20], [7.4, -5], [9.4, 4], [13, 50], [17, 62], [20.2, 172], [23.2, 189], [LOOP, 282]])
const pitch = track([[0, 11], [5.8, 7], [7.4, 1.5], [9.4, 1.5], [13, 13], [17, 13], [20.2, 3], [23.2, 3], [LOOP, 11]])
const NAMES = [['dough', 'div.dough'], ['sauce', 'div.sauce'], ['cheese', 'div.cheese'], ['basil', 'i.basil']]

export function turn(root, { lang = 'en' } = {}) {
  const w = strings[lang] ?? strings.en, still = matchMedia('(prefers-reduced-motion:reduce)')
  const sheet = new URL('turn.css', import.meta.url).href; if (![...document.styleSheets].some(s => s.href === sheet)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: sheet }))
  root.classList.add('turn')
  root.innerHTML = `<div class="turn-scene" role="img" aria-label="${w.picture}"><canvas></canvas><div class="turn-names" aria-hidden="true">${NAMES.map(([, name]) => `<span><b>${name}</b></span>`).join('')}</div></div>
    <div class="turn-words"><h2>${w.title}</h2><p>${w.text}</p></div>
    <div class="turn-foot"><button type="button">${w.stop}</button><p>${w.here}</p></div>`
  const $ = s => root.querySelector(s), box = $('.turn-scene'), canvas = $('canvas'), button = $('.turn-foot button'), tags = [...root.querySelectorAll('.turn-names span')]
  let scene = null, page = null, puts = null, wide = 0, high = 0, dots = 1, frame = 0, last = 0, clock = 0, water = 0, awake = false, stopped = still.matches, hand = 0, push = 0, held = null, slow = 0, seen = 0

  function pose(t) {
    page.things.forEach((thing, i) => {
      const [x, y] = thing.at, put = puts[i]; let z = thing.on, s = 1, a = thing.turn ?? 0
      if (thing.when !== undefined) {
        const k = clamp((t - thing.when) / .78, 0, 1), fall = k < .64 ? 1 - (k / .64) ** 1.8 : 0, back = k > .64 ? Math.sin((k - .64) / .36 * Math.PI) * (thing.t ? 9 : 0) * (1 - (k - .64) / .72) : 0
        z += 340 * fall + back; a += fall * (thing.hole || thing.art && !thing.back && thing.t < 8 ? 1.7 : 0); s = t > 21.6 ? 0 : ease(0, .3, k)
        const late = thing.far / 276 * .7; z += thing.far * ease(9.7 + late, 12.6 + late, t) * (1 - ease(17.2 - late, 19.6 - late, t))
      }
      put[0] = x; put[1] = y; put[2] = z; put[3] = a; put[4] = s
    })
    const narrow = wide < 900, tall = Math.max(narrow ? 930 : 900, (narrow ? 760 : 1180) * high / wide), away = 2700, up = -205
    return { yaw: yaw(t) + hand, pitch: pitch(t), roll: -1.5 * ease(9.4, 13, t) * (1 - ease(17, 20, t)), rise: 5 * Math.sin(water * .8), puts, time: water, level: -PAGE.h / 2 - 46,
      lens: { wide: 2 * Math.atan(tall / 2 / away) * 180 / Math.PI, away, up, lean: 0, x: narrow ? 0 : .33, y: narrow ? -.36 : -.37 } }
  }
  function paint() {
    if (!scene) return
    const t = clock % LOOP; scene.draw(pose(t))
    // the names of the layers, while they stand apart
    const shown = ease(12.9, 13.7, t) * (1 - ease(16.7, 17.3, t)); $('.turn-names').style.opacity = hand > -40 && hand < 40 ? shown : 0
    if (shown > 0) NAMES.forEach(([kind], k) => {
      const all = page.names[kind], i = kind === 'basil' || kind === 'cheese' ? all.reduce((best, j) => page.things[j].at[1] > page.things[best].at[1] ? j : best) : all[0], thing = page.things[i], top = Math.max(...thing.outline.map(([, y]) => y))
      const [x, y] = scene.spot(i, [0, kind === 'basil' ? 6 : top - 3, thing.t]), row = wide < 900 ? 16 + (3 - k) * 19 : k % 2 ? 26 : 58; tags[k].style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`; tags[k].style.setProperty('--long', Math.max(20, y - scene.spot(page.names.page[0], [0, PAGE.h / 2, 0])[1] + row) + 'px')
    })
  }
  function step(now) {
    frame = requestAnimationFrame(step); const past = Math.min(.1, (now - last) / 1000); last = now
    if (!held) { hand += push * past; push *= Math.exp(-past * 2.2); hand *= Math.exp(-past * (Math.abs(push) < 8 ? 1.1 : 0)); if (Math.abs(hand) < .02) hand = 0; clock += past }
    water += past; paint()
    // pictures that come late: fewer dots
    seen++; slow += past; if (seen === 45) { if (slow / seen > .03 && dots > 1) { dots = Math.max(1, dots * .8); fit() } seen = slow = 0 }
  }
  const run = () => { const on = awake && !stopped && scene && !document.hidden; if (on && !frame) { last = performance.now(); seen = slow = 0; frame = requestAnimationFrame(step) } else if (!on && frame) { cancelAnimationFrame(frame); frame = 0 } }
  function fit() { wide = box.clientWidth; high = box.clientHeight; if (!scene || !wide) return; scene.size(wide, high, dots); if (!frame) paint() }

  async function begin() {
    if (begin.done) return; begin.done = true
    await Promise.all([['500 43px News', w.page.title], ['500 17px Inter', w.page.when + w.page.bowls.join('') + w.page.oven], ['400 20px JB', '<div class="dough">' + w.page.title]].map(([font, text]) => document.fonts.load(font, text).catch(() => {})))
    page = pizza(w.page); puts = page.things.map(() => [0, 0, 0, 0, 1]); if (page.things.length > 64) throw Error('too many things')
    dots = Math.min(devicePixelRatio || 1, 2); while (box.clientWidth * box.clientHeight * dots * dots > 3.8e6) dots *= .95
    try { scene = slabs(canvas, page) } catch (error) { console.error(error) } if (!scene) { root.classList.add('plain'); return }
    if (stopped) clock = 15
    fit(); root.classList.add('ready'); run()
  }
  new ResizeObserver(fit).observe(box)
  new IntersectionObserver(([e], look) => { if (e.isIntersecting) { look.disconnect(); begin() } }, { rootMargin: '700px' }).observe(root)
  document.addEventListener('visibilitychange', run)
  canvas.addEventListener('webglcontextlost', e => { e.preventDefault(); cancelAnimationFrame(frame); frame = 0; scene = null }); canvas.addEventListener('webglcontextrestored', () => { scene = slabs(canvas, page); fit(); run() })
  const word = () => { button.textContent = stopped ? w.go : w.stop }; word()
  button.addEventListener('click', () => { stopped = !stopped; word(); run() })

  // ---- a hand on the page: sideways it turns, up and down the site scrolls
  box.addEventListener('pointerdown', e => { if (e.button) return; held = [e.clientX, e.timeStamp]; push = 0; box.setPointerCapture(e.pointerId); box.classList.add('held') })
  box.addEventListener('pointermove', e => { if (!held) return; const [x, time] = held, by = (e.clientX - x) * .34; hand += by; push = clamp(by / Math.max(.008, (e.timeStamp - time) / 1000), -260, 260); held = [e.clientX, e.timeStamp]; if (!frame) paint() })
  for (const end of ['pointerup', 'pointercancel']) box.addEventListener(end, () => { held = null; box.classList.remove('held') })
  return {
    pause() { awake = false; run() }, resume() { awake = true; begin(); run() },
    /** For the tests: the picture of a given second, and nothing moves. */
    async at(second) { stopped = true; run(); await begin(); while (!root.matches('.ready,.plain')) await new Promise(r => setTimeout(r, 50)); clock = second; water = second; hand = 0; fit() }, get scene() { return scene },
  }
}

// A page that turns by itself, above still water: its elements come one after the other and lie on each other, it faces the reader and is an ordinary page,
// then its layers stand apart, it goes round, and its back shows its source. Nobody has anything to do; a hand can turn it too.
// It is drawn (slabs.js) where the machine has the room for it; before that, and elsewhere, pictures of it made beforehand take its place (flat.js).
//   turn(emptySection, { lang }) → { pause(), resume(), at(seconds) }
import { strings } from './words.js'
import { detail } from '../perf/detail.js'
import { perf } from '../perf/perf.js'
import { flat } from './flat.js'

const LOOP = 26, clamp = (v, a, b) => Math.min(b, Math.max(a, v)), ease = (a, b, t) => { const k = clamp((t - a) / (b - a), 0, 1); return k * k * (3 - 2 * k) }
/** A line through points [second, value], without overshoot; `round`: what is added at each loop, so that the end goes on into the beginning. */
function track(points, turn = 0) {
  const n = points.length, last = points[n - 1][0], slope = i => { const [a, b] = [points[i], points[i + 1]]; return (b[1] - a[1]) / (b[0] - a[0]) }
  const lean = points.map((_, i) => { const before = i ? slope(i - 1) : slope(n - 2), after = i < n - 1 ? slope(i) : slope(0); return before * after <= 0 ? 0 : 2 * before * after / (before + after) })
  return t => { let i = 0; while (i < n - 2 && t > points[i + 1][0]) i++; const [t0, a] = points[i], [t1, b] = points[i + 1], h = t1 - t0, k = clamp((t - t0) / h, 0, 1), k2 = k * k, k3 = k2 * k; return (2 * k3 - 3 * k2 + 1) * a + (k3 - 2 * k2 + k) * h * lean[i] + (3 * k2 - 2 * k3) * b + (k3 - k2) * h * lean[i + 1] }
}
const yaw = track([[0, -78], [3, -48], [5.8, -20], [7.4, -5], [9.4, 4], [13, 50], [17, 62], [20.2, 172], [23.2, 189], [LOOP, 282]])
const pitch = track([[0, 11], [5.8, 7], [7.4, 1.5], [9.4, 1.5], [13, 13], [17, 13], [20.2, 3], [23.2, 3], [LOOP, 11]])
const NAMES = [['sponge', 'div.sponge'], ['cream', 'div.cream'], ['filling', 'div.filling'], ['icing', 'div.icing'], ['flower', 'i.flower']], CALM = 15, WHOLE = 9.2   // the second one sees when nothing moves; the one when the page is whole and faces the reader

export function turn(root, { lang = 'en' } = {}) {
  const w = strings[lang] ?? strings.en, still = matchMedia('(prefers-reduced-motion:reduce)')
  const sheet = new URL('turn.css', import.meta.url).href; if (![...document.styleSheets].some(s => s.href === sheet)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: sheet }))
  root.classList.add('turn')
  root.innerHTML = `<div class="turn-scene" role="img" tabindex="0" aria-label="${w.picture}"><div class="turn-flat" aria-hidden="true"></div><canvas aria-hidden="true"></canvas><div class="turn-names" aria-hidden="true">${NAMES.map(([, name]) => `<span><b>${name}</b></span>`).join('')}</div></div>
    <div class="turn-words"><h2>${w.title}</h2><p>${w.text}</p></div>
    <div class="turn-foot"><button type="button">${w.stop}</button><p>${w.here}</p></div><p class="turn-said" role="status" lang="en"></p>`
  const $ = s => root.querySelector(s), box = $('.turn-scene'), button = $('.turn-foot button'), tags = [...root.querySelectorAll('.turn-names span')]
  let canvas = $('canvas'), scene = null, page = null, puts = null, wide = 0, high = 0, clock = WHOLE - 1, water = 0, stopped = still.matches, hand = 0, push = 0, held = null, wait = 0, mine = false, act = null, PAGE = null, moment = 0
  const pictures = flat($('.turn-flat'), { lang, box, still, named: on => names(on), found: said => { $('.turn-said').textContent = said }, played: () => word() })

  const narrow = () => wide < 900
  function pose(t) {
    page.things.forEach((thing, i) => {
      const [x, y] = thing.at, put = puts[i]; let z = thing.on, s = 1, a = thing.turn ?? 0
      if (thing.when !== undefined) {
        const k = clamp((t - thing.when) / .78, 0, 1), fall = k < .64 ? 1 - (k / .64) ** 1.8 : 0, back = k > .64 ? Math.sin((k - .64) / .36 * Math.PI) * (thing.t ? 9 : 0) * (1 - (k - .64) / .72) : 0
        z += 340 * fall + back; s = t > 21.6 ? 0 : ease(0, .3, k)
        const late = thing.far / 275 * .7; z += thing.far * (narrow() ? .72 : 1) * ease(9.7 + late, 12.6 + late, t) * (1 - ease(17.2 - late, 19.6 - late, t))
      }
      put[0] = x; put[1] = y; put[2] = z; put[3] = a; put[4] = s; put[5] = 0; act.place(thing, put, water)
    })
    const tall = Math.max(narrow() ? 930 : 900, (narrow() ? 760 : 1180) * high / wide), away = 2700, up = -205
    const own = act.own; return { yaw: yaw(t) + hand, pitch: pitch(t) + (7 - pitch(t)) * own, roll: -1.5 * ease(9.4, 13, t) * (1 - ease(17, 20, t)) * (1 - own), rise: 5 * Math.sin(water * .8), puts, time: water, level: -PAGE.h / 2 - 46, ring: act.ring,
      lens: { wide: 2 * Math.atan(tall / 2 / away) * 180 / Math.PI, away, up, lean: 0, x: narrow() ? 0 : .33, y: narrow() ? -.36 : -.37 } }
  }
  function paint() {
    if (!scene) return
    const t = clock % LOOP; scene.draw(pose(t))
    // the names of the layers, while they stand apart
    const shown = ease(12.9, 13.7, t) * (1 - ease(16.7, 17.3, t)); $('.turn-names').style.opacity = hand > -40 && hand < 40 ? shown * (1 - act.own) : 0
    if (shown > 0) NAMES.forEach(([kind], k) => {
      const all = page.names[kind], i = all[0], thing = page.things[i], top = Math.max(...thing.outline.map(([, y]) => y))
      const [x, y] = scene.spot(i, [0, top - 3, thing.t]), row = narrow() ? 16 + (4 - k) * 18 : k % 2 ? 26 : 58; tags[k].style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`; tags[k].style.setProperty('--long', Math.max(20, y - scene.spot(page.names.page[0], [0, PAGE.h / 2, 0])[1] + row) + 'px')
    })
  }
  function step(past, now) {
    if (!scene) return false; const moves = stopped ? 0 : past
    if (!held && moves) { hand += push * past; if (Math.abs(push) > 30) act.turned(hand); push *= Math.exp(-past * 2.2); wait -= past; if (act.told) { const off = ((yaw(clock % LOOP) + hand - 180) % 360 + 540) % 360 - 180; hand -= off * (1 - Math.exp(-past * 1.4)) } else if (act.away || act.phase === 'again') { if (wait < 0) hand *= Math.exp(-past * (Math.abs(push) < 8 ? 1.1 : 0)); if (Math.abs(hand) < .02) hand = 0 } }
    if (!held && act.away) clock += moves
    water += moves; act.step(moves, stopped && (mine || !still.matches) ? 0 : past, now); paint()
    return stopped && (act.away || !still.matches || mine) ? false : held || !act.away || Math.abs(hand) > .5 ? true : 'idle'
  }
  function fit() { wide = box.clientWidth; high = box.clientHeight; if (!wide) return; pictures.fit(wide, high); if (!scene) return; scene.size(wide, high, detail(wide, high)); act.step(0, 0, 0); paint(); run() }

  const mine_ = perf.scene(box, {
    from: 'light', keepMotion: true,
    async load() {
      const [{ slabs }, { cake, PAGE: size }, { hands }] = await Promise.all([import('./slabs.js'), import('./cake.js'), import('./hands.js')]); PAGE = size
      await Promise.all([['500 38px Fira', Object.values(w.page).join()], ['400 20px JB', '<div class="sponge">' + w.page.title]].map(([font, text]) => document.fonts.load(font, text).catch(() => {})))
      page = cake(w.page); puts = page.things.map(() => [0, 0, 0, 0, 1, 0]); if (page.things.length > 64) throw Error('too many things')
      act = hands(page, {
        scene: () => scene, yaw: () => yaw(clock % LOOP) + hand, wide: () => wide, narrow, stopped: () => stopped, level: -PAGE.h / 2 - 46,
        fade(change) { canvas.style.opacity = 0; setTimeout(() => { if (!scene) return; change(); canvas.style.opacity = 1; act.step(0, 0, 0); paint(); run() }, 240) },
        found(yes) { $('.turn-said').textContent = yes ? page.said : '' },
        back(now) { const from = yaw(clock % LOOP) + hand; clock = stopped ? CALM : WHOLE; hand = now ? 0 : ((from - yaw(clock)) % 360 + 540) % 360 - 180; push = 0 },
      })
      const made = slabs(canvas, page); if (!made) throw Error('no WebGL 2'); scene = made; page.art.width = page.art.height = 1 // (it is on the card)
      canvas.addEventListener('webglcontextlost', e => { e.preventDefault(); if (scene === made) mine_.drop() }, { once: true })
      stopped ||= pictures.touched; clock = stopped ? CALM : clock; hand = push = 0; pictures.stop(); word(); fit(); requestAnimationFrame(() => requestAnimationFrame(() => scene && root.classList.add('ready')))
    },
    draw: step,
    free() { const gone = scene; scene = page = act = puts = null; held = null; root.classList.remove('ready'); gone?.free(); const c = canvas.cloneNode(); c.width = c.height = 1; canvas.replaceWith(c); canvas = c; canvas.style.opacity = ''; $('.turn-said').textContent = ''; pictures.show(); word() },
  }), run = () => mine_.ask()
  /** Without the scene, the names stand where the picture has the layers. */
  function names(on) { if (scene) return; $('.turn-names').style.opacity = on ? 1 : 0; if (on) pictures.names(narrow()).forEach(([x, y, long], k) => { tags[k].style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`; tags[k].style.setProperty('--long', long.toFixed(1) + 'px') }) }
  new ResizeObserver(fit).observe(box)
  function word() { button.textContent = scene ? stopped ? w.go : w.stop : pictures.going ? w.stop : w.once } word()
  button.addEventListener('click', () => { if (!scene) return pictures.play(!pictures.going); stopped = !stopped; mine = true; word(); run() })

  // ---- a hand on the page: sideways it turns, up and down the site scrolls. Without the scene, it is the pictures that turn.
  const turned = by => { hand += by; act.turned(hand) }, spot = e => { const { left, top } = box.getBoundingClientRect(); return [e.clientX - left, e.clientY - top] }, after = () => { if (stopped) { act.step(0, 0, 0); paint() } run() }
  box.addEventListener('pointerdown', e => { if (e.button) return; box.setPointerCapture(e.pointerId); box.classList.add('held'); if (!scene) return pictures.down(...spot(e), e.pointerType === 'mouse' ? 8 : 16); const pulls = act.down(...spot(e), e.pointerType === 'mouse' ? 8 : 16); held = [e.clientX, e.timeStamp, pulls]; push = 0; after() })
  box.addEventListener('pointermove', e => { if (!scene) return pictures.move(...spot(e)); if (!held) return; const [x, time, pulls] = held; if (pulls) act.move(...spot(e)); else { const by = (e.clientX - x) * .34; turned(by); push = clamp(by / Math.max(.008, (e.timeStamp - time) / 1000), -260, 260) } held = [e.clientX, e.timeStamp, pulls]; after() })
  for (const end of ['pointerup', 'pointercancel']) box.addEventListener(end, e => { box.classList.remove('held'); if (!scene) return pictures.up(); if (!held) return; if (stopped || e.timeStamp - held[1] > 70) push = 0; held = null; act.up(); after() })
  box.addEventListener('keydown', e => {
    if (e.metaKey || e.ctrlKey || e.altKey) return; const way = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (!scene) { if (pictures.key(e.key, true, way)) e.preventDefault(); return }
    if (way) { e.preventDefault(); wait = 1.4; push = 0; turned(way * 9); after() } else if (e.key === 'ArrowUp' && act.key(true, performance.now())) { e.preventDefault(); after() }
  })
  box.addEventListener('keyup', e => { if (!scene) return pictures.key(e.key, false); if ( e.key === 'ArrowUp' && act.key(false, performance.now())) after() }); box.addEventListener('blur', () => { if (!scene) return pictures.key('ArrowUp', false); if (act.key(false, 0)) after() })
  return {
    pause() { pictures.pause() }, resume() { pictures.meet() },
    /** For the tests: the picture of a given second, and nothing moves. */
    async at(second) { stopped = true; word(); while (!scene) await new Promise(r => setTimeout(r, 50)); clock = second; water = second; hand = 0; fit() }, get scene() { return scene }, get act() { return act }, get page() { return page }, get yaw() { return scene ? yaw(clock % LOOP) + hand : pictures.yaw }, pictures,
    /** For source/still.mjs: the page turned by `by` degrees from the moment when nothing moves, in the state `state` (hands.js), as a picture of `w` x `h` points whose axis stands at `x`, `y`; `k` points for each of its own. */
    shot({ by = 0, state = {}, w: W, h: H, x, y, k }) {
      clock = CALM; water = CALM; hand = by; wide = 1300; act.set(state); const p = pose(CALM); scene.size(W, H, 1); wide = W; high = H
      p.lens = { ...p.lens, wide: 2 * Math.atan(H / k / 2 / 2700) * 180 / Math.PI, x: 2 * x / W - 1, y: 1 - 2 * y / H }; p.room = [W / k / 1742, H / k / 900, 1, 1]; p.rise = 0; scene.draw(p)
      const spots = NAMES.map(([kind]) => { const i = page.names[kind][0], thing = page.things[i]; return scene.spot(i, [0, Math.max(...thing.outline.map(([, y]) => y)) - 3, thing.t]) }); return { canvas, names: spots.map(([a, b]) => [(a - x) / k, (b - y) / k]), top: (scene.spot(page.names.page[0], [0, PAGE.h / 2, 0])[1] - y) / k }
    },
  }
}

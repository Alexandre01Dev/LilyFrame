// Six steps, one app: each shows the few lines that make something of the app, and a pink thread goes from the line to what it makes. Nothing to press:
// the page scrolls, the step plays by itself. The hand on the screen presses the app's real buttons; if the visitor takes the app, it lets go.
import { paint } from './paint.js'
const { max, min, floor } = Math
/** Which lines of which files each step shows. The files are the app's own. */
const SHOWN = [
  [['run.fletx', [[/^export fun Run/, /^}/]]]],
  [['diary.fletx', [[/state next/, /effect \{/], [/for \(run in/, /open=/]]]],
  [['week.fletx', [[/^store/, /^}/]]], ['hills.fletx', [[/for \(run in/, /d=\{hill/]]], ['diary.fletx', [[/derived total/]]]],
  [['look.moss', [[/^tokens \{/, /^}/], [/^tokens @dark/, /^}/]]]],
  [['main.fletx', [[/^fun routes/, /^}/]]]],
  [['relief.dew', [[/^export shader/, /^}/]]]],
]

/** A path through some places, its corners round. */
const round_ = p => { let d = `M${p[0]}`; for (let i = 1; i < p.length; i++) { const [a, b, c] = [p[i - 1], p[i], p[i + 1]]; if (!c) { d += `L${b}`; break } const u = Math.hypot(b[0] - a[0], b[1] - a[1]), v = Math.hypot(c[0] - b[0], c[1] - b[1]), r = min(12, u / 2, v / 2), at = (o, n) => [b[0] + (o[0] - b[0]) * r / (n || 1), b[1] + (o[1] - b[1]) * r / (n || 1)]; d += `L${at(a, u)}Q${b} ${at(c, v)}` } return d }

/** On a phone, the lines that say the most: the app is above them, and has to be seen too. */
const SMALL = { 1: [['diary.fletx', [[/state next/, /effect \{/], [/for \(run in/, null, true]]]], 0: [['run.fletx', [[/^export fun Run/]]]], 2: [['week.fletx', [[/^store/, /id: 1/, true]]]], 5: [['relief.dew', [[/^export shader/, /pixel/], [/const drawn/, /color =/]]]] }

export async function steps(root, t, calm) {
  const files = [...new Set(SHOWN.flat().map(([f]) => f))], texts = Object.fromEntries(await Promise.all(files.map(async f => { const r = await fetch(new URL(`app/source/${f}`, import.meta.url)); if (!r.ok) throw Error(`${f}: ${r.status}`); return [f, await r.text()] })))
  const $ = s => root.querySelector(s), pin = $('.web-pin'), app = $('iframe'), parts = [...root.querySelectorAll('.step')], words = [...root.querySelectorAll('.web-all a')], hand = $('.hand'), threads = $('.threads')
  const narrow = innerWidth <= 900; parts.forEach((e, i) => e.querySelector('.files').innerHTML = (narrow && SMALL[i] || SHOWN[i]).map(([f, p]) => paint(f, texts[f], p)).join(''))
  const doc = () => app.contentDocument, q = s => doc()?.querySelector(s), named = w => [...doc().querySelectorAll('button')].find(b => (b.ariaLabel || b.textContent).includes(w)), theme = v => doc().documentElement.dataset.theme = v
  let now = -1, run = 0, taken = 0, keys = false
  /** Someone with a keyboard is in the app: even when the button they pressed is gone, and its place with it. */
  const held = () => document.activeElement === app && (keys || !!doc().activeElement?.matches(':focus-visible'))

  /** Where something is, in the pinned view: an element of the page, or one of the app inside the frame. */
  const place = e => { const p = pin.getBoundingClientRect(), r = e.getBoundingClientRect(); if (e.ownerDocument === document) return { x: r.left - p.left, y: r.top - p.top, w: r.width, h: r.height }; const o = app.getBoundingClientRect(), k = o.width / app.offsetWidth, c = e.ownerSVGElement?.getBoundingClientRect() ?? { left: 0, top: 0, right: 1e5, bottom: 1e5 }, x = o.left - p.left + max(0, c.left, r.left) * k, y = o.top - p.top + max(0, c.top, r.top) * k; return { x, y, w: min(o.right - p.left, o.left - p.left + min(c.right, r.right) * k) - x, h: min(o.bottom - p.top, o.top - p.top + min(c.bottom, r.bottom) * k) - y } }
  const lineOf = (i, words) => [...parts[i].querySelectorAll('.line')].find(l => l.textContent.includes(words))
  let live = []
  const clear = () => { for (const l of live) { l.g.classList.add('gone'); l.line?.classList.remove('lit'); setTimeout(() => l.g.remove(), 400) } live = [] }
  /** A thread from a line of code to what it makes. It follows both while it is there. */
  const tie = (i, words, find) => { const line = words && lineOf(i, words); line?.classList.add('lit'); const g = document.createElementNS('http://www.w3.org/2000/svg', 'g'); g.innerHTML = '<path pathLength="1"/><rect rx="10" pathLength="1"/>'; threads.append(g); const l = { g, line, find }; live.push(l); draw(l) }
  const draw = l => {
    const e = l.find(); if (!e) return l.g.style.visibility = 'hidden'; const b = place(e), [path, ring] = l.g.children, pad = 5; l.g.style.visibility = 'visible'; for (const [k, v] of [['x', b.x - pad], ['y', b.y - pad], ['width', b.w + 2 * pad], ['height', b.h + 2 * pad]]) ring.setAttribute(k, v.toFixed(1))
    if (!l.line) return; const a = place(l.line.firstElementChild), box = place(parts[now].querySelector('.files')), x0 = min(a.x + a.w + 10, box.x + box.w - 8), y0 = a.y + min(a.h / 2, 11), side = innerWidth > 900, y1 = b.y + b.h / 2, x1 = b.x - pad
    // beside: straight to the left half; to the right half it goes round by the top, then down between the two columns of the app, and lies on nothing one reads
    const f = place($('.split')), mid = f.x + f.w / 2, gap = box.x + box.w + min(20, (f.x - box.x - box.w) / 2)
    path.setAttribute('d', round_(!side ? [[x0, y0], [pin.clientWidth + 9, y0], [pin.clientWidth + 9, y1], [b.x + b.w + pad, y1]] : x1 < mid - 12 ? [[x0, y0], [gap, y0], [gap, y1], [x1, y1]] : [[x0, y0], [gap, y0], [gap, f.y + 19], [min(mid, x1 - 6), f.y + 19], [min(mid, x1 - 6), y1], [x1, y1]]))
  }
  const wait = (ms, my) => new Promise((ok, no) => setTimeout(() => my === run ? ok() : no('left'), calm ? 0 : ms))
  /** The hand goes to a button of the app and presses it. */
  const press = async (find, my, times = 1) => { const e = find(); if (!e || e.disabled) return false; const b = place(e); if (!hand.classList.contains('on')) { hand.style.transition = 'opacity .3s'; hand.style.transform = `translate(${b.x + b.w * .55 + 54}px,${b.y + b.h * .6 + 70}px)`; hand.getBoundingClientRect(); hand.style.transition = '' } hand.classList.add('on'); hand.style.transform = `translate(${b.x + b.w * .55}px,${b.y + b.h * .6}px)`; await wait(850, my); for (let n = 0; n < times; n++) { hand.classList.add('down'); await wait(130, my); find()?.click(); hand.classList.remove('down'); await wait(360, my) } return true }
  /** The app as it is opened the first time: the week, its three runs. */
  const fresh = async my => { home(); await wait(80, my); if ((doc()?.querySelectorAll('li').length ?? 0) <= 3) return; app.classList.add('away'); await wait(240, my); app.contentWindow.location.reload(); await wait(120, my); while (!q('main') || doc().readyState !== 'complete') await wait(60, my); app.classList.remove('away'); await wait(200, my) }
  const home = () => { if (app.contentWindow.location.hash.length > 2) app.contentWindow.location.hash = '#/' }

  const PLAY = [
    async (my) => { await fresh(my); const call = parts[0].querySelector('.call'), rows = k => () => doc().querySelectorAll('li')[k]; call.classList.remove('good'); await wait(3200, my); call.classList.add('good'); await wait(700, my); tie(0, 'export fun Run', rows(0)); await wait(1700, my); for (const k of [1, 2]) { clear(); tie(0, 'export fun Run', rows(k)); await wait(900, my) } await wait(2200, my); clear(); await wait(500, my) },
    async (my) => {
      await fresh(my); await wait(500, my); tie(1, 'state next', () => q('svg path:last-of-type')); await press(() => named(t.name === 'Runs' ? 'Longer' : 'Plus loin'), my, 3); await wait(1500, my); clear()
      await press(() => named(t.name === 'Runs' ? 'Add' : 'Ajouter'), my); tie(1, 'derived total', () => q('p')); await wait(1500, my); clear(); tie(1, 'effect', () => $('.tab')); await wait(1500, my); clear(); tie(1, 'for (run in', () => [...doc().querySelectorAll('li')].at(-1)); await wait(1900, my); clear(); hand.classList.remove('on'); await wait(900, my)
    },
    async (my) => { await fresh(my); await wait(400, my); tie(2, 'runs: List', () => q('ul')); await wait(1700, my); clear(); tie(2, 'for (run in', () => q('svg')); await wait(1700, my); clear(); tie(2, 'derived total', () => q('p')); await wait(1700, my); clear(); await wait(600, my) },
    async (my) => { await fresh(my); const line = n => [...parts[3].querySelectorAll('.line')].filter(l => l.textContent.trim().startsWith('sky'))[n]; theme('light'); await wait(1300, my); theme('dark'); line(1).classList.add('lit'); await wait(1100, my); tie(3, 'tokens @dark', () => q('section')); await wait(2600, my); clear(); line(1).classList.remove('lit'); theme('light'); line(0).classList.add('lit'); await wait(1100, my); tie(3, 'tokens {', () => q('section')); await wait(2200, my); clear(); line(0).classList.remove('lit') },
    async (my) => { await fresh(my); await wait(500, my); tie(4, 'route("/",', () => $('.field span')); await wait(1300, my); clear(); await press(() => doc().querySelectorAll('li button')[2], my); await wait(250, my); hand.classList.remove('on'); tie(4, '{id:int}', () => $('.field span')); await wait(3000, my); clear(); await press(() => q('section:last-child>button'), my); hand.classList.remove('on'); await wait(700, my) },
    async (my) => { app.contentWindow.location.hash = '#/runs/3'; await wait(700, my); tie(5, 'shader Relief', () => q('canvas')); await wait(6000, my); clear(); app.contentWindow.location.hash = '#/runs/2'; await wait(4200, my); app.contentWindow.location.hash = '#/runs/1'; await wait(4200, my) },
  ]
  /** For who asks for less motion: the same thread, there from the start, and the two lines one under the other. */
  const HELD = [['export fun Run', () => q('li')], ['derived total', () => q('p')], ['runs: List', () => q('ul')], ['tokens @dark', () => q('section')], ['{id:int}', () => $('.field span')], ['shader Relief', () => q('canvas')]]
  const still = i => { if (i > 3) app.contentWindow.location.hash = '#/runs/3'; else home(); theme(i === 3 ? 'dark' : 'light'); setTimeout(() => { if (now === i && !live.length) tie(i, ...HELD[i]) }, 120) }
  const show = async i => {
    if (i === now) return; now = i; const my = ++run; clear(); hand.classList.remove('on', 'down'); app.classList.remove('away'); parts.forEach((e, n) => { e.classList.toggle('on', n === i); e.inert = n !== i }); words.forEach((e, n) => { e.classList.toggle('now', n === i); n === i ? e.setAttribute('aria-current', 'step') : e.removeAttribute('aria-current') }); root.querySelectorAll('.lit').forEach(e => e.classList.remove('lit'))
    if (i < 0 || !q('main')) return void (i >= 0 && setTimeout(() => { if (my === run) { now = -1; show(i) } }, 200)); theme('light'); if (calm) return still(i)
    try { await wait(500, my); for (;;) { if (performance.now() < taken || held()) { await wait(500, my); continue } await PLAY[i](my) } } catch (e) { if (e !== 'left') throw e }
  }
  const look = () => { const r = root.getBoundingClientRect(), each = (r.height - innerHeight) / parts.length, seen = r.top < innerHeight * .5 && r.bottom > innerHeight * .5; show(seen ? max(0, min(parts.length - 1, floor(-r.top / each))) : -1) }
  // the threads follow what they hold: the page may scroll, the app may change under them
  const loop = () => { if (now >= 0) for (const l of live) draw(l); requestAnimationFrame(loop) }; if (!calm) loop(); else for (const e of ['scroll', 'resize']) addEventListener(e, () => live.forEach(draw), { passive: true })
  addEventListener('scroll', look, { passive: true }); addEventListener('resize', look); look()
  const to = i => { const r = root.getBoundingClientRect(), each = (r.height - innerHeight) / parts.length; scrollTo({ top: scrollY + r.top + each * (i + .35), behavior: calm ? 'instant' : 'smooth' }) }
  words.forEach((e, i) => e.addEventListener('click', v => { v.preventDefault(); to(i) }))
  // whoever takes the app, with the hand or with the keys, keeps it: the step plays again twelve seconds after, and never while a key's place is in it
  let later = 0; const back = () => { if (now !== -2) return; if (held()) return void (later = setTimeout(back, 4000)); now = -1; look() }
  const mine = e => { if (!e.isTrusted || calm) return; keys = e.type !== 'pointerdown'; taken = performance.now() + 12000; clear(); hand.classList.remove('on'); app.classList.remove('away'); run++; now = -2; clearTimeout(later); later = setTimeout(back, 12000) }
  // the app may have loaded before us, or not yet have drawn anything: each of its documents is heard once, whenever we meet it
  const heard = new WeakSet, hear = () => { const d = doc(); if (!d || heard.has(d)) return; heard.add(d); for (const k of ['pointerdown', 'keydown', 'keyup']) d.addEventListener(k, mine, true) }; app.addEventListener('load', hear); hear()
  return { show: to, get now() { return now } }
}

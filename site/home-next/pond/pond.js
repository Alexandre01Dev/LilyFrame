// The first thing one sees: six applications that run, side by side on a pond at night, and the water that mixes their lights. One clicks
// a window: it becomes the screen of the device it was made for. A click elsewhere, or Escape, and it goes back.
//   pond.js   the still pond, the one everybody gets first: a picture of the water, taken from the real one (source/bake.mjs), under six
//             windows that are real pages. Nothing runs; a hand on the water makes rings, moved by the browser alone.
//   live.js   the pond that moves, for a machine that has proved it has the room (computer/perf/perf.js)
// The applications are in six.js, their devices in devices.js, the place of both in space in stand.js, the water in water.js.
import { perf } from '../../computer/perf/perf.js'
import { flower, leaf } from '../flora.js'
import { PICTURES, STANDS } from './still/devices.js'
const { min, max, round } = Math, clamp = (v, a, b) => max(a, min(b, v)), pause = ms => new Promise(r => setTimeout(r, ms))

export const strings = {
  en: { title: 'Your apps, everywhere.', text: 'Write your app once, in HTML and CSS. LilyFrame opens it on Windows, macOS, iOS, Android and the web. These six run: open one.', learn: 'Learn', weigh: 'See what it weighs', open: n => `Open ${n}`, apps: 'Six applications that run' },
  fr: { title: 'Vos apps, partout.', text: 'Écrivez votre application une fois, en HTML et en CSS. LilyFrame l’ouvre sur Windows, macOS, iOS, Android et sur le web. Ces six marchent : ouvrez-en une.', learn: 'Apprendre', weigh: 'Voir ce que ça pèse', open: n => `Ouvrir ${n}`, apps: 'Six applications qui marchent' },
}
/** The places in the row, before the applications are there: size, how near the water's edge they stand, their colour and their corners. */
const ROW = [[200, 290, 1, '#FFE6AE', 9], [160, 256, 0, '#FFB534', 40], [252, 252, 1, '#17B26A', 26], [212, 228, 0, '#FF8C6B', 26], [268, 226, 1, '#16C1C6', 26], [262, 228, 0, '#22154B', 22]]
const here = name => new URL(`./still/${name}`, import.meta.url).href

export async function pond(root, { lang = 'en', learn = '#', weigh = '#weights', dark = 0, size = 0 } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion: reduce)').matches; root.classList.add('pond')
  root.innerHTML = `<div class="pond-still" aria-hidden="true"><picture><source media="(max-width:859px)" srcset="${here('narrow.webp')}"><source media="(min-width:1500px),(min-resolution:1.5dppx)" srcset="${here('wide-2.webp')}"><img class="pond-picture" src="${here('wide.webp')}" alt="" decoding="async" fetchpriority="high"></picture></div><div class="pond-row" role="group" aria-label="${t.apps}"></div><div class="pond-flora" aria-hidden="true">${leaf(150, 0, 'p1')}${leaf(96, 1, 'p2')}${leaf(120, 2, 'p3')}${leaf(74, 3, 'p4')}${flower(92, 'pf')}</div>
  <div class="pond-words"><h1>${t.title}</h1><div><p>${t.text}</p><p class="pond-links"><a class="first" href="${learn}">${t.learn}</a><a href="${weigh}">${t.weigh}</a></p></div></div>`
  const $ = s => root.querySelector(s), row = $('.pond-row'), words = $('.pond-words'), picture = $('.pond-picture'), under = $('.pond-still'), plants = [...$('.pond-flora').children]
  const wins = ROW.map(([w, h, near, colour, round], i) => { const e = document.createElement('div'); e.className = 'pond-win off'; e.style.cssText = `width:${w}px;height:${h}px;--own:${colour};--round:${round}px`; e.innerHTML = '<i class="pond-dark"></i>'; row.append(e); return { i, near, e, app: { small: [w, h] }, mode: 'small', x: 0, foot: 0, handle: null } })
  let at = {}, open = -1, live = null

  // ---- the place: the row keeps the room that the words leave; on a tall and narrow screen it stands in two rows
  const wideOf = l => l.reduce((a, w) => a + w.app.small[0], 0) + 9 * (l.length - 1), tallOf = l => max(...l.map(w => w.app.small[1]))
  const measure = () => {
    const W = root.clientWidth, narrow = W < 860; root.classList.toggle('narrow', narrow); const H = root.clientHeight, bar = narrow ? 62 : 76, said = words.offsetHeight + (narrow ? 24 : 54), room = H - said - bar, rows = [wins.filter(w => [1, 3, 4].includes(w.i)), wins.filter(w => [0, 2, 5].includes(w.i))]
    const one = min((W - 20) / wideOf(wins), (room - 70) / (tallOf(wins) + 40)), two = min((W - 24) / max(...rows.map(wideOf)), (room - 92) / (tallOf(rows[0]) + tallOf(rows[1]) + 34)), split = two * .9 > one, S = size || clamp(split ? two : one, .25, 1.55)
    const lines = split ? rows : [wins], free = room - (split ? tallOf(rows[0]) + tallOf(rows[1]) + 34 : tallOf(wins) + 40) * S; let y = bar + 12 + max(0, free) * (split ? .16 : .13), foot = 0, Y = 0
    for (const [n, l] of lines.entries()) { y += tallOf(l) * S; let x = (W - wideOf(l) * S) / 2; for (const w of l) { w.x = x + w.app.small[0] * S / 2; w.foot = y + (split ? w.near * 8 : w.near * 31) * S; x += (w.app.small[0] + 9) * S; foot = max(foot, w.foot) } if (!n) Y = y - 15 * S; y += 34 * S }
    const spots = narrow ? [[W * .84, foot + 62 * S, .72], [W * 1.0, foot + 30 * S, .7], [-6, foot + 64 * S, .7], [W * .17, foot + 26 * S, .6], [W * .835, foot + 57 * S, .72]] : [[W * .845, foot + 112 * S, 1], [W * .925, foot + 68 * S, 1], [W * .012, foot + 92 * S, 1], [W * .09, foot + 42 * S, .9], [W * .843, foot + 106 * S, 1]]
    plants.forEach((p, i) => { p.at = spots[i]; p.wide = [150, 96, 120, 74, 150][i]; p.style.left = spots[i][0].toFixed(1) + 'px'; p.style.top = spots[i][1].toFixed(1) + 'px'; p.style.scale = (spots[i][2] * clamp(S, .62, 1.25)).toFixed(3) })
    // the picture has the horizon, the middle and the size of the row; past its sides the night goes on
    const pic = PICTURES[split ? 'narrow' : 'wide']; if (pic) { const k = S / pic.scale, w = pic.width * k; Object.assign(picture.style, { width: w.toFixed(1) + 'px', height: (pic.height * k).toFixed(1) + 'px', left: ((W - w) / 2).toFixed(1) + 'px', top: (Y - pic.horizon * k).toFixed(1) + 'px' }); under.classList.toggle('beyond', w < W - 2) } under.style.setProperty('--words', words.offsetTop + 'px')
    return at = { W, H, S, Y, foot, narrow, rowed: split ? foot - Y - 40 * S : 0 }
  }
  const stands = w => { const { S } = at, [a, b] = w.app.small, sink = 5 * S; w.e.style.transform = `translate(${(w.x - a * S / 2).toFixed(2)}px,${(w.foot + sink - b * S).toFixed(2)}px) scale(${S.toFixed(4)})`; w.e.style.clipPath = 'inset(-60px -60px 5px -60px)' }
  const place = () => { if (live) return live.place(); measure(); for (const w of wins) if (w.i === open) settle(w); else stands(w) }

  // ---- a window becomes a device. Still: the device is a picture around the page, which is real; it comes forward from where the window stood
  const body = Object.assign(new Image(), { className: 'pond-body', alt: '', hidden: true }), wet = Object.assign(new Image(), { className: 'pond-wet', alt: '', hidden: true }); $('.pond-flora').after(body); under.append(wet)
  const wear = (w, mode, [a, b]) => { w.mode = mode; for (const m of ['small', 'device']) w.s.classList.toggle(m, m === mode); for (const n of [w.s, w.e]) { n.style.width = a + 'px'; n.style.height = b + 'px' } w.s.inert = mode === 'small'; w.b.hidden = mode !== 'small'; w.handle.shape?.(mode) }
  const spot = w => { const d = STANDS[w.app.device], { W, S, narrow } = at, top = narrow ? 66 : 82, low = words.offsetTop - (narrow ? 12 : 56), c = min(d.most * clamp(S, .8, 1.35), (low - top) / d.tall, W * (narrow ? .94 : .62) / d.wide), half = d.wide * c / 2, high = d.tall * c; return { k: c / d.c, x: clamp(w.x, 8 + half, max(8 + half, W - 8 - half)), y: narrow ? low - max(0, low - top - high) * .4 : clamp(max(w.foot - w.app.small[1] * S / 2 + high / 2, top + high), w.foot, low) } }
  const move = ({ x, y, k }, d) => `translate(${x.toFixed(2)}px,${y.toFixed(2)}px) scale(${k.toFixed(4)}) translate(${-d.at[0]}px,${-d.at[1]}px)`
  const settle = w => { const d = STANDS[w.app.device], p = spot(w), m = move(p, d); w.e.style.transform = body.style.transform = m; wet.style.transform = m; w.e.style.clipPath = 'none'; return p }
  const bring = w => { const d = STANDS[w.app.device]; if (body.dataset.of !== w.app.device) { body.dataset.of = w.app.device; body.srcset = `${here(w.app.device + '.webp')} 1x, ${here(w.app.device + '-2.webp')} 2x`; wet.src = here(w.app.device + '-water.webp'); for (const [e, [x, y, a, b]] of [[body, d.body], [wet, d.water]]) e.style.cssText = `left:${x}px;top:${y}px;width:${a}px;height:${b}px;transform-origin:${-x}px ${-y}px` } return d }
  const glide = (list, frames, ms) => list.map(e => e.animate(frames, { duration: calm ? 0 : ms, easing: 'cubic-bezier(.2,.8,.3,1)', fill: 'backwards' }))
  const show = (i, focus = true) => {
    if (i === open || i >= 0 && !wins[i].handle) return; const was = wins[open], w = wins[i]; open = i
    if (was) { wear(was, 'small', was.app.small); was.s.style.transform = was.s.style.clipPath = ''; was.e.classList.remove('front'); was.handle.pause?.(); body.hidden = wet.hidden = true; stands(was); if (!w) { glide([was.e], [{ opacity: 0 }, { opacity: 1 }], 140); if (focus) was.b.focus({ preventScroll: true }) } }
    if (!w) return; const d = bring(w), from = { x: w.x, y: w.foot }; wear(w, 'device', d.page); w.handle.grow?.(1, ...d.page); w.s.style.transform = d.css; w.s.style.clipPath = d.clip; w.e.classList.add('front'); body.hidden = wet.hidden = false; const p = settle(w)
    glide([w.e, body], [{ opacity: 0, transform: move({ x: p.x + (from.x - p.x) * .5, y: p.y + (from.y - p.y) * .5, k: p.k * .84 }, d) }, { opacity: 1, offset: .5 }, { opacity: 1, transform: move(p, d) }], 280); glide([wet], [{ opacity: 0 }, { opacity: 1 }], 280)
    if (focus) w.s.focus({ preventScroll: true }); run()
  }
  const choose = (i, focus) => live ? live.choose(i, focus) : show(i, focus), opened = () => live ? live.open : open
  const inside = e => { if (live) return live.body(e); const r = body.getBoundingClientRect(); return open >= 0 && e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom }

  // ---- the hand on the water: a ring is a small drawing that the browser spreads by itself
  let turn = 0; const rings = calm ? [] : Array.from({ length: 4 }, () => { const e = document.createElement('i'); e.className = 'pond-ring'; e.hidden = true; under.append(e); return e })
  const ring = (x, y, size = 1) => { const e = rings[turn++ % rings.length]; if (!e || live) return; const k = clamp((y - at.Y) / 300, .3, 1.2) * size; e.hidden = false; e.style.left = x + 'px'; e.style.top = y + 'px'; e.animate([{ transform: `scale(${.06 * k})`, opacity: .55 }, { transform: `scale(${k})`, opacity: 0 }], { duration: 1500, easing: 'cubic-bezier(.1,.6,.4,1)' }).onfinish = () => { e.hidden = true } }
  root.addEventListener('pointerdown', e => { if (live || e.target.closest('a,button,.pond-win')) return; const r = root.getBoundingClientRect(), y = e.clientY - r.top; if (y > at.foot) ring(e.clientX - r.left, y) })
  document.addEventListener('pointerdown', e => { if (opened() >= 0 && !e.target.closest?.('.pond-win') && !inside(e)) choose(-1, false) })
  let used = false; const watch = new MutationObserver(() => { used = true }) // Escape belongs first to the application: if it closed something with it, the device stays
  const mine = e => e.key === 'Escape' && opened() >= 0 && (e.target === document.body || root.contains(e.target))
  document.addEventListener('keydown', e => { if (!mine(e)) return; used = false; watch.observe(wins[opened()].s, { subtree: true, childList: true, attributes: true }) }, true)
  document.addEventListener('keydown', e => { if (!mine(e)) return; used ||= watch.takeRecords().length > 0; watch.disconnect(); if (!used && !e.defaultPrevented) choose(-1) })

  // ---- who runs: with the still pond, only the application one has opened, and not for long without a hand on it
  let seen = true, last = 0, clock = 0, touched = 0; const hidden = () => !seen || document.hidden
  const run = () => { const all = !!live && !hidden() && performance.now() - last < 900; for (const w of wins) w.handle?.[all || !live && w.i === open && !hidden() && performance.now() - touched < 30000 ? 'resume' : 'pause']?.(); clearTimeout(clock); if (all || !live && open >= 0) clock = setTimeout(run, 1000) }
  for (const n of ['pointermove', 'pointerdown', 'keydown']) root.addEventListener(n, () => { const slept = performance.now() - touched > 29000; touched = performance.now(); if (slept && !live && open >= 0) run() }, { passive: true })
  new IntersectionObserver(l => { seen = l.at(-1).isIntersecting; run() }).observe(root); document.addEventListener('visibilitychange', run)

  // ---- it begins: the water and the words, then the applications, one at a time, so that nobody waits for them
  measure(); wins.forEach(stands); new ResizeObserver(() => { if (root.clientWidth !== at.W || root.clientHeight !== at.H) place() }).observe(root); document.fonts?.ready.then(place)
  const dress = (w, app) => {
    const { e } = w, s = document.createElement('section'), b = document.createElement('button'), text = app.words?.[lang] ?? app.words?.en, name = app.name[lang] ?? app.name.en
    s.className = `app six ${app.id} small`; s.setAttribute('aria-label', name); s.tabIndex = -1; s.inert = true; s.innerHTML = app.html(text, name); b.type = 'button'; b.className = 'pond-open'; b.innerHTML = `<span>${t.open(name)}</span>`; b.setAttribute('aria-label', t.open(name)); e.prepend(s, b)
    Object.assign(w, { app, name, s, b, near: app.near, text }); w.s.style.width = app.small[0] + 'px'; w.s.style.height = app.small[1] + 'px'
    w.handle = app.mount(s, () => live?.stir(w), text, lang) ?? {}; w.handle.shape?.('small'); if (!live) setTimeout(() => { if (!live && open !== w.i) w.handle.pause?.() }, 90); else live.lit(w)
    b.addEventListener('click', () => choose(w.i)); for (const n of ['pointerenter', 'focus']) b.addEventListener(n, () => { if (!live) { bring(w); if (n === 'pointerenter') for (const k of [.12, .88]) ring(w.x + (k - .5) * app.small[0] * at.S, w.foot + 3, .5) } })
    e.classList.remove('off')
  }
  const ready = (async () => { const { SIX } = await import('./six.js'); for (const i of [2, 1, 3, 0, 4, 5]) { dress(wins[i], SIX[i]); await pause(40) } })()

  // ---- and it moves, where there is room for it. With less movement asked for, the still pond is the pond
  const p = { root, words, plants, wins, lang, dark, measure, ask: null }
  const scene = calm ? null : perf.scene(root, {
    async load() { const { alive } = await import('./live.js'); await ready; while (open >= 0) await pause(300); live = await alive(p, perf); p.ask = () => scene.ask(); last = performance.now(); run() },
    draw(h, now) { if (performance.now() - last > 900) { last = performance.now(); run() } last = performance.now(); const more = live.draw(h, now); root.classList.add('live'); return more },
    free() { live?.free(); live = null; p.ask = null; root.classList.remove('live'); place(); run() },
  }); perf.on(() => { if (live && perf.level !== 'still') live.dots() })
  return { wins, choose, ready, get live() { return live }, get at() { return at }, get open() { return opened() }, pause: () => scene?.hold(), resume: () => scene?.release() }
}

// The weights without a graphics card and without a canvas to draw again: the water is a picture (source/bake.mjs), each iron is drawn once,
// and the browser moves it, its rope and its window by transforms alone. When nothing moves any more, nothing runs.
import { STEP } from './water.js'
import { plants, drawLeaves } from './pads.js'
import { TONES, iron } from './iron.js'
import { PICTURES } from './still/pictures.js'
const { min, max, sin, atan2, hypot, round, PI } = Math
const WAVE = PICTURES.time, swell = x => 2.6 * sin(x * .011 + WAVE * 1.05) + 1.7 * sin(x * .026 - WAVE * .8) + .7 * sin(x * .061 + WAVE * 1.9) // the same surface as water.js, stopped where the picture was taken

/** `p`: what weights.js holds. */
export function painter(p) {
  const { pool, scene, views, lotus, lang, t } = p, { rafts, irons, ropes } = scene, here = n => new URL(`./still/${n}`, import.meta.url).href, make = (tag, name) => Object.assign(document.createElement(tag), { className: name })
  const under = make('div', 'under'), picture = make('picture'), img = Object.assign(new Image(), { className: 'water', alt: '', decoding: 'async' }), marks = [1, 2, 3, 4].map(() => { const e = make('i', 'mark'); e.append(make('b')); return e }), strings = irons.map(() => make('i', 'string')), casts = irons.map((_, i) => { const c = make('canvas', 'iron'); c.dataset.i = i; return c }), seas = views.map(v => { const e = make('i', 'sea'); v.append(e); return e })
  const lilies = make('canvas', 'lilies')
  lilies.ariaHidden = 'true'
  pool.append(lilies)
  under.ariaHidden = 'true'; picture.append(make('source'), make('source'), img); under.append(picture, ...marks, ...strings, ...casts); pool.prepend(under)
  let W = 0, H = 0, y0 = 0, small = false, look = '', sizes = [0, 0], shown = ''
  /** The iron as it will be in the end: while it grows, the browser makes this one smaller. */
  const cast = i => { const load = scene.far[i] * 400 / scene.scale, s = scene.size(load), key = `${s.toFixed(1)} ${scene.far[i]}`; if (casts[i].dataset.key === key) return; casts[i].dataset.key = key; sizes[i] = s; const d = min(2, devicePixelRatio || 1), w = s * 1.2, h = s * 1.36, c = casts[i], x = c.getContext('2d'); c.width = round(w * d); c.height = round(h * d); c.style.width = w + 'px'; c.style.height = h + 'px'; x.scale(d, d); iron(x, { x: s * .6, y: s * .34, a: 0, s: 0, c: 1, ox: 0, oy: 0, size: s, mb: scene.far[i] }, TONES[i], lang) }
  const wear = v => { look = v; lilies.hidden = v !== 'lit'; const n = `${small ? 'narrow' : 'wide'}-${v}`; if (n === shown) return; shown = n; const [fine] = picture.children; fine.media = '(min-width:1500px),(min-resolution:1.5dppx)'; if (small) fine.removeAttribute('srcset'); else fine.srcset = here(n + '-2.webp'); img.src = here(n + '.webp'); pool.dataset.look = v }
  const place = () => {
    ({ W, H, y0, small } = p); const pic = PICTURES[small ? 'narrow' : 'wide'], k = (H - y0) / (pic.height - pic.line); Object.assign(img.style, { top: (y0 - pic.line * k).toFixed(1) + 'px', height: (pic.height * k).toFixed(1) + 'px' }); shown = ''; wear(p.look)
    const at = x => y0 + swell(x / W * pic.width) * k; let d = `M0 ${(at(0) - y0 + 12).toFixed(1)}`; for (let x = 12; x <= W + 12; x += 12) d += `L${x} ${(at(x) - y0 + 12).toFixed(1)}`
    const sea = `<svg width="${W + 12}" height="190"><path d="${d}V190H0Z" fill="url(#deep)"/><path d="${d}" fill="none" stroke="#C4FBF4C0" stroke-width="1.7"/><defs><linearGradient id="deep" gradientUnits="userSpaceOnUse" x1="0" y1="2" x2="0" y2="142"><stop stop-color="#1F636F" stop-opacity=".69"/><stop offset="1" stop-color="#0B3440" stop-opacity=".88"/></linearGradient></defs></svg>`
    for (const [i, e] of seas.entries()) { e.innerHTML = sea.replaceAll('deep', 'deep' + i); e.style.transformOrigin = '0 0' }
    // The stems are baked into the water. Use its coordinates for the
    // foreground, too. Repaint this small strip only when the size changes.
    const row = plants(pic.width, small), ratio = W / pic.width, X = row.flower * ratio
    const scale = row.scale * min(1, ratio), dx = 30 * scale
    lotus.style.transform = `translate(${X.toFixed(1)}px,${(at(X) + scale).toFixed(1)}px) rotate(${(atan2(at(X + dx) - at(X - dx), 2 * dx) * .7).toFixed(4)}rad) scale(${scale})`
    const dpr = min(2, devicePixelRatio || 1)
    lilies.width = round(dpr * W); lilies.height = round(dpr * 40)
    lilies.style.top = (y0 - 20) + 'px'; lilies.style.height = '40px'
    const ctx = lilies.getContext('2d')
    ctx.setTransform(lilies.width / pic.width, 0, 0, lilies.height / 40, 0, 0)
    drawLeaves(ctx, row.leaves, x => 20 + swell(x) * k, STEP)
    marks.forEach((e, i) => { e.style.top = (y0 + (i + 1) * 100 * scene.unit).toFixed(1) + 'px' }); draw()
  }
  let told = ''; const draw = () => {
    const words = [1, 2, 3, 4].map(i => `${round(i * 100 / (400 / scene.scale))} ${t.unit}`), all = words.join(); if (all !== told) { told = all; marks.forEach((e, i) => { e.firstChild.textContent = words[i] }) }
    rafts.forEach((r, i) => { views[i].style.transform = `translate(${(r.x - r.w0 / 2).toFixed(2)}px,${(r.y - r.h0 / 2).toFixed(2)}px) rotate(${r.a.toFixed(4)}rad)`; seas[i].style.transform = `translate(${(r.w0 / 2).toFixed(1)}px,${(r.h0 / 2).toFixed(1)}px) rotate(${(-r.a).toFixed(4)}rad) translate(${(-r.x).toFixed(2)}px,${(y0 - 12 - r.y).toFixed(2)}px)` })
    irons.forEach((w, i) => { cast(i); const k = w.size / sizes[i], [a, b] = w.out(0, 0); casts[i].style.transform = `translate(${a.toFixed(2)}px,${b.toFixed(2)}px) rotate(${w.a.toFixed(4)}rad) scale(${k.toFixed(4)}) translate(${(-sizes[i] * .6).toFixed(2)}px,${(-sizes[i] * .34).toFixed(2)}px)`
      const r = ropes[i], u = rafts[i].out(...r.pa), v = w.out(...r.pb), l = hypot(v[0] - u[0], v[1] - u[1]); strings[i].style.transform = `translate(${u[0].toFixed(2)}px,${u[1].toFixed(2)}px) rotate(${(atan2(v[1] - u[1], v[0] - u[0]) - PI / 2).toFixed(4)}rad) translateY(${(l - 1400).toFixed(1)}px)`; strings[i].style.clipPath = `inset(${max(0, 1400 - l).toFixed(1)}px 0 0 0)` })
  }
  place()
  return { place, wear, draw, dots() {}, moving(on) { for (const e of [...casts, ...strings, ...views, ...seas]) e.style.willChange = on ? 'transform' : '' }, free() { lilies.remove(); under.remove(); for (const e of seas) e.remove(); for (const c of casts) c.width = c.height = 1; delete pool.dataset.look } }
}

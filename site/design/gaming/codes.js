// The key C, while one plays: each thing that a page draws gets a small name beside it, and the pointer is free. A click on a name unfolds its lines, another
// folds them. The interface has names, and so has what stands in the world and comes from a page: the frogs (their SVG) and the screens (their HTML page).
// The wood, the water and the lamps are solids of the game: they have none. The lines are read in the page at that very moment, so they change as the thing does.
import { html, css, rules, sheet, reader, written } from './peek.js'

const { min, max, abs } = Math, clamp = (v, a, b) => max(a, min(b, v)), PAGE = '../../home/sections/game/pc/frogs/marsh/marsh.css'
/** The pieces of the interface. `side`, `along`: where the name stands; `box`: what is outlined, when it is not the whole piece; `runs`: it changes all the time, and what is new is not marked; the rest is said as in peek.js. */
const HUD = [
  { on: '.task', side: 'below', wide: 48, one: ['li'], kinds: true, fold: { li: '' }, css: [['.task li.lit', ['background']]] },
  { on: '.compass', side: 'below', along: .5, wide: 46, one: ['i', 'b'], kinds: true, fold: { i: '' }, style: ['transform'], runs: true, css: [['.compass i.lit', ['background']]] },
  { on: '.chart.open>div', name: '.chart', side: 'below', along: .5, wide: 50, one: ['i'], kinds: true, style: ['left', 'top'], css: [['.chart i.lit', ['background']]] },
  { on: '.life', side: 'above', wide: 46, style: ['transform'], css: [['.life i', ['background', 'border-radius']]] },
  { on: '.bag', side: 'above', wide: 46, fold: { li: 'small' }, keep: 'held none', css: [['.bag .held', ['background']]] },
  { on: '.pocket', side: 'above', along: 1, wide: 46, css: [['.pocket', ['width', 'height', 'border-radius', 'background']]] },
  { on: '.leave', side: 'below', along: 1, wide: 46, fold: { svg: '' }, css: [['.yours .leave', ['padding', 'border-radius', 'background']]] },
  { on: '.prompt', side: 'above', along: .5, wide: 46, style: ['--part'], css: [['.prompt', ['padding', 'border-radius', 'gap']]] },
  { on: '.aim', box: 'i', side: 'below', along: .5, wide: 46, fold: { svg: '' }, style: ['transform'], runs: true, css: [['.aim>i', ['width', 'height', 'border-radius', 'background']]] },
]
const LETTER = { side: 'below', along: 1, wide: 46, fold: { '.answers': '' }, css: [['.letters li', ['display', 'padding', 'border-radius', 'background']]] }
/** A page that one sees on a screen of the game. */
const SHOWN = { wide: 46, fold: { '.map': '', '.faces': '', '.friend': 'h3', '.word': '', '.news': '', footer: 'b' } }
const near = (f, wide) => { const doc = f.contentDocument; return [[['', '<'], ['b', 'iframe'], ['', ' src='], ['q', `"…/${f.src.split('/').pop().split('?')[0]}"`], ['', '>']], [['', '  #document']], ...[...doc?.body?.children ?? []].filter(n => n.localName !== 'script').flatMap(n => html(n, { ...SHOWN, wide }, 2)), [['', '</'], ['b', 'iframe'], ['', '>']]] }

/** One tag of a drawing, with these attributes: what is too long for the line is cut. */
const tag = (n, names, depth, wide, end = '>') => {
  const l = [['', '  '.repeat(depth) + '<'], ['b', n.localName]]; let used = depth * 2 + 1 + n.localName.length + end.length
  for (const a of names) { let v = n.getAttribute(a); if (v === null) continue; if (a === 'transform') v = v.replace(/^.+\) (?=\w+\()/, '… '); const room = max(5, wide - used - a.length - 4); if (v.length > room) v = v.slice(0, room - 1) + '…'; used += a.length + 4 + v.length + 2 * (a === 'fill'); l.push(['', ` ${a}=`], ...(a === 'fill' ? [['i', v]] : []), ['q', `"${v}"`]) }
  return [...l, ['', end]]
}
/** A frog: her body, her head that turns, her eye, her scarf. The other parts are only told of (…). */
const frog = (svg, wide) => {
  const all = svg.firstElementChild, head = [...all.children].find(n => n.localName === 'g' && n.hasAttribute('transform')); if (!head) return []; const eye = [...head.children].filter(n => n.localName === 'g')[1], more = depth => [['', '  '.repeat(depth) + '…']], shut = (n, d) => [['', '  '.repeat(d) + '</'], ['b', n.localName], ['', '>']]
  return [tag(svg, [], 0, wide), more(1), tag(head.previousElementSibling, ['fill', 'd'], 1, wide), tag(head, ['transform'], 1, wide), more(2), tag(eye.previousElementSibling, ['fill', 'd'], 2, wide), tag(eye, [], 2, wide), tag(eye.firstElementChild, ['r', 'fill'], 3, wide), tag(eye.lastElementChild, ['transform'], 3, wide, '>…</g>'), shut(eye, 2), more(2), shut(head, 1), tag(head.nextElementSibling, ['fill', 'd'], 1, wide), more(1), shut(svg, 0)]
}

/** `e`: the interface one plays with; `stand`: what lies on the world and does not lean with the interface; `words`: [the button, what it does]; `seat()`, `phone()`: the screens, once they are there;
 *  `turn(v)`: the names come or go, and with them the pointer; `back()`: the game has the keys again. */
export const codes = ({ e, stand, world, words, seat, phone, turn, back }) => {
  const layer = up => { const d = document.createElement('div'); d.className = 'codes'; d.innerHTML = '<i class="ring" hidden></i>'; up.append(d); return d }, there = layer(stand), here = layer(e)
  here.insertAdjacentHTML('beforeend', '<div class="card" hidden><pre></pre><pre></pre></div>'); e.insertAdjacentHTML('beforeend', `<button type="button" class="code" aria-pressed="false" aria-label="${words[1]}"><kbd>C</kbd><span>${words[0]}</span></button>`)
  const button = e.querySelector('.code'), card = here.querySelector('.card'), [first, second] = card.children, tell = reader(first), bits = new Map, ask = {}
  let on = false, open = null, over = null, count = 0, letter = 0, W = 1, H = 1, lines = 0, lost = 0
  sheet().then(s => { if (s) ask.hud = rules(s, false) }); const page = () => ask.wait ??= fetch(new URL(PAGE, import.meta.url)).then(r => r.ok ? r.text() : '').then(s => { ask.page = rules(s.replace(/\s*\{/g, '{'), false) }).catch(() => {})

  const add = (key, name, how) => {
    const b = document.createElement('button'), v = { key, b, how, box: null, at: null, out: true }; b.type = 'button'; b.className = 'bit off'; b.textContent = name; b.setAttribute('aria-expanded', 'false'); (how.world ? there : here).append(b); bits.set(key, v)
    b.addEventListener('click', ev => { press(v); if (ev.detail) back() }); b.addEventListener('pointerenter', () => { over = v }); b.addEventListener('pointerleave', () => { if (over === v) over = null }); return v
  }
  const drop = v => { if (over === v) over = null; if (open === v) fold(); v.b.remove(); bits.delete(v.key) }

  // ---- what there is to name, a few times a second
  const seen = n => { const s = getComputedStyle(n); return s.visibility === 'visible' && +s.opacity > .5 && s.display !== 'none' }
  /** Is there ground between the eye and that place? */
  const hidden = p => { const a = world.eye, d = p.map((v, i) => v - a[i]), far = Math.hypot(...d), { high } = world.world; for (let t = .8; high && t < far - 1.1; t += .45) { const k = t / far; if (high(Math.floor(a[0] + d[0] * k), Math.floor(a[2] + d[2] * k)) > a[1] + d[1] * k) return true } return false }
  const find = () => {
    const now = new Set, keep = (key, name, how) => { now.add(key); return bits.get(key) ?? add(key, name, how) }, used = phone()?.out ? phone() : seat()?.all.find(v => v.on)
    for (const how of HUD) { const n = e.querySelector(how.on); if (n && seen(n)) keep(how.on, how.name ?? how.on, { ...how, of: n }) }
    for (const n of e.querySelectorAll('.letters li:not(.gone)')) keep(n, '.' + n.classList[0], { ...LETTER, of: n })
    if (used) keep(used, 'iframe', { world: true, used, side: 'above', wide: 46, page: used.frame })
    else {
      for (const f of world.picture.cast.all) if (f.foot && f.far < 34) keep(f, 'svg', { world: true, frog: f, side: 'above', along: .5, wide: 50, runs: true })
      for (const v of seat()?.all ?? []) keep(v, 'iframe', { world: true, screen: v, side: 'above', along: .5, wide: 46, page: v.frame })
    }
    for (const v of [...bits.values()]) if (!now.has(v.key) || (v.how.world && !!v.how.used !== !!used)) drop(v)
  }

  // ---- where it is in the picture: [left, top, width, height], or null
  const where = (v, k, from) => {
    const { how } = v, on = p => { const q = world.spot(p); return q && [q[0] * W, q[1] * H] }
    if (how.frog) { const { foot, side } = how.frog, a = on(foot), b = a && on([foot[0], foot[1] + 1.75, foot[2]]); if (!b || hidden([foot[0], foot[1] + 1.2, foot[2]])) return null; const h = a[1] - b[1], m = h / 1.75; return h < 34 ? null : [a[0] + m * (side > 0 ? -.55 : -1.2), b[1], m * 1.75, h] }
    if (how.screen) {
      const { at: { o, X, Y, Z }, half } = how.screen, d = world.eye.map((c, i) => c - o[i]); if (Math.hypot(...d) > 13 || d[0] * Z[0] + d[1] * Z[1] + d[2] * Z[2] < .4 || hidden(o.map((c, i) => c + Y[i] * half[1]))) return null
      const all = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([i, j]) => on(o.map((c, n) => c + X[n] * half[0] * i + Y[n] * half[1] * j))); if (all.some(p => !p)) return null; const x = all.map(p => p[0]), y = all.map(p => p[1]), l = min(...x), t = min(...y); return [l, t, max(...x) - l, max(...y) - t]
    }
    const n = how.used ? how.used.frame : how.box ? how.of.querySelector(how.box) : how.of, r = n.getBoundingClientRect(); return r.width ? [(r.left - from.left) * k, (r.top - from.top) * k, r.width * k, r.height * k] : null
  }
  const G = 5, meet = (a, b) => max(0, min(a[0] + a[2], b[0] + b[2]) - max(a[0], b[0])) * max(0, min(a[1] + a[3], b[1] + b[3]) - max(a[1], b[1]))
  const place = () => {
    const from = e.getBoundingClientRect(), k = e.offsetWidth / (from.width || 1), still = stand.getBoundingClientRect(), all = [...bits.values()], put = []
    for (const v of all) { v.box = where(v, k, v.how.world ? still : from); v.size ??= [v.b.offsetWidth, v.b.offsetHeight] }
    // (the interface first, then what is near in the world: a name that would lie on another, or out of the picture, waits)
    all.sort((a, b) => !!a.how.world - !!b.how.world || (a.how.frog?.far ?? 0) - (b.how.frog?.far ?? 0)); const pieces = all.filter(v => v.box && !v.how.world).map(v => v.box)
    for (const v of all) {
      const { box, size: [w, h], how } = v; let at = null; const free = c => c[0] > 4 && c[1] > 4 && c[0] + w < W - 4 && c[1] + h < H - 4 && !put.some(p => meet(p, c)) && !(how.world && pieces.some(p => meet(p, c)))
      if (box) { const [x, y, a, b] = box; at = [[x + (a - w) * (how.along ?? 0), how.side === 'below' ? y + b + G : y - h - G], ...(how.used ? [[x - w - G, y + b * .3], [x + a + G, y + b * .3], [x + 14, y + 10]] : [])].map(c => [...c, w, h]).find(free) ?? null }
      const out = !at; if (at) put.push(v.at = at)
      if (v.out !== out) { v.out = out; v.b.classList.toggle('off', out); v.b.tabIndex = out ? -1 : 0 } if (!out) v.b.style.transform = `translate(${at[0].toFixed(1)}px,${at[1].toFixed(1)}px)`
    }
    const lit = over && !over.out ? over : open; for (const d of [there, here]) { const r = d.firstElementChild, mine = !!lit?.box && !lit.out && (lit.how.world ? there : here) === d; if (r.hidden === mine) r.hidden = !mine; if (mine) { const [x, y, w, h] = lit.box; r.style.transform = `translate(${(x - G).toFixed(1)}px,${(y - G).toFixed(1)}px)`; r.style.width = (w + 2 * G).toFixed(1) + 'px'; r.style.height = (h + 2 * G).toFixed(1) + 'px' } }
  }

  // ---- the lines
  const spans = (pre, list) => { pre.innerHTML = list.map(l => `<span>${l.map(n => written(n)).join('')}</span>`).join('') }
  const said = ({ how }) => how.frog ? frog(how.frog.svg, how.wide) : how.page ? near(how.page, how.wide) : html(how.of, how)
  /** Beside the piece, on the side where it hides the least of it, and of the others; there it stays, so that one can read. */
  const lay = () => {
    const { box, at, how } = open, l = min(box[0], at[0]), t = min(box[1], at[1]), r = max(box[0] + box[2], at[0] + at[2]), b = max(box[1] + box[3], at[1] + at[3]), w = card.offsetWidth, h = card.offsetHeight, x = l + (r - l - w) * (how.along ?? 0), ways = { below: [x, b + 8], above: [x, t - h - 8], right: [r + 14, t], left: [l - w - 14, t], rise: [r + 14, b - h], back: [l - w - 14, b - h], clear: [r + 14, clamp(t, 106, H - 132 - h)], free: [l - w - 14, clamp(t, 106, H - 132 - h)] } /* (the last two: between what lies along the top and the foot) */
    const others = [...bits.values()].filter(v => v !== open && v.box && !v.out); const best = (how.world ? ['clear', 'free', 'right', 'left', 'rise', 'back', 'below', 'above'] : [how.side, 'left', 'right', 'clear', 'free', 'rise', 'back', 'below', 'above']).map(n => { const c = [clamp(ways[n][0], 12, W - 12 - w), clamp(ways[n][1], 12, H - 12 - h)]; return [c, meet([...c, w, h], [l, t, r - l, b - t]) + others.reduce((n, v) => n + (v.how.world ? .1 : .4) * meet([...c, w, h], v.box) + 2 * meet([...c, w, h], v.at), 0)] }).reduce((a, c) => c[1] < a[1] * .8 - 1 ? c : a)[0]; card.style.left = best[0].toFixed(1) + 'px'; card.style.top = best[1].toFixed(1) + 'px'
  }
  const read = fresh => { const n = tell(said(open), fresh, !!open.how.runs); if (fresh || n !== lines) { lines = n; if (open.box) lay() } }
  const fold = () => { if (!open) return; open.b.setAttribute('aria-expanded', 'false'); open = null; card.hidden = true }
  const press = async v => {
    if (open === v) return fold(); fold(); if (v.how.page) await page(); if (!on || open || bits.get(v.key) !== v || !v.box || !v.at) return; open = v; lost = 0; v.b.setAttribute('aria-expanded', 'true')
    const list = v.how.frog ? [] : v.how.page ? ask.page ? css([['main', ['border-radius', 'background']], ['.lit .glass', ['fill']]], ask.page, 46) : [] : ask.hud ? css(v.how.css, ask.hud, 46) : []; spans(second, list); second.hidden = !list.length; card.hidden = false; read(true)
  }

  const self = {
    get on() { return on }, get open() { return !!open }, fold,
    set(v) { if (on === v) return; on = v; count = 0; for (const n of [e, stand]) n.classList.toggle('coded', v); button.setAttribute('aria-pressed', String(v)); if (!v) { fold(); over = null; for (const b of [...bits.values()]) drop(b); for (const d of [there, here]) d.firstElementChild.hidden = true } turn(v) },
    toggle() { self.set(!on) },
    /** A click in the world, there: on a frog or a screen it does what its name does. Answers whether it was for the code. */
    pick(x, y) { const v = [...bits.values()].filter(n => n.how.world && !n.how.used && n.box && !n.out).sort((a, b) => (a.how.frog?.far ?? 0) - (b.how.frog?.far ?? 0)).find(({ box: [l, t, w, h] }) => x > l && x < l + w && y > t && y < t + h); if (v) press(v); else if (open) fold(); else return false; return true },
    /** After each picture. */
    step(w, h, s) {
      if (!on) return; const big = clamp(13.4 * min(w / 980, h / 612), 13.4, 16); if (abs(big - letter) > .05) { letter = big; for (const d of [there, here]) d.style.setProperty('--letter', big.toFixed(2) + 'px'); for (const v of bits.values()) v.size = null } W = w; H = h
      if (count++ % 6 === 0) { find(); if (open) read(false) } place(); if (open) { lost = open.out ? lost + s : 0; if (lost > .8) fold() }
    },
  }
  button.addEventListener('click', ev => { self.toggle(); if (ev.detail) back() }); return self
}

// The page that turns like a 3D model.
//
//   import { tilt } from '../tilt/tilt.js'
//   const model = tilt(document.querySelector('main'), { mode: 'scroll' })   // 'arrive' | 'scroll' | 'hand' | 'off'
//   model.set({ mode, strength }); model.turn(rx, ry, spread); model.rest()
//
// How it works. The page itself turns, not a copy of it: `main` and what is beside it (header, footer) take one same rigid
// transform. What stands on the page is not moved in 3D. A flat thing above the sheet, seen from the eye, is the same thing
// made larger about the foot of the eye on the sheet: each raised element only gets a `translate` and a `scale`, exact to the
// pixel, and none of its parents has to be `preserve-3d`. So sections that cut what goes past them, canvases, frames and
// fixed bars live on. The sides under it are real boards, seen through one CSS `perspective`.
//
// Three moments: `survey` reads the page, at rest; `raise` writes what is in view, a few milliseconds a frame; `draw` sets a
// few numbers and reads nothing. At rest all of it is taken off.

const { sin, cos, min, max, abs, hypot, atan2, atanh, tanh, round, ceil, exp, sign, PI } = Math
const RAD = PI / 180, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, n2 = v => +v.toFixed(2)
/** From 0 to 1, leaving with a speed `v`, landing with none. */
const ease = (t, v = 0) => (t = clamp(t, 0, 1), v * t + (10 - 6 * v) * t ** 3 + (8 * v - 15) * t ** 4 + (6 - 3 * v) * t ** 5)
const nextFrame = window.requestAnimationFrame.bind(window), noFrame = window.cancelAnimationFrame.bind(window)
const idle = window.requestIdleCallback?.bind(window) ?? (f => setTimeout(f, 60)), wait = ms => new Promise(ok => setTimeout(ok, ms))

// ---- What each kind of thing is worth: its height on the sheet, and on another thing (px)
const HEIGHT = { window: [34, 10], picture: [26, 10], button: [18, 9], title: [13, 5], text: [6, 4], rider: [.5, .5] }
const SHEET = 30, BAR = 46, GLASS = 9 // how thick the sheet is; how high a bar floats, and how thick it is
// Safari sorts what is turned by depth, even between things that are not in one 3D scene. So each layer is also set apart in
// depth, after the perspective: it does not show, and nothing goes through anything else.
const DEEP = { space: -9e4, sheet: -2, fall: 1, plate: 2, bar: 3, veil: 9e4, dark: 95e3, apart: 99e3 }

const PICTURE = 'img,video,canvas,svg,iframe,picture,object'
const CONTROL = 'button,input,select,textarea,summary,a,[role=button],[role=tab],[role=switch],[role=radio],[role=slider],[role=spinbutton]'
const DRAWN = 'input:is([type=range],[type=checkbox],[type=radio]),progress,meter' // (the browser draws them: their background is not seen)
const LINES = 'p,li,dt,dd,blockquote,pre,figcaption,label,th,td', MUTE = /^(SCRIPT|STYLE|TEMPLATE|LINK|NOSCRIPT|TILT-.*)$/
const PAPER = 'background-color background-image background-size background-position background-repeat background-origin'.split(' '), BARE = { 'background-color': 'transparent', 'background-image': 'none' }
const FONT = ('font-family font-size font-weight font-style font-stretch font-feature-settings font-variant-numeric letter-spacing word-spacing line-height text-align text-indent '
  + 'text-transform text-wrap white-space padding-top padding-right padding-bottom padding-left box-sizing width height direction word-break overflow-wrap hyphens').split(' ')
const KID = [...FONT, ...'display position top right bottom left margin-top margin-right margin-bottom margin-left vertical-align transform'.split(' ')]
/** How an element inside a title looks: its slices are no longer where the page's rules find it. */
function dress(c) {
  if (c.tagName === 'BR') return null; const s = getComputedStyle(c)
  return { ink: read(s.color), font: KID.map(p => `${p}:${s.getPropertyValue(p)}`).join(';') + ';background:none;box-shadow:none;animation:none;transition:none' + (c.getBoundingClientRect().width < 2 ? ';display:none' : c.matches(PICTURE) ? ';visibility:hidden' : '') }
}

// ---- Colours
const COLOUR = /(?:rgba?|color|oklab|oklch|lab|lch)\([^)]+\)/g, known = new Map(); let dab = null
/** Red, green, blue, and how much it covers. `color-mix()` and the newer ways of writing a colour are painted once, to see what they are. */
function read(c) {
  if (known.has(c)) return known.get(c); let v = null; const m = /^rgba?\(([^)]+)\)/.exec(c)
  if (m) { v = m[1].split(/[ ,/]+/).filter(Boolean).map(Number); v[3] ??= 1 } else if (/\(/.test(c)) { dab ??= new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true }); dab.clearRect(0, 0, 1, 1); dab.fillStyle = c; dab.fillRect(0, 0, 1, 1); v = [...dab.getImageData(0, 0, 1, 1).data]; v[3] /= 255 }
  known.set(c, v); return v
}
const blend = (a, b, t) => [0, 1, 2].map(i => mix(a[i], b[i], t)), light = c => c[0] * .3 + c[1] * .59 + c[2] * .11
const css = (c, k = 1) => `rgb(${c.slice(0, 3).map(v => round(clamp(v * k, 0, 255))).join()})`
/** The colour a box is painted in, a gradient's taken together, seen over `ground`; nothing when it is hardly painted. */
function paint(st, ground = [0, 0, 0], least = .3) {
  const flat = read(st.backgroundColor); if (flat && flat[3] > least) return blend(ground, flat, flat[3])
  const all = (st.backgroundImage.match(COLOUR) || []).map(read).filter(c => c[3] > least)
  return all.length ? [0, 1, 2].map(i => all.reduce((s, c) => s + mix(ground[i], c[i], c[3]), 0) / all.length) : null
}
/** Does a picture fill its background? A small one that is not repeated is only an icon. */
const covered = st => /url\(/.test(st.backgroundImage) && (/cover|contain|100%/.test(st.backgroundSize) || /(^|[ ,])(repeat|round|space)/.test(st.backgroundRepeat))
/** What goes round a box and gives its sides their colour: a border, or a ring made of shadow (`0 0 0 7px`), which also makes the box larger. */
function frameOf(st) {
  let ring = null; for (const [, c, px] of st.boxShadow.matchAll(/(\w+\([^)]+\)) 0px 0px 0px ([\d.]+)px(?! inset)/g)) if (+px > (ring?.out ?? 1.4) && read(c)[3] > .6) ring = { colour: read(c), out: +px }
  const edge = read(st.borderLeftColor); return ring ?? (parseFloat(st.borderLeftWidth) >= 2 && edge?.[3] > .6 ? { colour: edge, out: 0 } : null)
}
// At night the edge of a dark thing has no darker side: it catches the light of the sky. And every edge has a thin line of it.
const WET = [72, 142, 152], SKY = [96, 160, 172], GLINT = [216, 238, 240]
/** By day, on a light ground, what is in the shade is not black: the light comes from everywhere. */
const day = (k, by) => by ? 1 - (1 - k) * .5 : k
const sideOf = c => light(c) < 64 ? blend(c, SKY, .4) : c, glint = c => blend(c, GLINT, light(c) < 64 ? .42 : .5)

// ---- Elements
const make = (name, style) => { const e = document.createElement('tilt-' + name); e.style.cssText = 'display:block;position:absolute;left:0;top:0;pointer-events:none;' + style; return e }
const shell = (name, style) => { const e = make(name, style); e.setAttribute('aria-hidden', 'true'); return e }
/** Sets styles, and gives back what takes them off. An element may wear several sets, taken off in any order: its own styles come back with the last. */
const worn = new WeakMap()
function wear(n, styles) {
  const w = worn.get(n) || worn.set(n, { own: {}, sets: [] }).get(n); w.sets.push(styles)
  for (const p in styles) { w.own[p] ??= [n.style.getPropertyValue(p), n.style.getPropertyPriority(p)]; n.style.setProperty(p, styles[p], 'important') }
  return () => {
    w.sets.splice(w.sets.indexOf(styles), 1)
    for (const p in styles) { const other = w.sets.findLast(s => p in s), [v, i] = other ? [other[p], 'important'] : w.own[p]; if (!other) delete w.own[p]; v ? n.style.setProperty(p, v, i) : n.style.removeProperty(p) }
    if (!w.sets.length) { worn.delete(n); if (!n.getAttribute('style')) n.removeAttribute('style') }
  }
}

// What is built for an element is put after its children. The page's rules that count children from the end are told once not to
// count it; at rest they mean what they meant.
const told = new WeakSet()
function tell(sheet) {
  if (!sheet || told.has(sheet)) return; told.add(sheet)
  const each = rules => {
    for (const r of rules) {
      if (r.styleSheet) tell(r.styleSheet); else if (r.cssRules?.length) each(r.cssRules)
      if (/:(last|only|nth-last)-child/.test(r.selectorText)) r.selectorText = r.selectorText.replace(/:only-child/g, ':where(:first-child):last-child').replace(/:last-child/g, ':nth-last-child(1)')
        .replace(/:nth-last-child\(([^()]*)\)/g, (as, n) => / of /.test(n) ? as : `:nth-last-child(${n} of :not(:where(tilt-under)))`)
    }
  }
  try { each(sheet.cssRules) } catch {} // (a sheet from another site cannot be read)
}

export function tilt(root, options = {}) {
  const html = document.documentElement, body = document.body, still = matchMedia('(prefers-reduced-motion: reduce)')
  const here = { x: scrollX, y: scrollY, w: innerWidth, h: innerHeight } // where the window is on the page: read in events, never in a frame
  let mode = '', strength = .6, eye = 2400, night = null
  let plan = null, draft = null, built = null // what was read of the page, what is being read, what is built
  let tight = false // the page was laid out otherwise because of what is built: then what cuts is left as it is
  let stale = 2, bars = false // since it was read: 1, something has changed; 2, the page was laid out again and the plan is worth nothing. And whether a bar has changed

  // ==== The survey: what stands on the page, how high, of what colour =================================================
  const set = (...values) => values.some(v => v && v !== 'none' && v !== 'normal')
  const forms = (st, item) => st.position === 'fixed' || st.position === 'sticky' || (st.zIndex !== 'auto' && (st.position !== 'static' || item)) || +st.opacity < 1 || st.transform !== 'none'
    || set(st.translate, st.rotate, st.scale, st.perspective, st.maskImage || st.webkitMaskImage, st.containerType) || st.transformStyle === 'preserve-3d' || st.filter !== 'none' || (st.backdropFilter || 'none') !== 'none' || st.clipPath !== 'none' || st.isolation === 'isolate' || st.mixBlendMode !== 'normal'
    || /transform|opacity|filter/.test(st.willChange) || /paint|layout|strict|content/.test(st.contain)
  const speaks = n => { for (const c of n.childNodes) if (c.nodeType === 3 && c.data.trim()) return true; return false }
  const LOOSE = CSS.supports('overflow-clip-margin', '1px')
  /** Does it stay in the window while the page scrolls: fixed, or sticky and now against its edge? */
  const sticks = (st, b) => st.position === 'fixed' || (st.position === 'sticky' && (abs(b.top - parseFloat(st.top)) < 1.5 || abs(here.h - b.bottom - parseFloat(st.bottom)) < 1.5))
  /** Is it in the window, or not far from it? */
  const near = t => { if (t.part.fixed) return true; const y = t.y + gone(t.pin); return y < here.y + here.h * 1.5 && y + t.h > here.y - here.h * .5 }
  /** How far such a thing, inside the page, has gone along the page since it was read (px). */
  const gone = pin => pin ? pin.moved + (pin.held ? here.y - pin.from : 0) : 0

  /** Reads the page for so many milliseconds, going on from where it was. The last plan serves until the new one is whole. True when there is one. */
  function survey(ms = 1e9) {
    const until = performance.now() + ms; if (stale > 1) plan = draft = null; if (!draft && (stale || !plan)) chart()
    if (draft) { for (const p of draft.parts) if (!p.fixed) { p.dx = scrollX; p.dy = scrollY } while (draft.todo.length && performance.now() < until) look(draft, ...draft.todo.pop()); if (!draft.todo.length) { plan = draft; draft = null } }
    if (plan && bars) again(); return !!plan
  }
  let stirred = 0; const raised = new WeakMap(), grown = new Set(), sizes = new ResizeObserver(list => {
    for (const e of list) {
      const { inlineSize: w, blockSize: h } = e.borderBoxSize[0], t = raised.get(e.target); for (const p of plan?.parts ?? []) if (p.node === e.target) p.tall = h
      if (built && (t?.up || t?.lost) && abs(w - t.size[0]) + abs(h - t.size[1]) > 3) { grown.add(t); stirred = performance.now(); wake() } // (its sides no longer fit)
    }
  })
  /** Reads the bars again, and only them. */
  function again() { bars = false; plan.nodes = null; for (const all of ['things', 'clips']) plan[all] = plan[all].filter(t => !t.part.bar); for (const p of plan.parts) if (p.bar) measure(plan, p); while (plan.todo.length) look(plan, ...plan.todo.pop()) }
  /** Begins a new reading. The parts are `root`, and all that is beside it up to the body. */
  function chart() {
    for (const s of [...document.styleSheets, ...document.adoptedStyleSheets]) tell(s)
    stale = 0; bars = false; draft = { parts: [], apart: [], things: [], left: new Set(), clips: [], pins: [], joints: [], todo: [], W: html.clientWidth, H: html.scrollHeight, paper: paint(getComputedStyle(body)) || paint(getComputedStyle(html)) || [255, 255, 255] }
    for (let a = root; a !== body; a = a.parentElement) for (const node of a.parentElement.children) {
      if ((node !== root && node.contains(root)) || MUTE.test(node.tagName) || !node.getClientRects().length) continue
      if (node.dataset.depth === 'none') { if (getComputedStyle(node).translate === 'none') draft.apart.push(node); continue }
      const part = { node }; draft.parts.push(part); measure(draft, part)
      if (!part.bar) for (const c of node.children) draft.joints.push(c.getBoundingClientRect().top + scrollY)
    }
  }
  /** A stacking context: what is raised in it has its sides there. `m` leads from its own px to those of the page. */
  const context = (node, m, z, part, on, pin, alone) => ({ node, m, back: m.inverse(), x: m.e, y: m.f, k: hypot(m.a, m.b), z, part, on, pin, alone })
  function measure(into, part) {
    const { node } = part, st = getComputedStyle(node), b = node.getBoundingClientRect(), fixed = sticks(st, b), dx = fixed ? 0 : scrollX, dy = fixed ? 0 : scrollY, colour = paint(st, into.paper)
    // a bar floats above the page as a plate of glass; at the top of the page, when it is only words, it stays near the sheet
    const z = !fixed ? 0 : colour || (scrollY > b.height && b.width > into.W * .6) ? clamp(into.W * .05, 18, BAR) : 8
    if (fixed) sizes.observe(node)
    Object.assign(part, { fixed, bar: fixed || st.position === 'sticky', tall: b.height, z, dx, dy, x: b.left + dx, y: b.top + dy, w: b.width, h: b.height, colour, layer: +st.zIndex || 1, tone: colour || into.paper, paper: !fixed && colour ? PAPER.map(p => `${p}:${st.getPropertyValue(p)}`).join(';') : '' })
    const inner = new DOMMatrix().translate(part.x + node.clientLeft, part.y + node.clientTop), next = { part, stack: context(node, inner, z, part, []), floor: { ...part, w: fixed ? b.width : into.W, ground: true }, clip: null, tone: part.tone, item: /flex|grid/.test(st.display), inside: false, scrolls: /auto|scroll|hidden/.test(st.overflowX + st.overflowY), pin: null }
    cut(into, node, st, part, next, inner, true); part.stack = next.stack; later(into, node, next)
  }
  /** What an element hides of what is in it. A section is let loose while it turns; in a box that scrolls or cuts, things stand less high near its edge, and have their sides in it. */
  function cut(into, n, st, { x, y, w, h }, next, inner, whole, alone) {
    const openX = st.overflowX === 'visible', openY = st.overflowY === 'visible', open = openX || openY; if (openX && openY) return
    const over = n.scrollHeight - n.clientHeight, more = !openY && over >= 40, { z, part, on, pin } = next.stack, hid = /hidden|auto|scroll/.test(st.overflowX + st.overflowY)
    if (LOOSE && whole && !/inline/.test(st.display) && !n.scrollLeft && !n.scrollTop && n.scrollWidth - n.clientWidth < 40 && !(more && /auto|scroll/.test(st.overflowY)) && !parseFloat(st.borderTopLeftRadius)) {
      // (`hidden` made it a block of its own, that may be smaller than what it holds, and where sticky things stay: `clip` does not)
      const least = hid ? Object.fromEntries([['min-width', st.minWidth], ['min-height', st.minHeight]].filter(([, v]) => v === 'auto').map(([p]) => [p, '0'])) : {}
      into.clips.push(next.loose = { n, part, y, h, hid, outer: next.loose, keep: false, styles: { overflow: 'clip', 'overflow-clip-margin': `${open ? max(400, over + 60) : more ? 24 : 140}px`, ...(hid && st.display === 'block' ? { display: 'flow-root' } : {}), ...least } })
      if (more) next.clip = { x, y, w, h, z: next.floor.z, give: 24 }; return // (something is really cut at its foot: only a little)
    }
    next.clip = { x: openX ? x - 1e6 : x, y: openY ? y - 1e6 : y, w: openX ? w + 2e6 : w, h: openY ? h + 2e6 : h, z: next.floor.z, give: 0 }
    next.stack = context(n, inner.translate(-n.scrollLeft, -n.scrollTop), z, part, on, pin, alone) // (it scrolls with what is in it)
  }
  const later = (into, n, at) => { for (let c = n.lastElementChild; c; c = c.previousElementSibling) into.todo.push([c, at]) } // (the last one first: they are taken from the end)

  /** What fills a box from the inside, and gives it its colour. */
  function cover(n, b, tone, cuts, deep = 3) {
    for (const c of n.children) {
      const r = c.getBoundingClientRect(), more = [b.left - r.left, b.top - r.top, r.right - b.right, r.bottom - b.bottom]; if (more.some(v => v < -1.5 || (v > 1.5 && !cuts))) continue
      const st = getComputedStyle(c); if (st.transformStyle === 'preserve-3d') continue // (a scene stands by itself)
      const got = c.matches(PICTURE) || paint(st, tone) ? c : deep && cover(c, b, tone, cuts, deep - 1); if (got) return got
    }
    return null
  }
  /** Reads one element: what it is, how high it stands, and what its children stand on. */
  function look(into, n, at) {
    const want = n.dataset?.depth; if (want === 'none' || MUTE.test(n.tagName) || n.checkVisibility?.() === false) return // (a closed menu has a box, and is not drawn)
    const st = getComputedStyle(n); if (st.display === 'none' || +st.opacity === 0) return
    const mute = st.visibility === 'hidden' || (n.getAttribute('aria-hidden') === 'true' && want === undefined) // (decoration, or not seen for now: it does not stand by itself, but goes with what it is laid on)
    const { part, stack, floor, clip } = at, k = stack.k, b = n.getBoundingClientRect(), x = b.left + part.dx, y = b.top + part.dy, w = b.width, h = b.height
    // what moves it by CSS: `translate`, `rotate` and `scale` (`pre`), then `transform`. What already stands in 3D is left as it is
    const own = st.transform === 'none' ? null : new DOMMatrix(st.transform), put = [st.translate, st.rotate, st.scale].map(v => v && v !== 'none' ? v : ''), moved = own || put.some(Boolean)
    const scene = st.transformStyle === 'preserve-3d'; if ((own && !own.is2D) || / .* |[xyz]/.test(put[1])) return into.left.add(n)
    const pre = put.some(Boolean) ? new DOMMatrix() : null, [sx, sy = sx] = put[2] ? put[2].split(' ').map(Number) : [1]
    if (pre) { const [tx = '0', ty = '0'] = put[0].split(' '), px = (v, size) => parseFloat(v || 0) * (/%$/.test(v) ? (size || 0) / 100 : 1); pre.translateSelf(px(tx, n.offsetWidth), px(ty, n.offsetHeight)).rotateSelf(parseFloat(put[1]) || 0).scaleSelf(sx, sy) }
    const M = pre ? own ? pre.multiply(own) : pre : own || new DOMMatrix(), a = moved ? hypot(M.a, M.b) || 1 : 1, turned = abs(M.b) > 1e-4 || abs(stack.m.b) > 1e-4

    const placed = st.position === 'absolute' || st.position === 'fixed', picture = n.matches(PICTURE), dyed = n.matches(DRAWN) && st.appearance !== 'none' ? null : paint(st, at.tone, n.matches(CONTROL) ? .05 : .3)
    // (a box that has just the colour of what it stands on, and no edge, is not seen from the front: it is no box)
    const bare = dyed && st.backgroundImage === 'none' && st.boxShadow === 'none' && !parseFloat(st.borderTopWidth) && hypot(...dyed.map((v, i) => v - at.tone[i])) < 4 ? null : dyed
    // a layer that only holds a box as large as itself, or a box that shows nothing but what fills it, is that box: raised in its place, it has its sides under its neighbours, not over them
    const cuts = !picture && (st.overflowX !== 'visible' || st.overflowY !== 'visible'), skin = !bare && !picture && w && h && (cuts || forms(st, at.item)) ? cover(n, b, at.tone, cuts) : null
    if (scene && ((!skin && !bare) || n.getAnimations().length)) return into.left.add(n) // (a scene in 3D, flat for now, is one block with what fills it; opening, or with nothing that fills it, it is left as it is)
    const face = skin ? getComputedStyle(skin) : st, shows = skin ?? n, colour = bare || (skin && paint(face, at.tone))
    const framed = !colour && ['Top', 'Right', 'Left'].every(s => parseFloat(st[`border${s}Width`]) > 0) && (read(st.borderTopColor) || [])[3] > .3
    const wide = w >= .95 * floor.w, full = wide && (floor.ground || h >= .92 * floor.h), faint = +st.opacity < .4 || /blur/.test(st.filter)
    // what it is
    let kind = ''
    if (mute || !w || !h || faint || st.display === 'inline' || st.display === 'contents' || +st.zIndex < 0) kind = ''
    else if (shows.matches(PICTURE)) kind = w < 36 || h < 36 || full ? '' : shows.matches('svg,canvas') && !colour ? (at.inside ? '' : 'text') : 'picture' // (a drawing on nothing has no sides)
    else if (colour || framed) kind = full ? '' : n.matches(CONTROL) || (h < 60 && speaks(n)) ? 'button' : 'window'
    else if (at.inside) kind = ''
    else if (/^H[1-6]$/.test(n.tagName)) kind = 'title'
    else if (n.matches(CONTROL) || speaks(n) || (n.matches(LINES) && !n.firstElementChild?.matches(CONTROL))) kind = 'text' // (a line that only holds a button is nothing)
    // what sticks to the window inside the page has to be carried along; a fixed thing would even lose its place (unless it already hangs from something of the page)
    const hangs = st.position === 'fixed' && !part.bar && !at.holds, pin = hangs || (st.position === 'sticky' && !part.bar && !at.scrolls) ? { n, page: y, moved: 0, from: 0, held: false, outer: at.pin } : at.pin
    if (st.position === 'sticky') for (let c = at.loose; c; c = c.outer) c.keep ||= c.hid
    if (pin !== at.pin) into.pins.push(pin); if (hangs && !kind && w && h) kind = full ? 'rider' : 'window'
    // what an animation of the page moves would leave its sides behind: it stands, and has none
    if (kind && st.animationName !== 'none' && n.getAnimations().some(a => a.effect?.getKeyframes().some(f => f.transform || f.translate || f.scale || f.rotate))) kind = 'text'
    // what is laid over a raised thing, without being in it, stands on it too
    const below = placed || at.item ? stack.on.findLast(t => x + w * .5 > t.x && x + w * .5 < t.x + t.w && y + h * .5 > t.y && y + h * .5 < t.y + t.h) : null
    const within = below && x > below.x - 8 && y > below.y - 8 && x + w < below.x + below.w + 8 && y + h < below.y + below.h + 8
    if (!kind && below && (within || (!mute && ((st.outlineStyle !== 'none' && parseFloat(st.outlineWidth) > 0) || !floor.ground)))) kind = 'rider'
    if (mute && !kind) return

    const next = { ...at, tone: colour || at.tone, moves: at.moves || moved, holds: at.holds || moved || st.filter !== 'none' || (st.backdropFilter || 'none') !== 'none' || st.perspective !== 'none' || /transform|perspective|filter/.test(st.willChange) || /paint|layout|strict|content/.test(st.contain), item: /flex|grid/.test(st.display), scrolls: at.scrolls || /auto|scroll|hidden/.test(st.overflowX + st.overflowY), pin }, raised = kind || want !== undefined
    let laid = null, inner = null
    if (raised || cuts || forms(st, at.item)) {
      // where it was laid, without what moves it, in the px of its stacking context: its middle is the one point its own transforms cannot hide
      const lw = turned ? n.offsetWidth || w / k / a : w / k / a, lh = turned ? n.offsetHeight || h / k / a : h / k / a, [o0, o1] = st.transformOrigin.split(' ').map(parseFloat)
      const c = stack.back.transformPoint({ x: x + w / 2, y: y + h / 2 }), qx = lw / 2 - o0, qy = lh / 2 - o1, ox = c.x - (M.a * qx + M.c * qy + M.e), oy = c.y - (M.b * qx + M.d * qy + M.f)
      laid = { x: ox - o0, y: oy - o1, w: lw, h: lh, ox, oy }
      inner = stack.m.translate(ox, oy).multiply(M).translate(n.clientLeft - o0, n.clientTop - o1)
    }
    if (raised) {
      kind ||= 'window'; const foot = below ? below.z : floor.z, size = parseFloat(st.fontSize), words = kind === 'text' || kind === 'title'
      let up = want ? parseFloat(want) : HEIGHT[kind][foot > part.z ? 1 : 0], trim = null
      if (!want) {
        if (kind === 'title') up = clamp(size * .15, 4, HEIGHT.title[0]); else if (!words) up = min(up, .45 * min(w, h))
        if (wide && !floor.ground && kind === 'window') up = min(up, 4) // (a band across a window is hardly higher than it)
        // near the edge that cuts it, a thing stands less high; what that edge already cuts is a solid cut there
        if (clip && kind !== 'rider') {
          const bare = words && (n.firstElementChild || getComputedStyle(n, '::before').content !== 'none') ? 0 : parseFloat(st.paddingLeft) * k, edges = words ? [x + bare - clip.x] : [y - clip.y, clip.x + clip.w - x - w, clip.y + clip.h - y - h, x - clip.x]
          up = min(up, max(words ? .01 : 2.5, (min(...edges.filter(v => v > -2)) + clip.give) / .55 - (foot - clip.z))); if (!words && st.clipPath === 'none' && edges.some(v => v <= -2)) trim = edges.map(v => v > -2 ? 0 : -v / k)
        }
      }
      const cut = trim ?? (/inset\(([^)]+)\)/.exec(st.clipPath)?.[1] || '0').split(' ').map(v => max(0, parseFloat(v))), [c0, c1 = c0, c2 = c0, c3 = c1] = cut
      const rim = cuts ? st : face, frame = colour || framed ? frameOf(face) : null, out = frame?.out ?? 0, page = stack.m.transformPoint({ x: laid.ox, y: laid.oy }), corner = stack.m.transformPoint(laid)
      const t = {
        n, at, kind, part, stack, pin, hangs: hangs && [corner.x - part.stack.x, corner.y - part.stack.y, laid.w, laid.h], from: 0, foot, z: foot + up, base: floor.z, x, y, w, h, solid: !!colour || kind === 'picture', glass: !!colour && !covered(face) && !(face.backgroundColor + face.backgroundImage).match(COLOUR).some(c => read(c)[3] > .98),
        ox: page.x, oy: page.y, lx: laid.ox, ly: laid.oy, pre, was: moved ? M : null, put, scale: [sx, sy], // the middle of its own transforms, on the page and in its context
        box: { // what its sides are built on: the ring round it with it, and without what is cut off
          x: laid.x + c3 - out, y: laid.y + c0 - out, w: laid.w - c1 - c3 + 2 * out, h: laid.h - c0 - c2 + 2 * out,
          r: [rim.borderTopLeftRadius, rim.borderTopRightRadius, rim.borderBottomRightRadius, rim.borderBottomLeftRadius].map((v, i) => { const r = trim?.[i] || trim?.[(i + 3) % 4] ? 0 : parseFloat(v) * (/%$/.test(v) ? laid.w / 100 : 1) || 0; return min(r && r + out, laid.w / 2 + out, laid.h / 2 + out) }),
        },
        trim: trim && `inset(${trim.map(v => v ? n2(v / a) + 'px' : '-60px').join(' ')})`,
        placed: st.position !== 'static' || at.item, front: +st.zIndex >= 1 || +st.zIndex < 0, step: below && !(+st.zIndex >= 1) ? below.step + 1 : 0, eases: /all|translate|scale/.test(st.transitionProperty) && /[1-9]/.test(st.transitionDuration),
        page: shows.tagName === 'IFRAME', colour: shows.dataset?.side ? shows.dataset.side.match(/\w\w/g).map(v => parseInt(v, 16)) : frame?.colour || colour || (kind === 'picture' ? [70, 96, 104] : null),
        ink: read(st.color), tone: at.tone, font: kind === 'title' ? FONT.map(p => `${p}:${st.getPropertyValue(p)}`).join(';') : '', kids: kind === 'title' && n.firstElementChild ? [...n.querySelectorAll('*')].map(dress) : null,
        moves: at.moves || moved, size: [laid.w, laid.h], scene,
      }
      into.things.push(t); stack.on.push(t)
      next.floor = { x, y, w, h, z: t.z }; next.stack = context(n, inner, t.z, part, [], pin); next.inside = at.inside || words || kind === 'button'
    } else if (forms(st, at.item)) next.stack = context(n, inner, stack.z, part, [], pin)
    if (cuts) cut(into, n, st, { x, y, w, h }, next, inner, !kind, st.position === 'static' ? { position: 'relative', isolation: 'isolate' } : { isolation: 'isolate' })
    if (!picture && !scene && !mute) later(into, n, next)
  }

  // ==== What is built: only what is in view, and only while it turns ==================================================
  /** The outline of a rounded box, clockwise. */
  function outline({ w, h, r }) {
    const P = [], corners = [[r[0], r[0], 180, r[0], -1, -1], [w - r[1], r[1], 270, r[1], 1, -1], [w - r[2], h - r[2], 0, r[2], 1, 1], [r[3], h - r[3], 90, r[3], -1, 1]]
    for (const [x, y, a, q, i, j] of corners) { const m = q < 2 ? 0 : q < 9 ? 2 : q < 18 ? 4 : 6; if (!m) P.push([x + i * q, y + j * q]); else for (let s = 0; s <= m; s++) { const t = (a + 90 * s / m) * RAD; P.push([x + q * cos(t), y + q * sin(t)]) } }
    return P
  }
  /** The sides of a box, one board an edge: a line of light along the face, lit from the top left, darker at the foot. `eyes`: how far left and right the eye may go; a side it cannot see is not made. */
  function boards(box, top, deep, colour, eyes = [-1e6, 1e6], by = false) {
    const P = outline(box), all = [], bright = glint(colour), line = clamp(deep * .1, .8, 3.5)
    P.forEach(([px, py], i) => {
      const [qx, qy] = P[(i + 1) % P.length], dx = qx - px, dy = qy - py, L = hypot(dx, dy); if (L < .4 || (abs(dx) < 1 && (eyes[dy > 0 ? 1 : 0] - box.x - px) * dy <= 0)) return
      const lit = day(.74 + .2 * dx / L - .12 * dy / L, by) // (its outward side is dy, -dx)
      all.push(make('side', `transform-origin:0 0;width:${n2(L + .6)}px;height:${n2(deep)}px;background:linear-gradient(${css(bright, lit * 1.1)} ${n2(line * .5)}px,${css(colour, lit)} ${n2(line * 1.6)}px,${css(colour, lit * day(.5, by))});`
        + `transform:translate3d(${n2(box.x + px)}px,${n2(box.y + py)}px,${n2(top)}px) rotateZ(${n2(atan2(dy, dx) / RAD)}deg) rotateX(-90deg)`))
    })
    return all
  }
  /** The same letters again, one slice of their thickness. `tint`: the colour of this slice, for letters of a colour. */
  function letters(t, style, tint) {
    const e = make('ink', `${t.font};${style};color:${tint(t.ink)}`); e.append(...t.n.cloneNode(true).childNodes)
    if (t.kids) e.querySelectorAll('*').forEach((c, i) => { const kid = t.kids[i]; c.removeAttribute('id'); if (kid) c.style.cssText = `${kid.font};color:${tint(kid.ink)}` }); return e
  }
  /** Where the sides and the shadows of a stacking context live: under its raised things. What stands on one of them, without being in it, has its own a step above. */
  function under(s, tone) {
    if (s.under) return s.under
    s.dusk = light(tone) < 64 ? .72 : .36; if (s.alone) built.undo.push(wear(s.node, s.alone))
    s.under = shell('under', 'width:0;height:0;min-width:0;min-height:0;margin:0;padding:0;border:0;z-index:' + (s.step ?? 0) + ';opacity:1;transform:none;translate:none;animation:none;transition:none'); s.shade = make('shade', 'width:0;height:0'); s.under.append(s.shade); s.node.append(s.under); built.stacks.push(s); return s.under
  }

  /** Pushed by the scroll, the page is seen for a moment and from nearly in front: fewer things stand, with fewer sides. */
  const brief = () => on('scroll') && !asked && !arrival, limit = () => round((brief() ? 56 : 150) * share)
  const place = () => { here.x = scrollX; here.y = scrollY } // (the event of the last scroll may still be on its way)
  function build(sure = false) {
    place(); for (const p of plan.parts) if (p.bar) { const b = p.node.getBoundingClientRect(); if (abs(b.top + (p.fixed ? 0 : here.y) - p.y) + abs(b.height - p.h) > 1) bars = true } if (bars) again()
    for (const p of plan.pins) { const b = p.n.getBoundingClientRect(); p.moved = b.top + here.y - p.page; p.from = here.y; p.held = sticks(getComputedStyle(p.n), b) }
    // a script may have moved a box, or made it larger, without a word to anyone: then the page is read again
    if (!sure && plan.things.some(t => {
      if (t.moves || !t.solid || !t.colour || !near(t)) return false; const b = t.n.getBoundingClientRect(), at = t.part.fixed ? { x: 0, y: 0 } : here
      return abs(b.left + at.x - t.x) + abs(b.top + at.y - t.y - gone(t.pin)) + abs(b.width - t.w) + abs(b.height - t.h) > 3
    })) { stale = max(stale, 1); draft = null; survey(); return build(true) }
    const { W, H, paper } = plan, dark = light(paper) < 64; eye = clamp(1.67 * max(W, here.h), 1400, 3000); night ??= pond()
    built = { undo: [], stacks: [], things: new Set(), queue: [], near: null, whole: false, fresh: true }
    built.space = shell('space', `position:fixed;inset:0;z-index:-2;overflow:hidden;background:#02070a;transform:translateZ(${DEEP.space}px)`); built.space.append(night)
    built.sheet = shell('sheet', `width:${W}px;height:${H}px;z-index:-1;transform-origin:0 0;transform-style:preserve-3d;will-change:transform;background:${css(paper)};box-shadow:0 0 0 1px ${dark ? '#8FD0D859' : '#ffffffd9'}`)
    edge()
    const R = ceil(hypot(W, here.h) / 2) + 20; built.veil = shell('veil', `position:fixed;left:${round(W / 2 - R)}px;top:${round(here.h / 2 - R)}px;width:${2 * R}px;height:${2 * R}px;z-index:2147483000;`
      + 'background:linear-gradient(90deg,#02080b,#02080bcc 11%,#02080b75 24%,#02080b30 37%,#02080b0b 47%,#02080b00 55%);opacity:0;will-change:transform,opacity')
    // a turned page is larger than itself: the body cuts it, so the window's scroll keeps its length
    const h = getComputedStyle(html), b = getComputedStyle(body), own = h.overflowX !== 'visible' || h.overflowY !== 'visible', y = own ? h.overflowY : b.overflowY, wide = html.scrollWidth > W + 1, tall = body.scrollHeight > body.offsetHeight + 1, o = body.getBoundingClientRect()
    built.sheet.style.left = -(o.left + here.x + body.clientLeft) + 'px'; built.sheet.style.top = -(o.top + here.y + body.clientTop) + 'px'
    built.undo.push(wear(body, { ...BARE, ...(tall ? {} : { 'overflow-x': o.width >= W - 1 ? 'clip' : 'visible', 'overflow-y': 'clip' }), ...(b.position === 'static' ? { position: 'relative' } : {}) }))
    if (!tall) built.undo.push(wear(html, { 'overflow-x': wide ? 'auto' : 'hidden', 'overflow-y': y === 'visible' ? 'auto' : y, 'overflow-anchor': 'none' }))
    body.append(built.space, built.sheet, built.veil); for (const n of plan.apart) built.undo.push(wear(n, { translate: `0 0 ${DEEP.apart}px` }))
    for (const p of plan.parts) { built.undo.push(wear(p.node, { 'transform-origin': '0 0', 'will-change': 'transform', transform: 'none' })); if (p.fixed && p.colour) glaze(p)
      // what a part is painted with goes on the sheet: it would hide what hangs over it from the part before
      if (p.paper) { built.sheet.append(make('floor', `left:${n2(p.x)}px;top:${n2(p.y)}px;width:${n2(p.w)}px;height:${n2(p.h)}px;transform:translateZ(.3px);${p.paper}`)); built.undo.push(wear(p.node, BARE)) }
    }
    gather(); lend(true)
  }
  /** The sheet, as long as the page, and its four sides. */
  function edge() {
    const { W, H, paper } = plan; for (const e of built.edge ?? []) e.remove(); built.sheet.style.height = H + 'px'
    built.sheet.prepend(...built.edge = boards({ x: 0, y: 0, w: W, h: H, r: [0, 0, 0, 0] }, 0, SHEET, light(paper) < 64 ? WET : paper))
  }
  /** Boxes that have another size, and what is in them, are read again and raised again: they, and nothing else. */
  function renew(list) {
    for (const p of plan.parts) if (!p.fixed) { p.dx = scrollX; p.dy = scrollY } plan.nodes = null; built.near = null
    for (const t of list) {
      if (t.pin || !(t.lost || plan.things.includes(t))) continue; const { on } = t.stack, i = on.indexOf(t), after = i < 0 ? [t] : on.splice(i), inside = new Set(plan.things.filter(o => t.n.contains(o.n)))
      for (const o of inside) if (o.up) lower(o); plan.things = plan.things.filter(o => !inside.has(o))
      if (t.n.isConnected) look(plan, t.n, t.at); while (plan.todo.length) look(plan, ...plan.todo.pop()); on.push(...after.slice(1)) // (in its place among its neighbours)
      if (!plan.things.some(o => o.n === t.n)) { t.lost = true; t.size = [t.n.offsetWidth, t.n.offsetHeight]; raised.set(t.n, t); sizes.observe(t.n); built.undo.push(() => sizes.unobserve(t.n)) } // (between two states it may show nothing: it is still watched)
    }
  }
  /** The page was laid out again under what stands: a part of it came later, a font. What has not moved stays; what has moved lies down until the page is read again. True when nothing had to. */
  function keep() {
    let all = true; built.old = true; lie(); if (html.scrollHeight !== plan.H) { plan.H = html.scrollHeight; edge() }
    for (const p of plan.parts) if (!p.fixed) { const b = p.node.getBoundingClientRect(); p.x = b.left + here.x; p.y = b.top + here.y }
    for (const t of built.things) {
      if (t.moves || t.pin) continue; const b = t.n.getBoundingClientRect(), at = t.part.fixed ? { x: 0, y: 0 } : here
      if (abs(b.left + at.x - t.x) + abs(b.top + at.y - t.y) + abs(b.width - t.w) + abs(b.height - t.h) > 2.5) { t.off = true; lower(t); all = false }
    }
    return all
  }
  /** A fixed bar is a plate of glass: it has edges, a little light on it, and its shadow falls on the page far below. */
  function glaze(p) {
    const at = `position:fixed;left:${p.x}px;top:${p.y}px;z-index:${p.layer - 1};transform-origin:0 0;`, size = `width:${p.w}px;height:${p.h}px;`, dark = light(p.colour) < 64
    p.fall = shell('fall', at + 'will-change:transform,opacity;opacity:0'); p.fall.append(make('cast', size + `top:-2000px;box-shadow:${n2(p.z * .3)}px ${n2(2000 + p.z * .75)}px ${n2(p.z * .9)}px #000`)); p.dusk = dark ? .62 : .26
    p.plate = shell('plate', at + 'transform-style:preserve-3d;will-change:transform'); p.plate.append(...boards({ x: 0, y: 0, w: p.w, h: p.h, r: [0, 0, 0, 0] }, 0, GLASS, dark ? WET : p.colour, undefined, light(plan.paper) > 128)); body.append(p.fall, p.plate)
    p.sheen = make('sheen', size + `left:${n2(p.x - p.stack.x)}px;top:${n2(p.y - p.stack.y)}px;opacity:0;` + (dark ? 'background:linear-gradient(100deg,#d8eef01f,#d8eef00d 45%,#d8eef01a);box-shadow:inset 0 1px #d8eef04d,inset 0 -1px #d8eef026' : 'box-shadow:inset 0 0 0 1px #00000014'))
    under(p.stack, p.tone).prepend(p.sheen)
  }
  /** A bar that changes its look while the page is turned (it often does as one scrolls): its plate changes with it. */
  function polish(p) {
    const colour = paint(getComputedStyle(p.node), plan.paper), h = p.tall; if (h === p.h && String(colour) === String(p.colour)) return
    for (const e of [p.plate, p.fall, p.sheen]) e?.remove(); p.plate = p.fall = p.sheen = null; Object.assign(p, { h, colour, tone: colour || plan.paper })
    if (colour) { glaze(p); for (const e of [p.plate, p.fall, p.sheen]) e.animate({ opacity: [0, e.style.opacity || 1] }, 140) }
  }
  /** What comes in view is queued, the largest first; what is far from it is taken down. */
  function gather() {
    const { y, h } = here, top = y - h * .5, bottom = y + h * 1.5, quick = brief(); if (built.near !== null && abs(built.near - y) < h * .16) return; built.near = y
    for (const t of built.things) if (!t.part.fixed) { const at = t.y + gone(t.pin); if (at > bottom + h * .5 || at + t.h < top - h * .5) lower(t) }
    if (!tight) for (const c of plan.clips) if (!c.off && !c.keep && (c.part.fixed || (c.y < bottom && c.y + c.h > top))) {
      c.off = true; const back = wear(c.n, c.styles); built.undo.push(() => { c.off = false; back() })
    }
    built.queue = plan.things.filter(t => !t.up && !t.off && t.n.isConnected && near(t) && !(quick && t.kind === 'text' && t.foot === t.stack.z)) // (in a push, words alone do not show that they stand)
      .sort((a, b) => b.w * b.h - a.w * a.h).slice(0, max(0, limit() - built.things.size))
  }
  /** Raises the queued things, for so many milliseconds: the browser has to paint them too. Once all have stood, they may be seen. */
  function work(ms) { const until = performance.now() + ms; while (built.queue.length && performance.now() < until) raise(built.queue.shift()); built.whole ||= !built.queue.length }
  function raise(t) {
    const { stack: s, kind, box } = t, { x, y, w, h, r } = box, K = s.k, foot = (t.foot - s.z) / K, up = (t.z - t.foot) / K, back = [], quick = brief(), at = (px, py, pz) => `transform:translate3d(${n2(px)}px,${n2(py)}px,${n2(pz)}px)`
    back.push(wear(t.n, { translate: t.put[0] || 'none', scale: '1', 'will-change': 'transform', ...(t.eases ? { transition: 'none' } : {}), ...(t.trim ? { 'clip-path': t.trim } : {}), ...(t.placed ? {} : { position: 'relative' }), ...(t.front ? {} : { 'z-index': String(1 + t.step) }),
      ...(t.hangs ? { left: n2(t.hangs[0]) + 'px', top: n2(t.hangs[1] + gone(t.pin)) + 'px', right: 'auto', bottom: 'auto', width: n2(t.hangs[2]) + 'px', height: n2(t.hangs[3]) + 'px', margin: '0', 'box-sizing': 'border-box' } : {}) })); t.from = here.y
    const made = []; t.up = { back, goes: null, made }; built.things.add(t); if (kind === 'text' || kind === 'rider' || !(kind === 'title' || (t.solid && t.colour))) return
    if (kind !== 'title') { raised.set(t.n, t); sizes.observe(t.n); back.push(() => { if (!t.part.bar || t.n !== t.part.node) sizes.unobserve(t.n) }) }
    let layer = s; for (let i = 1; i <= t.step; i++) layer = layer.over ??= { ...s, under: null, shade: null, over: null, step: i }
    let sides = under(layer, t.tone), shade = layer.shade; const add = (to, e) => { to.append(e); made.push(e); back.push(() => e.remove()); return e }
    if (t.was || t.pin?.n === t.n) { // it has transforms of its own, that a script may change while the page is turned, or it sticks to the window: what is built for it goes with it
      const group = () => make('group', 'width:0;height:0;transform-style:preserve-3d'); t.up.goes = { sides: sides = add(sides, group()), shade: shade = add(shade, group()), own: null, by: 0 }
    }
    const by = light(t.tone) > 128 // (it stands on a light ground)
    const reach = quick ? 460 * max(1, amount()) : 1e4, slip = (max(abs(t.x + t.w / 2 - plan.W / 2) + t.w / 2, 500) + min(reach, 800)) * (t.z - t.foot) / eye // how far the eye may go, and its face slide from its foot
    if (kind === 'title') {
      const m = clamp(ceil(slip / 1.1), 3, quick ? 6 : 10), wall = sideOf(t.tone) // (the sides of the letters take the colour of the ground)
      add(shade, letters(t, `text-shadow:0 0 ${n2(up)}px #000,0 0 ${n2(up * .4)}px #000;${at(x + up * .3, y + up * .7, 0)}`, () => 'transparent'))
      for (let i = 0; i < m; i++) { const lit = mix(by ? .8 : .42, .95, (i / (m - 1)) ** 1.3); add(sides, letters(t, `text-shadow:0 0 1px currentColor;${at(x, y, foot + up * i / m)}`, ink => css(blend(ink, wall, by ? .3 : .64), lit))) }
      return
    }
    const side = sideOf(t.colour), size = `width:${n2(w)}px;height:${n2(h)}px;border-radius:${r.map(v => n2(v) + 'px').join(' ')}`, away = h + up * 4 // (a box hides the shadow behind it: it is set apart, and only its shadow falls here)
    add(shade, make('cast', `${size};box-shadow:0 ${n2(away)}px ${n2(up * .45)}px #000${t.glass ? 4 : 8},${n2(up * .2)}px ${n2(away + up * .5)}px ${n2(up * 1.6)}px #000${t.glass ? 5 : 'c'};${at(x + up * .12, y + up * .3 - away, 0)}`))
    if (t.page) add(sides, make('slice', `${size};background:${css(t.colour)};${at(x, y, foot + up - .3)}`)) // (a frame may not have painted yet what the turn brings into view)
    if (t.w * t.h > (quick ? 26000 : 6000)) for (const e of boards(box, foot + up, up, side, t.was ? undefined : [(plan.W / 2 - reach - s.x) / K, (plan.W / 2 + reach - s.x) / K], by)) add(sides, e)
    else for (let i = 0, m = clamp(ceil(slip / 1.8), 2, 7); i < m; i++) { // a small one is a pile of slices, the last one in the light
      const c = i === m - 1 ? css(glint(side), .86) : css(side, day(mix(.42, .8, i / m), by)); add(sides, make('slice', `${size};${t.glass ? 'box-shadow:inset 0 0 0 1.4px ' : 'background:'}${c};${at(x, y, foot + up * i / m)}`)) // (one sees through glass: only its rim)
    }
  }
  function lower(t) { for (const off of t.up.back) off(); t.up = null; built.things.delete(t) }
  /** What the page hides while it is turned takes its sides and its shadow with it: they fade as it fades, and are taken off once it is not seen. */
  function fade(n) {
    const a = n.getAnimations().find(a => a.transitionProperty === 'opacity'), opacity = a?.effect.getKeyframes().at(-1)?.opacity; if (opacity === undefined) return
    const { duration, delay, easing } = a.effect.getTiming(); for (const t of built.things) if (n.contains(t.n)) for (const e of t.up.made) e.animate({ opacity }, { duration, delay, easing, fill: 'forwards' })
  }
  const SEEN = { checkOpacity: true, checkVisibilityCSS: true, opacityProperty: true, visibilityProperty: true }
  function hide(where) { for (const t of built.things) if (where.contains(t.n) && t.n.checkVisibility?.(SEEN) === false) { t.off = true; lower(t) } }
  function clear() {
    if (!built) return; lend(false); for (const t of built.things) lower(t); for (const s of built.stacks) { s.under.remove(); s.under = s.shade = null }
    for (const p of plan.parts) { p.plate?.remove(); p.fall?.remove(); p.plate = p.fall = p.sheen = null }
    for (const back of built.undo.reverse()) back(); for (const e of [built.space, built.sheet, built.veil]) e?.remove(); built = null
  }

  // ==== A picture of it: a few numbers, nothing read ==================================================================
  function draw() {
    lies = false; const { rx, ry, rz, s, spread } = now, vw = plan.W, vh = here.h, X = rx * RAD, Y = ry * RAD, Z = rz * RAD
    // where the eye is, seen from the page: its foot on the sheet, from the middle of the window, and its distance
    let a = 0, b = 0, c = eye / s; [b, c] = [c * sin(X), c * cos(X)]; [a, c] = [-c * sin(Y), c * cos(Y)]; [a, b] = [a * cos(Z) + b * sin(Z), b * cos(Z) - a * sin(Z)]
    const E = c / max(spread, 1e-4) // (all heights made smaller, or the eye as much farther: the same picture)
    const pose = `perspective(${n2(eye)}px) rotateX(${rx.toFixed(3)}deg) rotateY(${ry.toFixed(3)}deg) rotateZ(${rz.toFixed(3)}deg) scale3d(${s.toFixed(4)},${s.toFixed(4)},${s.toFixed(4)})`
    const turned = (x, y, z, deep) => `translate3d(${n2(x)}px,${n2(y)}px,${deep}px) ${pose} translate3d(${n2(-x)}px,${n2(-y)}px,${n2(z * spread)}px)`, mx = here.x + vw / 2, my = here.y + vh / 2, solid = min(1, spread)
    built.sheet.style.transform = turned(mx, my, 0, DEEP.sheet)
    for (const p of plan.parts) {
      const cx = p.fixed ? vw / 2 : mx, cy = p.fixed ? vh / 2 : my, move = (deep, z = p.z) => turned(cx - p.x, cy - p.y, z, deep); p.fx = cx + a; p.fy = cy + b
      p.node.style.setProperty('transform', move(p.fixed ? DEEP.bar : 0), 'important')
      if (p.plate) { p.plate.style.transform = move(DEEP.plate); p.fall.style.transform = move(DEEP.fall, 0); p.fall.style.opacity = n2(p.dusk * solid); p.sheen.style.opacity = n2(solid) }
    }
    for (const t of built.things) {
      const r = (E - t.base) / (E - t.z), { fx, fy } = t.part, k = t.stack.k, dx = n2((r - 1) * (t.ox - fx) / k), dy = n2(((r - 1) * (t.oy + gone(t.pin) - fy) + (t.hangs ? here.y - t.from : 0)) / k), [tx, ty = '0px'] = t.put[0].split(' '), [sx, sy] = t.scale
      t.n.style.setProperty('scale', sx === sy ? (r * sx).toFixed(5) : `${(r * sx).toFixed(5)} ${(r * sy).toFixed(5)}`, 'important')
      t.n.style.setProperty('translate', tx ? `calc(${tx} + ${dx}px) calc(${ty} + ${dy}px)` : `${dx}px ${dy}px`, 'important'); if (t.up.goes) follow(t, t.up.goes)
    }
    const seen = spread > .012 ? '' : 'hidden'
    for (const u of built.stacks) { const { fx, fy } = u.part, st = u.under.style; st.visibility = seen; st.perspective = n2((E - u.z) / u.k) + 'px'; st.perspectiveOrigin = `${n2((fx - u.x) / u.k)}px ${n2((fy - u.y - gone(u.pin)) / u.k)}px`; u.shade.style.opacity = n2(u.dusk * solid) }
    // what is far goes into the dark, and the night moves a little behind
    const lean = hypot(sin(X), sin(Y)); built.veil.style.transform = `translateZ(${DEEP.veil}px) rotate(${n2(atan2(-sin(X), sin(Y)) / RAD + 180)}deg)`; built.veil.style.opacity = n2(clamp(lean * 1.5, 0, .85))
    night.style.transform = `scale(1.12) translate(${n2(-ry * vw / 1600)}px,${n2(rx * vh / 900)}px)`
  }
  /** Its sides and its shadow, where its own transforms and the window have it now. (Its inline style is read, not the page.) */
  function follow(t, goes) {
    const own = t.n.style.transform, by = t.pin?.n === t.n ? (gone(t.pin) - gone(t.pin.outer)) / t.stack.k : 0; if (own === goes.own && by === goes.by) return; goes.own = own; goes.by = by
    let m = t.was || new DOMMatrix(); if (own) try { const now = new DOMMatrix(own); m = t.pre ? t.pre.multiply(now) : now } catch {} // (em, %: as it was read)
    goes.sides.style.transform = goes.shade.style.transform = new DOMMatrix().translate(t.lx, t.ly + by).multiply(m).translate(-t.lx, -t.ly)
  }

  // ==== The night around it: the pond, seen just above the water. Painted once. =======================================
  function pond() {
    const c = document.createElement('canvas'), W = c.width = 1200, H = c.height = round(1200 * clamp(innerHeight / innerWidth, .4, 2.2)), x = c.getContext('2d'), line = H * .47; c.style.cssText = 'position:absolute;inset:0;width:100%;height:100%'
    let seed = 7; const any = () => (seed = seed * 16807 % 2147483647) / 2147483647, near = X => exp(-(((X - W / 2) / (W * .36)) ** 2)) // (the light of the page falls on the water below it)
    const wash = (y0, y1, stops) => { const g = x.createLinearGradient(0, y0, 0, y1); for (const [at, colour] of stops) g.addColorStop(at, colour); x.fillStyle = g; x.fillRect(0, y0, W, y1 - y0) }
    wash(0, line, [[0, '#030B10'], [.55, '#061A22'], [1, '#113843']]); wash(line, H, [[0, '#123A44'], [.1, '#0B2A33'], [.55, '#061A22'], [1, '#030C11']])
    x.save(); x.translate(W / 2, line); x.scale(1, .62); const pool = x.createRadialGradient(0, 0, 0, 0, 0, W * .62); for (const [at, v] of [[0, .34], [.45, .22], [1, 0]]) pool.addColorStop(at, `rgba(70,146,156,${v})`); x.fillStyle = pool; x.fillRect(-W / 2, 0, W, H); x.restore()
    x.fillStyle = '#04121A'; x.beginPath(); x.moveTo(0, line + 1); for (let X = 0; X <= W + 5; X += 5) x.lineTo(X, line - 10 - 8 * sin(X * .004 + 1) - 4 * sin(X * .015 + 2) - 2 * sin(X * .06) - any() * 2); x.lineTo(W, line + 1); x.fill()
    for (let i = 0; i < 1000; i++) { // ripples: long and wide apart near us, short and close far away
      const d = any() ** 2.2, Y = line + 2 + d * (H - line), X = any() * W, l = 8 + d * 130 * (.4 + any()), up = any() < .55, a = (up ? .16 + .3 * near(X) : .45) * (1 - d * .7) * (.4 + .6 * any()), k = up ? '140,208,212' : '2,12,17', g = x.createLinearGradient(X - l, 0, X + l, 0)
      g.addColorStop(0, `rgba(${k},0)`); g.addColorStop(.5, `rgba(${k},${a})`); g.addColorStop(1, `rgba(${k},0)`); x.fillStyle = g; x.beginPath(); x.ellipse(X, Y, l, .5 + d * 2.3, 0, 0, 7); x.fill()
    }
    wash(line - 40, line + 36, [[0, 'rgba(70,146,156,0)'], [.5, 'rgba(70,146,156,.2)'], [1, 'rgba(70,146,156,0)']]); return c
  }

  // ==== The canvases of the page keep their last picture while it turns, or go on more slowly: their frames wait here ==
  let waiting = null, due = 0, heavy = false, theirs = null
  function hold(on) {
    if (options.hold === false || on === !!waiting) return
    if (on) { let n = 0; waiting = new Map(); const [, stop] = theirs = [window.requestAnimationFrame, window.cancelAnimationFrame]; window.requestAnimationFrame = f => { waiting.set(--n, f); return n }; window.cancelAnimationFrame = i => i < 0 ? waiting?.delete(i) : stop.call(window, i) }
    else { const all = [...waiting.values()]; waiting = null; [window.requestAnimationFrame, window.cancelAnimationFrame] = theirs; for (const f of all) window.requestAnimationFrame(f) }
  }
  /** Gives them back every 40 ms, so that the page lives on. Once they have been slow, only while nothing moves (held still, or behind the night): they would be felt. */
  function breathe(t) {
    const quiet = arrival ? !arrival.ms : abs(pace.rx) + abs(pace.ry) < 3; if (!waiting?.size || t < due || (heavy && !quiet)) return
    const from = performance.now(), all = [...waiting.values()]; waiting.clear(); for (const f of all) try { f(t) } catch (e) { setTimeout(() => { throw e }) } heavy = performance.now() - from > 5; due = t + 40
  }

  // ==== The page's own scripts may measure it meanwhile, and keep the sizes they find: they must find it as it lies ======
  const MEASURES = [[Element, 'getBoundingClientRect'], [Element, 'getClientRects'], [Range, 'getBoundingClientRect'], [Range, 'getClientRects'], [Element, 'scrollIntoView'], [HTMLElement, 'focus']]
  let lent = null, lies = false
  function lend(on) {
    if (options.hold === false || on === !!lent) return
    if (on) lent = MEASURES.map(([kind, name]) => { const own = kind.prototype[name]; kind.prototype[name] = function (...with_) { lie(); return own.apply(this, with_) }; return () => { kind.prototype[name] = own } })
    else { for (const back of lent) back(); lent = null }
  }
  /** Flat, until this task is over: the browser paints nothing before, so nobody sees it. */
  function lie() {
    if (lies || !built) return; lies = true; queueMicrotask(() => { if (lies && built) draw(); lies = false })
    for (const p of plan.parts) p.node.style.setProperty('transform', 'none', 'important')
    for (const t of built.things) { t.n.style.setProperty('scale', t.put[2] || 'none', 'important'); t.n.style.setProperty('translate', t.put[0] || 'none', 'important') }
  }

  // ==== The movement ==================================================================================================
  const FLAT = { rx: 0, ry: 0, rz: 0, s: 1, spread: 0 }, REST = { rx: 0, ry: 0, rz: 0, s: 0, spread: 0 }
  let now = { ...FLAT }, goal = { ...FLAT }, pace = { ...REST }, stiff = 10, id = 0, last = 0, flatSince = 0, share = 1, frames = 0, began = 0, cost = 0, worst = 0, before = 0, soon = 0, anew = 0, lull = 200 // (what its frames cost: on the whole, the worst, and the worst before it moves)
  /** A spring that does not bounce, solved exactly: the same at any frame rate. */
  const spring = dt => { for (const k in now) { const d = now[k] - goal[k], e = exp(-stiff * dt), v = pace[k] + stiff * d; now[k] = goal[k] + (d + v * dt) * e; pace[k] = (pace[k] - stiff * v * dt) * e } }
  const lying = () => abs(now.rx) + abs(now.ry) + abs(now.rz) < .03 && abs(1 - now.s) < 4e-4 && now.spread < .006
  function wake() { if (id || document.hidden) return; last = flatSince = began = performance.now(); frames = worst = before = 0; id = nextFrame(frame) }
  function frame(t) {
    const from = performance.now(), dt = clamp((t - last) / 1000, .001, .2), slow = dt > .04, going = guide(t, dt); id = 0; last = t; frames++
    if (!arrival) { if (still.matches) now = { ...goal }; else spring(dt) }
    const flat = !going && lying(); if (!flat) flatSince = t; else if (!built || t - flatSince > (on('scroll') ? 160 : 40)) return end()
    try {
      if (built) built.fresh = false
      if (built && grown.size && stale < 2 && t - stirred > 120) { built.old = true; if (!arrival && !brief()) renew([...grown]); grown.clear() } // (once they have settled)
      if (built && stale > 1 && t > soon) { // (the page was laid out again under it: built anew only when that shows and there is time for it, in one go, and less and less often)
        soon = t + 90; grown.clear(); if (keep() || arrival || brief()) stale = 1; else if (t > anew) { anew = t + (lull = min(lull * 2, 4000)); clear(); survey(); build(); work(60) }
      }
      if (built && bars) { bars = false; for (const p of plan.parts) if (p.fixed) polish(p) }
      if (!built) { if ((plan && stale < 2) || survey(arrival && !slow ? 3.3 : 1e9)) build() } else { gather(); work(slow ? 3 : 1.3) } // (the arrival reads the page behind the night, a little a frame)
      if (built) { hold(!flat); if (!flat && (arrival || !on('scroll'))) breathe(t); draw() } watch.takeRecords() // (these changes are ours)
    } catch (e) { mode = 'off'; end(); throw e } // whatever goes wrong, the page stays there to be read
    const ms = performance.now() - from; if (built?.whole && !(arrival?.ms === 0)) { cost = mix(cost, ms, .1); worst = max(worst, ms) } else before = max(before, ms); id = nextFrame(frame)
  }
  /** Flat, at once, with nothing left of it. */
  function end() {
    if (id) noFrame(id); if (frames > 12) { const mean = (last - began) / frames; share = clamp(share * (mean > 34 ? .8 : mean < 20 ? 1.3 : 1), .6, 1) } // a slow machine stands fewer things
    id = frames = way = speed = 0; lull = 200; arrival = grip = asked = null; cursor(''); dark?.remove(); dark = null; now = { ...FLAT }; goal = { ...FLAT }; pace = { ...REST }
    if (built) { stale = max(stale, built.old ? 2 : 1); clear() } watch.takeRecords(); hold(false); prepare() // (the page has lived meanwhile: it is read again, in idle moments)
  }

  // ==== The three ways ================================================================================================
  let arrival = null, dark = null, grip = null, asked = null, side = 1
  const on = name => mode.split(' ').includes(name), amount = () => strength / .6, relief = () => clamp(.5 + .5 * amount(), 0, 1.35)
  const far = turn => 1 - .18 * min(1, turn / 16) - .12 * clamp((turn - 14) / 28, 0, 1) // the more it turns, the farther it stands: its near corner stays in the window
  /** Says where the page should be, and whether it is on its way there. */
  function guide(t, dt) {
    const stands = built?.whole ? 1 : 0 // (nothing rises before all that is in view can rise together)
    if (arrival) { // it comes from the night, turned, and lies down
      const a = arrival, m = amount(); if (stands && a.warm++ > 1) a.ms += min(dt, .1) * 1000 * a.rate
      const u = a.ms / 1600, lift = a.nod ? ease(a.ms / 460) : 1, k = (1 - ease(u, .3)) * lift, j = (1 - ease((u - .2) / .8)) * lift
      now = { rx: 14 * k * m, ry: 28 * k * m, rz: -2.2 * k * m, s: 1 - .28 * k * min(1, m), spread: j * relief() * stands * (a.nod ? 1 : 1.2) }; if (dark) dark.style.opacity = 1 - ease(a.ms / 340)
      if (u >= 1) { arrival = null; dark?.remove(); dark = null; now = { ...FLAT }; goal = { ...FLAT } } return true
    }
    if (grip) { stiff = grip.far < 4 ? 16 : 26; const turn = hypot(grip.rx, grip.ry); Object.assign(goal, { rx: grip.rx, ry: grip.ry, rz: 0, s: far(turn), spread: relief() * min(1, turn / 5) * stands }); return true }
    if (asked) { stiff = 9; Object.assign(goal, asked); return true }
    if (on('scroll') && !still.matches) { // pushed along by the scroll, it leans back: more with speed, most where two sections meet, not at all for a small step
      if (t - moved > clamp(beat * 1.5, 60, 420)) speed *= exp(-dt * 16) // (the hand has stopped)
      const k = push(), m = min(1, k); stiff = k * 13 > abs(now.rx) ? 15 : 11
      Object.assign(goal, { rx: sign(speed) * 13 * k, ry: side * 10 * k, rz: -side * sign(speed) * 1.2 * k, s: 1 - .15 * m, spread: min(1, k * 1.8) * relief() * stands }); if (k > 0) return true
    } else stiff = 9
    Object.assign(goal, FLAT); return false
  }

  // ---- arriving: the night first, then the page in it. If the page was already seen, it only lifts and lies down again.
  async function arrive(first) {
    end(); if (still.matches || !strength) return; const a = arrival = { ms: 0, rate: 1, warm: 0, nod: first && performance.getEntriesByType('paint').length > 0 }
    if (!a.nod) {
      night ??= pond(); const copy = night.cloneNode(); copy.getContext('2d').drawImage(night, 0, 0); copy.style.transform = 'scale(1.12)'; dark = shell('dark', `position:fixed;inset:0;z-index:2147483001;overflow:hidden;background:#02070a;transform:translateZ(${DEEP.dark}px)`); dark.append(copy); body.append(dark)
      if (!first) { dark.animate([{ opacity: 0 }, { opacity: 1 }], 180); await wait(200) }
    }
    if (document.hidden) await new Promise(ok => document.addEventListener('visibilitychange', ok, { once: true }))
    const there = document.readyState === 'complete' ? Promise.resolve() : new Promise(ok => addEventListener('load', ok, { once: true }))
    await Promise.race([there.then(() => document.fonts.ready).then(() => new Promise(idle)), wait(900)]); if (arrival === a) { stale = 2; wake() }
  }

  // ---- by hand: hold an empty place, or Alt and anywhere, or two fingers, or Alt and the arrows
  const TURN = [38, 56], bend = (v, m) => m * tanh(v / m), unbend = (v, m) => m * atanh(clamp(v / m, -.98, .98))
  /** Takes hold of it. The page floats: pressed on one side (`dip`), that side goes down a little, before one pulls. */
  function grab(x, y, by, dip = 0) {
    grip = { x, y, by, x0: unbend(now.ry, TURN[1]) + dip * 5.5 * (x / here.w * 2 - 1), y0: unbend(now.rx, TURN[0]) - dip * 4 * (y / here.h * 2 - 1), far: 0 }; asked = null
    grip.rx = bend(grip.y0, TURN[0]); grip.ry = bend(grip.x0, TURN[1]); if (dip) wake()
  }
  function pull(x, y) {
    const k = .26; grip.far = max(grip.far, hypot(x - grip.x, y - grip.y)); if (grip.far < 4) return
    grip.rx = bend(grip.y0 - (y - grip.y) * k, TURN[0]); grip.ry = bend(grip.x0 + (x - grip.x) * k, TURN[1]); if (grip.by > 0) html.setPointerCapture(grip.by); cursor('grabbing'); wake()
  }
  function release() { if (!grip) return; dragged = grip.far > 4; grip = null; cursor(''); if (dragged) setTimeout(() => { dragged = false }, 50); if (still.matches) end() }
  let dragged = false, pair = null
  const cursor = v => { if (html.style.cursor === v) return; html.style.cursor = v; if (!html.getAttribute('style')) html.removeAttribute('style') }
  /** Nothing there but the sheet? */
  const empty = e => {
    if (!e.target.isConnected || e.target.closest?.(CONTROL + ',[data-depth=none]')) return false; if (built) return true; if (!plan || stale > 1) survey()
    plan.nodes ??= new Set(plan.things.map(t => t.n)); for (let n = e.target; n; n = n.parentElement) if (plan.nodes.has(n) || plan.left.has(n)) return false; return true
  }
  const hear = (type, f, o) => addEventListener(type, f, o)
  const aim = e => { const v = e.clientX / here.w * 2 - 1; if (abs(v) > .12) side = clamp(sign(v) * (.45 + .55 * abs(v)), -1, 1) }
  hear('pointerdown', e => { aim(e); if (arrival) arrival.rate = 3; if (on('hand') && e.altKey && !e.button && e.pointerType !== 'touch' && !e.target.closest?.('[data-depth=none]')) { e.stopPropagation(); grab(e.clientX, e.clientY, e.pointerId, 1) } }, true)
  hear('pointerdown', e => { if (on('hand') && !grip && !e.button && !e.ctrlKey && e.pointerType !== 'touch' && !e.defaultPrevented && empty(e)) grab(e.clientX, e.clientY, e.pointerId, still.matches ? 0 : 1) })
  hear('mousedown', e => { if (grip) e.preventDefault() }, true)
  hear('pointermove', e => { aim(e); if (on('hand') && !grip && e.pointerType === 'mouse' && !built) cursor(empty(e) ? 'grab' : '') }, { passive: true })
  hear('pointermove', e => { if (grip?.by !== e.pointerId) return; pull(e.clientX, e.clientY); if (grip.far >= 4) e.stopPropagation() }, true) // (the hand holds the page: what is on it does not follow the pointer)
  hear('mousemove', e => { if (grip?.far >= 4) e.stopPropagation() }, true)
  for (const type of ['pointerup', 'pointercancel']) hear(type, e => { if (grip?.by === e.pointerId) release() }, true)
  hear('click', e => { if (dragged) { e.preventDefault(); e.stopPropagation(); dragged = false } else if (built && e.target.closest?.('a[href*="#"]')) end() }, true) // (a link to a place of the page finds it flat)
  hear('dragstart', e => { if (grip) e.preventDefault() }, true)
  hear('blur', release)
  // two fingers that go the same way turn it; two that part are left to the browser, which zooms
  const middle = ({ touches: [a, b] }) => [(a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2, hypot(a.clientX - b.clientX, a.clientY - b.clientY)]
  const touch = {
    touchstart(e) { if (e.touches.length === 2) pair = middle(e); else { pair = null; if (grip?.by === 'touch') release() } },
    touchmove(e) {
      if (!pair || e.touches.length !== 2) return; const [x, y, gap] = middle(e)
      if (!grip) { if (!e.cancelable || abs(gap - pair[2]) > hypot(x - pair[0], y - pair[1])) { pair = null; return } grab(pair[0], pair[1], 'touch') } e.preventDefault(); pull(x, y)
    },
    touchend(e) { if (e.touches.length < 2) { pair = null; if (grip?.by === 'touch') release() } },
  }
  hear('keydown', e => {
    if (arrival) arrival.rate = 3; if (e.key === 'Tab' && built) return end() // (the browser brings the focus into view: it must find the page flat)
    if (e.key === 'Escape' && (grip || asked)) { release(); api.rest() }
    const d = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [1, 0], ArrowDown: [-1, 0] }[e.key]; if (!d || !on('hand') || !e.altKey || e.ctrlKey || e.metaKey || e.target.closest?.('input,textarea,select,[contenteditable]')) return
    e.preventDefault(); if (grip?.by !== 'keys') grab(0, 0, 'keys'); grip.far = 9; grip.y0 += d[0] * 7; grip.x0 += d[1] * 7; grip.rx = bend(grip.y0, TURN[0]); grip.ry = bend(grip.x0, TURN[1]); wake()
  }, true)
  hear('keyup', e => { if (e.key === 'Alt' && grip?.by === 'keys') release() }, true)

  // ---- the scroll stays the browser's: it is only listened to. How far this push has gone, how fast (px a second), when it
  // last moved and how long it had not, and when the hand last pushed.
  let way = 0, speed = 0, moved = 0, beat = 0, pushed = -1e9
  /** How much the page leans for it, from 0. Someone who reads goes slowly, or a little at a time: nothing moves. */
  const push = () => {
    const fast = clamp((abs(speed) - 320) / 1500, 0, 1) ** .8 * clamp((way - 90) / 220, 0, 1), middle = here.y + here.h / 2
    const joint = plan ? 1 - clamp(min(...plan.joints.map(y => abs(y - middle))) / (here.h * .55), 0, 1) : 1; return fast * mix(.66, 1, ease(joint)) * amount()
  }
  hear('scroll', e => {
    if (e.target !== document) return old(1)
    const y = scrollY, t = performance.now(), dy = y - here.y, gap = t - moved, held = t - pushed < gap + 250; here.x = scrollX; here.y = y; moved = t; if (!on('scroll') || still.matches || arrival) return
    if (gap > (held ? 600 : 160) || dy * speed < 0) way = speed = beat = 0; else beat = gap // (a slow machine tells it rarely: while the hand goes on, it is one push)
    if (abs(dy) > here.h * .8 && !held) { way = speed = 0; return } // (a link, End: a jump is not a push)
    way += abs(dy); speed = mix(speed, dy / clamp(gap, 8, 600) * 1000, beat > 60 ? .75 : .3); if (!built && !id && push() > .04 && survey(2)) wake()
  }, { passive: true, capture: true })
  for (const type of ['wheel', 'touchstart', 'touchmove']) hear(type, () => { pushed = performance.now(); if (arrival) arrival.rate = 3 }, { passive: true })

  // ==== What makes the survey old, and when it is made again: in idle moments =========================================
  let planned = false
  function prepare(ms = 250) { if (planned || (!on('scroll') && !on('hand'))) return; planned = true; setTimeout(() => idle(ready, { timeout: 1500 }), ms) }
  function ready() { planned = false; if (built || arrival || document.hidden) return; survey(3); if (draft) { planned = true; idle(ready, { timeout: 500 }) } else { night ??= pond(); if (stale) prepare(1000) } }
  const old = how => { stale = max(stale, how); prepare() }, changed = m => m.type === 'attributes' || [...m.addedNodes, ...m.removedNodes].some(n => n.nodeType === 1), inBar = n => plan?.parts.some(p => p.bar && p.node.contains(n))
  const watch = new MutationObserver(list => { const real = list.filter(changed); if (!real.length) return; if (real.every(m => inBar(m.target))) { bars = true; prepare() } else { old(1); if (built) for (const n of new Set(real.map(m => m.target))) hide(n) } })
  watch.observe(body, { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'hidden', 'open', 'data-depth', 'data-side'] }); document.fonts.addEventListener?.('loadingdone', () => old(2))
  let size = 0; new ResizeObserver(() => {
    const s = root.offsetWidth + root.offsetHeight / 1e5, was = size; size = s; if (!was || s === was || (built?.fresh && tight)) return
    if (built?.fresh) tight = true; old(2) // (it has just been built: that is what moved the page)
  }).observe(root)
  // what a transition of the page has moved was read on its way (and a bar has its new colour only at the end)
  hear('transitionend', e => { if (built && /opacity|visibility/.test(e.propertyName)) hide(e.target); if (inBar(e.target)) { bars = true; prepare() } else if (/transform|translate|scale|rotate|opacity|width|height|margin|padding|top|left|gap|flex|grid/.test(e.propertyName)) old(1) }, true)
  hear('animationend', () => old(1), true)
  hear('transitionrun', e => {
    if (!built) return; const t = raised.get(e.target); if (e.propertyName === 'opacity') fade(e.target)
    if (t?.up && t.scene && /transform|rotate|scale|translate/.test(e.propertyName)) { t.off = true; lower(t) } // (a scene that opens is on its own again)
  }, true)
  hear('resize', () => {
    here.w = innerWidth; here.h = innerHeight; if (plan?.W === html.clientWidth) return
    if (!arrival || built) end(); night = null; old(2) // (a phone finds its width while the page loads: the arrival is still to come)
  })
  document.addEventListener('visibilitychange', () => { if (document.hidden && !arrival) end() }); hear('beforeprint', end); hear('pagehide', end)

  const api = {
    set(o = {}) {
      if (o.strength !== undefined) strength = clamp(+o.strength, 0, 1)
      if (o.mode !== undefined) {
        const first = !mode; mode = o.mode; asked = null; release(); cursor(''); if (on('arrive')) arrive(first); else if (arrival) end(); if (on('off')) end()
        for (const type in touch) (on('hand') ? addEventListener : removeEventListener)(type, touch[type], { passive: false }); prepare()
      }
      return api
    },
    /** Turns to a pose and stays there: degrees, degrees, and how far things stand out (1: as high as they are; left out, what the strength says). */
    turn(rx, ry, spread = relief(), more = {}) {
      const { at, ...pose } = more; if (arrival) end(); place(); asked = { rx, ry, rz: 0, s: far(hypot(rx, ry)), spread, ...pose }; if (!at) wake()
      else { now = { ...asked }; if (!built) { stale = 2; survey(); build() } else gather(); hold(true); work(1e3); draw() } return api // (at once, for a picture)
    },
    rest() { asked = grip = null; if (built) wake(); return api },
    /** For a panel or a test. */
    get state() { return { mode, strength, turning: !!built, pose: { ...now }, all: plan?.things.length, raised: built?.things.size ?? 0, share, cost: n2(cost), worst: n2(worst), before: n2(before) } },
  }
  return api.set({ strength: options.strength ?? .6, mode: options.mode ?? 'scroll' })
}

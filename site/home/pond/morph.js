// A window goes from its poster to its application and back without a cut. The frame grows where it stands. What the two layouts have in
// common glides from one place to the other: the elements marked data-key. The rest of the application comes in once there is room for it.
//   data-key          keeps its shape and changes its size (a text, a bubble, a button)
//   data-key="cover"  shows more or less of itself (a picture, a sheet)
//   data-key="box"    is really laid out again at each size (a panel, a chart): a direct child of the application, position:absolute in both layouts
const { max, min } = Math, mix = (a, b, t) => a + (b - a) * t, geo = (a, b, t) => a > 0 && b > 0 ? a * (b / a) ** t : mix(a, b, t), clamp = (v, a, b) => max(a, min(b, v)), px = v => v.toFixed(2) + 'px'
const rgba = c => { const v = (c.match(/[\d.]+/g) ?? [0, 0, 0, 0]).map(Number); if (c.startsWith('color(')) for (let i = 0; i < 3; i++) v[i] *= 255; return v.length > 3 ? v : [...v, 1] }
const blend = (a, b, t) => { const o = mix(a[3], b[3], t); return o < .002 ? 'transparent' : `rgba(${[0, 1, 2].map(i => (mix(a[i] * a[3], b[i] * b[3], t) / o).toFixed(1))},${o.toFixed(3)})` }, same = (a, b) => a.every((v, i) => Math.abs(v - b[i]) < .5)

/** Where everything stands in the layout that the window wears now. The window must not be scaled while it is read. */
export function look(app) {
  const R = app.getBoundingClientRect(), place = r => ({ x: r.left - R.left, y: r.top - R.top, w: r.width, h: r.height }), keys = new Map(), st = getComputedStyle(app)
  for (const n of app.querySelectorAll('[data-key]')) {
    const s = getComputedStyle(n), out = place(n.getBoundingClientRect()); if (!out.w || !out.h || s.visibility === 'hidden') continue
    let seen = out; if (!n.dataset.key && !n.childElementCount && n.textContent.trim()) { const g = document.createRange(); g.selectNodeContents(n); seen = place(g.getBoundingClientRect()) }
    keys.set(n, { out, seen, ink: rgba(s.color), ground: rgba(s.backgroundColor), round: parseFloat(s.borderTopLeftRadius) || 0 })
  }
  return { keys, w: R.width, h: R.height, ground: rgba(st.backgroundColor), round: ['TopLeft', 'TopRight'].map(k => parseFloat(st[`border${k}Radius`]) || 0) }
}

export function morph(app) {
  let A = null, B = null, unit = 1, pairs = [], late = [], held = []
  const wipe = (n, ...names) => { for (const k of names) n.style[k] = '' }
  return {
    get linked() { return !!A },
    /** From the look of the poster (drawn at the scale `s`) to the look of the application, which the window wears now. */
    link(small, full, s) {
      this.end(); A = small; B = full; unit = s; pairs = [...full.keys].filter(([n]) => small.keys.has(n)).map(([n, b]) => ({ n, a: small.keys.get(n), b })); const keys = pairs.map(p => p.n)
      const walk = (n, hold) => { for (const c of n.children) {
        if (keys.includes(c)) continue
        if (keys.some(k => c.contains(k))) { const st = getComputedStyle(c), rolls = st.overflowX !== 'visible' || st.overflowY !== 'visible', h = { n: c, ground: rgba(st.backgroundColor), rolls, top: c.scrollTop, left: c.scrollLeft, box: rolls ? c.getBoundingClientRect() : hold?.box }; held.push(h); walk(c, h) }
        else { const r = c.getBoundingClientRect(), b = hold?.box, cut = b ? [b.top - r.top, r.right - b.right, r.bottom - b.bottom, b.left - r.left].map(v => max(0, v)) : null; late.push({ n: c, own: +getComputedStyle(c).opacity, gone: !!cut && (cut[0] + cut[2] >= r.height || cut[1] + cut[3] >= r.width) && r.height > 0, cut: cut?.some(v => v > .5) ? `inset(${cut.map(px).join(' ')})` : '' }) } // what is rolled away in a list stays hidden while the list is open
      } }; walk(app, null)
      for (const h of held) if (h.rolls) { Object.assign(h.n.style, { overflow: 'visible', minWidth: 0, minHeight: 0 }); if (h.top || h.left) for (const c of h.n.children) c.style.translate = `${-h.left}px ${-h.top}px` }
      for (const l of late) if (l.cut) l.n.style.clipPath = l.cut; for (const p of pairs) p.n.style.transformOrigin = '0 0'
    },
    /** How far (0: the poster, 1: the application), and the frame, in pixels. Gives the radius of the frame. */
    at(o, w, h) {
      if (!A) return null; const kx = w / A.w, ky = h / A.h, t = clamp((o - .46) / .46, 0, 1), come = t * t * (3 - 2 * t); app.style.backgroundColor = blend(A.ground, B.ground, clamp(o * 1.3, 0, 1))
      for (const { n, a, b } of pairs) {
        const kind = n.dataset.key; if (!same(a.ink, b.ink)) n.style.color = blend(a.ink, b.ink, o); if (!same(a.ground, b.ground)) n.style.backgroundColor = blend(a.ground, b.ground, o)
        if (kind === 'box') { const m = (p, q, k) => mix(p * k, q, o); Object.assign(n.style, { left: px(m(a.out.x, b.out.x, kx)), top: px(m(a.out.y, b.out.y, ky)), width: px(m(a.out.w, b.out.w, kx)), height: px(m(a.out.h, b.out.h, ky)), borderRadius: px(mix(a.round * unit, b.round, o)) }); continue }
        const cx = mix((a.seen.x + a.seen.w / 2) * kx, b.seen.x + b.seen.w / 2, o), cy = mix((a.seen.y + a.seen.h / 2) * ky, b.seen.y + b.seen.h / 2, o), W = geo(a.seen.w * unit, b.seen.w, o), H = geo(a.seen.h * unit, b.seen.h, o), s = kind === 'cover' ? max(W / b.seen.w, H / b.seen.h) : H / b.seen.h
        n.style.transform = `translate(${px(cx - s * (b.seen.x - b.out.x + b.seen.w / 2) - b.out.x)},${px(cy - s * (b.seen.y - b.out.y + b.seen.h / 2) - b.out.y)}) scale(${s.toFixed(4)})`
        if (kind === 'cover') { const dx = max(0, (b.out.w - W / s) / 2), dy = max(0, (b.out.h - H / s) / 2); n.style.clipPath = dx > .4 || dy > .4 ? `inset(${px(dy)} ${px(dx)} round ${px(mix(a.round * unit, b.round, o) / s)})` : '' }
      }
      for (const l of late) l.n.style.opacity = l.gone ? 0 : come * l.own; for (const g of held) if (g.ground[3]) g.n.style.backgroundColor = blend([...g.ground.slice(0, 3), 0], g.ground, come)
      return B.round.map((r, i) => mix(A.round[i] * unit, r, o))
    },
    end() {
      for (const { n } of pairs) wipe(n, 'transform', 'transformOrigin', 'clipPath', 'color', 'backgroundColor', ...(n.dataset.key === 'box' ? ['left', 'top', 'width', 'height', 'borderRadius'] : [])); for (const { n } of late) wipe(n, 'opacity', 'clipPath'); app.style.backgroundColor = ''
      for (const g of held) { wipe(g.n, 'backgroundColor'); if (g.rolls) { wipe(g.n, 'overflow', 'minWidth', 'minHeight'); for (const c of g.n.children) c.style.translate = ''; g.n.scrollTop = g.top; g.n.scrollLeft = g.left } } A = B = null; pairs = []; late = []; held = []
    },
  }
}

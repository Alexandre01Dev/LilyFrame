// The picture of a window, painted again from its own elements: it is what the water gives back. Small and quick: words too small to
// be read in the water are only bars, since the waves blur them anyway.
const { min, max, round } = Math

/** Paints `e` on the canvas `c`, `k` dots for one pixel of the window. Reads the page: the window must not be turned while it does. */
export function print(e, c, k) {
  const was = e.style.transform, cut = e.style.clipPath; e.style.transform = 'none'; e.style.clipPath = 'none'
  try { paint(e, c, k) } finally { e.style.transform = was; e.style.clipPath = cut }
}
function paint(e, c, k) {
  const R = e.getBoundingClientRect(), q = k * (e.offsetWidth / R.width || 1), W = max(1, round(e.offsetWidth * k)), H = max(1, round(e.offsetHeight * k)), x = c.getContext('2d'); if (c.width !== W || c.height !== H) { c.width = W; c.height = H } else x.clearRect(0, 0, W, H)
  const place = r => [(r.left - R.left) * q, (r.top - R.top) * q, r.width * q, r.height * q], corner = (v, a, z = 1) => v.endsWith('%') ? parseFloat(v) / 100 * a : (parseFloat(v) || 0) * k * z, form = (X, Y, w, h, r) => { x.beginPath(); x.roundRect(X, Y, w, h, r) }, corners = (st, w, h, z) => ['TopLeft', 'TopRight', 'BottomRight', 'BottomLeft'].map(n => max(0, min(corner(st[`border${n}Radius`], w, z), w / 2, h / 2)))
  const text = (n, z) => {
    const st = getComputedStyle(n.parentElement), size = parseFloat(st.fontSize) * k * z; if (!st.color || st.color === 'rgba(0, 0, 0, 0)') return; const range = document.createRange(); range.selectNodeContents(n); const rows = [...range.getClientRects()]; if (!rows.length) return
    x.fillStyle = st.color; if (size < 8 || rows.length > 1) { const a = x.globalAlpha; x.globalAlpha = a * .5; for (const r of rows) { const [X, Y, w, h] = place(r); if (Y > H || Y + h < 0) continue; x.fillRect(X, Y + h * .3, w, max(.8, h * .36)) } x.globalAlpha = a; return }
    const [X, Y, , h] = place(rows[0]); x.font = `${st.fontStyle === 'italic' ? 'italic ' : ''}${st.fontWeight} ${size}px ${st.fontFamily}`; x.textBaseline = 'middle'; x.textAlign = 'left'; x.fillText(n.data.trim(), X, Y + h / 2)
  }
  const drawing = n => { for (const f of n.querySelectorAll('path,circle,ellipse,rect,line,polygon')) {
    if (f.closest('defs,clipPath,mask,symbol')) continue; const a = getComputedStyle(f), m = f.getScreenCTM(); if (!m || a.opacity === '0' || a.display === 'none') continue; const v = i => +f.getAttribute(i) || 0, P = new Path2D(f.tagName === 'path' ? f.getAttribute('d') || '' : '')
    if (f.tagName === 'circle') P.arc(v('cx'), v('cy'), v('r'), 0, 7); if (f.tagName === 'ellipse') P.ellipse(v('cx'), v('cy'), v('rx'), v('ry'), 0, 0, 7); if (f.tagName === 'rect') P.rect(v('x'), v('y'), v('width'), v('height')); if (f.tagName === 'line') { P.moveTo(v('x1'), v('y1')); P.lineTo(v('x2'), v('y2')) } if (f.tagName === 'polygon') P.addPath(new Path2D('M' + f.getAttribute('points') + 'Z'))
    x.save(); x.setTransform(m.a * q, m.b * q, m.c * q, m.d * q, (m.e - R.left) * q, (m.f - R.top) * q); x.globalAlpha *= +a.opacity
    if (a.fill !== 'none' && !a.fill.startsWith('url')) { x.fillStyle = a.fill; x.fill(P) } if (a.stroke !== 'none' && !a.stroke.startsWith('url')) { x.strokeStyle = a.stroke; x.lineWidth = parseFloat(a.strokeWidth) || 1; x.lineCap = a.strokeLinecap; if (a.strokeDasharray !== 'none') x.setLineDash(a.strokeDasharray.split(/[ ,]+/).map(parseFloat)); x.stroke(P) } x.restore() } }
  const walk = (n, z) => { // z: how much what holds this element is scaled inside the window
    if (n.nodeType === 3) { if (n.data.trim()) text(n, z); return } if (n.nodeType !== 1) return
    const st = getComputedStyle(n); if (st.display === 'none' || st.visibility === 'hidden' || +st.opacity < .02) return; const [X, Y, w, h] = place(n.getBoundingClientRect()); if (h > 0 && (Y > H || Y + h < 0) && st.position !== 'fixed') return
    if (n !== e && st.transform.startsWith('matrix(')) z *= Math.abs(parseFloat(st.transform.slice(7))) || 1
    x.save(); x.globalAlpha *= +st.opacity; const R4 = corners(st, w, h, z), r = max(...R4)
    if (w > 0 && h > 0) {
      if (st.backgroundColor !== 'rgba(0, 0, 0, 0)') { x.fillStyle = st.backgroundColor; if (r > .5) { form(X, Y, w, h, R4); x.fill() } else x.fillRect(X, Y, w, h) }
      if (st.backgroundImage.includes('linear-gradient')) { const L = st.backgroundImage.match(/rgba?\([^)]+\)/g) || [], G = x.createLinearGradient(0, Y, 0, Y + h); L.forEach((v, i) => G.addColorStop(i / max(1, L.length - 1), v)); form(X, Y, w, h, R4); x.fillStyle = G; x.fill() }
      if (n.tagName === 'CANVAS' || n.tagName === 'IMG') { if (r > .5) { form(X, Y, w, h, R4); x.clip() } try { x.drawImage(n, X, Y, w, h) } catch {} x.restore(); return }
      if (n.tagName === 'INPUT') { const size = parseFloat(st.fontSize) * k * z; x.fillStyle = st.color; x.globalAlpha *= .6; if (n.value || n.placeholder) x.fillRect(X + 10 * k * z, Y + h / 2 - size * .2, min(w - 20 * k, (n.value || n.placeholder).length * size * .5), max(.8, size * .4)); x.restore(); return }
      if (st.overflowX !== 'visible' || st.overflowY !== 'visible') { form(X, Y, w, h, R4); x.clip() }
    }
    if (n.tagName === 'svg') drawing(n); else for (const f of n.childNodes) walk(f, z); x.restore()
  }
  x.save(); form(0, 0, W, H, corners(getComputedStyle(e), W, H, 1)); x.clip(); walk(e, 1); x.restore()
}

/** Draws the mirror image of a window on the water: `x` is the map of the reflections, `q` its dots for a pixel of the page. `r` is the window
 *  on the screen (left, foot, width, height, and how much of it is under water), `cut` the part of the picture that is seen, from 0 to 1. */
export function mirror(x, q, picture, r, cut, light) {
  const { width: W, height: H } = picture, out = 1 - r.sink / r.height; if (out <= .01) return; x.globalAlpha = light; x.setTransform(q, 0, 0, -q, r.left * q, (r.foot + r.height * out) * q) // out: the part that stands out of the water
  x.drawImage(picture, cut.x * W, cut.y * H, (1 - cut.x - cut.x2) * W, (1 - cut.y - cut.y2) * H * out, 0, 0, r.width, r.height * out)
  x.setTransform(q, 0, 0, q, 0, 0); x.globalAlpha = light * .4; x.fillStyle = '#fff'; x.fillRect(r.left, r.foot - .5, r.width, 1.6); x.globalAlpha = 1 // the edge of the water shines
}

// A rough picture of a page, redrawn from its own boxes, frames included: the water, the case and the planks take their light from it.
// Nobody looks at it directly, so letters may be a little out of place. It works in short slices, so that no frame is late.

const images = new Map() // pictures named in a style sheet: asked for once
const image = url => { if (!images.has(url)) { const i = new Image(); i.src = url; images.set(url, i) } return images.get(url) }
/** A drawing made of many paths is slow to paint: a small copy is kept for the next time. (These canvases stay on the processor's side: reading them back from the card would stop it.) */
const copies = new Map(), small = (n, w, h) => {
  const key = `${n.currentSrc || n.src} ${Math.round(w / 12)} ${Math.round(h / 12)}`; let c = copies.get(key)
  if (!c) { c = document.createElement('canvas'); c.width = Math.max(1, Math.ceil(w)); c.height = Math.max(1, Math.ceil(h)); c.getContext('2d', { willReadFrequently: true }).drawImage(n, 0, 0, c.width, c.height); if (copies.size > 80) copies.clear(); copies.set(key, c) } return c
}
/** A canvas drawn by the card is only full until the end of its frame. A small copy is taken then, right after the page has drawn it, and serves the next time. Reading it back stops the card for a moment, so it is only done while the camera rests. */
const shots = new WeakMap(), shoot = (n, win) => win.requestAnimationFrame(() => {
  const c = shots.get(n) || document.createElement('canvas'), x = c.getContext('2d', { willReadFrequently: true }); if (!n.width || !n.height) return; c.width = 128; c.height = 96
  try { x.drawImage(n, 0, 0, 128, 96); const d = x.getImageData(0, 0, 128, 96).data; if (d.some((v, i) => i % 4 < 3 && v > 3)) shots.set(n, c); else shots.delete(n) } catch {}
})
const colours = v => v.match(/rgba?\([^)]+\)|#[0-9a-f]{3,8}/gi) || []
const clear = c => !c || c === 'transparent' || /,\s*0\)$/.test(c) || /\/\s*0\)$/.test(c)

/** A pale page under a dark bar: the light of a page that cannot be read. */
function neutral(c) { const x = c.getContext('2d'); x.fillStyle = '#D5DEDC'; x.fillRect(0, 0, c.width, c.height); x.fillStyle = '#20262B'; x.fillRect(0, 0, c.width, 34) }

/** Draws `el`, laid out in W x H, into the canvas `c`. Each `next()` works until `slice.until`; at the end, says whether the page could be read. */
export function* imprint(el, c, W, H, slice) {
  const x = c.getContext('2d'), inner = el.localName === 'iframe' ? doc(el) : null; c.width = 512 // (begins anew: a look that was given up may have left a clip)
  if (el.localName === 'iframe' && !inner?.documentElement) { neutral(c); return false }
  x.fillStyle = '#0B1013'; x.fillRect(0, 0, c.width, c.height); x.save()
  if (el.localName !== 'iframe') { const r = el.getBoundingClientRect(); x.setTransform(c.width / r.width, 0, 0, c.height / r.height, -r.left * c.width / r.width, -r.top * c.height / r.height); yield* walk(el, window, 1) } // (only right while the element lies flat)
  else { x.setTransform(c.width / W, 0, 0, c.height / H, 0, 0); yield* walk(inner.documentElement, inner.defaultView, 1) }
  x.restore(); return true

  function doc(f) { try { return f.contentDocument } catch { return null } }
  function shape(r, s) { const k = parseFloat(s.borderTopLeftRadius) || 0; x.beginPath(); if (k > 1) x.roundRect(r.left, r.top, r.width, r.height, Math.min(s.borderTopLeftRadius.endsWith('%') ? k / 100 * r.width : k, r.width / 2, r.height / 2)); else x.rect(r.left, r.top, r.width, r.height) }
  function* walk(n, win, seen) {
    if (performance.now() > slice.until) yield
    if (n.nodeType === 3) return words(n, win, seen)
    if (n.nodeType !== 1 || n.localName === 'template' || n.localName === 'script' || n.localName === 'style') return
    const s = win.getComputedStyle(n); if (s.display === 'none') return
    const alpha = seen * +s.opacity, r = n.getBoundingClientRect(), shown = s.visibility !== 'hidden' && alpha > .02, big = r.width > 0 && r.height > 0
    if (big && (r.bottom < 0 || r.top > win.innerHeight || r.right < 0 || r.left > win.innerWidth) && s.overflow !== 'visible') return
    if (shown && big) {
      x.globalAlpha = alpha
      if (!clear(s.backgroundColor)) { shape(r, s); x.fillStyle = s.backgroundColor; x.fill() }
      if (s.backgroundImage !== 'none') {
        const url = /url\("?(.*?)"?\)/.exec(s.backgroundImage), stops = colours(s.backgroundImage)
        if (stops.length > 1) { const flat = /to right|90deg/.test(s.backgroundImage), g = flat ? x.createLinearGradient(r.left, 0, r.right, 0) : x.createLinearGradient(0, r.top, 0, r.bottom); try { stops.forEach((v, i) => g.addColorStop(i / (stops.length - 1), v)); shape(r, s); x.fillStyle = g; x.fill() } catch {} }
        else if (url) { const i = image(new URL(url[1], win.document.baseURI).href); if (i.complete && i.naturalWidth) { x.save(); shape(r, s); x.clip(); const k = Math.max(r.width / i.naturalWidth, r.height / i.naturalHeight); x.drawImage(i, r.left + (r.width - i.naturalWidth * k) / 2, r.top + (r.height - i.naturalHeight * k) / 2, i.naturalWidth * k, i.naturalHeight * k); x.restore() } }
      }
      const b = parseFloat(s.borderBottomWidth); if (b >= 1 && !clear(s.borderBottomColor) && s.borderBottomStyle !== 'none') { x.fillStyle = s.borderBottomColor; x.fillRect(r.left, r.bottom - b, r.width, b) }
      try {
        if (n.localName === 'img' && n.complete && n.naturalWidth) { const k = Math.min(r.width / n.naturalWidth, r.height / n.naturalHeight), w = n.naturalWidth * k, h = n.naturalHeight * k; const f = s.objectFit === 'contain' ? [r.left + (r.width - w) / 2, r.top + (r.height - h) / 2, w, h] : [r.left, r.top, r.width, r.height], q = x.getTransform().a; x.drawImage(small(n, f[2] * q, f[3] * q), ...f) }
        if (n.localName === 'video') x.drawImage(n, r.left, r.top, r.width, r.height)
        if (n.localName === 'canvas') { if (slice.still) shoot(n, win); if (shots.has(n)) x.drawImage(shots.get(n), r.left, r.top, r.width, r.height) }
      } catch {}
      if (n.localName === 'input' && n.value) line(n.value, s, r.left + parseFloat(s.paddingLeft), r.top + r.height / 2)
    }
    if (n.localName === 'svg') { if (shown) yield* drawing(n, win, alpha); return }
    if (n.localName === 'iframe') {
      const d = doc(n); if (!shown || !n.offsetWidth || !big) return; if (!d || !d.documentElement) { x.fillStyle = '#E6ECEB'; return x.fillRect(r.left, r.top, r.width, r.height) } // (a page of another site: nobody can read it, it gives the light of a pale one)
      const kx = r.width / n.offsetWidth, ky = r.height / n.offsetHeight; x.save(); x.beginPath(); x.rect(r.left, r.top, r.width, r.height); x.clip(); x.transform(kx, 0, 0, ky, r.left, r.top); yield* walk(d.documentElement, d.defaultView, alpha); x.restore(); return
    }
    const cut = big && s.overflow !== 'visible' && n !== win.document.documentElement && n !== win.document.body; if (cut) { x.save(); shape(r, s); x.clip() }
    const kids = [...(n.shadowRoot || n).childNodes], level = new Map(kids.map(k => [k, k.nodeType === 1 ? +win.getComputedStyle(k).zIndex || 0 : 0])) // (what lies in front comes last)
    for (const k of kids.sort((a, b) => level.get(a) - level.get(b))) yield* walk(k, win, alpha)
    if (cut) x.restore()
  }
  function line(text, s, X, Y) { x.fillStyle = s.color; x.font = `${s.fontStyle === 'italic' ? 'italic ' : ''}${s.fontWeight} ${s.fontSize} ${s.fontFamily}`; x.textBaseline = 'middle'; x.textAlign = 'left'; x.fillText(text, X, Y) }
  function words(n, win, seen) {
    const text = n.data.replace(/\s+/g, ' ').trim(); if (!text) return; const s = win.getComputedStyle(n.parentElement); if (s.visibility === 'hidden') return
    const range = win.document.createRange(); range.selectNodeContents(n); const rows = [...range.getClientRects()].filter(r => r.width > 1 && r.bottom > 0 && r.top < win.innerHeight); if (!rows.length) return
    x.globalAlpha = seen; const whole = rows.reduce((a, r) => a + r.width, 0); let from = 0, sum = 0
    rows.forEach((r, i) => { sum += r.width; let to = i === rows.length - 1 ? text.length : Math.round(text.length * sum / whole); while (to < text.length && to > from && text[to] !== ' ') to--; line(text.slice(from, to).trim(), s, r.left, r.top + r.height / 2); from = to })
  }
  function* drawing(n, win, alpha) {
    for (const f of n.querySelectorAll('path,circle,ellipse,rect,line,polygon,polyline')) {
      if (performance.now() > slice.until) yield
      if (f.closest('defs,clipPath,mask,symbol')) continue; const s = win.getComputedStyle(f), m = f.getScreenCTM(), v = i => f[i].baseVal.value; if (!m || s.display === 'none' || s.visibility === 'hidden') continue
      const p = new Path2D(f.localName === 'path' ? f.getAttribute('d') || '' : f.points ? 'M' + [...f.points].map(q => q.x + ' ' + q.y).join('L') + (f.localName === 'polygon' ? 'Z' : '') : '')
      if (f.localName === 'circle') p.arc(v('cx'), v('cy'), v('r'), 0, 7); if (f.localName === 'ellipse') p.ellipse(v('cx'), v('cy'), v('rx'), v('ry'), 0, 0, 7); if (f.localName === 'rect') p.rect(v('x'), v('y'), v('width'), v('height')); if (f.localName === 'line') { p.moveTo(v('x1'), v('y1')); p.lineTo(v('x2'), v('y2')) }
      x.save(); x.transform(m.a, m.b, m.c, m.d, m.e, m.f); x.globalAlpha = alpha * +s.opacity
      const paint = c => { const u = /url\("?#(.*?)"?\)/.exec(c); if (!u) return c; const g = win.document.getElementById(u[1]); const stop = g && g.querySelector('stop:last-of-type'); return stop ? win.getComputedStyle(stop).stopColor : 'transparent' }
      if (s.fill !== 'none') { x.fillStyle = paint(s.fill); x.fill(p) } if (s.stroke !== 'none') { x.strokeStyle = paint(s.stroke); x.lineWidth = parseFloat(s.strokeWidth) || 1; x.stroke(p) } x.restore()
    }
  }
}

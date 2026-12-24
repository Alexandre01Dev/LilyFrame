// The living page bends with the glass. A filter of the browser moves each of its points by the same sum as the shader that cuts its outline (`t` in GLASS_F),
// so page and glass agree; the page stays an ordinary page. Chromium does this on the graphics card, sixty times a second; the other browsers would not, and
// there the page stays flat behind the curved glass.
//
// What one presses must be what one sees, and the browser finds what is under the pointer without knowing of the filter. So the page is pushed aside, by whole
// pixels, until the point one sees is really there, and the filter pushes its picture back by as much: nothing moves to the eye.
export function bends() {
  if (!navigator.userAgentData || navigator.userAgentData.mobile) return false
  const g = document.createElement('canvas').getContext('webgl2', { failIfMajorPerformanceCaveat: true }); g?.getExtension('WEBGL_lose_context')?.loseContext(); return !!g // (nothing where there is no graphics card)
}
const NS = 'http://www.w3.org/2000/svg', MAP = [180, 105]; let made = 0

/** The address of a picture `w` x `h` whose points `at(i, j)` gives as [red, green], 0 to 255. It is written by hand, as a BMP: a browser that guards against tracking alters what a canvas gives back. */
function picture(w, h, at) {
  const row = (w * 3 + 3) & ~3, b = new Uint8Array(54 + row * h), head = new DataView(b.buffer), put = (where, ...v) => v.forEach((n, i) => head.setInt32(where + i * 4, n, true)); b.set([66, 77]); put(2, b.length, 0, 54, 40, w, -h, 1 | 24 << 16)
  for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) { const [x, y] = at(i, j), k = 54 + j * row + i * 3; b[k + 1] = Math.round(y); b[k + 2] = Math.round(x) }
  let text = ''; for (const v of b) text += String.fromCharCode(v); return 'data:image/bmp;base64,' + btoa(text)
}

/** Bends the element `el`, once `size` has said how. */
export function bend(el) {
  const put = (up, name, o) => { const n = document.createElementNS(NS, name); for (const k in o) n.setAttribute(k, o[k]); up.append(n); return n }, id = 'glass-' + ++made
  const svg = put(document.body, 'svg', { width: 0, height: 0, 'aria-hidden': true, style: 'position:absolute' }), filter = put(svg, 'filter', { id, filterUnits: 'userSpaceOnUse', 'color-interpolation-filters': 'sRGB' })
  // from a point one sees (-1 to 1) to the point of the page that is there, in heights of the page
  let bow = null, ratio = 1, span = 1, W = 1, H = 1, dx = 0, dy = 0
  const away = (u, v) => [u * v * v * bow[0] * ratio / 2, v * u * u * bow[1] / 2], [w, h] = MAP
  const map = more => picture(w, h, (i, j) => away((i + .5) / w * 2 - 1, (j + .5) / h * 2 - 1).map(v => 127.5 + v / span * 255 + more))
  // (The filter takes the nearest point: letters would have small steps. So the page is read twice, about half a point apart, and a very fine blur, less than a point, joins the two.)
  const maps = [0, 1].map(k => put(filter, 'feImage', { x: 0, y: 0, preserveAspectRatio: 'none', result: 'map' + k })), moves = [0, 1].map(k => put(filter, 'feDisplacementMap', { in: 'SourceGraphic', in2: 'map' + k, xChannelSelector: 'R', yChannelSelector: 'G', result: 'page' + k }))
  put(filter, 'feComposite', { in: 'page0', in2: 'page1', operator: 'arithmetic', k1: 0, k2: .5, k3: .5, k4: 0 }); const join = put(filter, 'feGaussianBlur', {}), back = put(filter, 'feOffset', { dx: 0, dy: 0 })
  return {
    get shift() { return [dx, dy] },
    /** The page is `l` wide and `k` high and has `dots` dots for each of its points; `by`: how much the picture bows, across and up (model.js). */
    size(l, k, dots, by) {
      W = l; H = k; if (by !== bow || Math.abs(l / k - ratio) > .01) { bow = by; ratio = l / k; span = Math.max(bow[0] * ratio, bow[1]) * 1.02; maps.forEach((n, i) => n.setAttribute('href', map(i - .5))) } const e = Math.ceil(span * H / 2) + 2; for (const [n, o] of [...maps.map(n => [n, { width: W, height: H }]), ...moves.map(n => [n, { scale: (span * H).toFixed(2) }]), [join, { stdDeviation: (.6 / dots).toFixed(3) }], [filter, { x: -e, y: -e, width: W + 2 * e, height: H + 2 * e }]]) for (const a in o) n.setAttribute(a, o[a])
      el.style.filter = `url(#${id})`
    },
    /** The pointer is on the point (`px`, `py`) of the page, as the browser finds it. Says whether the page had to be pushed. */
    aim(px, py) {
      const at = (p, l) => Math.max(-1, Math.min(1, p / l * 2 - 1)), [a, b] = away(at(px - dx, W), at(py - dy, H)).map(v => Math.round(v * H)); if (a === dx && b === dy) return false
      back.setAttribute('dx', dx = a); back.setAttribute('dy', dy = b); return true
    },
    /** The page is flat again. */
    stop() { svg.remove(); el.style.filter = '' },
  }
}

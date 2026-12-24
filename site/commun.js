// Outils communs aux maquettes : des volumes en CSS 3D, faits de planches, et un ressort.
export const { sin: S, cos: C, PI, abs, max, min, exp, hypot, atan2, round } = Math
export const borne = (v, a, b) => max(a, min(b, v)), mel = (a, b, t) => a + (b - a) * t
export const $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)]
export const calme = matchMedia('(prefers-reduced-motion: reduce)').matches
const rvb = c => { const m = /^#(..)(..)(..)$/.exec(c); return m ? m.slice(1).map(x => parseInt(x, 16)) : (c.match(/[\d.]+/g) || [90, 90, 90]).slice(0, 3).map(Number) }
export const fonce = (c, f) => { const [r, g, b] = rvb(c), k = v => round(borne(v * f, 0, 255)); return `rgb(${k(r)},${k(g)},${k(b)})` }
/** Les coins d'un rectangle arrondi, dans le sens des aiguilles d'une montre. */
export function arrondi(l, h, r, n = 3) {
  r = min(r, l / 2, h / 2); if (r < 1.5) return [[0, 0], [l, 0], [l, h], [0, h]]
  const P = []; for (const [cx, cy, a] of [[r, r, 180], [l - r, r, 270], [l - r, h - r, 0], [r, h - r, 90]]) for (let i = 0; i <= n; i++) { const t = (a + 90 * i / n) * PI / 180; P.push([cx + r * C(t), cy + r * S(t)]) }
  return P
}
/** Donne une epaisseur a un element : une planche par bord, eclairee selon son orientation. `haut` : une valeur CSS. */
export function prisme(e, points, haut, couleur) {
  e.querySelector(':scope > .planches')?.remove(); const g = document.createElement('i'); g.className = 'planches'; g.ariaHidden = 'true'
  points.forEach(([x, y], i) => {
    const [x2, y2] = points[(i + 1) % points.length], dx = x2 - x, dy = y2 - y, L = hypot(dx, dy); if (L < .3) return
    const p = document.createElement('b'); p.style.cssText = `width:${(L + .7).toFixed(2)}px;height:${haut};background:${fonce(couleur, .7 + .12 * dy / L + .13 * dx / L)};transform:translate3d(${x.toFixed(2)}px,${y.toFixed(2)}px,0) rotateZ(${(atan2(dy, dx) * 180 / PI).toFixed(2)}deg) rotateX(-90deg)`; g.append(p)
  }); e.prepend(g); return g
}
/** Un ressort : va vers `but`, s'endort quand il y est. */
export const ressort = (v = 0, raide = 60, frein = 13) => ({ v, but: v, d: 0, raide, frein, pas(dt) { this.d += ((this.but - this.v) * this.raide - this.d * this.frein) * dt; this.v += this.d * dt }, get dort() { return abs(this.but - this.v) < 2e-4 && abs(this.d) < 2e-4 } })

// Only for judging the picture: draws the scene once, at rest, and shows several crops of it. ?page=pond|white|dark &v=<w,h,zoom,x,y;...> &a=<aspect of the window it is seen in> &k=v options
import { tan, times, undo, at, along, cross, unit, add, frame, smooth } from './math.js'
import { scene } from './scene.js'
import { PICTURE } from './model.js'
import { standing, bulge } from './computer.js'
const q = new URLSearchParams(location.search), num = (k, d) => (q.has(k) ? +q.get(k) : d)
const load = u => new Promise(r => { const i = new Image(); i.onload = () => r(i); i.src = u })
const page = `bench-${q.get('page') || 'pond'}.png`, img = await load(page), pic = document.createElement('canvas'); pic.width = 512; pic.height = 384; pic.getContext('2d').drawImage(img, 0, 0, 512, 384)
const cv = document.createElement('canvas'), S = await scene(cv, { lang: q.get('lang') || 'en' }); S.picture(pic)
const W = num('W', 1440), H = num('H', 900), view = { ...standing(W / H), ...JSON.parse(q.get('view') || '{}') }
const L = view.look, C0 = at(S.SW, [0, 0, 0]), eye0 = [L[0], view.height, L[2] + view.away]
const Z = unit(add(eye0, L, -1)), X = unit(cross([0, 1, 0], Z)), Y = cross(Z, X), V = frame(X, Y, Z, eye0)
const focus = Math.max(8, (eye0[0] - C0[0]) * Z[0] + (eye0[1] - C0[1]) * Z[1] + (eye0[2] - C0[2]) * Z[2])
const ks = JSON.parse(q.get('ks') || '[]'); let nth = 0 // ks: other values for each cell, [{"KEY0":14,"SKYK":2},…]
const cells = (q.get('v') || '1440,900,1,0,0').split(';').map(s => s.split(',').map(Number)), all = document.querySelector('#all')
const D = num('d', 1); let first = true
for (const [w, h, z, x, y] of cells) { // z: how many times larger than in the window; x, y: the middle of the crop, -1 to 1 in the window
  const scale = z * H / h, fov = 2 * Math.atan(tan(view.fov / 2) / scale * (1)), sx = (view.shift[0] - x) * (W / H) / (w / h) * scale, sy = (view.shift[1] - y) * scale, shift = [sx, sy]
  S.resize(w, h, D); const f = 1 / tan(fov / 2), HW = PICTURE.w / 2, HH = PICTURE.h / 2, pw = 800, ph = 600
  const own = ks[nth++] || {}, args = { key: own.KEY0 ?? num('key', undefined), knobs: { ...Object.fromEntries([...q].filter(([k]) => k === k.toUpperCase() && k.length > 2).map(([k, v]) => [k, +v])), ...own }, view: V, eye: eye0, fov, shift, near: 0, tape: num('tape', 0), ghost: 1, cut: 0, glow: 1, time: num('t', 40), live: 0, rect: [0, 0, HW, HH, HH * h / tan(fov / 2) / focus], rings: new Float32Array(32), focus, lensing: num('lens', .5) * scale, led: 1, pressed: [], bend: [.05, -.014, num('bend', 1)] }
  if (first) { for (let i = 0; i < 15; i++) { S.draw(args); await new Promise(r => setTimeout(r, 4)) } first = false } S.draw(args); S.draw(args)
  const cell = document.createElement('div'); cell.className = 'cell'; cell.style.cssText = `width:${w}px;height:${h}px`; const i = await load(page); i.width = pw; i.height = ph
  const lens = [f * h / 2, 0, 0, 0, 0, -f * h / 2, 0, 0, -w / 2 * (1 + shift[0]), -h / 2 * (1 - shift[1]), 0, -1, 0, 0, 0, 0]
  const m = times(times(lens, undo(V)), times(S.SW, [2 * HW / pw, 0, 0, 0, 0, -2 * HH / ph, 0, 0, 0, 0, 1, 0, -HW, HH, 0, 1])).map((v, i, m) => v / m[15]); m[2] = m[6] = m[8] = m[9] = m[11] = m[14] = 0; m[10] = 1; i.style.transform = `matrix3d(${m.map(v => +v.toFixed(9)).join()})`
  if (num('bend', 1)) { const b = bulge(i); b.fit(pw, ph); b.set(num('bend', 1), HW * h * f / focus / pw) }
  const c = document.createElement('canvas'); c.width = cv.width; c.height = cv.height; c.style.cssText = `width:${w}px;height:${h}px`; c.getContext('2d').drawImage(cv, 0, 0); cell.append(i, c); all.append(cell)
}
window.done = true

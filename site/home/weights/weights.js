// The same page, weighed twice. Two windows float on the pond; under each one hangs what it weighs. The weights are solids:
// one can lift them, throw them, put one on the other or on a window, and the water answers. The heavy one is slow to come.
import { Scene, RATE } from './scene.js'
import { harbour } from './app.js'
import { light } from './light.js'
import { flower } from '../flora.js'
const { min, max, sin, hypot, exp, round, PI } = Math

/** What was measured: a line for each measure. `scale` is what the bottom of the pond stands for. A choice of system, or of
 *  processor and graphics card, appears by itself as soon as two lines differ by it. */
export const MEASURES = [
  { what: 'memory', system: 'windows', lily: 41.5, electron: 157.1, scale: 200 },
  { what: 'disk', system: 'windows', lily: 33.7, electron: 375.1, scale: 400 },
]
export const strings = {
  en: { title: 'The same page, weighed twice.', lead: 'One small app, made with LilyFrame, then with Electron. Pick up the weights: you will feel which is which.', what: 'What is weighed', memory: 'In memory', disk: 'On disk', unit: 'MB', more: 'Every measure, even where we lose', hold: (n, v) => `The weight of ${n}, ${v}. Enter picks it up or lets it go, the arrows move it.`,
    system: 'System', windows: 'Windows', macos: 'macOS', linux: 'Linux', draws: 'Drawn by', gpu: 'Graphics card', cpu: 'Processor',
    notes: { memory: 'All its processes, after ten seconds at rest, windows hidden. Windows 11, 6 December 2026, one run on each side, with a page of one line. This very app will be weighed on Windows, macOS and Linux before the site opens.', disk: 'The folder to ship. Windows x64, 6 December 2026, Electron 45.6.1. Tools that use the web view of the system, such as Tauri, take even less room.' } },
  fr: { title: 'La même page, pesée deux fois.', lead: 'Une petite application, faite avec LilyFrame, puis avec Electron. Soulevez les poids : vous sentirez lequel est lequel.', what: 'Ce qu’on pèse', memory: 'En mémoire', disk: 'Sur le disque', unit: 'Mo', more: 'Toutes les mesures, même celles où nous perdons', hold: (n, v) => `Le poids de ${n}, ${v}. Entrée le prend ou le lâche, les flèches le déplacent.`,
    system: 'Système', windows: 'Windows', macos: 'macOS', linux: 'Linux', draws: 'Dessiné par', gpu: 'Carte graphique', cpu: 'Processeur',
    notes: { memory: 'Tous les processus, après dix secondes au repos, fenêtres cachées. Windows 11, 6 décembre 2026, un essai de chaque côté, avec une page d’une ligne. Cette application-ci sera pesée sur Windows, macOS et Linux avant l’ouverture du site.', disk: 'Le dossier à livrer. Windows x64, 6 décembre 2026, Electron 45.6.1. Les outils qui passent par la vue web du système, comme Tauri, prennent encore moins de place.' } },
}
const TONES = [{ top: '#9CEBB8', mid: '#3F9F63', low: '#154A2C', deep: '#0C3320', edge: '#D2FFE2' }, { top: '#A3B7BF', mid: '#4F6570', low: '#1A262C', deep: '#17232A', edge: '#DCEBF0' }]
const NAMES = ['LilyFrame', 'Electron']

/** `water`: 'calm' (a gradient and a few shafts) or 'lit' (the net of light, the stems and their leaves). */
export function weights(root, { lang = document.documentElement.lang, water: look = 'calm' } = {}) {
  const t = strings[lang] ?? strings.en, number = v => v.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + ' ' + t.unit, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, whats = [...new Set(MEASURES.map(m => m.what))]
  root.classList.add('weights'); root.innerHTML = `<div class="pool"><canvas class="light" aria-hidden="true"></canvas><canvas class="back" aria-hidden="true"></canvas><svg class="lotus" width="1" height="1" aria-hidden="true">${flower(66, 'wl')}</svg><div class="harbour"></div><div class="harbour"></div><canvas class="front" aria-hidden="true"></canvas>${NAMES.map(n => `<p class="tag" aria-hidden="true"><b></b><span>${n}</span></p>`).join('')}${NAMES.map((_, i) => `<button type="button" class="hold" data-i="${i}"></button>`).join('')}</div>
  <div class="words"><h2>${t.title}</h2><p class="lead">${t.lead}</p><div class="choices"></div><p class="note"></p><a class="more" href="#">${t.more}</a></div><p class="aloud" aria-live="polite"></p>`
  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)], pool = $('.pool'), back = $('.back').getContext('2d'), front = $('.front').getContext('2d'), tags = $$('.tag'), holds = $$('.hold'), views = $$('.harbour'), lotus = $('.lotus'), chosen = { what: whats[0] }
  const scene = new Scene({ calm }), { world, water, rafts, irons, ropes, lines } = scene; let W = 0, H = 0, small = false, y0 = 0, seen = false, over = -1, rays = null, scale = 1

  // ---- what is weighed
  const measure = () => MEASURES.find(m => Object.keys(chosen).every(k => m[k] === undefined || m[k] === chosen[k])) ?? MEASURES[0]
  const choices = () => { // one row of buttons for each thing that differs between the measures
    const rows = ['what', 'system', 'draws'].map(k => [k, [...new Set(MEASURES.filter(m => k === 'what' || m.what === chosen.what).map(m => m[k]).filter(Boolean))]]).filter(([k, v]) => v.length > 1); for (const [k, v] of rows) if (!v.includes(chosen[k])) chosen[k] = v[0]
    $('.choices').innerHTML = rows.map(([k, v]) => `<div class="choice" role="radiogroup" aria-label="${t[k]}">${v.map(x => `<button type="button" role="radio" data-k="${k}" data-v="${x}" aria-checked="${chosen[k] === x}" tabindex="${chosen[k] === x ? 0 : -1}">${t[x]}</button>`).join('')}</div>`).join('') }
  const choose = (k, v, focus) => { chosen[k] = v; choices(); if (focus) $(`[data-k=${k}][data-v=${v}]`)?.focus(); tell(); wake() }
  const tell = () => { const m = measure(), v = [m.lily, m.electron]; scene.weigh(v, m.scale); $('.note').textContent = t.notes[m.what]; $('.aloud').textContent = NAMES.map((n, i) => `${n}, ${number(v[i])}`).join('. '); holds.forEach((b, i) => b.setAttribute('aria-label', t.hold(NAMES[i], number(v[i])))) }
  $('.choices').addEventListener('click', e => { const b = e.target.closest('button'); if (b) choose(b.dataset.k, b.dataset.v) })
  $('.choices').addEventListener('keydown', e => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key], b = e.target.closest('button'); if (!d || !b) return; e.preventDefault(); const l = [...b.parentNode.children]; const o = l[(l.indexOf(b) + d + l.length) % l.length]; choose(o.dataset.k, o.dataset.v, true) })

  // ---- the place
  const place = () => {
    W = pool.clientWidth; H = pool.clientHeight; small = W < 861; y0 = small ? 220 : 322; const d = min(2, devicePixelRatio || 1); for (const c of [back, front]) { c.canvas.width = round(W * d); c.canvas.height = round(H * d); c.setTransform(d, 0, 0, d, 0, 0) }
    rays?.size(W, H, scale); scene.place({ W, H, y0, room: small ? .62 : 1, windows: views.map(v => [v.offsetWidth, v.offsetHeight]), homes: small ? [.27, .73] : [.572, .815], sides: small ? [-30, W + 30] : [W * .43, W], margin: small ? 40 : 58 })
  }

  // ---- the picture
  const drawWater = (x, t) => { // calm: a gradient, wide shafts of light, a few specks that rise, and the warm light under each window
    let g = x.createLinearGradient(0, y0, 0, H); g.addColorStop(0, '#15505C'); g.addColorStop(.22, '#0E3742'); g.addColorStop(1, '#040E12'); x.save(); x.beginPath(); x.moveTo(0, H); for (let X = 0; X <= W + 6; X += 6) x.lineTo(X, water.at(X)); x.lineTo(W, H); x.fillStyle = g; x.fill(); x.clip(); x.globalCompositeOperation = 'lighter'
    for (const r of rafts) { const R = 190 * (small ? .7 : 1); g = x.createRadialGradient(r.x, y0 - 20, 4, r.x, y0 - 20, R); g.addColorStop(0, 'rgba(255,150,40,.30)'); g.addColorStop(1, 'rgba(255,150,40,0)'); x.fillStyle = g; x.fillRect(r.x - R - 10, y0 - 30, R * 2 + 20, R + 10) }
    for (let i = 0; i < 7; i++) { const X = W * (.04 + i * .155) + 26 * sin(t * .13 + i * 2), l = 40 + 34 * sin(i * 3.1) ** 2, o = .035 + .02 * sin(t * .5 + i * 1.3); g = x.createLinearGradient(0, y0, 0, y0 + 480); g.addColorStop(0, `rgba(150,235,232,${o})`); g.addColorStop(1, 'rgba(150,235,232,0)'); x.fillStyle = g; x.beginPath(); x.moveTo(X, y0 - 30); x.lineTo(X + l, y0 - 30); x.lineTo(X + l * 2.1 - 130, y0 + 480); x.lineTo(X - 130 - l * .6, y0 + 480); x.fill() }
    x.globalCompositeOperation = 'source-over'; x.fillStyle = '#BFE9E6'; for (let i = 0; i < 46; i++) { const X = (i * 197.3 + 14 * sin(t * .3 + i)) % W, Y = y0 + 20 + ((i * 91.7 - t * (3 + i % 4)) % (H - y0) + (H - y0)) % (H - y0); x.globalAlpha = .1 + .12 * (i % 3) / 2; x.beginPath(); x.arc(X, Y, .8 + (i % 3) * .5, 0, 7); x.fill() } x.globalAlpha = 1; x.restore()
  }
  const PADS = [[.045, 58], [.105, 0], [.205, 44], [.335, 34], [.425, 52], [.505, 0], [.695, 40], [.735, 26], [.965, 50]] // the leaves on the pond, seen from the side: where, how wide; 0 is a stem alone
  const stems = () => PADS.map(([x, r], i) => [x * W, r, 1.6 + (i * 7 % 5) * .42])
  const drawPad = (x, X, r) => { const a = water.at(X - r * .6), b = water.at(X + r * .6), G = x.createLinearGradient(0, -r * .12, 0, r * .14); G.addColorStop(0, '#5FAE6E'); G.addColorStop(.4, '#2F7A4B'); G.addColorStop(1, '#0F3B2A'); x.save(); x.translate(X, (a + b) / 2 - 1); x.rotate(Math.atan2(b - a, r * 1.2)); x.fillStyle = G; x.beginPath(); x.moveTo(-r, -r * .035); x.quadraticCurveTo(-r * .4, -r * .15, 0, -r * .09); x.quadraticCurveTo(r * .5, -r * .17, r, -r * .03); x.quadraticCurveTo(r * .55, r * .12, 0, r * .11); x.quadraticCurveTo(-r * .6, r * .12, -r, -r * .035); x.fill(); x.strokeStyle = '#A6E3A8A0'; x.lineWidth = 1.1; x.beginPath(); x.moveTo(-r, -r * .035); x.quadraticCurveTo(-r * .4, -r * .15, 0, -r * .09); x.quadraticCurveTo(r * .5, -r * .17, r, -r * .03); x.stroke(); x.restore() }
  const trace = (x, p, r = 0) => { x.beginPath(); if (!r) p.forEach(([a, b], i) => i ? x.lineTo(a, b) : x.moveTo(a, b)); else { const n = p.length, [a, b] = p[n - 1], [c, d] = p[0]; x.moveTo((a + c) / 2, (b + d) / 2); p.forEach(([a, b], i) => { const [c, d] = p[(i + 1) % n]; x.arcTo(a, b, (a + c) / 2, (b + d) / 2, r) }) } x.closePath() }
  const drawIron = (x, w, tone, lit) => {
    const s = w.size, ux = -w.s, uy = -w.c, my = s * .47, g = (r, list) => { const G = x.createLinearGradient(ux * r, my + uy * r, -ux * r, my - uy * r); for (const [k, c] of list) G.addColorStop(k, c); return G }, T = s * .39, B = s * .515, h = s * .94, body = [[-T, 0], [T, 0], [B, h], [-B, h]]; x.save(); x.translate(w.x, w.y); x.rotate(w.a); x.translate(-w.ox, -w.oy); x.lineJoin = x.lineCap = 'round'
    x.lineWidth = s * .1; x.strokeStyle = tone.low; x.beginPath(); x.arc(0, -s * .1, s * .115, 0, 7); x.stroke(); x.lineWidth = s * .062; x.strokeStyle = tone.mid; x.beginPath(); x.arc(0, -s * .1, s * .115, 0, 7); x.stroke(); x.lineWidth = s * .02; x.strokeStyle = tone.edge + 'B0'; x.beginPath(); x.arc(0, -s * .102, s * .128, PI * 1.12, PI * 1.75); x.stroke() // the ring
    trace(x, [[-s * .15, -s * .035], [s * .15, -s * .035], [s * .24, s * .03], [-s * .24, s * .03]]); x.fillStyle = tone.low; x.fill() // its foot
    trace(x, body, s * .085); x.fillStyle = g(s * .52, [[0, tone.top], [.09, tone.mid], [.55, tone.mid], [1, tone.low]]); x.fill(); x.save(); x.clip()
    const side = x.createLinearGradient(-B, 0, B, 0); side.addColorStop(0, '#ffffff26'); side.addColorStop(.16, '#ffffff00'); side.addColorStop(.8, '#00000000'); side.addColorStop(1, '#00000038'); x.fillStyle = side; x.fillRect(-B, 0, B * 2, h)
    trace(x, body, s * .085); x.lineWidth = s * .045; x.strokeStyle = g(s * .5, [[0, tone.edge + 'C0'], [.2, tone.edge + '22'], [.5, '#00000000'], [1, '#00000050']]); x.stroke()
    const c = [[-T * .74, s * .17], [T * .74, s * .17], [B * .73, h * .84], [-B * .73, h * .84]]; trace(x, c, s * .06); x.fillStyle = g(s * .36, [[0, '#0000004A'], [.3, '#00000026'], [1, '#00000014']]); x.fill(); x.lineWidth = max(1, s * .016); x.strokeStyle = g(s * .36, [[0, '#00000066'], [.45, '#00000000'], [1, tone.edge + '88']]); x.stroke() // the hollow of the casting, and the number in it
    if (s > 34) { const n = w.mb >= 100 ? round(w.mb).toString() : w.mb.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }); x.textAlign = 'center'; x.textBaseline = 'middle'; x.font = `600 ${(s * .27).toFixed(1)}px Inter,Fira,sans-serif`; x.fillStyle = tone.edge + '70'; x.fillText(n, 0, s * .5 + max(1, s * .012)); x.fillStyle = tone.deep; x.fillText(n, 0, s * .5) }
    if (!calm && w.wet > .1) { x.globalCompositeOperation = 'lighter'; x.lineWidth = max(1, s * .03); for (let k = 0; k < 3; k++) { x.strokeStyle = `rgba(150,240,228,${((.10 - k * .02) * w.wet * exp(-max(0, w.y - y0) / 380)).toFixed(3)})`; x.beginPath(); for (let a = -s * .6; a <= s * .6; a += s * .06) { const y = s * (.08 + k * .26) + s * .06 * sin(a / s * 6 + water.t * 1.1 + k * 2.1) + s * .03 * sin(a / s * 13 - water.t * 1.7 + k); a > -s * .6 ? x.lineTo(a, y) : x.moveTo(a, y) } x.stroke() } x.globalCompositeOperation = 'source-over' }
    if (lit) { x.fillStyle = '#ffffff14'; x.fillRect(-B, 0, B * 2, h) } x.restore(); x.restore()
  }
  const drawRope = (x, P) => { const way = () => { x.beginPath(); x.moveTo(P[0][0], P[0][1]); for (let j = 1; j < P.length - 1; j++) x.quadraticCurveTo(P[j][0], P[j][1], (P[j][0] + P[j + 1][0]) / 2, (P[j][1] + P[j + 1][1]) / 2); x.lineTo(P.at(-1)[0], P.at(-1)[1]) }; x.lineCap = 'round'; x.lineJoin = 'round'; for (const [c, w, dash] of [['#5F5743', 3.8, []], ['#CDBF9B', 2.6, []], ['#F3EAD0', 1.3, [2.4, 4.4]]]) { x.strokeStyle = c; x.lineWidth = w; x.setLineDash(dash); way(); x.stroke() } x.setLineDash([]) }
  const draw = () => {
    const x = back, y = water.t; x.clearRect(0, 0, W, H); if (rays) { rays.draw(water, rafts.map(r => [r.x, r.y, .85, 0]), H - (small ? 26 : 40), stems()); for (const [p, r] of PADS) if (r) drawPad(x, p * W, r * (small ? .62 : 1)); const X = W * (small ? .5 : .105), a = water.at(X - 30), b = water.at(X + 30); lotus.style.transform = `translate(${X.toFixed(1)}px,${((a + b) / 2 + 2).toFixed(1)}px) rotate(${(Math.atan2(b - a, 60) * .7).toFixed(4)}rad) scale(${small ? .62 : 1})` } else drawWater(x, y); x.font = `400 ${small ? 14 : 16}px Fira,sans-serif`; x.textBaseline = 'alphabetic'; const g0 = small ? 0 : W * .455
    for (let i = 1; i <= 4; i++) { const Y = round(y0 + i * 100 * scene.unit) + .5; x.strokeStyle = '#A8DAD72B'; x.lineWidth = 1; x.beginPath(); x.moveTo(g0, Y); x.lineTo(W, Y); x.stroke(); x.fillStyle = '#A3C8C5'; x.textAlign = small ? 'right' : 'left'; x.fillText(`${round(i * 100 / scene.zoom)} ${t.unit}`, small ? W - 12 : g0, Y - 7) }
    lines.forEach(P => P && drawRope(x, P)); irons.forEach((w, i) => { if (w.load > 3.5) drawIron(x, w, TONES[i], over === i || world.hand?.s === w) })
    if (!rays) { x.beginPath(); for (let X = 0; X <= W + 6; X += 6) x.lineTo(X, water.at(X)); x.strokeStyle = '#8FE0DC90'; x.lineWidth = 2; x.stroke() }
    for (const b of water.bubbles) { x.strokeStyle = '#C9F3EE88'; x.lineWidth = 1; x.beginPath(); x.arc(b.x, b.y, b.r, 0, 7); x.stroke(); x.fillStyle = '#E8FFFB55'; x.beginPath(); x.arc(b.x - b.r * .35, b.y - b.r * .35, b.r * .28, 0, 7); x.fill() }
    rafts.forEach((r, i) => { views[i].style.transform = `translate(${(r.x - r.w0 / 2).toFixed(2)}px,${(r.y - r.h0 / 2).toFixed(2)}px) rotate(${r.a.toFixed(4)}rad)` })
    const f = front; f.clearRect(0, 0, W, H); for (const r of rafts) { // the water that stands in front of a window
      const [l, , rr, b] = r.box; if (b < y0 - 60) continue; f.save(); f.translate(r.x, r.y); f.rotate(r.a); f.beginPath(); f.roundRect(-r.w0 / 2 - .5, -r.h0 / 2 - .5, r.w0 + 1, r.h0 + 1, 10.5); f.rotate(-r.a); f.translate(-r.x, -r.y); f.clip(); f.beginPath(); f.moveTo(l - 2, b + 4); for (let X = l - 2; X <= rr + 4; X += 6) f.lineTo(X, water.at(X)); f.lineTo(rr + 4, b + 4); const G = f.createLinearGradient(0, y0 - 10, 0, y0 + 130); G.addColorStop(0, rays ? '#1F636FB0' : '#15505CA8'); G.addColorStop(1, rays ? '#0B3440E0' : '#0E3742D8'); f.fillStyle = G; f.fill(); f.beginPath(); for (let X = l - 2; X <= rr + 4; X += 6) f.lineTo(X, water.at(X)); f.strokeStyle = rays ? '#C4FBF4C0' : '#8FE0DCC0'; f.lineWidth = rays ? 1.7 : 2; f.stroke(); f.restore() }
    f.fillStyle = '#D5FBF6'; for (const d of water.drops) { f.globalAlpha = .85; const L = min(9, hypot(d.vx, d.vy) * .012), a = Math.atan2(d.vy, d.vx); f.beginPath(); f.ellipse(d.x, d.y, d.r + L * .5, d.r * .8, a, 0, 7); f.fill() } f.globalAlpha = 1
    const h = world.hand; if (h) { const [a, b] = h.s.out(...h.at), d = hypot(h.x - a, h.y - b), k = min(1, d / 170); f.lineCap = 'round'; f.strokeStyle = '#3B0B22'; f.lineWidth = 6 - 3 * k; f.beginPath(); f.moveTo(a, b); f.lineTo(h.x, h.y); f.stroke(); f.strokeStyle = '#F78BB6'; f.lineWidth = 4 - 2.4 * k; f.stroke(); f.fillStyle = '#F78BB6'; f.beginPath(); f.arc(a, b, 4.5, 0, 7); f.fill(); f.beginPath(); f.arc(h.x, h.y, 6, 0, 7); f.fill(); f.fillStyle = '#3B0B22'; f.beginPath(); f.arc(h.x, h.y, 2.4, 0, 7); f.fill() }
    irons.forEach((w, i) => { const e = tags[i], s = w.size; e.firstChild.textContent = number(w.mb); const wide = e.wide = e.wide && e.long === e.firstChild.textContent.length ? e.wide : (e.long = e.firstChild.textContent.length, e.offsetWidth), Y = w.y - (small ? 24 : 36), far = s * .56 + (small ? 10 : 20), free = X => X + wide < W - 8 && X > (small ? 8 : W * .43) && !rafts.some(r => X < r.box[2] + 6 && X + wide > r.box[0] - 6 && Y < r.box[3] + 4 && Y + 74 > r.box[1]), sides = [w.x + far, w.x - far - wide], side = sides[e.left = free(sides[e.left ?? 0]) ? e.left ?? 0 : free(sides[1 - (e.left ?? 0)]) ? 1 - (e.left ?? 0) : sides[0] + wide > W - 8 ? 1 : 0], k = e.at && !calm ? .22 : 1; e.at = [(e.at?.[0] ?? side) + (side - (e.at?.[0] ?? side)) * k, (e.at?.[1] ?? Y) + (Y - (e.at?.[1] ?? Y)) * k]; e.style.transform = `translate(${e.at[0].toFixed(1)}px,${e.at[1].toFixed(1)}px)`; const b = holds[i], z = max(s * 1.06, 48); b.style.cssText = `width:${z.toFixed(1)}px;height:${(z * 1.12).toFixed(1)}px;transform:translate(${(w.x - z / 2).toFixed(1)}px,${(w.y - z * .62).toFixed(1)}px) rotate(${w.a.toFixed(3)}rad)` })
  }

  // ---- the hand
  const where = e => { const r = pool.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] }, reach = ([x, y]) => [max(small ? 0 : W * .43, min(W, x)), max(-150, min(H, y))]
  const grip = (el, s, e) => { if (e.button) return; const [x, y] = where(e); el.setPointerCapture(e.pointerId); e.preventDefault(); const inside = s.holds(x, y, 14); world.take(s, inside ? x : s.x, inside ? y : s.y); [world.hand.x, world.hand.y] = reach([x, y]); world.hand.id = e.pointerId; wake() }
  const follow = e => { if (world.hand?.id === e.pointerId) { [world.hand.x, world.hand.y] = reach(where(e)); wake() } }, free = e => { if (world.hand?.id === e.pointerId) { world.let(); wake() } }
  const listen = (el, s) => { el.addEventListener('pointerdown', e => grip(el, s(), e)); el.addEventListener('pointermove', follow); for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) el.addEventListener(n, free) }
  holds.forEach((b, i) => { listen(b, () => irons[i]); b.addEventListener('pointerenter', () => { over = i; wake() }); b.addEventListener('pointerleave', () => { if (over === i) over = -1; wake() })
    b.addEventListener('keydown', e => { const w = irons[i], mine = world.hand?.s === w, d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]; if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (mine) world.let(); else world.take(w, w.x, w.y) } else if (e.key === 'Escape' && mine) world.let(); else if (d) { e.preventDefault(); if (!mine) world.take(w, w.x, w.y); const h = world.hand; [h.x, h.y] = reach([h.x + d[0] * 34, h.y + d[1] * 34]) } else return; wake() }); b.addEventListener('blur', () => { if (world.hand?.s === irons[i] && world.hand.id === undefined) world.let() }) })
  views.forEach((v, i) => v.addEventListener('pointerdown', e => { const bar = e.target.closest('.bar'); if (bar) grip(bar, rafts[i], e) })); for (const v of views) { v.addEventListener('pointermove', follow); for (const n of ['pointerup', 'pointercancel']) v.addEventListener(n, free) }

  // ---- the loop: it runs in view only, and with less movement asked for, only after a gesture
  let last = 0, rest = 0, frame = 0, still = 0, slow = 0; const club = harbour(views, lang, { calm })
  const turn = now => { frame = 0; const dt = min(.05, (now - last) / 1000 || 0); last = now; rest += dt; let n = 0; while (rest >= 1 / RATE && n++ < 14) { scene.step(1 / RATE); rest -= 1 / RATE } if (n >= 14) rest = 0; scene.hang(1 / 60); draw(); still += dt; if (rays && dt > .026 && scale > .5 && ++slow > 40) { slow = 0; scale -= .25; rays.size(W, H, scale) } if (seen && (!calm || still < 4 || world.hand)) frame = requestAnimationFrame(turn) }
  const wake = () => { still = 0; if (seen && !frame) { last = performance.now(); frame = requestAnimationFrame(turn) } }
  const settle = () => { scene.live(7); draw() }
  /** Changes the look of the water. */
  const wear = v => { look = v; if (v === 'lit') { rays ??= light($('.light')); rays?.size(W, H, scale) } else rays = null; root.classList.toggle('lit', !!rays); lit.key = rays ? 'lit' : 'calm' }, lit = { key: '' }
  choices(); tell(); place(); wear(look); if (calm) { scene.came = true; settle() } else { scene.live(1); draw() }
  document.fonts?.ready.then(() => { for (const e of tags) e.wide = 0; place(); if (calm) settle(); else draw() })
  new ResizeObserver(() => { if (pool.clientWidth !== W || pool.clientHeight !== H) { place(); if (calm) settle(); else draw() } }).observe(pool)
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (e.intersectionRatio > .28 || e.intersectionRect.height > innerHeight * .55) scene.came = true; if (seen) { club.resume(); wake() } else club.pause() }, { threshold: [0, .1, .2, .3, .5] }).observe(pool)
  document.addEventListener('visibilitychange', () => { if (document.hidden) club.pause(); else if (seen) { club.resume(); wake() } })
  /** For the tests: `live(false)` stops the loop, `advance(2)` lives two seconds at once. */
  return { scene, choose, wear(v) { wear(v); draw(); wake() }, live(on) { seen = on; if (on) wake() }, advance(s) { scene.live(s); draw() } }
}

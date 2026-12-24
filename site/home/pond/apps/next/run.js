// The run, on the watch. The route is in the hand: pull it, or turn the crown, and the hills go by. Five pages look at the same runner:
// on the way, the heart, from near (the pace), from far (the sun), and on the whole route (the alert).
import { $, $$, PI, sin, cos, min, max, floor, round, clamp, mix, calm, rgb, shade, number, clock, line } from '../tools.js'
const { abs, exp, log, sign } = Math

// ---- Saturday 26 December 2026, from ten past eight. A hill is [km, metres, how steep], straight sides and a round top; one sees the highest, hence the folds between them
const soft = l => { const top = max(...l); return top + 2.2 * log(l.reduce((s, v) => s + exp((v - top) / 2.2), 0)) }, hills = l => km => soft([2, ...l.map(([c, h, k]) => h - k * (Math.hypot(km - c, .3) - .3))])
const pace = up => 390 * (1 + .036 * up + .0011 * up * up) // the seconds for one km, by the slope in %
const ROUTES = [
  [8.4, [[-.3, 9, 20], [.85, 16, 34], [2.2, 32, 46], [3.35, 15, 30], [5.39, 60, 66], [6.85, 25, 44], [8, 11, 26], [9, 7, 20]]],
  [6.1, [[-.3, 8, 20], [.8, 15, 40], [3.62, 84, 40], [5.2, 34, 48], [6.4, 8, 24]]],
].map(([long, l]) => {
  const high = hills(l), up = km => (high(km + .01) - high(km - .01)) * 5, time = [], beat = [], turns = []; let s = 0, b = 118
  for (let i = 0; i <= long * 50 + 1; i++) { const k = up(i / 50); if (i && i < long * 50 && k < 0 !== up(i / 50 - .02) < 0) turns.push(i / 50); time.push(s); beat.push(b); s += pace(k) / 50; b += (139 + k * 3.4 + i * .018 - b) * .055 } // every 20 metres: the seconds, the heart
  return { long, high, up, time, beat, turns, top: turns.reduce((a, b) => high(b) > high(a) ? b : a) }
})
const FAR = hills([[-.5, 40, 50], [.5, 60, 70], [1.7, 28, 55], [3.34, 93, 137], [4.5, 48, 60], [5.6, 70, 90]]) // the hills behind, where nobody runs today
const SUN = [8 + 43 / 60, 16 + 41 / 60], SKY = [[0, '#17205C'], [7, '#2C2F80'], [8.1, '#C9588A'], [8.75, '#FF8C6B'], [9.3, '#FFB890'], [10.2, '#FFE4D2'], [11.4, '#A9DEF0'], [12.2, '#86D3F5'], [14.8, '#86D3F5'], [15.7, '#D6E8EC'], [16.4, '#FFC9A0'], [16.9, '#FF7A59'], [17.6, '#A8478F'], [18.8, '#2C2F80'], [24, '#17205C']]
const HERE = 5.2, SLOW = .0128, PULL = [-.008, -.008, -.0021, .05, 1 / 17] // where the watch is opened; how fast one runs while nobody touches it, in km a second; what one pixel of the hand is worth on each page
const BELL = '<path d="M12 3a6 6 0 0 1 6 6c0 5 2 6 2 8H4c0-2 2-3 2-8a6 6 0 0 1 6-6ZM9.500 18.500h5a2.500 2.500 0 0 1-5 0Z"/><path class="off" d="M4 4L20 20"/>'
const flag = c => `<g class="flag"><path stroke="#0C1B4D" stroke-width="2.4" stroke-linecap="round" d="M0 0V-27"/><path fill="${c}" d="M1 -27H18L13.500 -20.500L18 -14H1Z"/></g>`

export default {
  id: 'run', device: 'watch', near: 0, small: [212, 228], glow: '#FF8C6B', name: { en: 'Run', fr: 'Course à pied' },
  words: {
    en: { told: ['Start', 'Uphill', 'Downhill soon', 'Downhill', 'Uphill soon', 'Flat', 'Nearly there', 'Finish', 'At the top'], effort: ['Easy', 'Steady', 'Hard', 'All out'], top: 'Highest', slope: ['#% uphill', '#% downhill'], mean: 'On average', sun: ['Sunrise', 'Sunset'], now: 'It is', rings: 'Rings at', quiet: 'The alert is off', after: 'After the finish', past: 'Already behind you', far: 'In', there: 'That’s', routes: ['Around the lake', 'The long climb'], route: 'Route', along: 'Along the route', tell: 'Tell me at', next: 'Next page', pages: ['the run', 'the heart', 'the pace', 'the sun', 'the alert'] },
    fr: { told: ['Départ', 'Ça monte', 'Bientôt la descente', 'Ça descend', 'Bientôt la montée', 'Terrain plat', 'Bientôt l’arrivée', 'Arrivée', 'Au sommet'], effort: ['Tranquille', 'Régulier', 'Soutenu', 'À fond'], top: 'Au plus haut', slope: ['Montée de # %', 'Descente de # %'], mean: 'En moyenne', sun: ['Lever du soleil', 'Coucher du soleil'], now: 'Il est', rings: 'Sonne à', quiet: 'L’alerte est coupée', after: 'Après l’arrivée', past: 'Déjà passé', far: 'Dans', there: 'Et voilà', routes: ['Le tour du lac', 'La grande côte'], route: 'Parcours', along: 'Le long du parcours', tell: 'Prévenez-moi à', next: 'Page suivante', pages: ['la course', 'le cœur', 'l’allure', 'le soleil', 'l’alerte'] },
  },
  html: t => `<svg class="view" data-key="box" aria-hidden="true"><ellipse class="arc"/><circle class="sun"/><path class="hill" fill="#3D7DF6"/><path class="hill" fill="#1D4FD0"/><line class="pole"/>${flag('#FFC42B')}${flag('#fff')}<path class="trail"/>${'<circle class="step"/>'.repeat(8)}<circle class="dot"/><path class="heart" d="M0 6L-6 -.5A3.700 3.700 0 0 1 -.9 -5.600L0 -4.700L.9 -5.600A3.700 3.700 0 0 1 6 -.5Z"/></svg>
    <div class="pull" role="slider" tabindex="0" aria-label="${t.along}" aria-valuemin="0"></div>
    <div class="page"><b class="far" data-key><i></i> <u>km</u></b><span class="told" data-key></span><em></em><button class="route" type="button"><span></span></button></div>
    <div class="page"><b><i></i> <u>bpm</u></b><span></span><em></em></div>
    <div class="page"><b><i></i> <u>/km</u></b><span></span><em></em></div>
    <div class="page"><b><i></i></b><span></span><em></em></div>
    <div class="page"><b><i></i> <u>km</u></b><span></span><em></em><div class="alert" role="slider" tabindex="0" aria-label="${t.tell}" aria-valuemin=".5" aria-valuemax="8"><span>${line(BELL)}</span></div></div>
    <p class="note" role="status"></p><button class="dots" type="button">${'<i></i>'.repeat(5)}</button>`,

  mount(e, changed, t, lang) {
    const handle = { glow: '#FF8C6B' }, set = (n, o) => { for (const k in o) n.setAttribute(k, o[k]) }, put = (n, s) => { s = String(s); if (n.textContent !== s) n.textContent = s }, move = (n, x, y, k) => n.setAttribute('transform', `translate(${x.toFixed(1)} ${y.toFixed(1)}) scale(${k.toFixed(3)})`)
    const [view, sun, arc, pole, trail, dot, heart, pull, pin, route, note, more] = ['.view', '.sun', '.arc', '.pole', '.trail', '.dot', '.heart', '.pull', '.alert', '.route', '.note', '.dots'].map(s => $(s, e)), ridges = $$('.hill', e), flags = $$('.flag', e), steps = $$('.step', e), pages = $$('.page', e), dots = $$('i', more)
    let W = 212, H = 228, m = 0, p = HERE, d = null, gap = 0 // m: 0 on the poster, 1 on the watch; p, d: the km of the runner on each; gap: how far he is from the middle of the picture
    let at = 0, near = [1, 0, 0, 0, 0], slide = 0, look = 0 // the page, how near one is to each, how far the finger pulls towards another; the hours that one looks ahead
    let other = 0, q = 0, level = 8, on = true, ring = 9, phase = 0 // the route, on its way to it (0 to 1), the alert, the seconds since it rang, the beats of the heart
    let trip = null, speed = 0, hand = null, pulled = false
    const both = f => q % 1 ? mix(f(ROUTES[0]), f(ROUTES[1]), q) : f(ROUTES[q]), high = v => both(r => r.high(v)), read = (k, v) => both(r => { const i = clamp(v, 0, r.long) * 50, n = floor(i); return mix(r[k][n], r[k][n + 1], i - n) }), hour = v => 8 + 1 / 6 + read('time', v) / 3600
    const km = v => number(v, lang, v % 1 ? 1 : 0) + ' km', span = s => { s = round(s); return `${floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }
    const told = (r, v) => { const up = r.up(v), soon = (r.turns.find(x => x > v + .001) ?? 99) - v < .25; return v < .03 ? 0 : v > r.long - .005 ? 7 : r.long - v < .401 ? 6 : abs(r.top - v) < .08 ? 8 : soon ? up > 0 ? 2 : 4 : abs(up) < .3 ? 5 : up > 0 ? 1 : 3 }

    // ---- the picture: each number is the sum of what it is on the poster and on the five pages, by how near one is to each
    const draw = () => {
      const X = W / 200, Y = H / 244, w = [1 - m, ...near.map(v => v * m)], S = (...v) => v.reduce((s, n, i) => s + n * w[i], 0), all = f => w.reduce((s, k, i) => k ? s + k * f(i) : s, 0)
      const D = d ?? p, r = ROUTES[m < .5 ? 0 : other], now = mix(p, D, m), long = both(r => r.long), cam = D - gap, base = high(D), hold = v => high(clamp(v, 0, long))
      const A = [-2.764, .5 - cam * .625, .5 - cam * .625, .62 - D / .42, .2, .09], B = [.5896, .625, .625, 1 / .42, .6 / long, .085] // a km stands at A + B km, from 0 on the left to 1 on the right
      const tops = [v => H * (.939 - .00395 * ROUTES[0].high(v)), v => (172 - .75 * high(v)) * Y, v => (176 - .9 * (read('beat', v) - 118)) * Y, v => (168 - 1.7 * (high(v) - base)) * Y, v => (199 - .24 * hold(v)) * Y, v => (186 - .7 * hold(v)) * Y]
      const backs = [u => H * (.939 - .00395 * FAR(1.642 + u * 1.696)), u => (178 - .72 * FAR(cam * .45 + (u - .5) * 1.6)) * Y, u => (158 - .62 * high((u - A[2]) / B[2])) * Y, u => (160 - .5 * FAR(D * .45 + (u - .5) * .9)) * Y, u => (192 - .2 * FAR(1.2 + u * 2.4)) * Y, u => (180 - .4 * FAR(1.2 + u * 2.4)) * Y]
      const front = u => all(i => tops[i]((u - A[i]) / B[i])), back = u => all(i => backs[i](u)), spot = (v, first = v) => [all(i => A[i] + B[i] * (i ? v : first)) * W, all(i => tops[i](i ? v : first))]
      const ridge = (f, a, b) => Array.from({ length: 81 }, (_, i) => { const u = mix(a, b, i / 80); return `${(u * W).toFixed(1)} ${f(u).toFixed(1)}` }).join('L'), foot = H + 2 + 8 * m; [back, front].forEach((f, i) => ridges[i].setAttribute('d', `M-9 ${foot}L${ridge(f, -.05, 1.05)}L${W + 11} ${foot}Z`))
      // the sky and the sun, by the hour
      const h = hour(D), v = h + look, sky = shade(SKY, mix(SKY[3][0], v, m)), light = rgb(sky).reduce((s, v, i) => s + v * [.3, .59, .11][i], 0) > 178; handle.glow = sky; e.style.setProperty('--sky', sky); e.style.color = light ? '#0C1B4D' : '#fff'; e.style.backgroundColor = m && m < 1 ? sky : ''; view.setAttribute('viewBox', `0 0 ${W.toFixed(1)} ${H.toFixed(1)}`)
      const a = PI * clamp((v - SUN[0]) / (SUN[1] - SUN[0]), -.4, 1.4), sx = (134 + (h - 8.75) * 30) * X, sy = 134 - (h - 8.75) * (h > 8.75 ? 40 : 110) // up to the words, never behind them
      set(sun, { cx: S(W * .64, sx, sx, sx, (100 - 78 * cos(a)) * X, sx), cy: S(H * .72, sy * Y, (sy + 4) * Y, sy * Y, (182 - 70 * sin(a)) * Y, (sy + 24) * Y), r: S(40, 28, 28, 28, 15, 24) }); set(arc, { cx: 100 * X, cy: 182 * Y, rx: 78 * X, ry: 70 * Y, opacity: w[4] * .6 })
      // the runner, what is behind and what is ahead
      const [x, y] = spot(D, p), size = S(6, 6, 0, 7, 3.5, 5); set(dot, { cx: x.toFixed(1), cy: (y - size + 1.5).toFixed(1), r: size.toFixed(2) }); move(heart, x, y - 12, S(0, 0, 2, 0, 0, 0) * (1 + .18 * exp(-5 * (phase % 1))))
      set(trail, { d: 'M' + ridge(front, max(-.05, spot(0)[0] / W), x / W), opacity: 1 - w[3] - w[4], 'stroke-width': 3 }); let back_ = D; steps.forEach((n, i) => { back_ -= 12 / pace(both(r => r.up(back_))); const [x, y] = spot(max(0, back_)); set(n, { cx: x, cy: y - 2, r: back_ < 0 ? 0 : S(0, 0, 0, 2.7, 0, 0), opacity: 1 - i / 9 }) })
      const alive = on && level <= r.long; [[level, alive], [long, true]].forEach(([v, yes], i) => { const [x, y] = spot(v); move(flags[i], x, y + 1, yes ? S(0, 1, 0, 1.2, 0, i ? .75 : 0) : 0) }); const post = (18 + 17 * level) * X, seen = clamp(w[5] * 2 - 1, 0, 1); set(pole, { x1: post, x2: post, y1: 118 * Y, y2: tops[5](level) + 1, opacity: seen })
      // the words of each page
      const sec = read('time', now), up = round(both(r => r.up(D))), bpm = round(read('beat', D)), next = max(0, SUN.findIndex(x => x > v + .005)), ahead = level > D && level <= r.long
      const say = [[number(floor(now * 10 + .01) / 10, lang, 1), t.told[told(r, now)], `${floor(sec / 60 + .01)} min`], [bpm, t.effort[[130, 148, 165, 999].findIndex(x => bpm < x)], `${t.top} ${round(max(bpm, ...r.beat.slice(0, D * 50)))}`], [span(pace(both(r => r.up(D)))), up ? t.slope[up < 0 ? 1 : 0].replace('#', abs(up)) : t.told[5], `${t.mean} ${span(D > .02 ? read('time', D) / D : pace(0))}`], [clock(SUN[next]), t.sun[next], `${t.now} ${clock(v)}`], [number(level, lang, level % 1 ? 1 : 0), !on ? t.quiet : level > r.long ? t.after : ahead ? `${t.rings} ${clock(hour(level))}` : t.past, ahead ? `${t.far} ${number(level - D, lang, 1)} km` : '']]
      say.forEach(([x, y, z], i) => { const g = pages[i]; put($('i', g), x); put($('span', g), y); put($('em', g), z); g.style.setProperty('--k', clamp(mix(+!i, near[i], m) * 2 - 1, 0, 1).toFixed(3)) })
      put($('span', route), t.routes[other]); route.ariaLabel = `${t.route}, ${t.routes[other]}`; pin.style.left = 18 + 17 * level - 24 + 'px'; pin.classList.toggle('off', !on); set(pin, { 'aria-valuenow': level, 'aria-valuetext': `${km(level)}, ${say[4][1]}` })
      set(pull, { 'aria-valuemax': at === 3 ? 24 : r.long, 'aria-valuenow': (at === 3 ? v : now).toFixed(2), 'aria-valuetext': [`${say[0][0]} km`, ...(at ? [$('b', pages[at]).textContent, say[at][1]] : say[0].slice(1))].join(', ') }); e.style.setProperty('--x', calm || ring > 1.2 ? '0px' : (5 * exp(-ring * 4) * sin(ring * 50)).toFixed(1) + 'px'); e.style.setProperty('--n', clamp(min(ring * 8, (2.6 - ring) * 4), 0, 1).toFixed(2))
    }

    // ---- time: one loop. While nobody touches anything it only draws the runner, twelve times a second, six on the poster
    let id = 0, last = 0, said = 0, awake = true, idle = false
    const wake = () => { idle = false; if (!id && awake) { last = performance.now(); id = requestAnimationFrame(tick) } }
    const tick = now => {
      id = 0; if (idle && now - last < (m ? 80 : 160)) { id = requestAnimationFrame(tick); return }
      const s = clamp((now - last) / 1000, 0, .2), ease = calm ? 1 : 1 - exp(-s * 9), beats = !calm && m === 1 && near[1] > 0, goal = [0, 0, 0, 0, 0]; last = now
      goal[at] = 1 - abs(slide); if (slide) goal[at + sign(slide)] = abs(slide); let moves = false; const come = (v, to) => { if (abs(to - v) < .002) return to; moves = true; return mix(v, to, ease) }
      near = near.map((v, i) => come(v, goal[i])); q = come(q, other); if (at !== 3) look = come(look, 0)
      if (trip) { trip.t = calm ? 1 : min(1, trip.t + s / trip.s); const k = trip.t; along(mix(trip.from, trip.to, k * k * (3 - 2 * k))); if (at !== 3) gap = come(gap, -.3); if (k === 1) trip = null }
      if (speed && !hand) { along(place() + speed * PULL[at] * s); speed *= exp(-s * 5); if (abs(speed) < 6) speed = 0 }
      if (ring < 3) ring += s; if (beats) phase += read('beat', d) / 60 * s; moves ||= !!trip || !!speed && !hand || ring < 3 || beats
      const runs = !calm && !hand && !trip && !speed && (m === 0 || m === 1 && at !== 3 && d < ROUTES[other].long); if (runs) { const step = SLOW * s; if (m) { go(d + step); gap = max(gap, min(gap + step, .2)) } else p = p > 6.42 ? 4.64 : p + step }
      idle = !moves; draw(); if (now - said > 32 || !moves) { said = now; changed() } if ((moves || runs) && awake) id = requestAnimationFrame(tick)
    }
    /** Brings the runner to `v` km. When he goes past the alert, it rings. */
    const go = v => { const was = d; d = clamp(round(v * 1e6) / 1e6, 0, ROUTES[other].long); if (on && was < level && d >= level) { ring = 0; note.innerHTML = line(BELL); note.append(`${t.there} ${km(level)}`) } }
    const place = () => at === 3 ? look : d, along = v => { if (at === 3) look = clamp(v, -hour(d), 23.98 - hour(d)); else go(v) }
    const turn = v => { at = clamp(v, 0, 4); slide = 0; trip = null; speed = 0; if (pages.some((n, i) => i !== at && n.contains(document.activeElement))) pull.focus({ preventScroll: true }); pages.forEach((n, i) => { n.inert = i !== at }); dots.forEach((n, i) => n.classList.toggle('on', i === at)); more.ariaLabel = `${t.next}, ${t.pages[(at + 1) % 5]}`; wake() }
    /** Runs to the next moment that counts: the top, the foot of a hill, the alert, the finish; then back to where one was. On the page of the sun, to its next one. */
    const next = () => { const r = ROUTES[other], h = hour(d), list = at === 3 ? SUN.map(v => v - h) : [...(at === 4 ? [] : r.turns), ...(on && level < r.long ? [level] : []), r.long].sort((a, b) => a - b), from = place(), to = list.find(v => v > from + .012) ?? (at === 3 ? 0 : HERE); speed = 0; trip = { from, to, t: 0, s: at === 3 ? 1.4 : clamp(.8 + abs(to - from) * .8, 0, 2.6) }; wake() }
    const plant = v => { level = clamp(round(v * 2) / 2, .5, 8); wake() }

    // ---- the hand: sideways the route, up and down the pages, and the alert by itself
    e.addEventListener('pointerdown', v => { trip = null; speed = 0; pulled = false; hand = { x: v.clientX, y: v.clientY, pin: v.target === pin, from: { x: v.target.offsetLeft + v.offsetX, y: v.target.offsetTop + v.offsetY, place: place(), level } } })
    e.addEventListener('pointermove', v => {
      if (hand && !v.buttons) { hand = null; wake() } if (!hand) return; const a = abs(v.clientX - hand.x), b = abs(v.clientY - hand.y) // a hand let go outside
      if (!hand.way) { if (max(a, b) > 5) { hand.way = hand.pin ? 'pin' : a > b ? 'along' : 'page'; pulled = true; pull.setPointerCapture(v.pointerId) } return } // from here on, places are given in the pixels of the page
      if (v.target !== pull) return; const { from, way } = hand, dx = v.offsetX - from.x, dy = v.offsetY - from.y
      if (way === 'pin') plant(from.level + dx / 17); else if (way === 'page') { slide = clamp(-dy / 150, -1, 1); if (at + sign(slide) < 0 || at + sign(slide) > 4) slide = 0 } else { const s = max(8, v.timeStamp - (hand.time ?? 0)) / 1000; speed = clamp(mix(speed, (dx - (hand.dx ?? 0)) / s, .5), -900, 900); along(from.place + dx * PULL[at]); hand.time = v.timeStamp; hand.dx = dx } wake()
    })
    for (const n of ['pointerup', 'pointercancel']) e.addEventListener(n, v => { if (!hand) return; const { way, time = 0 } = hand; hand = null; if (way === 'page') turn(at + (abs(slide) > .2 ? sign(slide) : 0)); if (v.timeStamp - time > 80) speed = 0; wake() })
    e.addEventListener('click', v => { const after = pulled && v.detail; pulled = false; if (after) return; const n = v.target; // the end of a pull is not a touch; a key is one
      if (n.closest('.dots')) turn((at + 1) % 5); else if (n.closest('.route')) { other = 1 - other; go(d); wake() } else if (n.closest('.alert')) { on = !on; wake() } else next() })
    e.addEventListener('wheel', v => { if (v.ctrlKey) return; const was = place(); trip = null; speed = 0; along(was + (abs(v.deltaX) > abs(v.deltaY) ? v.deltaX : v.deltaY) * (at === 3 ? .008 : .002)); if (place() !== was) { v.preventDefault(); wake() } }, { passive: false }) // the crown; at both ends of the route the site scrolls, and two fingers zoom the page
    e.addEventListener('keydown', v => {
      const side = { ArrowRight: 1, ArrowLeft: -1 }[v.key], up = { ArrowUp: 1, ArrowDown: -1 }[v.key], held = v.target === pin, press = v.key === 'Enter' || v.key === ' '
      if (held && side) plant(level + side * .5); else if (side) { trip = null; along(place() + side * (at === 3 ? .25 : .1)); wake() } else if (up) turn(at - up); else if (press && held) { on = !on; wake() } else if (press && [e, pull].includes(v.target)) next(); else return; v.preventDefault()
    })

    handle.grow = (o, w, k) => { m = o; W = w; H = k; draw(); if (o === 1) wake() }
    handle.shape = mode => { if (mode === 'small') { m = 0; [W, H] = [212, 228]; look = 0; ring = 9; near = [1, 0, 0, 0, 0]; turn(0) } else { if (d === null) { d = p; gap = clamp(p - 5.536, -.5, .5) } if (m) { m = 1; [W, H] = [200, 244] } } draw(); changed() }
    handle.pause = () => { awake = false; cancelAnimationFrame(id); id = 0 }; handle.resume = () => { awake = true; wake() }; turn(0); return handle
  },
}

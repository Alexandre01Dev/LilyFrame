// The tide, on the watch. The hour is in the hand. Four pages look at the same sea, the same boat and the same sun:
// from where one stands, from near (the wind), from far (the sun and the moon), and beside the tide post (the bell).
import { $, $$, PI, sin, cos, min, max, floor, round, atan2, clamp, mix, calm, rgb, shade, number, clock, line, HULL } from '../tools.js'
const { abs, exp, sign } = Math, RAD = PI / 180, NOW = 8.17, SPAN = 7.2 // NOW: ten past eight. SPAN: the hours that the face shows

// ---- Saturday 26 December 2026. The sea is the sum of three waves: the moon's, the sun's, and a small one from the shallows
const reed = t => 2.75 + 1.456 * cos((28.9841 * t - 12.27) * RAD) + .48 * cos((30 * t - 14) * RAD) + .113 * cos((57.9682 * t + 227.45) * RAD), windy = t => .3 + .86 * reed(t - .42)
const WIND = [[205, 27, 38], [210, 26, 37], [215, 25, 36], [230, 24, 35], [265, 21, 31], [280, 17, 25], [285, 13, 19], [280, 10, 15], [270, 9, 13], [255, 8, 12], [240, 9, 13], [225, 11, 16], [215, 13, 19], [205, 15, 22], [195, 18, 26], [190, 20, 30], [185, 23, 33], [185, 24, 35], [190, 24, 35], [195, 23, 33], [200, 22, 32], [205, 21, 30], [215, 20, 29], [225, 19, 27], [230, 18, 26]] // each hour: from where, knots, gusts
const wind = t => { const n = clamp(floor(t), 0, 23); return WIND[n].map((v, i) => mix(v, WIND[n + 1][i], t - n)) }, RISES = [8.1, 10.17, 16.07, 19.3] // sunrise, moonset, sunset, moonrise
const SKY = [[0, '#17205C'], [6.6, '#2C2F80'], [7.6, '#C2558C'], [8.2, '#FF8C6B'], [9.2, '#FFBE94'], [10, '#FFE4D2'], [11.2, '#A9DEF0'], [12, '#86D3F5'], [14.4, '#86D3F5'], [15.2, '#D6E8EC'], [15.9, '#FFC9A0'], [16.5, '#FF7A59'], [17.4, '#A8478F'], [18.6, '#2C2F80'], [24, '#17205C']]
/** The hours of the day when `f` changes its sign. */
const roots = f => { const all = []; for (let i = 0, a = f(0); i < 479; i++) { const b = f((i + 1) / 20); if (a < 0 !== b < 0) all.push((i + a / (a - b)) / 20); a = b } return all }
const GUSTS = roots(v => wind(v + .1)[1] - wind(max(0, v - .1))[1]) // when the wind is the weakest, then the strongest

// ---- the drawings
const post = v => 212 - v * 18.5, BELL = '<path d="M12 3a6 6 0 0 1 6 6c0 5 2 6 2 8H4c0-2 2-3 2-8a6 6 0 0 1 6-6ZM9.500 18.500h5a2.500 2.500 0 0 1-5 0Z"/><path class="off" d="M4 4L20 20"/>'
const BUOY = '<g class="buoy"><path fill="#EF4A31" d="M-9 -1H9L6 7H-6Z"/><path fill="#FFC42B" d="M-5 -2L-2 -15H2L5 -2Z"/><circle fill="#EF4A31" cy="-18" r="3"/></g>'
const POST = `<g class="post"><rect x="84" y="107" width="32" height="140" rx="5" fill="#FFF7E6"/><path stroke="#0C1B4D" stroke-width="2" d="${[1, 2, 3, 4, 5].map(v => `M84 ${post(v)}h9`).join('')}"/>${[1, 2, 3, 4, 5].map(v => `<text x="104" y="${post(v) + 4.6}">${v}</text>`).join('')}</g>`

export default {
  id: 'tide', device: 'watch', near: 0, small: [212, 228], glow: '#FF8C6B', name: { en: 'Tide', fr: 'Marée' },
  words: {
    en: { up: 'The tide is rising', down: 'The tide is going out', high: 'High water', low: 'Low water', day: 'The hour', ports: ['Reed Island', 'Windy Point'], port: 'Port', now: 'It is', knots: 'knots', gusts: 'gusts', from: ['North', 'North-east', 'East', 'South-east', 'South', 'South-west', 'West', 'North-west'], sky: ['Sunrise', 'Moonset', 'Sunset', 'Moonrise'], rings: 'Rings at', quiet: 'The bell is off', never: 'Not before tomorrow', tell: 'Tell me when the water reaches', there: 'The water is at', next: 'Next page', pages: ['the tide', 'the wind', 'the sun and the moon', 'the bell'] },
    fr: { up: 'La mer monte', down: 'La mer descend', high: 'Pleine mer', low: 'Basse mer', day: 'L’heure', ports: ['Île aux Roseaux', 'Pointe du Vent'], port: 'Port', now: 'Il est', knots: 'nœuds', gusts: 'rafales', from: ['Nord', 'Nord-est', 'Est', 'Sud-est', 'Sud', 'Sud-ouest', 'Ouest', 'Nord-ouest'], sky: ['Lever du soleil', 'Coucher de lune', 'Coucher du soleil', 'Lever de lune'], rings: 'Sonne à', quiet: 'La cloche est muette', never: 'Pas avant demain', tell: 'Prévenez-moi quand l’eau atteint', there: 'L’eau est à', next: 'Page suivante', pages: ['la marée', 'le vent', 'le soleil et la lune', 'la cloche'] },
  },
  html: t => `<svg class="view" data-key="box" aria-hidden="true"><ellipse class="arc"/><ellipse class="arc"/><circle class="sun"/><g class="moon"><circle fill="rgba(255,255,255,.22)" r="10"/><path fill="#EDEBFF" d="M0 -10A10 10 0 0 0 0 10A8.200 10 0 0 0 0 -10Z"/><circle fill="#CFCBEF" cx="-3" cy="-3" r="2.200"/><circle fill="#CFCBEF" cx="2.500" cy="2.500" r="2.800"/><circle fill="#CFCBEF" cx="-3.500" cy="5" r="1.400"/></g>${POST}<g class="sail">${HULL}</g>${BUOY}${BUOY}<path class="sea" fill="#3D7DF6"/><path class="sea" fill="#1D4FD0"/></svg>
    <div class="pull" role="slider" tabindex="0" aria-label="${t.day}" aria-valuemin="0" aria-valuemax="24"></div>
    <div class="page"><b class="hour" data-key></b><span class="told" data-key></span><em></em><button class="port" type="button"><span></span></button></div>
    <div class="page"><b><i></i> <u>${t.knots}</u></b><span></span><em></em></div>
    <div class="page"><b><i></i></b><span></span><em></em></div>
    <div class="page"><b><i></i> <u>m</u></b><span></span><em></em><div class="bell" role="slider" tabindex="0" aria-orientation="vertical" aria-label="${t.tell}" aria-valuemin="1" aria-valuemax="5"><span>${line(BELL)}</span></div></div>
    <p class="note" role="status"></p><button class="dots" type="button"><i></i><i></i><i></i><i></i></button>`,

  mount(e, changed, t, lang) {
    const handle = { glow: '#FF8C6B' }, set = (n, o) => { for (const k in o) n.setAttribute(k, o[k]) }, put = (n, s) => { if (n.textContent !== s) n.textContent = s }
    const view = $('.view', e), pull = $('.pull', e), pages = $$('.page', e), dots = $$('.dots i', e), seas = $$('.sea', e), arcs = $$('.arc', e), buoys = $$('.buoy', e), bell = $('.bell', e), port = $('.port', e), note = $('.note', e), sail = $('.sail', e)
    let W = 212, H = 228, m = 0, h = NOW // m: 0 on the poster, 1 on the watch
    let at = 0, near = [1, 0, 0, 0], slide = 0 // the page, how near one is to each, and how far the finger pulls towards another
    let other = 0, q = 0, level = 3, on = true, ring = 9 // the port, on its way to it (0 to 1), the bell, and the seconds since it rang
    let trip = null, speed = 0, swell = 0, known, turns = [], bells = [] // known: for which port and which bell the hours of the turns and of the bells were looked for
    const tide = v => q === 0 ? reed(v) : q === 1 ? windy(v) : mix(reed(v), windy(v), q), after = (list, v = h) => list.find(x => x > v + .01)

    // ---- the picture: each number is the sum of what it is on the poster and on the four pages, by how near one is to each
    const draw = () => {
      const what = `${q} ${on && level}`; if (known !== what) { known = what; turns = roots(v => tide(v + .01) - tide(v - .01)); bells = on ? roots(v => tide(v) - level) : [] }
      const now = mix(NOW, h, m), X = W / 200, Y = H / 244, K = near.map((v, i) => mix(+!i, v, m)), S = (poster, ...v) => v.reduce((s, n, i) => s + n * K[i] * m, poster * (1 - m)), [from, knots, gusts] = wind(now)
      const old = v => H * .86 - (1.9 + 1.9 * cos((v - 12.97) / 12.42 * 2 * PI)) / 3.8 * H * .34, high = v => 178 - (tide(v) - .77) * 12.4, wave = (u, k) => k * sin(u * 8 - swell), rough = .8 + knots * .27
      const top = (u, front) => S(old(4.6 + 6.8 * u - front * .9) + front * H * .1, (high(now + (u - .5) * SPAN - front * .9) + front * 27) * Y, (190 + front * 22 + wave(u * 1.1 + front * .4, rough)) * Y, (199 + front * 14 + wave(u + front, 1)) * Y, (post(tide(now)) + front * 15 + wave(u + front, 1.5)) * Y)
      const foot = H + 2 + 8 * m; seas.forEach((n, f) => { let d = `M-2 ${foot}`; for (let i = 0; i <= 48; i++) d += `L${(i === 0 ? -2 - 6 * m : i === 48 ? W + 2 + 6 * m : i / 48 * W).toFixed(1)} ${top(i / 48, f).toFixed(1)}`; n.setAttribute('d', d + `L${W + 2 + 6 * m} ${foot}Z`) })
      const sky = shade(SKY, now), light = rgb(sky).reduce((s, v, i) => s + v * [.3, .59, .11][i], 0) > 178; handle.glow = sky; e.style.setProperty('--sky', sky); e.style.color = light ? '#0C1B4D' : '#fff'; e.style.backgroundColor = m && m < 1 ? sky : ''; view.setAttribute('viewBox', `0 0 ${W.toFixed(1)} ${H.toFixed(1)}`)
      // the sun low and the moon high, as in winter: far away each one follows its own arc, elsewhere the same one
      const path = p => { const a = PI * clamp(p, -.5, 1.5), s = sin(a); return [cos(a), s, s < 0 ? -1.7 * (-s) ** .6 : s ** .6] }, [sx, sy, sz] = path((now - RISES[0]) / 7.97), [mx, my, mz] = path((now + (now < 12 ? 24 : 0) - RISES[3]) / 14.87), a = 100 - 72 * sx, b = 172 - 46 * sz, c = 100 - 72 * mx, d = 172 - 46 * mz, low = 16, dark = clamp((abs(now - 12.1) - 4.4) * 2, 0, 1) * 2.1
      set($('.sun', e), { cx: S(W * .6, a * X, a * X, (100 - 46 * sx) * X, a * X), cy: S(old(4.6 + 6.8 * .6) + 2, b * Y, (b + low) * Y, (199 - 44 * sy) * Y, (b + low) * Y), r: S(40, 26, 26, 14, 0) }); $('.moon', e).setAttribute('transform', `translate(${S(0, c, c, 100 - 80 * mx, c).toFixed(1)} ${S(150, d, d + low, 199 - 90 * my, d + low).toFixed(1)}) scale(${S(0, dark, dark, 1.7, 0).toFixed(3)})`)
      arcs.forEach((n, i) => set(n, { cx: 100 * X, cy: 199 * Y, rx: (i ? 80 : 46) * X, ry: (i ? 90 : 44) * Y, opacity: K[2] * m * .55 }))
      // the boat, the post, the buoys
      const slope = .5 * atan2(high(now + .1) - high(now - .1), 5.55) / RAD, gust = calm ? 0 : max(0, sin(swell * .37)) ** 8, lean = mix(knots, gusts, gust) * .9 + (calm ? 0 : sin(swell * .8) * rough * .5)
      sail.setAttribute('transform', `translate(${(S(100, 100, 100, 100, 44) * X).toFixed(1)} ${(S(old(NOW) / Y, high(now), 190 + wave(.55, rough), 199, post(tide(now))) * Y).toFixed(1)}) rotate(${S(0, slope, lean, 0, sin(swell) * 2).toFixed(1)}) scale(${S(0, .36, .8, .16, .3).toFixed(3)}) translate(-152 -138)`)
      $('.post', e).setAttribute('transform', `translate(0 ${((1 - K[3] * m) * 170).toFixed(1)})`); const seen = bells.filter(v => abs(v - now) < SPAN / 2)
      buoys.forEach((n, i) => { const v = seen[i]; n.setAttribute('transform', v === undefined ? 'scale(0)' : `translate(${((v - now) / SPAN * 200 + 100) * X} ${high(v) * Y}) rotate(${(abs(v - now) < .3 && ring < 3 ? 24 * exp(-ring * 1.6) * sin(ring * 14) : 0).toFixed(1)}) scale(${(K[0] * m * min(1, (SPAN / 2 - abs(v - now)) * 3)).toFixed(3)})`) })
      // the words of each page
      const slack = turns.find(v => abs(v - now) < .25), told = slack ? tide(slack) > 2.75 ? t.high : t.low : tide(now + .05) > tide(now) ? t.up : t.down, rise = RISES.findIndex(v => v > now + .01), i = rise < 0 ? 0 : rise, due = after(bells, now), metres = number(level, lang, 1), is = `${t.now} ${clock(now)}`
      const say = [[clock(now), told, number(tide(now), lang, 2) + ' m'], [`${round(knots)}`, `${t.from[round(from / 45) % 8]}, ${t.gusts} ${round(gusts)}`, is], [clock(RISES[i]), t.sky[i], is], [metres, on ? due ? `${t.rings} ${clock(due)}` : t.never : t.quiet, is]]
      say.forEach(([x, y, z], i) => { const p = pages[i]; put($('i', p) ?? $('b', p), x); put($('span', p), y); put($('em', p), z); p.style.setProperty('--k', clamp(K[i] * 2 - 1, 0, 1).toFixed(3)) })
      put($('span', port), t.ports[other]); port.setAttribute('aria-label', `${t.port}, ${t.ports[other]}`); bell.style.top = post(level) - 22 + 'px'; bell.classList.toggle('off', !on); set(bell, { 'aria-valuenow': level.toFixed(1), 'aria-valuetext': `${metres} m, ${say[3][1]}` })
      set(pull, { 'aria-valuenow': now.toFixed(2), 'aria-valuetext': [clock(now), ...(at ? [$('b', pages[at]).textContent, say[at][1]] : say[0].slice(1))].join(', ') }); e.style.setProperty('--x', calm || ring > 1.2 ? '0px' : (5 * exp(-ring * 4) * sin(ring * 50)).toFixed(1) + 'px'); e.style.setProperty('--n', clamp(min(ring * 8, (2.6 - ring) * 4), 0, 1).toFixed(2))
    }

    // ---- time: one loop, and only while something moves
    let id = 0, last = 0, said = 0, awake = true
    const wake = () => { if (!id && awake) { last = performance.now(); id = requestAnimationFrame(tick) } }
    const tick = now => {
      id = 0; const s = clamp((now - last) / 1000, 0, .05), ease = calm ? 1 : 1 - exp(-s * 9), blows = !calm && m === 1 && near[1] > 0, goal = [0, 0, 0, 0]
      goal[at] = 1 - abs(slide); if (slide) goal[at + sign(slide)] = abs(slide); let moves = false; const come = (v, to) => { if (abs(to - v) < .002) return to; moves = true; return mix(v, to, ease) }
      near = near.map((v, i) => come(v, goal[i])); q = come(q, other)
      if (trip) { trip.t = calm ? 1 : min(1, trip.t + s / trip.s); const k = trip.t; go(mix(trip.from, trip.to, k * k * (3 - 2 * k))); if (k === 1) trip = null }
      if (speed && !hand) { go(h + speed * s); speed *= exp(-s * 5); if (abs(speed) < .06) speed = 0 }
      if (ring < 3) ring += s; if (blows) swell += s * (1.3 + wind(h)[1] * .08); last = now
      moves ||= !!trip || !!speed && !hand || ring < 3 || blows; draw(); if (now - said > 32 || !moves) { said = now; changed() } if (moves && awake) id = requestAnimationFrame(tick)
    }
    /** Brings the hour to `v`. When it goes past the height of the bell, the bell rings. */
    const go = v => { const was = h; h = clamp(v, 0, 23.98); if (on && h > was && tide(was) < level !== tide(h) < level) { ring = 0; note.innerHTML = line(BELL); note.append(`${t.there} ${number(level, lang, 1)} m`) } }
    const turn = p => { at = clamp(p, 0, 3); slide = 0; if (pages.some((n, i) => i !== at && n.contains(document.activeElement))) pull.focus({ preventScroll: true }); pages.forEach((n, i) => { n.inert = i !== at }); dots.forEach((n, i) => n.classList.toggle('on', i === at)); $('.dots', e).setAttribute('aria-label', `${t.next}, ${t.pages[(at + 1) % 4]}`); wake() }
    /** Sails to the next moment that counts on this page; after the last one, back to ten past eight. */
    const next = () => { const list = [[...turns, ...bells].sort((a, b) => a - b), GUSTS, RISES, bells][at], to = (after(list) ?? NOW - .0007) + .0007; speed = 0; trip = { from: h, to, t: 0, s: clamp(.7 + abs(to - h) * .22, 0, 2.4) }; wake() }
    const lift = v => { level = clamp(round(v * 10) / 10, 1, 5); wake() }

    // ---- the hand: sideways the hours, up and down the pages, and the bell by itself
    let hand = null, pulled = false
    e.addEventListener('pointerdown', v => { trip = null; speed = 0; pulled = false; hand = { x: v.clientX, y: v.clientY, bell: v.target === bell, from: { x: v.target.offsetLeft + v.offsetX, y: v.target.offsetTop + v.offsetY, h, level } } })
    e.addEventListener('pointermove', v => {
      if (!hand) return; const a = abs(v.clientX - hand.x), b = abs(v.clientY - hand.y)
      if (!hand.way) { if (max(a, b) > 5) { hand.way = hand.bell ? 'bell' : a > b ? 'hour' : 'page'; pulled = true; pull.setPointerCapture(v.pointerId) } return } // from here on, places are given in the pixels of the page
      if (v.target !== pull) return; const { from, way } = hand, dx = v.offsetX - from.x, dy = v.offsetY - from.y
      if (way === 'bell') lift(from.level - dy / 18.5); else if (way === 'page') { slide = clamp(-dy / 150, -1, 1); if (at + sign(slide) < 0 || at + sign(slide) > 3) slide = 0 } else { const was = h, s = max(8, v.timeStamp - (hand.time ?? 0)) / 1000; go(from.h - dx / 200 * SPAN); speed = clamp(mix(speed, (h - was) / s, .5), -9, 9); hand.time = v.timeStamp } wake()
    })
    for (const n of ['pointerup', 'pointercancel']) e.addEventListener(n, v => { if (!hand) return; if (hand.way === 'page') turn(at + (abs(slide) > .2 ? sign(slide) : 0)); if (v.timeStamp - (hand.time ?? 0) > 80) speed = 0; hand = null; wake() })
    e.addEventListener('click', v => { if (pulled) { pulled = false; return } const n = v.target; if (n.closest('.dots')) turn((at + 1) % 4); else if (n.closest('.port')) { other = 1 - other; wake() } else if (n.closest('.bell')) { on = !on; wake() } else next() })
    let rolled = 0, quiet = 0; e.addEventListener('wheel', v => { // one movement of the wheel, one page; after the last one, the site scrolls
      const side = abs(v.deltaX) > abs(v.deltaY), to = at + sign(v.deltaY); if (v.timeStamp - quiet > 160) rolled = 0; quiet = v.timeStamp; if (!side && rolled !== null && (to < 0 || to > 3)) return
      v.preventDefault(); if (side) { trip = null; go(h + v.deltaX / 200 * SPAN * .6); wake() } else if (rolled !== null && abs(rolled += v.deltaY) > 24) { turn(to); rolled = null }
    }, { passive: false })
    e.addEventListener('keydown', v => {
      const side = { ArrowRight: 1, ArrowLeft: -1 }[v.key], up = { ArrowUp: 1, ArrowDown: -1 }[v.key], held = v.target === bell, press = v.key === 'Enter' || v.key === ' '
      if (held && (side || up)) lift(level + (side || up) * .1); else if (side) { trip = null; go(h + side * .25); wake() } else if (up) turn(at - up); else if (press && held) { on = !on; wake() } else if (press && v.target === pull) next(); else return; v.preventDefault()
    })

    handle.grow = (o, w, k) => { m = o; W = w; H = k; draw() }
    handle.shape = mode => { if (mode === 'small') { m = 0; [W, H] = [212, 228]; trip = null; speed = 0; ring = 9; near = [1, 0, 0, 0]; turn(0) } else if (m) { m = 1; [W, H] = [200, 244] } draw(); changed() }
    handle.pause = () => { awake = false; cancelAnimationFrame(id); id = 0 }; handle.resume = () => { awake = true; wake() }; turn(0); return handle
  },
}

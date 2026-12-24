// The thermostat: its colour is the warmth, and its ring sets whatever the glass shows
import { $, $$, PI, sin, cos, min, max, round, floor, atan2, clamp, mix, blend, shade, calm, number, clock, line } from '../tools.js'
const { abs, exp, hypot } = Math, TODAY = 5, SWING = 2.36, LESS = 2.5 // Saturday; the ring goes from -SWING to SWING; how much cooler outside the warm hours
const WARMTH = [[14, '#4C8DFF'], [17, '#56C5E8'], [19, '#9AD268'], [21.5, '#FFB534'], [24, '#FF8038'], [28, '#EE4035']], POSTER = 7.5 / 14
const point = (r, a) => `${(84 + r * sin(a)).toFixed(2)} ${(84 - r * cos(a)).toFixed(2)}`, turn = (r, a, b) => `M${point(r, a)}A${r} ${r} 0 ${b - a > PI ? 1 : 0} 1 ${point(r, b)}`, angle = h => h / 12 * PI, apart = (a, b) => abs((a - b + 36) % 24 - 12)

// ---- the warm hours of the three rooms: a week day, Saturday, Sunday
const WEEKS = [[[[6.5, 8.5], [17, 22.5]], [[7, 23]], [[8, 22.5]]], [[[6.5, 8], [18.5, 20.5]], [[6.5, 10], [18, 21]], [[8, 13.5], [18.5, 20.5]]], [[[6.25, 7.5], [21, 22.5]], [[6.5, 9], [20.5, 23]], [[7.5, 9.5], [20.5, 22.5]]]]
const copy = l => l.map(p => [...p]), quarter = h => round(h * 4) / 4
/** Puts warm hours in order: those that touch become one, the empty ones go. */
const tidy = l => copy(l).sort((p, q) => p[0] - q[0]).reduce((out, [a, b]) => { const z = out.at(-1); if (z && a <= z[1] + .01) z[1] = max(z[1], b); else if (b - a > .1) out.push([a, b]); return out }, [])

const ICONS = {
  0: 'M4 11.5L12 4.5L20 11.5M6.5 9.5V19.5H17.5V9.5', 1: 'M4.5 8.5H19.5V19H4.5ZM9 8.5V5H15V8.5', 2: 'M19.5 14.5A8 8 0 1 1 9.5 4.5A6.5 6.5 0 0 0 19.5 14.5Z', 3: 'M12.5 3.5C13 7.5 17.5 9.5 17.5 14.5A5.5 5.5 0 0 1 6.5 14.5C6.5 12 7.5 10.5 9 9C9.5 10.5 10.5 11 11.5 11C12.8 9 13 6.5 12.5 3.5Z',
  week: 'M4.5 6H19.5V19.5H4.5ZM4.5 10.5H19.5M8.5 3.5V7M15.5 3.5V7', sets: 'M4 8H12.5M17.5 8H20M4 16H6.5M11.5 16H20M15 5.5a2.5 2.5 0 1 1-.01 0M9 13.5a2.5 2.5 0 1 1-.01 0', close: 'M6.5 6.5L17.5 17.5M17.5 6.5L6.5 17.5', add: 'M12 5.5V18.5M5.5 12H18.5', lock: 'M6 11H18V19.5H6ZM8.5 11V8A3.5 3.5 0 0 1 15.5 8V11',
}
const icon = n => line(`<path d="${ICONS[n]}"/>`), HOUR = 'role="slider" tabindex="0" aria-valuemin="0" aria-valuemax="24"', time = () => performance.now(), hear = (n, kinds, f) => { for (const k of kinds.split(' ')) n.addEventListener(k, f) }

export default {
  id: 'heat', device: 'wall', near: 0, small: [160, 256], glow: '#FFB534', name: { en: 'Thermostat', fr: 'Thermostat' },
  words: {
    en: { dial: 'Temperature', on: 'The heating is on', off: 'Nothing to do', cool: 'Cooling down', rooms: ['Living room', 'Kitchen', 'Bedroom'], week: 'Week', close: 'Close', add: 'Add warm hours', sets: 'Settings', ways: ['Home', 'Away', 'Night', '1 hour'], names: ['At home', 'Away', 'Night', 'Warmer'], how: 'Follows the week', all: 'everywhere', till: 'until', more: '# left', light: 'Brightness', lock: 'Lock', locked: 'Locked', keep: 'Hold it', days: ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'], many: 'days', to: 'to', whole: 'The whole week', warm: 'warm', ends: ['start', 'end'], gone: 'removed', curve: 'Curve of the day' },
    fr: { dial: 'Température', on: 'Le chauffage tourne', off: 'Rien à faire', cool: 'La pièce refroidit', rooms: ['Salon', 'Cuisine', 'Chambre'], week: 'Semaine', close: 'Fermer', add: 'Ajouter des heures', sets: 'Réglages', ways: ['Maison', 'Absent', 'Nuit', '1 heure'], names: ['À la maison', 'Absent', 'Nuit', 'Plus chaud'], how: 'Suit la semaine', all: 'partout', till: 'jusqu’à', more: 'Encore #', light: 'Luminosité', lock: 'Verrouiller', locked: 'Verrouillé', keep: 'Maintenez', days: ['Lundi', 'Mardi', 'Mercredi', 'Jeudi', 'Vendredi', 'Samedi', 'Dimanche'], many: 'jours', to: 'à', whole: 'Toute la semaine', warm: 'au chaud', ends: ['début', 'fin'], gone: 'retiré', curve: 'Courbe du jour' },
  },
  html: t => {
    const row = (kind, name, list) => `<div class="row" role="group" aria-label="${name}">${list.map(([top, name], i) => `<button type="button" data-${kind}="${i}">${top}<span>${name}</span></button>`).join('')}</div>`, view = 'viewBox="0 0 168 168"'
    return `<i class="glass"></i><div class="dial" data-key role="slider" tabindex="0" aria-valuemin="0" aria-valuemax="100"><svg class="one" ${view}><path class="track" d="${turn(68, -SWING, SWING)}"/><path class="warm"/><circle class="knob" r="11"/></svg><svg class="day" ${view}><circle class="track" cx="84" cy="84" r="68"/><path class="hours"/><path class="warm"/><circle class="spot"/><path class="sign" d="M90 40.5A6.5 6.5 0 1 1 82.5 31.5A5.5 5.5 0 0 0 90 40.5Z"/><circle class="sign" cx="84" cy="131" r="3.4"/><circle class="rays" cx="84" cy="131" r="7"/></svg><div class="pins"></div><b></b><small></small></div>
<div class="told"><strong data-key></strong><span data-key></span></div><button type="button" class="door"></button><button type="button" class="door more"></button>
${row('room', t.dial, t.rooms.map(n => ['<b></b>', n]))}${row('way', t.ways[0], t.ways.map((n, i) => [icon(i), n]))}<div class="week"><svg class="land" viewBox="0 0 240 44" ${HOUR} aria-label="${t.curve}"><path/><path class="past"/><path class="rule"/><circle/></svg><div class="days" role="group" aria-label="${t.week}"><i></i><svg viewBox="0 0 240 38"><path d="M5.14 7H240"/><g></g></svg>${t.days.map((n, i) => `<button type="button" data-day="${i}" aria-label="${n}">${n[0]}</button>`).join('')}</div></div>${row('set', t.sets, [['<b></b>', 'Celsius'], ['<b></b>', 'Fahrenheit'], [icon('lock'), t.lock]])}`
  },
  mount(e, changed, t, lang) {
    const [dial, one, day, pins, land, days, big, small, title, words] = ['.dial', '.one', '.day', '.pins', '.land', '.days', '.dial>b', 'small', 'strong', '.told span'].map(q => $(q, e)), [left, right] = $$('.door', e), panels = $$('.row,.week', e), [rooms, ways, sets, week] = ['room', 'way', 'set', 'day'].map(k => $$(`[data-${k}]`, e)), born = time(), handle = {}
    let m = 0, page = 0, live = false, run = 0, then = 0, told = 0, timer = 0, later = 0 // m: 0 the poster, 1 the wall; page: the dial, the house, the week, the settings
    let on = 0, way = 0, end = 0, unit = 0, bright = 1, locked = false, from = TODAY, to = TODAY // the room, how the house lives, when its hour ends; the days taken
    let hold = null, last = null, look = null, line = [], strips = '' // what the finger holds, what it held (the glass says it until later), the hour it reads
    const T = [21.5, 19, 17], aside = [0, 16, 17], plan = WEEKS.map(w => Array.from({ length: 7 }, (_, d) => copy(w[max(0, d - 4)])))

    // ---- the house
    const now = () => 8 + 1 / 6 + (time() - born) / 36e5, rest = () => max(0, end - time()) / 1000, more = i => (way && 2) - (plan[i][TODAY].some(([a, b]) => now() >= a && now() < b) ? 0 : LESS), goal = i => aside[way] || clamp(T[i] + more(i), 14, 28)
    /** The temperature of a room each quarter of an hour, from `v` at the quarter `n`: 1.6° an hour up, 0.4° down. */
    const course = (i, list, v, n = 0) => { const l = [], go = (v, to, k) => v + clamp(to - v, -.1, .4) * k; for (; n <= 96; n++) { l.push(v); const k = list.reduce((s, [a, b]) => s + max(0, min(b, n / 4 + .25) - max(a, n / 4)), 0) * 4; v = go(go(v, T[i], k), T[i] - LESS, 1 - k) } return l }
    const whole = (i, d, list) => course(i, list, course(i, plan[i][(d + 6) % 7], T[i] - LESS).at(-1)), past = T.map((_, i) => whole(i, TODAY, plan[i][TODAY])), read = (l, h) => { const n = min(95, floor(h * 4)); return mix(l[n], l[n + 1], h * 4 - n) }
    const far = v => round(v * 1.8 + 32), deg = (v, low = 1) => (unit ? far(v) : number(v, lang, low, 1)) + '°', notch = v => unit ? (far(v) - 32) / 1.8 : round(v * 2) / 2, minutes = s => `${floor(s / 60)}:${String(floor(s) % 60).padStart(2, '0')}`

    // ---- what the ring sets, from 0 to 1, and its colour
    const RING = {
      heat: { get: () => (goal(on) - 14) / 14, put: f => { const v = notch(14 + f * 14); if (aside[way]) aside[way] = v; else T[on] = clamp(v - more(on), 14, 28) }, step: 1 / 28, text: f => deg(notch(14 + f * 14)), hue: () => goal(on), name: t.dial },
      hour: { get: () => rest() / 3600, put: f => { end = time() + max(1, round(f * 60)) * 6e4 }, step: 1 / 60, text: f => minutes(hold ? max(1, round(f * 60)) * 60 : round(f * 3600)), hue: () => 25, name: t.names[3] },
      light: { get: () => (bright - .2) / .8, put: f => { bright = .2 + round(f * 16) / 20 }, step: 1 / 16, text: f => 20 + round(f * 16) * 5 + (lang === 'fr' ? ' %' : '%'), hue: () => 21.5, name: t.light },
    }, kind = () => page === 3 ? 'light' : page === 1 && way === 3 ? 'hour' : 'heat', share = a => clamp(a / SWING / 2 + .5, 0, 1)

    // ---- the warm hours of the days taken
    const taken = () => [min(from, to), max(from, to)], put = l => { for (let [d, z] = taken(); d <= z; d++) plan[on][d] = tidy(l) }, list = () => plan[on][from], done = (side, l) => { last = { side, now: l }; later = time() + 1200 }
    /** What the finger takes at the hour `h`: an end of an arc (side 0 or 1), the arc (2), or nothing: it draws a new one (3). */
    const grab = h => {
      const l = copy(list()), inside = l.findIndex(([a, b]) => h > a && h < b); let near = 1.2, i = inside, side = 2; l.forEach((p, n) => p.forEach((x, s) => { const d = apart(h, x); if (d < near && (n !== inside || d < (p[1] - p[0]) * .35)) { near = d; i = n; side = s } }))
      if (i < 0) { side = 3; i = l.push([h, h]) - 1 } const [p] = l.splice(i, 1); S.off = side < 2 ? p[side] - h : 0; return { side, p, others: l, v: h, start: h }
    }
    const held = () => { const { side, p: [a, b], v, start } = hold, x = v + S.off, d = clamp(v - start, -a, 24 - b); return [[clamp(x, 0, b), b], [a, clamp(x, a, 24)], [a + d, b + d], [min(start, v), max(start, v)].map(h => clamp(h, 0, 24))][side] }

    // ---- what is shown runs after what is
    const S = { f: POSTER, hue: 21.5, week: 0, light: 1, grip: 0, a: TODAY, b: TODAY + 1, off: 0 }; let E = copy(plan[0][TODAY])
    const say = (n, s) => { if (n.textContent !== s) n.textContent = s }, set = (n, k, v) => { v = String(v); if (n.getAttribute(k) !== v) n.setAttribute(k, v) }, tell = (n, v, s) => { set(n, 'aria-valuenow', v); set(n, 'aria-valuetext', s) }, stand = (n, x, y) => { set(n, 'cx', x); set(n, 'cy', y) }, ring = (n, r, a) => stand(n, 84 + r * sin(a), 84 - r * cos(a)), face = (n, name, label) => { if (n.value !== String(name)) { n.value = name; n.innerHTML = icon(name) } set(n, 'aria-label', label) }
    const draw = moves => {
      const poster = m < .5, w = S.week * m, light = mix(1, S.light, m), dim = .3 + .7 * light, f = mix(POSTER, S.f, m), a = SWING * (2 * f - 1), hue = shade(WARMTH, mix(21.5, S.hue, m)), k = poster ? 'heat' : page === 2 ? 'week' : kind(), says = hold ?? (time() < later && last), v = goal(on), low = deg(notch(v), 0), is = read(past[on], now()), [lo, hi] = taken(), many = hi - lo + 1
      handle.glow = blend('#0B0F12', hue, light); e.style.setProperty('--warm', hue); e.dataset.view = poster ? '' : k === 'heat' || k === 'week' && !says && look === null ? k : 'hour'; one.style.opacity = (1 - w) * dim; day.style.opacity = pins.style.opacity = w * dim; big.style.opacity = dim; small.style.opacity = dim * m
      set(one.children[1], 'd', f > .004 ? turn(68, -SWING, a) : ''); ring(one.children[2], 68, a); if (w || page === 2) circle()
      const [B, s] = k === 'week' ? centre(says) : [poster ? number(21.5, lang) + '°' : RING[k].text(locked ? RING[k].get() : f), k === 'light' ? t.light : '']; say(big, B); say(small, s)
      say(title, poster ? t.rooms[0] : [t.rooms[on], t.names[way], many > 1 ? `${many} ${t.many}` : t.days[from], t.sets][page])
      say(words, poster ? t.on : page === 1 ? [t.how, `${low} ${t.all}`, `${low} ${t.till} 07:00`, `${low} ${t.till} ${clock(now() + rest() / 3600)}`][way] : page === 2 ? many < 2 ? t.rooms[on] : many > 6 ? t.whole : `${t.days[lo]} ${t.to} ${lang === 'fr' ? t.days[hi].toLowerCase() : t.days[hi]}` : page ? `${t.days[TODAY]} 26, ${clock(now())}` : locked ? hold?.key ? t.keep : t.locked : way ? [, t.names[1], `${t.names[2]} ${t.till} 07:00`, t.more.replace('#', minutes(rest()))][way] : v > is + .1 ? t.on : v < is - .3 ? t.cool : t.off)
      face(left, page ? 'close' : locked ? 'lock' : way, page ? t.close : locked ? t.keep : t.names[way]); left.classList.toggle('lit', !page && way > 0 || locked); right.hidden = page > 2 || locked; if (page < 3) face(right, ...[['week', t.week], ['sets', t.sets], ['add', t.add]][page])
      for (const [l, n] of [[rooms, on], [ways, way], [sets, unit]]) l.forEach((b, i) => set(b, 'aria-pressed', i === n)); rooms.forEach((b, i) => say(b.firstChild, deg(notch(goal(i))))); say(sets[0].firstChild, number(round(v * 2) / 2, lang) + '°'); say(sets[1].firstChild, far(v) + '°')
      const r = RING[kind()]; set(dial, 'aria-label', page === 2 ? t.week : r.name); tell(dial, round(r.get() * 100), page ? r.text(r.get()) : `${t.rooms[on]}, ${deg(v)}`); if (!moves || time() - told > 32) { told = time(); changed() }
    }
    /** What the glass says of a day: the temperature one reads, the hour one pulls, or how long it is warm. */
    const centre = l => {
      if (look !== null) return [deg(read(line, look)), clock(quarter(look))]; if (!l) { const n = list().reduce((n, [a, b]) => n + b - a, 0); return [`${floor(n)} h${n % 1 ? ' ' + n % 1 * 60 : ''}`, t.warm] }
      const [a, b] = l.now, s = l.side < 2 ? l.side : +(l.v > l.start); return l.side === 2 ? [clock(a), `${t.to} ${clock(b)}`] : [clock(l.now[s]), b - a < .2 && l.side < 3 ? t.gone : t.ends[s]]
    }
    const circle = () => {
      const h = hold ? clamp(hold.v + S.off, 0, 24) : look ?? (from === TODAY ? now() : null), dot = h !== null && !hold, n = E.length * 2, place = (n, h) => { n.style.left = 50 + 40.5 * sin(angle(h)) + '%'; n.style.top = 50 - 40.5 * cos(angle(h)) + '%' }, [, hours, warm, spot] = day.children
      set(warm, 'd', E.map(([a, b]) => turn(68, angle(a), min(angle(b), angle(a) + 6.28))).join('')); set(spot, 'r', dot ? 3 : 0)
      set(hours, 'd', Array.from({ length: 24 }, (_, i) => { const r = +!!(i % 12) + (hold ? 2.2 * S.grip * exp(apart(i, h) ** 2 * -.8) : 0), [x, y] = point(53, angle(i)).split(' '); return `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0` }).join('')) // the hours swell under the finger
      if (pins.childElementCount !== n + 1) pins.innerHTML = Array.from({ length: n }, (_, i) => `<i ${HOUR} data-end="${i}" aria-label="${t.ends[i % 2]}"></i>`).join('') + '<i class="grip"></i>'; const grip = pins.lastChild; grip.style.transform = `scale(${S.grip})`; if (hold) place(grip, h)
      E.flat().forEach((x, i) => { const p = pins.children[i]; place(p, x); x = quarter(x); tell(p, x, clock(x)) })
      // the curve: what was measured until now, then what the hours will give
      const q = now(), k = floor(q * 4) + 1, today = from === TODAY; line = today ? [...past[on].slice(0, k), ...course(on, E, past[on][k], k)] : whole(on, from, E); const base = min(...line, T[on] - LESS) - .4, top = max(...line, T[on]) + .1, y = v => (42 - (v - base) / (top - base) * 39).toFixed(1), path = l => l.map((v, i) => `${i ? 'L' : 'M'}${i * 2.5} ${y(v)}`).join(''), [area, was, rule, mark] = land.children
      set(area, 'd', `${path(line)}V44H0Z`); set(was, 'd', today ? `${path(line.slice(0, k))}L${q * 10} ${y(read(line, q))}` : ''); set(rule, 'd', hold || look !== null ? `M${h * 10} 3V44` : ''); set(mark, 'r', dot ? 4.5 : 0)
      ring(spot, 82, angle(h)); stand(mark, h * 10, y(read(line, h))); tell(land, quarter(h), `${clock(h)}, ${deg(read(line, h))}`)
      const [pick, { lastChild: bars }] = days.children, [lo, hi] = taken(), s = plan[on].map((l, d) => l.map(([a, b]) => `<rect x="${(d * 34.286 + 5.143 + a).toFixed(2)}" y="5" width="${b - a}" height="4"/>`).join('')).join(''); if (s !== strips) bars.innerHTML = strips = s // the seven days
      pick.style.left = S.a / .07 + '%'; pick.style.width = (S.b - S.a) / .07 + '%'; week.forEach((b, i) => { set(b, 'aria-pressed', i >= lo && i <= hi); b.tabIndex = i === to ? 0 : -1 })
    }

    // ---- images while something moves, one a second while the hour runs
    const wake = () => { if (live && !run) { if (time() - then > 100) then = time() - 16; run = requestAnimationFrame(tick) } }
    const tick = at => {
      run = 0; if (way === 3 && !rest()) way = 0; const h = clamp((at - then) / 1000, 0, .05), k = calm ? 1 : 1 - exp(-h * 14), r = RING[kind()], [lo, hi] = taken(); let moves = !!hold; then = at; if (time() > later) look = null
      if (hold?.key && (hold.t += h / .8) >= 1) { hold = null; locked = false }
      const goals = { f: hold?.key ? mix(r.get(), 1, hold.t) : r.get(), hue: page === 2 ? T[on] : r.hue(), week: +(page === 2), light: bright * (way === 2 ? .5 : 1), grip: +(!!hold && page === 2), a: lo, b: hi + 1, off: 0 }; for (const n in goals) { const d = goals[n] - S[n]; if (abs(d) < .001) S[n] = goals[n]; else { S[n] += d * k; moves = true } }
      if (hold && page === 2) E = tidy([...hold.others, held()]); else {
        if (hold && !hold.key) S.f = locked ? r.get() + clamp(hold.v - hold.start, -1, 1) * .03 : share(hold.v) + S.off
        const L = list(), mid = ([a, b]) => Array(2).fill((a + b) / 2); while (E.length < L.length) E.push(mid(L[E.length])); E = E.flatMap((p, i) => { const q = L[i] ?? mid(p); if (max(abs(q[0] - p[0]), abs(q[1] - p[1])) < .02) return L[i] ? [[...q]] : []; moves = true; return [p.map((v, s) => mix(v, q[s], k))] })
      }
      draw(moves); if (moves) wake(); else if (live && m) { clearTimeout(timer); if (way === 3 || time() < later) timer = setTimeout(wake, way === 3 ? rest() % 1 * 1000 + 5 : later - time() + 5) }
    }

    // ---- the hand
    const open = (k, to) => { page = e.dataset.page = k; hold = look = null; later = 0; panels.forEach((n, i) => { n.hidden = i !== k; n.classList.toggle('in', !!to) }); set(dial, 'role', k === 2 ? 'group' : 'slider'); dial.tabIndex = k === 2 ? -1 : 0; pins.inert = k !== 2; draw(); if (to) focus(to === true ? $('[aria-pressed=true]', panels[k]) : to) }
    const focus = n => n.focus({ preventScroll: true }), shake = () => calm || left.animate({ translate: ['0', '-4px', '4px', '-4px', '0'] }, 300), where = v => { const R = dial.clientWidth / 2; return atan2(v.offsetX - R, R - v.offsetY) }; let shut = false
    const pull = v => {
      if (!hold || hold.key) return; const a = where(v); let d = a - hold.a; if (d > PI) d -= 2 * PI; if (d < -PI) d += 2 * PI; hold.a = a; hold.v += page === 2 ? d / PI * 12 : d
      if (page === 2) { hold.now = held().map(quarter); put([...hold.others, hold.now]) } else if (!locked) RING[kind()].put(share(hold.v)); wake()
    }
    hear(dial, 'pointerdown', v => {
      const R = dial.clientWidth / 2, a = where(v), r = hypot(v.offsetX - R, v.offsetY - R) / R; if (m < .98 || r < .55) return; dial.setPointerCapture(v.pointerId)
      if (page === 2) hold = grab((a / PI * 12 + 24) % 24); else { const knob = SWING * (2 * S.f - 1), v = r > 1.1 || abs(a - knob) < .3 ? knob : a; S.off = S.f - share(v); hold = { v, start: v }; if (locked) shake() } hold.a = a; pull(v)
    }); hear(dial, 'pointermove', pull)
    hear(e, 'pointerup pointercancel', () => { if (!hold) return; if (hold.key) shake(); else if (page === 2) { const { side, v, start, others } = hold; let l = hold.now; if (side === 3 && abs(v - start) < .3) put([...others, l = [max(0, start - 1), min(24, start + 1)].map(quarter)]); done(side === 3 ? 2 : side, l) } hold = null; wake() })
    hear(left, 'pointerdown', v => { shut = locked; if (shut) { left.setPointerCapture(v.pointerId); hold = { key: true, t: 0 }; wake() } })
    const slide = (n, hand, up) => { hear(n, 'pointerdown', v => { n.setPointerCapture(v.pointerId); n.onpointermove = v => { hand(v); wake() }; hand(v, true); wake() }); n.onpointerup = n.onpointercancel = () => { n.onpointermove = null; up?.() } }
    slide(land, v => { look = clamp(v.offsetX / 10, 0, 24); later = time() + 1e6 }, () => { later = time() + 900; wake() }); slide(days, (v, down) => { to = clamp(floor(v.offsetX / 34.286), 0, 6); if (down) from = to; later = 0 })
    const add = () => { for (let i = 0; i < 23; i++) { const a = (12 + i) % 23, l = [a, a + 2]; if (list().every(([p, q]) => a + 2 < p || a > q)) { put([...list(), l]); return done(2, l) } } }
    hear(e, 'click', v => {
      const b = v.target.closest('button'); if (!b) return; const { room, way: w, set: s, day: d } = b.dataset
      if (b === left) { if (page) open(0, page === 2 ? right : left); else if (locked || shut && v.detail) locked &&= !!v.detail; else open(1, true) } else if (b === right) { if (page === 2) add(); else open(page ? 3 : 2, true) }
      else if (room) on = +room; else if (w) { way = +w; if (way === 3) end = time() + 36e5 } else if (s) { if (s < 2) unit = +s; else { locked = true; open(0, left) } } else if (d && !v.detail) from = to = +d; wake()
    })
    hear(e, 'keydown', v => {
      const n = v.target, i = n.dataset.end, d = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[v.key], group = n.closest('.row,.days')
      if (v.key === 'Escape' && page) open(0, page === 2 ? right : left)
      else if (i && (d || /^(Del|Back)/.test(v.key))) {
        const l = copy(list()), p = l[i >> 1], s = i & 1; if (d) p[s] = clamp(p[s] + d / 4, s ? p[0] + .25 : 0, s ? 24 : p[1] - .25); else l.splice(i >> 1, 1); put(l); done(s, d ? p : [p[0], p[0]])
        if (list().length !== E.length) { E = copy(list()); draw(); focus(E.length ? pins.children[min(i, E.length * 2 - 1)] : right) }
      } else if (d && n === dial) { const r = RING[kind()]; if (locked) shake(); else r.put(clamp(r.get() + d * r.step, 0, 1)) }
      else if (d && n === land) { look = clamp(quarter(look ?? now()) + d / 4, 0, 24); later = time() + 1500 }
      else if (d && group) { const l = $$('button', group), b = l[clamp(l.indexOf(n) + (/t$/.test(v.key) ? d : -d), 0, l.length - 1)]; focus(b); if (b.dataset.day) { to = +b.dataset.day; if (!v.shiftKey) from = to } else if (!b.dataset.set) b.click() }
      else return; v.preventDefault(); wake()
    }); open(0)
    return Object.assign(handle, { grow(o) { m = o; told = time(); draw(true) }, shape(mode) { if (mode === 'small') { m = S.week = 0; open(0) } else wake() }, pause() { live = false; cancelAnimationFrame(run); clearTimeout(timer); run = 0; hold = null }, resume() { live = true; wake() } })
  },
}

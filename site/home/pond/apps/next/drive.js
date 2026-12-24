// The car: a road that comes towards us. On its dashboard one drives, and what one changes shows on the road
import { $, $$, PI, sin, cos, min, max, round, floor, atan2, clamp, mix, blend, shade, calm, number, clock, line, HULL } from '../tools.js'
const { sqrt, abs } = Math, ARROWS = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }

// ---- one road along the coast: where the three places are, the turns of a drive (at which part of it, to which side)
const PLACES = [10.8, 5.4, 24], TURNS = [[.15, 1], [.37, -1], [.6, -1], [.81, 1]], KM = 16.3, LONG = 15, BEND = 7 // how long a km and a turn are
const SONGS = [['Drunken Sailor', 161, 2.1], ['Skye Boat Song', 192, .8], ['Brave Marin', 178, 1.3]] // seconds, and how fast the hills dance
const AIR = [[16, '#6FA8FF'], [20, '#4FE0EE'], [23, '#FFC24D'], [26, '#FF7A4D']]

// ---- icons (lines, then what is filled), and the pictures of the songs
const ICONS = { 0: 'M7 20.5L10.5 3.5M17 20.5L13.5 3.5M12 7V8.5M12 12.5V14.5M12 18.5V20.5', 1: 'M9 17.5V6.5L19 4V15|M9 17.5a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0ZM19 15a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0Z', 2: 'M10 13.5V6A2 2 0 0 1 14 6V13.5A4 4 0 1 1 10 13.5ZM12 10V17', 3: 'M4.5 17V12L7 6H17L19.5 12V17ZM4.5 12H19.5M6.5 17V19.5M17.5 17V19.5M8 14.5H8.5M15.5 14.5H16', 4: 'M12 3.5V15.5M12 5L18.5 15.5H5.5L10 8.5M4 19H20', 5: 'M12 21V10.5M12 10.5V2.5M12 10.5L19 14.5M12 10.5L5 14.5', 6: 'M9 21L10.2 9.5H13.8L15 21ZM9.5 9.5V6L12 3.5L14.5 6V9.5M18 6.5H21M3 6.5H6', turn: 'M7 20V12A3.5 3.5 0 0 1 10.5 8.5H18.5M14 4L18.5 8.5L14 13', back: 'M6.5 6.5V17.5|M18 6V18L9 12Z', next: 'M17.5 6.5V17.5|M6 6V18L15 12Z', play: '|M8 5.5V18.5L19 12Z', pause: '|M8 6.5H9V17.5H8ZM15 6.5H16V17.5H15Z' }
const icon = n => line(ICONS[n].split('|').map((d, i) => `<path${i ? ' class="full"' : ''} d="${d}"/>`).join(''))
const COVERS = [['#FF9FBE', '#FFF3C9', 142, 24, '#1D4FD0', 15], ['#2C2F80', '#EDEBFF', 40, 22, '#17205C', -4], ['#FF8C6B', '#FFF3C9', 134, 52, '#3D7DF6', 4]].map(([sky, sun, a, b, sea, lean]) => `<svg viewBox="0 0 180 84" aria-hidden="true"><path fill="${sky}" d="M0 0H180V84H0Z"/><circle cx="${a}" cy="${b}" r="17" fill="${sun}"/><g transform="translate(92 60) rotate(${lean}) scale(.42) translate(-152 -138)">${HULL}</g><path fill="${sea}" d="M0 62Q15 56 30 62T60 62T90 62T120 62T150 62T180 62V84H0Z"/></svg>`)

export default {
  id: 'drive', device: 'car', near: 1, small: [268, 226], glow: '#16C1C6', name: { en: 'Car', fr: 'Voiture' },
  words: {
    en: { dial: 'Speed', go: 'Faster', slow: 'Slower', left: 'of range', places: ['Reed Island', 'Windy Point', 'The lighthouse'], at: 'at', there: 'You are there', on: 'Drive on', tabs: ['Route', 'Music', 'Climate', 'Car'], turn: ['Left', 'Right'], songs: ['Sea shanty', 'Scottish air', 'French song'], back: 'Previous song', next: 'Next song', play: 'Play', pause: 'Pause', song: 'Position', air: ['You', 'Passenger'], glass: 'Windscreen', manner: 'Driving', ways: ['Calm', 'Lively'], how: ['She pulls away gently', 'She leaps away'], stop: 'Stop', start: 'Set off', took: '0 to', took2: 'in', night: 'Night', doors: 'Doors', wait: 'Once stopped' },
    fr: { dial: 'Vitesse', go: 'Accélérer', slow: 'Ralentir', left: 'd’autonomie', places: ['Île aux Roseaux', 'Pointe du Vent', 'Le phare'], at: 'à', there: 'Vous y êtes', on: 'Repartir', tabs: ['Trajet', 'Musique', 'Climat', 'Voiture'], turn: ['À gauche', 'À droite'], songs: ['Chant de marins', 'Air d’Écosse', 'Vieille chanson'], back: 'Chanson d’avant', next: 'Chanson d’après', play: 'Écouter', pause: 'Pause', song: 'Position', air: ['Vous', 'Passager'], glass: 'Pare-brise', manner: 'Conduite', ways: ['Calme', 'Vive'], how: ['Elle part en douceur', 'Elle bondit'], stop: 'S’arrêter', start: 'Partir', took: 'De 0 à', took2: 'en', night: 'Nuit', doors: 'Portes', wait: 'À l’arrêt seulement' },
  },
  html: t => {
    const key = (n, name, more = '') => `<button type="button" data-do="${n}"${more}>${name}</button>`, sign = (n, more = '') => key(n, icon(n), ` aria-label="${t[n]}"${more}`), slide = (kind, name, inside, low, high) => `<div class="${kind}" role="slider" tabindex="0" aria-label="${name}" aria-valuemin="${low}" aria-valuemax="${high}">${inside}</div>`, hot = ' class="hot"', bar = '<i class="bar"><u></u></i>'
    return `<canvas data-key="box" aria-hidden="true"></canvas><svg class="arc" viewBox="0 0 200 200" aria-hidden="true"><path/><path/><circle r="5.5"/></svg><b class="speed" data-key></b><span class="unit" data-key>km/h</span>${slide('dial', t.dial, '', 0, 130)}<p class="turn">${icon('turn')}<span></span></p><nav role="tablist" aria-orientation="vertical">${t.tabs.map((n, i) => `<button type="button" role="tab" data-tab="${i}" aria-label="${n}">${icon(i)}</button>`).join('')}</nav>
<section class="route">${key('where', '<b></b><span></span>', ' aria-haspopup="true"')}<b class="range"></b><span>${t.left}</span>${bar}<p>${key('slow', t.slow)}${key('go', t.go, hot)}</p></section>
<section class="music"><i class="cover"></i><b></b><span></span>${slide('song', t.song, bar, 0, 200)}<p>${sign('back')}${sign('play', hot)}${sign('next')}</p></section>
<section class="climate">${t.air.map(n => slide('air', n, `<u></u><b></b><span>${n}</span>`, 16, 26)).join('')}<p>${key('glass', t.glass)}</p></section>
<section class="car"><div role="group" aria-label="${t.manner}">${key('calm', t.ways[0])}${key('lively', t.ways[1])}</div><span class="took" aria-live="polite">${t.how[0]}</span>${key('stop', t.stop, hot)}<p>${key('night', t.night)}${key('doors', t.doors)}</p></section>
<section class="places">${t.places.map((n, i) => `<button type="button" data-to="${i}">${icon(i + 4)}<b>${n}</b><span></span></button>`).join('')}</section>`
  },
  mount(e, changed, t, lang) {
    const c = $('canvas', e), x = c.getContext('2d'), pages = $$('section', e), tabs = $$('nav button', e), airs = $$('.air', e), found = {}, get = q => found[q] ??= $(/^\w+$/.test(q) ? `[data-do=${q}]` : q, e)
    let live = false, run = 0, then = 0, m = 0, N = 0, page = 0, way = 0, T = 0 // m: 0 the poster, 1 the dashboard; N: how dark; way: in dashes; T: seconds lived
    let speed = 72, want = 72, cruise = 72, km = 312, hour = 8.17, lively = false, push = 0, since = 0, there = false, from = 0, to = 0, all = PLACES[0], done = 0, rise = 1, coming = null // the drive
    let song = 0, at = 0, plays = false, beat = 0, dark = false, night = 0, melts = false, ice = 0, doors = false, flap = 0; const air = [20, 20] // the rest: what one asks, how far it is

    // ---- to draw
    const ink = (colour, path) => { x.fillStyle = colour; x.beginPath(); path(); x.fill() }, poly = (colour, ...p) => ink(colour, () => { for (let i = 0; i < p.length; i += 2) x[i ? 'lineTo' : 'moveTo'](p[i], p[i + 1]) }), dot = (colour, a, b, r) => ink(colour, () => x.arc(a, b, r, 0, 7)), rect = (colour, ...r) => { x.fillStyle = colour; x.fillRect(...r) }, tone = (a, b) => N > .004 ? blend(a, b, N) : a, pale = () => tone('#ffffff', '#C3CFE4')
    /** Where one goes, `k` large: the sea, a mound, and a boat by the reeds, three wind turbines, or a lighthouse. */
    const sight = k => {
      const sea = clamp((k - .16) / .3, 0, 1), white = pale(), green = tone('#0A6B62', '#0B2B40'), red = tone('#EF4A31', '#B23A3A'), [a, w, h] = [[-34, 78, 24], [24, 118, 11], [66, 58, 15]][to]
      rect(tone('#2A86E8', '#1B3F86'), -900, -3 * sea, 1800, 34 * sea); ink(green, () => x.ellipse(a, 5, w, h, 0, PI, 2 * PI))
      if (!to) {
        if (k > .2) for (let j = 0; j < 12; j++) { const b = j * 10 - 92 + 3 * sin(j * 5), l = b + 3 + 2 * sin(T * 1.3 + j), h = 32 + 13 * sin(j * 2.3); poly(green, b - 1.3, 0, b + 1.3, 0, l + .5, -h, l - .5, -h); poly(tone('#8A5230', '#463A50'), l - 1.8, 4 - h, l + 1.8, 4 - h, l + 1.6, -7 - h, l - 1.6, -7 - h) }
        x.translate(-2, -52 + 1.3 * sin(T * 1.7)); x.scale(.5, .5); poly('#FFC42B', 144, 40, 144, 110, 104, 110); poly('#fff', 155, 22, 213, 110, 155, 110); poly('#EF4A31', 82, 118, 224, 118, 200, 150, 106, 150)
      } else if (to < 2) for (const [a, h, f] of [[-68, 62, 0], [98, 54, 2], [52, 82, 1]]) {
        poly(white, a - 1.6, 2, a + 1.6, 2, a + .7, -h, a - .7, -h); for (let j = 0; j < 3; j++) { const t = T * .9 + f + j * 2 * PI / 3, c = cos(t) * h * .5, s = sin(t) * h * .5; poly(white, a, -h, a + c * .2 - s * .07, s * .2 - h + c * .07, a + c, s - h) } dot(N > .5 && sin(T * 2.4) > 0 ? '#FF4D4D' : white, a, -h, 2.6)
      } else {
        x.translate(62, 0); x.scale(.72, .72); if (N > .1) for (const s of [270, -270]) { const l = cos(T * .8) * s; poly(`rgba(255,236,170,${.3 * N})`, 0, -111, l, -134, l, -88) }
        for (const [a, b, c] of [[-3, 102, white], [28, 54, red], [78, 98, red]]) { const g = 11 - a * .045, h = 11 - b * .045; poly(c, -g, -a, g, -a, h, -b, -h, -b) } rect(N > .1 ? '#FFE9A0' : '#1C5566', -4.5, -117, 9, 15); poly(red, -7, -117, 7, -117, 0, -126)
      }
    }

    // ---- the road
    const part = (u, a) => clamp((u - a) / LONG, 0, 1), turns = () => TURNS.map(([a, s]) => [a * all * KM, s]), curve = (u, l) => l.reduce((n, [a, s]) => n + s * BEND * sin(PI * part(u, a)) ** 2, 0)
    const turn = () => turns().map(([a, side]) => ({ d: a / KM - done, side })).find(({ d }) => d < 1 && d > -.5)
    const view = () => {
      const W = c.clientWidth || 268, H = c.clientHeight || 226, w = round(W * 2), h = round(H * 2); if (c.width !== w || c.height !== h) Object.assign(c, { width: w, height: h }); x.setTransform(2, 0, 0, 2, 0, 0); N = night * m
      const P = push * m, hz = H * mix(.47, .40, m) + P * 4, mid = W / 2, half = min(W * .46, H * .62), D = H - hz, u = done * KM, list = turns(), end = D / 2, show = clamp((m - .3) / .5, 0, 1)
      const head = m * list.reduce((n, [a, s]) => { const p = part(u, a); return n + s * BEND * LONG / 2 * (p - sin(2 * PI * p) / 2 / PI) }, 0), bend = [0]; let X = 0, V = 0; for (let i = 1; i < 38; i++) { V += curve(u + i, list); X += V; bend.push(X / (i + 1) * m) }
      // a strip of the ground: from a and b at our feet (z = 1) to p and q at the horizon (z = end), and as the road bends
      const off = z => { const a = clamp(z - 1, 0, 36), k = floor(a); return mid + mix(bend[k], bend[k + 1], a - k) }, edge = (z, near, far) => [off(z) + mix(far, near, (1 / z - 1 / end) / (1 - 1 / end)), hz + D / z], steps = Array.from({ length: m ? 22 : 2 }, (_, i) => end ** (m ? i / 21 : i))
      const strip = (colour, a, b, p, q, l = steps) => poly(colour, ...l.flatMap(z => edge(z, a, p)), ...[...l].reverse().flatMap(z => edge(z, b, q))), fade = (...l) => { const g = x.createLinearGradient(0, hz, 0, H); for (const [p, v] of l) g.addColorStop(p, v); return g }, warm = a => `rgba(255,232,170,${a * N})`
      const hill = (colour, y, a, f, s, dance) => ink(colour, () => { x.moveTo(0, H); for (let i = 0; i <= W + 8; i += m ? 4 : 8) { const j = i + head, n = floor(j / 38); x.lineTo(i, y - mix(a * (1 + sin(j / f + s)), a * .5 + H * .17 * sin(PI * j / 38) ** 2 * (.18 + .82 * abs(sin(at * SONGS[song][2] * PI + n * 2.1)) ** .8 * (.6 + .4 * sin(n * 3.7))), dance)) } x.lineTo(W, H) })

      // the sky, the hills (they dance to the music), the place where one goes
      rect(tone('#16C1C6', '#0E1F45'), 0, 0, W, H); if (N > .02) { x.globalAlpha = N; const a = W * .42 - head, b = H * .14; for (let i = 0; i < 15; i++) dot('#DCE6FF', ((i * 67.3 - head) % 280 + 280) % 280 - 9, 8 + (i * 41) % (hz * .62), i % 4 ? .8 : 1.3); dot('#FFF1C6', a, b, 14); dot('#F0DCA4', a - 5, b - 3, 3); dot('#F0DCA4', a + 4, b + 5, 4); x.globalAlpha = 1 }
      const ground = tone('#0B8F9A', '#0F2549'); hill(tone('#0FA9B2', '#16305F'), hz + 6, H * .085, 46, 1.1, beat * m); hill(ground, hz + 8, H * .04, 31, 3.4, 0); rect(ground, 0, hz + 6, W, H)
      const k = 1.25 / (all - done + 1.25) * rise * show; if (k > .01) { x.save(); x.translate(mid - head, hz + 6 + 4 * k); x.scale(k, k); sight(k); x.restore() }

      // the road, what the lamps light of it, its lines, the posts
      strip(tone('#173448', '#0A1428'), -half, half, -3, 3); const paint = N > .02 ? fade([0, tone('#ffffff', '#2E4166')], [.2, '#ffffff'], [.7, '#ffffff'], [1, tone('#ffffff', '#5D7099')]) : '#fff'
      if (N > .02) for (const [w, a] of [[2.1, .1], [1, .36]]) strip(fade([.04, warm(0)], [.26, warm(a)], [.5, warm(a * .7)], [.82, warm(0)]), -half * w, half * w, -3 * w, 3 * w)
      for (let i = m ? 23 : 11, w = half * .035; i >= 0; i--) { const a = 1 + (i - way % 1) * .8; if (a > .6) strip(paint, -w, w, -w / end, w / end, [max(1, a), a + .4]) }
      for (const s of [-1, 1]) { strip(paint, s * half * .87, s * half * .93, s * 2.4, s * 3); for (let i = 8; i >= 0; i--) { const z = 6 + i * 5 - way * .8 % 5, [a, b] = edge(z, s * half * 1.13, s * 5), w = 6.5 / z, h = 44 / z * show; if (h && z > 1.05) { rect(tone('#E9F7F8', z < 12 ? '#D5DDEC' : '#40547A'), a - w / 2, b - h, w, h); rect('#FF7A3D', a - w / 2, b - h * .82, w, h * .2) } } }

      // the car: ahead of us when it pulls away, nearer when it brakes; its doors, its roof (the poster has none), its lamps
      x.save(); x.translate(mid + curve(u, list) * 1.2 * m, H * (.93 - .06 * P)); const q = half / 124 * (1 - .15 * P), box = (colour, ...r) => ink(colour, () => x.roundRect(...r)), l = 25 * flap * m; x.scale(q, q)
      if (l > .5) for (const s of [0, 1]) { box('#1C5566', s ? 36 : -36 - l, -48, l * .86, 24, 4); box(tone('#DDEBEE', '#9FB0CC'), s ? 40 : -40 - l, -30, l, 23, 4) }
      box('#0A1A26', -37, -7, 15, 14, 4); box('#0A1A26', 22, -7, 15, 14, 4); x.translate(0, 3 * max(0, P)); const skin = pale(), brakes = m * clamp(-push * 2.5, 0, 1), red = max(brakes, N * .55); if (m) { box(skin, -28, -28 - 26 * m, 56, 30 * m, [15, 15, 3, 3]); box(tone('#1C5566', '#101F3D'), -22, -30 - 19 * m, 44, 19 * m, [10, 10, 2, 2]) } box(skin, -42, -31, 84, 31, 9)
      const next = m > .5 && turn(), side = next && next.d < .34 && T * 1.7 % 1 < .55 && next.side
      for (const s of [-1, 1]) { if (red > .03) for (const r of [24, 16]) dot(`rgba(255,70,60,${red * .3})`, s * 29.5, -19.5, r); box(blend('#FF3D3D', '#FF7A66', brakes), s < 0 ? -38 : 21, -24, 17, 9, 3); if (side === s) box('#FFB52B', s < 0 ? -42 : 33, -24, 9, 9, 3) } box(tone('#C9DADF', '#7D8DAA'), -11, -15, 22, 8, 2); x.restore()

      // the frost, from the corners
      const f = ice * m; if (f > .01) for (const g of [1.3, 1]) ink(`rgba(228,246,250,${g > 1 ? .4 : .92})`, () => { for (const a of [0, W]) for (const b of [0, H]) for (let i = 0; i < 6; i++) { const r = f * g * (34 - i * 4.5 + 5 * sin(i * 2.6 + a + b)), l = i * 19 * f; for (const [X, Y] of [[abs(a - l), b], [a, abs(b - l)]]) { x.moveTo(X + r, Y); x.arc(X, Y, r, 0, 7) } } })
      handle.glow = tone('#16C1C6', '#3557A8')
    }

    // ---- what is written, only when it changes
    const set = (q, k, v) => { const n = q.style ? q : get(q); v = String(v); if (n.getAttribute(k) !== v) n.setAttribute(k, v) }, say = (q, s) => { const n = q.style ? q : get(q); if (n.textContent !== s) n.textContent = s }
    const spot = a => `${(100 + 84 * sin(a)).toFixed(1)} ${(100 - 84 * cos(a)).toFixed(1)}`, on = v => 4.4 * v / 140 - 2.2, arc = v => `M${spot(-2.2)}A84 84 0 ${on(v) > PI - 2.2 ? 1 : 0} 1 ${spot(on(v))}`; set('.arc path', 'd', arc(140))
    const here = () => mix(from, PLACES[to], done / all), reach = i => i === to ? all - done : max(1.6, abs(PLACES[i] - here())), told = i => there && i === to ? t.there : `${number(reach(i), lang)} km` + (want ? `, ${t.at} ${clock(hour + reach(i) / want)}` : '')
    const write = () => {
      const v = mix(72, speed, m), n = turn(), [name, long] = SONGS[song], r = km * (lively ? .95 : 1), p = plays ? 'pause' : 'play'; say('.speed', round(v) + ''); set('.arc path+path', 'd', arc(clamp(v, .6, 140))); set('.arc circle', 'transform', `translate(${spot(on(want))})`); set('.dial', 'aria-valuenow', want)
      get('.turn').hidden = !n || there; if (n) { say('.turn span', n.d > .05 ? `${round(n.d * 10) * 100 || 100} m` : t.turn[+(n.side > 0)]); get('.turn').classList.toggle('port', n.side < 0) }
      say('.route button b', t.places[to]); say('.route button span', told(to)); say('.range', `${round(r)} km`); get('.route u').style.width = r / 4.2 + '%'; get('slow').hidden = there; say('go', there ? t.on : t.go); $$('.places button', e).forEach((b, i) => { set(b, 'aria-pressed', i === to); say(b.lastChild, told(i)) })
      if (get('.music>b').textContent !== name) { say('.music>b', name); say('.music>span', t.songs[song]); get('.cover').innerHTML = COVERS[song] } get('.song u').style.width = at / long * 100 + '%'; set('.song', 'aria-valuenow', round(at)); set('.song', 'aria-valuetext', clock(at / 60)); if (get('play').name !== p) { get('play').name = p; get('play').innerHTML = icon(p); set('play', 'aria-label', t[p]) }
      airs.forEach((n, i) => { const v = air[i], u = n.firstChild, s = shade(AIR, v); say(u.nextSibling, number(v, lang, 0, 1) + '°'); Object.assign(u.style, { height: 32 + (v - 16) * 6.8 + '%', borderColor: s, background: blend('#0C1F2B', s, .5) }); set(n, 'aria-valuenow', v) })
      say('stop', want ? t.stop : t.start); for (const [n, v] of Object.entries({ glass: melts, calm: !lively, lively, night: dark, doors })) set(n, 'aria-pressed', v)
    }
    const redraw = () => { view(); write(); changed() }

    // ---- some hundredths of a second of the drive
    const near = (v, to, k) => v + clamp(to - v, -k, k), pedal = v => { if (there) return; v = clamp(v, 0, 130); since = v ? want || speed > 2 ? since : T : 0; want = v; if (v) { cruise = max(30, v); doors = false } }
    const drive = h => {
      const d = all - done, goal = min(want, there ? 0 : d < 1.4 ? 4 + 118 * sqrt(d / 1.4) : 999), was = speed, up = goal > speed, a = (up ? (lively ? 46 : 13) * (1 - .45 * speed / 140) : lively ? -60 : -34) * h; speed = up ? min(goal, speed + a) : max(goal, speed + a); push = near(push, clamp((speed - was) / h / 34, -1, 1), h * 4); T += h
      done = min(all, done + speed * h / 600); way += speed * h * .034; km = max(8, km - speed * h / 570); hour += h / 600; if (since && speed >= want) { say('.took', `${t.took} ${want} ${t.took2} ${number(T - since, lang)} s`); since = 0 } if (!there && all - done < .004) { there = true; want = since = 0 }
      if (plays && (at += h) >= SONGS[song][1]) does.next(); beat = near(beat, +plays, h * 2); night = near(night, +dark, h * 1.4); flap = near(flap, +doors, h * 4); ice = near(ice, melts ? 0 : clamp((17.8 - min(...air)) / 1.8, 0, 1), h / 2)
      if (coming) { rise -= h * 3; if (rise <= 0) { [to, all, from] = coming; coming = null; rise = done = 0; there = false; if (!want) pedal(cruise) } } else rise = min(1, rise + h * 1.6) // one place sinks, the next comes up far away
    }
    const tick = now => { run = live && !calm ? requestAnimationFrame(tick) : 0; if (now - then < (m > .02 ? 33 : 82)) return; const h = min(.12, (now - then) / 1000); then = now; if (m > .5) drive(h); else way += h * 2.448; redraw() }
    const act = () => { if (calm) { for (let i = 0; i < 80; i++) drive(.1); redraw() } } // without movement: at once what comes of it

    // ---- the hand and the keys
    const open = (k, focus) => { page = k; pages.forEach((p, i) => { p.hidden = i !== k; p.classList.toggle('in', i === k && focus) }); tabs.forEach((b, i) => { b.tabIndex = i === k % 4 ? 0 : -1; set(b, 'aria-selected', !b.tabIndex) }); redraw(); if (focus) (k === 4 ? $(`[data-to="${to}"]`, e) : tabs[k]).focus({ preventScroll: true }) }
    const manner = v => { lively = v > 0; say('.took', t.how[v]) }, leave = i => { if (i !== to) coming = [i, reach(i), here()] }, does = {
      where: () => open(4, true), go: () => there ? open(4, true) : pedal(round(want / 10) * 10 + 10), slow: () => pedal(round(want / 10) * 10 - 20), play: () => { plays = !plays }, back: () => { if (at < 3) song = (song + 2) % 3; at = 0 }, next: () => { song = (song + 1) % 3; at = 0 }, glass: () => { melts = !melts }, night: () => { dark = !dark },
      calm: () => manner(0), lively: () => manner(1), stop: () => { if (there) leave((to + 1) % 3); pedal(want ? 0 : cruise) }, doors: () => { if (speed > 1) say('.took', t.wait); else doors = !doors },
    }
    const slides = [[get('.dial'), v => pedal(round((clamp(atan2(v.offsetX - 100, 100 - v.offsetY), -2.2, 2.2) + 2.2) / 4.4 * 28) * 5), d => pedal(want + d * 5)], [get('.song'), v => { at = clamp(v.offsetX / 182, 0, .99) * SONGS[song][1] }, d => { at = clamp(at + d * 5, 0, 160) }], ...airs.map((n, i) => [n, v => { air[i] = clamp(round(52 - v.offsetY / 5.8) / 2, 16, 26) }, d => { air[i] = clamp(air[i] + d / 2, 16, 26) }])]
    slides.forEach(([n, hand], i) => { const pull = v => { hand(v); act() }; n.addEventListener('pointerdown', v => { if (!i && (v.offsetX - 100) ** 2 + (v.offsetY - 100) ** 2 < 2500) return; n.setPointerCapture(v.pointerId); n.onpointermove = pull; pull(v) }); n.onpointerup = n.onpointercancel = () => { n.onpointermove = null } })
    e.addEventListener('click', v => { const b = v.target.closest('button'); if (!b) return; const { do: d, tab, to: i } = b.dataset; if (tab) return open(+tab, true); if (i) { leave(+i); open(0, true) } else does[d](); act() })
    e.addEventListener('keydown', v => {
      const d = ARROWS[v.key], n = v.target, l = n.closest('nav,.places'), s = slides.find(s => s[0] === n); if (d && s) { s[2](d); act() } else if (d && l) { const b = $$('button', l), k = b[(b.indexOf(n) - d + b.length) % b.length]; k.focus({ preventScroll: true }); if (k.dataset.tab) k.click() } else if (v.key === 'Escape' && page) open(0, true); else return; v.preventDefault()
    })
    const handle = { grow(o) { m = o; view(); write() }, shape(mode) { if (mode === 'small') { m = 0; open(0) } else redraw() }, pause() { live = false; cancelAnimationFrame(run); run = 0 }, resume() { live = true; if (!run && !calm) run = requestAnimationFrame(tick) } }; open(0); return handle
  },
}

// Tides: one Saturday at Reed Island. The visitor holds the hour; the sun, the moon, the light and the height of the sea all come from it.
const { sin, cos, tan, asin, acos, atan2, sqrt, exp, log, abs, min, max, floor, round, sign, PI, hypot } = Math, RAD = PI / 180
const clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, turn = a => ((a % 360) + 360) % 360
const ease = t => { t = clamp(t, 0, 1); return t * t * (3 - 2 * t) }, step = (a, b, v) => ease((v - a) / (b - a))

export const strings = {
  en: {
    place: 'Reed Island', day: 'Saturday 26 December', now: 'Now', ask: 'When can we leave?', hour: 'Hour of the day', high: 'High water', low: 'Low water',
    rising: 'rising', falling: 'falling', slack: 'slack', unit: 'm', point: '.', time: s => s,
    points: ['North', 'North-east', 'East', 'South-east', 'South', 'South-west', 'West', 'North-west'],
    force: n => `force ${n}`, knots: (a, b) => `${a} knots, gusts ${b}`, sunrise: 'Sunrise', sunset: 'Sunset', moonrise: 'Moonrise', moonset: 'Moonset',
    go: h => `Heron can leave, until ${h}.`, water: d => `Heron needs ${d} more water.`, blow: 'Too much wind for Heron.', both: 'Too much wind, and not enough water.',
  },
  fr: {
    place: 'Île aux Roseaux', day: 'Samedi 26 décembre', now: 'Maintenant', ask: 'Quand peut-on partir ?', hour: 'Heure de la journée', high: 'Pleine mer', low: 'Basse mer',
    rising: 'monte', falling: 'descend', slack: 'étale', unit: 'm', point: ',', time: s => s.replace(':', ' h '),
    points: ['Nord', 'Nord-est', 'Est', 'Sud-est', 'Sud', 'Sud-ouest', 'Ouest', 'Nord-ouest'],
    force: n => `force ${n}`, knots: (a, b) => `${a} nœuds, rafales ${b}`, sunrise: 'Lever', sunset: 'Coucher', moonrise: 'Lever de lune', moonset: 'Coucher de lune',
    go: h => `Heron peut partir, jusqu’à ${h}.`, water: d => `Il manque ${d} d’eau à Heron.`, blow: 'Trop de vent pour Heron.', both: 'Trop de vent, et pas assez d’eau.',
  },
}

// ---- The day: the sun, the moon and the water of Saturday 26 December 2026 at 50.8 N, 1 W. Hours are decimal, angles in degrees.
const DAY = 9855.5, LAT = 50.8 * RAD, LON = -1, OPEN = 8 + 10 / 60 // DAY: from the first noon of 2000 to this Saturday, 0 h
/** From a place on the sun's yearly path to right ascension and declination, then to height and direction in our sky. */
const equator = (l, b) => {
  const e = 23.436 * RAD; l *= RAD; b *= RAD
  return [atan2(sin(l) * cos(e) - tan(b) * sin(e), cos(l)) / RAD, asin(sin(b) * cos(e) + cos(b) * sin(e) * sin(l)) / RAD]
}
const horizon = (ra, dec, d) => {
  const h = (turn(280.46061837 + 360.98564736629 * d) + LON - ra) * RAD, D = dec * RAD
  return [asin(sin(LAT) * sin(D) + cos(LAT) * cos(D) * cos(h)) / RAD, turn(atan2(-cos(D) * sin(h), sin(D) * cos(LAT) - cos(D) * cos(h) * sin(LAT)) / RAD)]
}
const lift = a => a + (a < -2 ? 0 : 1.02 / tan((a + 10.3 / (a + 5.11)) * RAD) / 60) // the air lifts what is near the horizon
const sunLon = d => { const g = (357.529 + .98560028 * d) * RAD; return turn(280.459 + .98564736 * d + 1.915 * sin(g) + .02 * sin(2 * g)) }
export const sunAt = t => { const d = DAY + t / 24, [a, z] = horizon(...equator(sunLon(d), 0), d); return { alt: lift(a), az: z } }
export const moonAt = t => {
  const d = DAY + t / 24, T = d / 36525, L = 218.3164477 + 481267.88123421 * T
  const D = (297.8501921 + 445267.1114034 * T) * RAD, M = (357.5291092 + 35999.0502909 * T) * RAD, m = (134.9633964 + 477198.8675055 * T) * RAD, F = (93.272095 + 483202.0175233 * T) * RAD
  const lon = L + 6.289 * sin(m) + 1.274 * sin(2 * D - m) + .658 * sin(2 * D) + .214 * sin(2 * m) - .185 * sin(M) - .114 * sin(2 * F) + .059 * sin(2 * D - 2 * m) + .057 * sin(2 * D - M - m) + .053 * sin(2 * D + m)
  const lat = 5.128 * sin(F) + .281 * sin(m + F) + .278 * sin(m - F) + .173 * sin(2 * D - F)
  const [a, z] = horizon(...equator(turn(lon), lat), d), e = acos(cos((lon - sunLon(d)) * RAD) * cos(lat * RAD))
  return { alt: lift(a - .95 * cos(a * RAD)), az: z, lit: (1 - cos(e)) / 2 }
}
/** The height of the sea, in metres above the chart's zero: M2 (the moon), S2 (the sun), and M4, which the shallows add. */
export const tide = t => {
  const d = DAY + t / 24, n = (125.0445 - .05295377 * d) * RAD, f = 1 - .037 * cos(n), S = 30 * t
  const M = S + 2 * (280.4661 + .98564736 * d - 218.3164 - 13.17639648 * d) - 2.14 * sin(n)
  return 2.75 + f * 1.5 * cos((M - 326) * RAD) + .48 * cos((S - 14) * RAD) + f * f * .12 * cos((2 * M - 40) * RAD)
}
// The wind of each hour: from where, knots, gusts. A front goes by before dawn; the next one is felt from two in the afternoon.
const WIND = [
  [205, 27, 38], [210, 26, 37], [215, 25, 36], [230, 24, 35], [265, 21, 31], [280, 17, 25], [285, 13, 19], [280, 10, 15], [270, 9, 13], [255, 8, 12], [240, 9, 13], [225, 11, 16], [215, 13, 19],
  [205, 15, 22], [195, 18, 26], [190, 20, 30], [185, 23, 33], [185, 24, 35], [190, 24, 35], [195, 23, 33], [200, 22, 32], [205, 21, 30], [215, 20, 29], [225, 19, 27], [230, 18, 26],
]
export const windAt = t => { const i = min(23, floor(t)), k = t - i; return WIND[i].map((v, n) => mix(v, WIND[i + 1][n], k)) }
const force = kn => [1, 4, 7, 11, 17, 22, 28, 34].filter(v => round(kn) >= v).length
// Heron needs this much water on the slipway, and less wind than this force. The club wants to go out at ten and be home at half past one.
const NEED = 2.4, BLOWS = 5, OUT = 10, HOME = 13.5
const minutes = f => Array.from({ length: 1441 }, (_, i) => f(i / 60)), heights = minutes(tide)
const TURNS = heights.flatMap((v, i) => i && i < 1440 && (v - heights[i - 1]) * (heights[i + 1] - v) <= 0 && v !== heights[i - 1] ? [{ t: i / 60, h: v, high: v > heights[i - 1] }] : [])
const free = heights.map((v, i) => v >= NEED && force(windAt(i / 60)[1]) < BLOWS), LEAVE = { from: free.indexOf(true) / 60, to: (free.lastIndexOf(true) + 1) / 60 }
/** The rises and sets: when the upper edge meets the horizon. */
const EVENTS = [['sun', minutes(t => sunAt(t).alt + .215)], ['moon', minutes(t => moonAt(t).alt + .215)]].flatMap(([body, V]) =>
  V.flatMap((v, i) => i && V[i - 1] * v < 0 ? [{ body, t: (i - v / (v - V[i - 1])) / 60, up: v > V[i - 1] }] : []))

// ---- The palette: the sky from the horizon to the top of the picture, for each height of the sun; first towards it, then away from it.
const W = 380, H = 620, HOR = 248, STOPS = [0, 12, 30, 60, 100, 150, 200, 248], PALETTE = [
  [-18, '121E31 111C2F 0F192B 0C1526 0A1222 08101E 070E1A 060C17', '101B2D 0F1A2C 0E1829 0C1525 0A1221 08101D 070E1A 060C17'],
  [-13, '3A2C2E 302B34 1F2635 15203A 101A33 0C1529 0A1222 080F1D', '101A2B 101B2C 0F1A2B 0E182A 0C1628 0B1324 09111F 080F1B'],
  [-9.5, 'B5603A 97573F 5A4A58 33405F 1E3054 152543 101D36 0C172C', '1A2842 1B2A46 1B2946 182643 14223C 101D35 0D192E 0B1526'],
  [-6.5, 'EE8438 E68A4E B7866F 767891 456091 2D4779 203863 172B51', '30436A 3A4B75 48527F 44517F 364A78 283E6D 1F335D 182A4E'],
  [-4, 'FF9A40 FC9E53 E8A277 B0979C 768AB1 4B699D 355387 284272', '42577F 596189 7F7098 857AA5 6674A8 486199 364F85 2A4172'],
  [-2, 'FFA944 FFAC58 F6AC7A D2A396 9691B0 5F7BAC 41639A 325387', '5A6D90 87799A B2889F A48CAE 7583B2 5371A8 3E5F97 325282'],
  [0, 'FFC765 FFB45E F6A671 DC9D8B A595AE 6B86B4 486DA1 35588B', '8590AA B197A6 BE9CAA A697B3 7F90B8 5B7FB2 436AA1 35588B'],
  [2, 'FFDC92 FFD08A F6C594 DDBBA9 A9AFC2 7197C1 4B78AF 366498', 'B0ADB5 BFB3B9 B6B2C1 99AAC6 7498C5 5480B5 3F6BA1 33598D'],
  [5, 'FAE8BE F5E0BC E8D8C4 C6CBCE 92B4CC 5F90BF 3F74AA 2F6095', 'C5C8CE BFC7D2 AEBFD3 8CADD0 6992C3 4A7BB2 38679D 2E5688'],
  [10, 'EFE9D6 E5E3D6 D1DADB AEC6D6 7BA6CB 4B83B7 326BA2 27588C', 'CBD5DB BDCED9 A5C0D5 84AACC 5F8EBC 4175A8 306394 275381'],
  [16, 'EAE9DE E0E3DD CBD9DD A6C4D8 709FC8 427CB2 2D669D 245487', 'C9D5DA BACDD8 A2BFD3 7FA7CA 5989B8 3C71A4 2D5F91 24507E'],
].map(([s, ...sides]) => [s, ...sides.map(l => l.split(' ').map(c => [0, 2, 4].map(i => parseInt(c.slice(i, i + 2), 16) / 255)))])
const SUNLIGHT = [[-6, 1, .10, .05], [-2, 1, .20, .07], [0, 1, .40, .13], [2, 1, .60, .29], [5, 1, .78, .52], [10, 1, .90, .73], [16, 1, .94, .82]] // the sun's own colour, once through the air
const CLOUDS = [[0, .66], [3.5, .7], [5, .5], [7, .42], [8.2, .46], [10, .34], [12.5, .4], [14.5, .55], [16, .6], [17.5, .52], [20, .56], [24, .62]] // hour, share of the sky
const between = (K, x) => {
  let i = 1; while (i < K.length - 1 && x > K[i][0]) i++
  const a = K[i - 1], b = K[i], k = clamp((x - a[0]) / (b[0] - a[0]), 0, 1); return a.slice(1).map((v, n) => mix(v, b[n + 1], k))
}
const spline = (a, b, c, d, t) => b + .5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)))
// Light and film: everything is added up as light, then a film turns it into a colour, as a camera does; strong light burns to white.
const film = new Float32Array(4096).map((_, i) => { const v = 1 - exp(-((i / 512) ** 2)); return (v <= .0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - .055) * 255 })
const shown = v => film[min(4095, sqrt(v) * 512) | 0], css = (r, g, b, a = 1) => `rgba(${[r, g, b].map(v => round(shown(max(0, v)))).join()},${a})`
const light = v => { v = clamp(v, 0, 1); return -log(1 - min(.985, v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4)) }
// Right ascension (hours), declination, magnitude: the bright stars, then Venus, Jupiter, Mars and Saturn as they stand that day.
const STARS = `6.75 -16.7 -1.5,5.24 -8.2 .1,7.66 5.2 .3,5.92 7.4 .5,4.6 16.5 .9,5.28 46 .1,7.76 28 1.1,7.58 31.9 1.6,5.42 6.3 1.6,5.44 28.6 1.7,5.6 -1.2 1.7,5.68 -1.9 1.7,5.53 -.3 2.2,5.8 -9.7 2.1,\
5.59 -5.9 2.8,6.98 -29 1.5,7.14 -26.4 1.8,6.38 -18 2,7.4 -29.3 2.4,6.63 16.4 1.9,5.99 45 1.9,2.12 23.5 2,.73 -18 2,1.16 35.6 2.1,.14 29.1 2.1,3.14 41 2.1,3.79 24.1 2.6,3.4 49.9 1.8,9.46 -8.7 2,\
10.14 12 1.4,10.33 19.8 2.1,11.82 14.6 2.1,11.24 20.5 2.6,13.42 -11.2 1,14.26 19.2 0,12.26 -17.5 2.6,12.57 -23.4 2.6,12.5 -16.5 2.9,12.69 -1.4 2.7,13.04 11 2.8,14.75 27.1 2.4,23.08 15.2 2.5,\
23.06 28.1 2.4,.22 15.2 2.8,21.74 9.9 2.4,22.96 -29.6 1.2,5.55 -17.8 2.6,5.47 -20.8 2.8,5.66 -34.1 2.6,8.13 -24.3 2.8,3.04 4.1 2.5,4.95 33.2 2.7,5.99 37.2 2.6,15.58 26.7 2.2,14.85 -16 2.8,\
15.28 -9.4 2.6,16 -22.6 2.3,1.91 20.8 2.6,3.96 -13.5 2.9,15.07 -13.9 -4.4,9.93 13.6 -2.4,10.76 11.2 -.3,.55 .8 .9`.split(',').map(l => l.split(' ').map(Number))

// ---- The picture looks south, from the place where the moon rises (left edge) to the place where it sets (right edge).
// Heights are drawn larger near the horizon, and what stands high a little lower than it is, to keep clear of the words.
const spot = (b, star) => ({ x: (b.az - 62) / 240 * W, y: HOR - (star && b.alt > 22 ? 94 + (b.alt - 22) * 2 : 109 * (1 - exp(-b.alt / 11))) })
const EYE = 6.2, METRE = 24, POST = 305, levelY = h => HOR + (EYE - h) * METRE // the eye's height above the chart's zero; pixels to a metre where the post stands
const LAMPS = [[8, .5], [231, .35], [262, .8], [268, .45], [332, .5], [339, 1], [345, .5], [371, .6]] // on the far shore

let seed = 7; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647
const table = (n, f) => new Float32Array(n).map((_, i) => f(i / (n - 1)))
/** A tile of soft noise that repeats, N x N. */
const cloudTile = (N, first, octaves, fall) => {
  const o = new Float32Array(N * N); let sum = 0
  for (let k = 0, a = 1, f = first; k < octaves; k++, a *= fall, f *= 2) {
    const L = new Float32Array(f * f).map(rnd), P = new Float32Array(N), I = new Int32Array(N); sum += a
    for (let x = 0; x < N; x++) { const u = x * f / N; I[x] = u | 0; P[x] = ease(u - I[x]) }
    for (let y = 0; y < N; y++) {
      const q = P[y], r0 = I[y] * f, r1 = ((I[y] + 1) % f) * f
      for (let x = 0; x < N; x++) {
        const i = I[x], p = P[x], n = i + 1 === f ? 0 : i + 1, A = L[r0 + i], B = L[r1 + i], t = A + (L[r0 + n] - A) * p
        o[y * N + x] += a * (t + (B + (L[r1 + n] - B) * p - t) * q)
      }
    }
  }
  return o.map(v => v / sum)
}
/** A tile of small waves: their slopes, across and towards the eye. They run mostly towards the eye, with sharp crests. */
const waveTile = N => {
  const h = new Float32Array(N * N), warp = cloudTile(N, 4, 3, .5), o = new Float32Array(N * N * 2), crest = new Float32Array(1024).map((_, i) => 1 - 1.55 * sqrt(abs(sin(i / 512 * PI)) + .02))
  for (let i = 0; i < 26; i++) {
    const k = 3 + 21 * rnd() ** 1.35, a = (rnd() + rnd() + rnd() - 1.5) * 1.15, A = round(k * sin(a)) * 4, B = (round(k * cos(a)) || 1) * 4, f = rnd() * 1024, m = 1 / k ** 1.15
    for (let y = 0, n = 0; y < N; y++) for (let x = 0; x < N; x++, n++) { const w = (warp[n] - .5) * N; h[n] += m * crest[(A * (x + w * .1) + B * (y + w * .32) + f) & 1023] }
  }
  let q = 0
  for (let y = 0, n = 0; y < N; y++) for (let x = 0; x < N; x++, n += 2) {
    const a = h[y * N + (x + 1) % N] - h[y * N + (x + N - 1) % N], b = h[((y + 1) % N) * N + x] - h[((y + N - 1) % N) * N + x]
    o[n] = a; o[n + 1] = b; q += a * a + b * b
  }
  q = sqrt(q / N / N / 2); return o.map(v => v / q)
}

// ---- The post: an oak pile and its painted scale, two dots to a pixel. TOP: where its picture begins; ROUND: half its width.
const POSTW = 44, POSTH = 196, TOP = 200, ROUND = 10, FINE = 2
const DIGITS = ['1.2 1.3 2.6 0 2.6 7', '.2 1.7 .8 .4 2 0 3.3 .5 3.8 1.9 3.1 3.4 .2 7 4 7', '.4 0 3.8 0 1.9 2.8 3.2 3.2 3.9 4.7 3.3 6.3 1.9 7 .2 6.2',
  '3.1 7 3.1 0 0 4.9 4.3 4.9', '3.6 0 .7 0 .4 3.1 2 2.6 3.5 3.4 3.9 4.8 3.2 6.4 1.8 7 .1 6.3'].map(l => l.split(' ').map(Number))
/** How far a point is from the stroke of a digit. */
const pen = (x, y, l) => {
  let m = 9
  for (let i = 2; i < l.length; i += 2) {
    const a = l[i - 2], b = l[i - 1], u = l[i] - a, v = l[i + 1] - b, k = clamp(((x - a) * u + (y - b) * v) / (u * u + v * v), 0, 1)
    m = min(m, hypot(x - a - u * k, y - b - v * k))
  }
  return m
}
/** Its colours in plain light (`tone`), which way each dot faces across (`face`), and how much of the dot it covers (`seen`). */
const makePost = cloud => {
  const w = POSTW * FINE, h = POSTH * FINE, tone = new Float32Array(w * h * 3), face = new Float32Array(w * h), seen = new Float32Array(w * h), edge = v => clamp(v * FINE + .5, 0, 1)
  for (let j = 0, n = 0; j < h; j++) for (let i = 0; i < w; i++, n++) {
    const X = (i + .5) / FINE - POSTW / 2, Y = TOP + (j + .5) / FINE, m = EYE - (Y - HOR) / METRE, q = X / (ROUND - .5 + (cloud(X < 0 ? 20 : 90, m * 30) - .5) * 2.4); if (abs(q) > 1.08) continue
    // the grain, the cracks, the worn top
    const a = asin(clamp(q, -1, 1)), f = cloud(a * 44 + 60, m * 9 + 90), g = cloud(a * 150 + 10, m * 24 + 5), c = abs(cloud(a * 40 + 150, m * 6 + 30) - .5)
    const crack = exp(-((c / .012) ** 2)) * step(.40, .54, cloud(a * 22 + 9, m * 14 + 70)), top = levelY(7.62) - 1.3 * sqrt(max(0, 1 - q * q)) + (cloud(X * 9 + 30, 7) - .5) * 3.2
    seen[n] = edge((1 - abs(q)) * ROUND) * edge(Y - top)
    face[n] = clamp(q + (cloud(a * 150 + 13, m * 24 + 5) - g) * 1.6 - (cloud(a * 40 + 152, m * 6 + 30) - .5 > 0 ? 1 : -1) * crack * .22, -1, 1)
    // grey with age at the top; darker, green, then with shells where the sea comes twice a day
    const k = clamp(.5 + 2.3 * (f - .5) + 1.5 * (g - .5), 0, 1) * (1 - .8 * crack), wet = .4 + 1.5 * k, damp = step(5.05, 4.6, m + (f - .5) * 1.3), weed = step(3.6, 2.4, m + (cloud(a * 60 + 33, m * 9) - .5) * 3)
    const shell = m > .3 && m < 4.3 ? step(.60, .67, cloud(a * 200 + 7, m * 130)) * step(.3, .9, m) * step(4.3, 3.4, m) : 0
    let R = mix(.15, .50, k), G = mix(.105, .405, k), L = mix(.07, .30, k); const lay = (r, g, b, v) => { R += (r - R) * v; G += (g - G) * v; L += (b - L) * v }
    lay(mix(.24, .60, k), mix(.215, .555, k), mix(.18, .49, k), .55 * step(6, 7.4, m)); lay(.10 * (.5 + k), .09 * (.5 + k), .055 * (.5 + k), .8 * damp)
    lay(.050 * wet, .064 * wet, .022 * wet, .85 * weed); lay(.50, .47, .40, .7 * shell)
    // the iron hoop and its shadow
    if (abs(m - 7.18) < .085) { const rust = step(.44, .60, f), e = m > 7.24 ? 1.9 : 1; lay(mix(.075, .26, rust) * e, mix(.068, .115, rust) * e, mix(.066, .05, rust) * e, 1) } else if (m < 7.095 && m > 7.03) lay(.05, .04, .03, .6)
    // the board: a mark every ten centimetres, a number at each metre, three bolts
    const b = edge(6 - abs(X)) * edge((6.03 - m) * METRE), old = cloud(X * 15 + 80, m * 22 + 11), e = .80 + .4 * old; if (X > 6 && X < 7.3 && m < 6) lay(.03, .025, .02, .55)
    if (b > 0) {
      face[n] *= 1 - b; lay(.82 * e, .775 * e, .67 * e, b); lay(.36, .35, .22, b * (.30 * damp + .34 * weed) * (.6 + .8 * old)); if (abs(X) > 4.6 && old > .60) lay(.24, .18, .12, b * .7)
      const u = ((m * 10) % 2 + 2) % 2, long = ((m * 10) % 10 + 10) % 10 >= 5 ? 2.9 : 4.5, bar = m > 0 ? edge((.5 - abs(u - .5)) * METRE / 10) * edge(long - 6 - X) : 0, M = round(m + .15)
      const number = M > 0 && M < 6 ? edge(.62 - pen(X - .5, Y - levelY(M) + 7, DIGITS[M - 1])) : 0; lay(.045, .045, .055, b * max(bar, number) * (old < .36 ? .55 : .95))
      const bolt = min(...[1.5, 3.5, 5.5].map(v => hypot(X - 3, (m - v) * METRE))); if (bolt < 1.2) lay(.16, .10, .07, b * edge(1 - bolt))
    }
    const mark = edge((.088 - abs(m - NEED)) * METRE); if (mark > 0) lay(.8 + .4 * old, .48 + .24 * old, .028, mark * (old < .37 && b === 0 ? .35 : .97)) // the club's own mark: from here Heron floats
    tone[n * 3] = R; tone[n * 3 + 1] = G; tone[n * 3 + 2] = L
  }
  return { w, h, tone, face, seen }
}

/** The painter. For each hour: `hour` gathers the light, `air` paints the sky at half size, `sky`, `post` and `sea` give the pixels. Between two hours only `sea` goes on. */
export function painter() {
  seed = 7
  const N = 256, C = cloudTile(N, 4, 6, .56), V = waveTile(N), grain = new Float32Array(1 << 14).map(() => (rnd() + rnd() - 1) * 1.25)
  const bell = table(256, v => exp(-7 * v)), mirror = table(256, v => .05 + .95 * (1 - v) ** 3.6), wave = new Float32Array(N * 2 + 2)
  const BW = W / 2 + 2, BH = HOR / 2 + 2, B = new Float32Array(BW * BH * 3) // the light of the sky at half size: this is what the water sees
  const cloud = (u, v) => {
    const x = floor(u), y = floor(v), p = u - x, q = v - y, i = x & 255, j = (y & 255) << 8, n = (i + 1) & 255, m = ((y + 1) & 255) << 8, a = C[j + i] + (C[j + n] - C[j + i]) * p
    return a + (C[m + i] + (C[m + n] - C[m + i]) * p - a) * q
  }
  const land = new Float32Array(W + 1).map((_, x) => { // the far shore, its height in pixels
    const n = (C[(x * 3) & 255] - .5) * 7 + (C[4096 + ((x * 11) & 255)] - .5) * 4.5
    return max(0, step(212, 300, x) * (4.2 + n * .8) + step(330, 384, x) * 2.4 + step(46, 0, x) * (1.8 + n * .3))
  })
  const pile = makePost(cloud), own = new Float32Array(POSTW * POSTH * 3), wood = new Uint8ClampedArray(pile.w * pile.h * 4) // `own`: the light the post gives back, for its reflection
  let d = 1, w = W, h = H, out, row, last, half, sx, sy, S
  /** One row of light, on the film, with its grain. */
  const expose = (y, off, row) => {
    for (let x = 0, o = 0, m = y * w * 4, n = off + y * 7919; x < w; x++, o += 3, m += 4, n++) {
      const g = grain[n & 16383]; out[m] = film[min(4095, sqrt(row[o]) * 512) | 0] + g; out[m + 1] = film[min(4095, sqrt(row[o + 1]) * 512) | 0] + g; out[m + 2] = film[min(4095, sqrt(row[o + 2]) * 512) | 0] + g
    }
  }
  return {
    get w() { return w }, get h() { return h }, get glow() { return S.glow }, get out() { return out }, pile: { w: pile.w, h: pile.h, out: wood },
    size(k) {
      d = k; w = round(W * d); h = round(H * d); out = new Uint8ClampedArray(w * h * 4).fill(255);
      [row, last, half] = [0, 0, 0].map(() => new Float32Array((w + 2) * 3)); sx = new Float32Array(w); sy = new Float32Array(w)
    },

    hour(t) {
      const sun = sunAt(t), moon = moonAt(t), s = sun.alt, P = PALETTE; let i = 1; while (i < P.length - 1 && s > P[i][0]) i++
      const k = clamp((s - P[i - 1][0]) / (P[i][0] - P[i - 1][0]), 0, 1), night = 1 - step(-13, -5, s), moonUp = step(-1, 14, moon.alt) * night, high = step(0, 18, moon.alt), level = tide(t)
      const side = [1, 2].map(n => { // the light of the sky, pixel by pixel above the horizon: towards the sun, and away from it
        const c = P[i - 1][n].map((a, j) => a.map((v, q) => mix(v, P[i][n][j][q], k))), o = new Float32Array((HOR + 1) * 3)
        for (let p = 0, j = 0; p <= HOR; p++) {
          while (j < 6 && p > STOPS[j + 1]) j++
          const u = (p - STOPS[j]) / (STOPS[j + 1] - STOPS[j])
          for (let q = 0; q < 3; q++) o[p * 3 + q] = light(spline(c[max(0, j - 1)][q], c[j][q], c[j + 1][q], c[min(7, j + 2)][q], u)) + moonUp * [.005, .021, .056][q] * (1.15 - .5 * p / HOR)
        }
        return o
      })
      const sp = spot(sun), mp = spot(moon), l = hypot(sp.x - mp.x, sp.y - mp.y), ph = acos(2 * moon.lit - 1)
      const trip = PI * (t - OUT) / (HOME - OUT), off = 60 + 65 * sin(trip) // Heron at sea: she goes east along the shore and comes back
      S = {
        t, s, sun, moon, night, moonUp, side, sp, mp, level, kn: windAt(t)[1], tint: between(SUNLIGHT, s), over: between(SUNLIGHT, s + 1.5), cover: between(CLOUDS, t)[0], sunUp: step(-1.2, 1.5, s),
        moonTint: [1, .55 + .42 * high, .26 + .72 * high], phase: [(sp.x - mp.x) / l * sin(ph), (sp.y - mp.y) / l * sin(ph), cos(ph)], amb: [0, 1, 2].map(q => (side[0][360 + q] + side[1][180 + q] + side[1][600 + q]) / 3),
        boat: trip > 0 && trip < PI ? { x: 398 - 306 * sin(trip), y: HOR + (EYE - level) / off * 260, k: 260 / off, way: trip < PI / 2 ? 1 : -1 } : null, stars: [],
      }
      for (const [ra, de, m] of STARS) {
        const v = m < -2 ? step(-1, -5, s) : m < 0 ? step(-4, -9, s) : step(-6, -12, s); if (v < .02) continue
        const [a, z] = horizon(ra * 15, de, DAY + t / 24); if (a < 1) continue
        const { x, y } = spot({ alt: a, az: z }, true); if (x > 0 && x < W && y > 2) S.stars.push([x, y, v * 1.5 * 10 ** (-.21 * m) * (1 - .3 * moonUp) * step(0, 9, a), m < -2 ? 1.15 : m < .6 ? .85 : .7])
      }
      return S
    },

    air() {
      const { sp, mp, side: [A, F], s, tint, over, moonUp, moonTint, cover, t, amb } = S, drift = 73 - t * 21, change = t * 5, T = .795 - .52 * cover
      const glow = step(-9, -1, s) * (1 - .55 * step(1, 9, s)), up = step(-3.2, .6, s), band = .9 * glow * step(8, 0, abs(s)), sY = min(HOR + 6, sp.y)
      const wa = table(BW, v => exp(-(((v * (BW - 1) * 2 - sp.x) / 185) ** 2))), wb = table(BW, v => exp(-((v * (BW - 1) * 2 - sp.x) ** 2) / 9000))
      const dens = (u, v) => clamp((cloud(u, v) * .60 + cloud(u * 2.7 + 71, v * 2.2 + change) * .28 + cloud(u * 5.1 + v * .9 + 13, v * 5.6 - change) * .12 - T) / .19, 0, 1)
      for (let j = 0, o = 0; j < BH; j++) {
        const p = clamp(HOR - j * 2, 0, HOR), D = 1 / tan((1.1 + 58 * (p / HOR) ** 1.2) * RAD), high = step(140, 236, p), far = exp(-((D / 19) ** 2)) * (.94 - .42 * high)
        const veil = step(80, 136, p), zen = 1 - .24 * veil - .08 * high, under = 1 - .70 * veil // where the words are, the sky is deeper and the clouds are in the shade
        const pi = p * 3, dy = HOR - p - sY, wy = band * exp(-p * p / 700), my = HOR - p - mp.y
        for (let i = 0; i < BW; i++, o += 3) {
          const x = i * 2, dx = x - sp.x, a = wa[i], q2 = dx * dx * .42 + dy * dy, c0 = 1 / (1 + q2 / 1500), g1 = glow * .55 * c0 * c0 + wy * wb[i]
          const mx = x - mp.x, m2 = mx * mx + my * my, c1 = 1 / (1 + m2 / 420), g2 = moonUp * (.24 * c1 * c1 + .055 / (1 + m2 / 5200))
          let r = F[pi] + (A[pi] - F[pi]) * a + g1 * tint[0] + g2 * .50 * moonTint[0]
          let g = F[pi + 1] + (A[pi + 1] - F[pi + 1]) * a + g1 * tint[1] + g2 * .78 * moonTint[1]
          let b = F[pi + 2] + (A[pi + 2] - F[pi + 2]) * a + g1 * tint[2] + g2 * 1.12 * moonTint[2]
          if (p > 4) { // a sheet of cloud high above, seen from below: its bands grow thin and close towards the horizon
            const az = (x - 190) * .0034, X = D * (az - az * az * az / 6), Z = D * (1 - az * az / 2), u = (X * .88 + Z * .47) * 6.4 + drift, v = (Z * .88 - X * .47) * 23 + 64, c = dens(u, v), al = c * c * (3 - 2 * c) * far
            if (al > .004) { // lit from the side of the sun, or of the moon
              const l = 1 / sqrt((sp.x - x) ** 2 + 3600), th = dens(u + (sp.x - x) * l * 3.4, v + 6), k = (.10 + .90 * (1 - th) ** 2) * up * (.80 + 2.6 / (1 + q2 / 2600)) * (1.35 - .5 * al) * under, ml = moonUp * (1 - .8 * th) ** 2 * (.07 + .55 * c1)
              r += (amb[0] * (.90 - .44 * veil) + over[0] * k + ml * .50 - r) * al; g += (amb[1] * (.86 - .22 * veil) + over[1] * k + ml * .76 - g) * al; b += (amb[2] * (.94 - .12 * veil) + over[2] * k + ml * 1.10 - b) * al
            }
          }
          B[o] = r * zen; B[o + 1] = g * zen; B[o + 2] = b * zen
        }
      }
      const sum = [0, 0, 0]; for (let o = 0; o < B.length; o++) sum[o % 3] += min(2.2, B[o])
      S.glow = '#' + sum.map(v => round(shown(v / BW / BH * .8)).toString(16).padStart(2, '0')).join('') // the average colour of the light
      const lit = step(-1.5, -5, s); if (lit > 0) for (const [x, k] of LAMPS) for (const j of [BH - 3, BH - 2]) { const o = (j * BW + (x >> 1)) * 3; B[o] += lit * k * 1.1; B[o + 1] += lit * k * .72; B[o + 2] += lit * k * .34 }
    },

    sky() {
      const { sp, mp, sunUp, tint, night, moonTint, s, phase, stars, amb } = S, off = (rnd() * 9973) | 0, lit = step(-1.5, -5, s), sk = 1 / d, high = step(1, 8, s), moonK = mix(.55, 2.1, night)
      const add = (x, r, g, b) => { x *= 3; row[x] += r; row[x + 1] += g; row[x + 2] += b }, span = (X, R, f) => { for (let x = max(0, ((X - R) * d) | 0), e = min(w, (X + R) * d); x < e; x++) f(x, (x + .5) * sk - X) }
      const disc = table(901, v => { const r = v * 150; return sunUp * (mix(1.7, 5, high) * exp(-r / mix(8, 5.5, high)) + .4 * exp(-r / 36) * step(148, 60, r) + mix(30, 9, high) * ease((mix(7, 6.2, high) - r) / mix(3.4, 6.2, high))) })
      for (let y = 0, end = min(h, round(HOR * d)); y < end; y++) {
        const Y = (y + .5) * sk, j = Y / 2, j0 = min(BH - 2, j | 0), v = j - j0, a = j0 * BW * 3, b = a + BW * 3, p = HOR - Y
        for (let x = 0, o = 0, i = sk / 4, di = sk / 2; x < w; x++, o += 3, i += di) {
          const i0 = i | 0, u = i - i0, m = a + i0 * 3, n = b + i0 * 3, k0 = (1 - u) * (1 - v), k1 = u * (1 - v), k2 = (1 - u) * v, k3 = u * v
          row[o] = B[m] * k0 + B[m + 3] * k1 + B[n] * k2 + B[n + 3] * k3; row[o + 1] = B[m + 1] * k0 + B[m + 4] * k1 + B[n + 1] * k2 + B[n + 4] * k3; row[o + 2] = B[m + 2] * k0 + B[m + 5] * k1 + B[n + 2] * k2 + B[n + 5] * k3
        }
        for (const [X, Z, I, q] of stars) if (abs(Z - Y) < 3) span(X, 3, (x, dx) => { const g = I * exp(-(dx * dx + (Z - Y) ** 2) / (q * q * .5)); add(x, g * .86, g * .94, g) })
        if (abs(Y - mp.y) < 7) span(mp.x, 7, (x, dx) => { // the moon, lit from where the sun is, with its grey plains
          const nx = dx / 5.8, ny = (Y - mp.y) / 5.8, r2 = nx * nx + ny * ny, g = clamp((1 - sqrt(r2)) * 5.8 * d + .5, 0, 1); if (!g) return
          const z = moonK * g * clamp((nx * phase[0] + ny * phase[1] + sqrt(max(0, 1 - r2)) * phase[2]) * 3.2 + .1, .02, 1) * (.42 + cloud(nx * 19 + 90, ny * 19 + 31)); add(x, z * moonTint[0], z * moonTint[1], z * moonTint[2])
        })
        if (p < 14) for (let x = 0; x < w; x++) { // the far shore
          const X = (x + .5) * sk, g = clamp((land[X | 0] - p) * d + .5, 0, 1); if (!g) continue
          const o = x * 3, q = ((BH - 6) * BW + (X >> 1)) * 3; row[o] += (B[q] * .34 + amb[0] * .06 - row[o]) * g; row[o + 1] += (B[q + 1] * .36 + amb[1] * .08 - row[o + 1]) * g; row[o + 2] += (B[q + 2] * .42 + amb[2] * .10 - row[o + 2]) * g
        }
        if (lit > 0 && p < 6) for (const [X, k] of LAMPS) span(X, 3, (x, dx) => { const g = 2.2 * lit * k * exp(-(dx * dx + (p - 2) ** 2) / .7); add(x, g, g * .70, g * .36) })
        const dy = (Y - sp.y) * 1.05; if (sunUp > 0 && abs(dy) < 150) span(sp.x, 150, (x, dx) => { const g = disc[min(900, sqrt(dx * dx + dy * dy) * 6 | 0)]; add(x, g * tint[0], g * tint[1], g * tint[2]) })
        expose(y, off, row)
      }
    },

    /** The post in the light of the hour: the two halves of the sky, the sun or the moon on its side, and what the sea has left wet. */
    post() {
      const { sun, moon, t, sunUp, moonUp, moonTint, side } = S, tint = S.tint.map(v => v * sunUp * 2.3), pale = moonTint.map((v, i) => v * [.10, .13, .17][i] * moonUp), RGB = [0, 1, 2]
      const [near, far] = side.map(A => RGB.map(q => (A[90 + q] + A[270 + q] + A[480 + q]) / 3 * .82 + .02)), way = az => { const a = (az - 62 - POST / W * 240) * RAD; return [sin(a), -cos(a)] }
      const [sx, sz] = way(sun.az), [mx, mz] = way(moon.az), off = (rnd() * 9973) | 0, dry = new Float32Array(pile.h).fill(9) // dry: hours since each height was under water
      for (let a = 0, j = pile.h - 1; a < 12.4; a += .1) { const y = (levelY(tide(t - a) + .1) - TOP) * FINE; while (j >= 0 && j >= y) dry[j--] = a }
      own.fill(0)
      for (let j = 0, n = 0; j < pile.h; j++) {
        const wet = exp(-dry[j] / 1.5), dark = 1 - .42 * wet
        for (let i = 0; i < pile.w; i++, n++) {
          const v = pile.seen[n], o = n * 4, k = ((j >> 1) * POSTW + (i >> 1)) * 3; if (!v) { wood[o + 3] = 0; continue }
          const nx = pile.face[n], nz = sqrt(1 - nx * nx), c = nx * sx + nz * sz, w = .5 + .5 * c, m = nx * mx + nz * mz, edge = (1 - nz) ** 3, shine = edge * (max(0, nx * sign(sx)) * .30 + .10) + wet * .05 * edge, glint = edge * max(0, nx * sign(mx)) * 1.3
          for (let q = 0; q < 3; q++) {
            const L = pile.tone[n * 3 + q] * dark * ((far[q] + (near[q] - far[q]) * w) + tint[q] * (c > 0 ? c : 0) + pale[q] * (m > 0 ? m * 6 : 0)) + shine * (near[q] * .5 + tint[q]) + glint * pale[q] * 3
            own[k + q] += L * .25; wood[o + q] = film[min(4095, sqrt(L) * 512) | 0] + grain[(n * 3 + q + off) & 16383]
          }
          wood[o + 3] = v * 255
        }
      }
      S.brim = css(...RGB.map(q => (near[q] + far[q]) * .42), .55) // the thin bright line where the water meets the post
      S.sail = [[.10, .06, .04], [.52, .19, .10]].flatMap((c, i) => c.map((v, q) => v * (near[q] * .25 + far[q] * .75) + i * v * tint[q] * .22)) // Heron's hull, then her tan sails, which let the sun through
    },

    /** Each pixel of the sea looks at the sky through the slope of a wave. `T`: seconds; `foot`: where the water meets the post. */
    sea(T, foot) {
      const { sp, mp, tint, sunUp, moonUp, moonTint, kn, level, amb, s, side: [A], sail, boat } = S, off = (rnd() * 9973) | 0, eye = EYE - level, sk = 1 / d, low = round(440 * d), m0 = (HOR / 2 - 3) * BW
      const rough = clamp(kn / 27, .15, 1), amp = .030 + .060 * rough, sun0 = (420 + 900 * step(6, 0, s)) * sunUp, moon0 = 90 * moonUp, py = max(0, HOR - sp.y), my = HOR - mp.y
      const b0 = (amb[0] * .62 + A[90] * .10 * step(5, .5, s)) * .13 + .0008, b1 = amb[1] * .165 + .002 + moonUp * .005, b2 = amb[2] * .175 + .004 + moonUp * .014 // the water's own colour
      const WAVES = [[15, .55 + .75 * rough, .35, -1.9], [5.3, .8, -.5, -1.2], [1.9, .62, .3, -.75], [0, .75, .06, -.05]] // size in metres, height, pace; the last keeps its size on the picture, for the far sea
      for (let y = round(HOR * d); y < h; y++) {
        const by = y < low ? 1 : 2; if (by === 2 && (y - low) % 2 === 0 && y < h - 1) continue // under the chart the sea is calm and dark: one dot in four is computed, the others lie between
        const Y = (y + .5) * sk, dy = Y - HOR, z = eye * 260 / dy, k = z / 260 * sk, deep = step(376, 430, Y), calm = 1 - .6 * deep; let wide = 60; sx.fill(0); sy.fill(0)
        for (let o = 0; o < 4; o++) {
          const [size, a0, vx, vy] = WAVES[o], far = !size, f = far ? 0 : N / size, a = a0 * amp * calm, small = max(k * f, z * f * .6 / dy * sk), am = a * (far ? step(2, 16, dy) * .9 + .1 : 1 - step(2.5, 13, small))
          wide += (a - am) ** 2 * 90000; if (am < .0008) continue // waves too small to be seen make the glitter wider
          const v = far ? log(z) * 150 + vy * T * 40 : z * f * .6 + vy * T * f * .3 + o * 77, j = floor(v), q = v - j, r0 = (j & 255) << 9, r1 = ((j + 1) & 255) << 9
          for (let n = 0; n < 512; n++) { const c = V[r0 + n]; wave[n] = (c + (V[r1 + n] - c) * q) * am } wave[512] = wave[0]; wave[513] = wave[1]
          const du = far ? .62 * sk : k * f, dv = du * by; let u = (far ? vx * T * 40 : vx * T * f * .3) + o * 31 + 25600 - W / 2 * d * du
          for (let x = 0; x < w; x += by, u += dv) { const i = u | 0, g = u - i, n = (i & 255) << 1, c = wave[n], e = wave[n + 1]; sx[x] += c + (wave[n + 2] - c) * g; sy[x] += e + (wave[n + 3] - e) * g }
        }
        const inv = 255 / 7 / wide, haze = exp(-dy / 3.2) * .6, base = dy * .92 + 1.5, look = dy / 340, still = (1 - .96 * step(372, 414, Y)) * 10 / wide, sunG = sun0 * still, moonG = moon0 * still
        for (let x = 0, o = 0; x < w; x += by, o += 3 * by) {
          const X = (x + .5) * sk; let p = base + sy[x] * 420, xr = X + sx[x] * 150, ct = look + sy[x] * .8
          if (p < 0) p = -p * .4; if (p > 244) p = 244; if (xr < 0) xr = 0; else if (xr > W - 1) xr = W - 1; if (ct < 0) ct = 0; else if (ct > 1) ct = 1
          const b = (((HOR - p) / 2 | 0) * BW + (xr / 2 | 0)) * 3, fr = mirror[ct * 255 | 0], un = 1 - fr; let r = B[b] * fr + b0 * un, g = B[b + 1] * fr + b1 * un, l = B[b + 2] * fr + b2 * un
          if (sunG > 0) { const gx = xr - sp.x, gy = p - py, e = (gx * gx * .8 + gy * gy) * inv; if (e < 255) { const G = sunG * bell[e | 0] * (.12 + .88 * fr); r += G * tint[0]; g += G * tint[1]; l += G * tint[2] } }
          if (moonG > 0) { const gx = xr - mp.x, gy = p - my, e = (gx * gx * .8 + gy * gy) * inv; if (e < 255) { const G = moonG * bell[e | 0] * (.12 + .88 * fr); r += G * moonTint[0]; g += G * moonTint[1]; l += G * moonTint[2] } }
          if (haze > .01) { const m = (m0 + (X / 2 | 0)) * 3; r += (B[m] - r) * haze; g += (B[m + 1] - g) * haze; l += (B[m + 2] - l) * haze }
          row[o] = r; row[o + 1] = g; row[o + 2] = l
        }
        // What stands in the water, upside down: the post, then the sail. Far from their foot, and in a wind, they go to pieces and fade.
        const blend = (x, c, src, n, m) => {
          const o = x * 3, fr = mirror[clamp(look + sy[x] * .8, 0, 1) * 255 | 0], un = 1 - fr, f = fr * m + (1 - m) * .5
          row[o] += (src[n] * f + b0 * un - row[o]) * c; row[o + 1] += (src[n + 1] * f + b1 * un - row[o + 1]) * c; row[o + 2] += (src[n + 2] * f + b2 * un - row[o + 2]) * c
        }
        if (Y > foot - 1) {
          const near = max(0, eye * 260 / (foot - HOR) - z) * METRE * 1.2, bend = ROUND * (foot - HOR) / 260, blur = 1.4 + near * (.02 + .10 * rough * rough), keep = exp(-near * rough * rough * .05) * ROUND / (ROUND + blur * .3)
          for (let x = round((POST - 60) * d / by) * by, end = (POST + 60) * d; x < end; x += by) {
            const px = (x + .5) * sk - POST + (sx[x - 3 * by] + sx[x - 2 * by] + sx[x - by] + sx[x] + sx[x + by] + sx[x + 2 * by] + sx[x + 3 * by]) / 7 * near, q = px / ROUND, c0 = clamp((1 - abs(q)) * ROUND / blur + .5, 0, 1); if (!c0) continue
            const u = Y - foot + bend * (1 - sqrt(max(0, 1 - q * q))) + (sy[x - 3 * by] + sy[x - by] + sy[x] + sy[x + by] + sy[x + 3 * by]) / 5 * near + .8, c = c0 * keep * clamp(u + .5, 0, 1) * clamp((foot - 203 - u) / 9, 0, 1)
            if (c > 0) blend(x, c, own, ((max(0, foot - TOP - u) | 0) * POSTW + (clamp(px + POSTW / 2, 12, 31) | 0)) * 3, .9)
          }
        }
        if (boat && Y > boat.y - 1 && Y < boat.y + 6.4 * boat.k) {
          const near = max(0, eye * 260 / (boat.y - HOR) - z) * boat.k, e = boat.k * .8
          for (let x = max(0, round((boat.x - 24) * d)), end = min(w, (boat.x + 24) * d); x < end; x++) {
            const u = (Y - boat.y + sy[x] * near) / boat.k, px = ((x + .5) * sk + sx[x] * near - boat.x) * boat.way / boat.k, hull = u < .6, a = hull ? -2.1 : mix(-2.2, -.7, min(1, u / 4.6)), b = hull ? 2 : mix(1.9, 1.2, u / 5.4)
            const c = clamp((px - a) * e, 0, 1) * clamp((b - px) * e, 0, 1) * clamp(u * boat.k + .5, 0, 1) * clamp((5.2 - u) * e, 0, 1) * .8; if (c > 0) blend(x, c, sail, hull ? 0 : 3, 1)
          }
        }
        // Behind the height of the water the glitter goes quiet, and under the chart the sea goes dark: the words must be read.
        const hush = 2.4 * exp(-(((Y - levelY(level) - 1) / 19) ** 2)), dim = 1 - .22 * deep, soft = .5 * deep
        if (hush > .05) for (let x = round(312 * d / by) * by; x < w; x += by) { const o = x * 3, m = 1 / (1 + hush * step(312, 326, (x + .5) * sk) * max(row[o], row[o + 1], row[o + 2])); for (let q = 0; q < 3; q++) row[o + q] = mix(amb[q] * .28, row[o + q], m) }
        if (deep > 0) for (let x = 0, o = 0; x < w; x += by, o += 3 * by) { row[o] *= dim / (1 + row[o] * soft); row[o + 1] *= dim / (1 + row[o + 1] * soft); row[o + 2] *= dim / (1 + row[o + 2] * soft) }
        if (by === 2) {
          for (let x = 1; x < w; x += 2) { const o = x * 3, n = x + 1 < w ? o + 3 : o - 3; row[o] = (row[o - 3] + row[n]) / 2; row[o + 1] = (row[o - 2] + row[n + 1]) / 2; row[o + 2] = (row[o - 1] + row[n + 2]) / 2 }
          for (let o = 0; o < w * 3; o++) half[o] = (last[o] + row[o]) / 2; expose(y - 1, off, half)
        }
        expose(y, off, row); const swap = last; last = row; row = swap
      }
    },
  }
}

/** Heron at sea, seen from the side; one unit is a metre. */
const HULL = 'M-2.4 .74C-1.5 .5 .9 .4 2.15 .6L1.95 .05C.9-.1-1.2-.1-1.85 .05Z', MAIN = 'M-.66 1L1.95 .86Q1.75 3.2 1.25 5.5L-.66 3.8Z', JIB = 'M-2.55 .84Q-1.35 2.4-.78 4.7Q-.9 2.6-.62 1.02Z'
const SPARS = 'M-.72 .5V5M-.7 3.8L1.3 5.6M-.7 .95L2 .84', CREW = 'M.35 .5V1.05M1.05 .5V1.12'
function paintBoat(x, { boat, sail, kn }, k, T) {
  const m = boat.k, of = (i, f) => css(sail[i] * f, sail[i + 1] * f, sail[i + 2] * f), fill = (d, c) => { x.fillStyle = c; x.fill(new Path2D(d)) }, draw = (d, w) => { x.lineWidth = w; x.stroke(new Path2D(d)) }
  x.save(); x.setTransform(k, 0, 0, k, boat.x * k, (boat.y + sin(T * 1.7) * .05 * m) * k); x.rotate((.05 + kn * .005 + sin(T * 1.3) * .012) * boat.way); x.scale(m * boat.way, -m)
  fill(JIB, of(3, .82)); fill(MAIN, of(3, 1)); x.strokeStyle = of(0, .7); draw(SPARS, max(.09, .5 / m)); draw(CREW, max(.3, .8 / m)); fill(HULL, of(0, 1)); x.restore()
}

// ---- The chart under the picture: a whole day, 24 hours across.
const X0 = 18, HOURPX = 344 / 24, hx = t => X0 + t * HOURPX, hy = m => 512 - m * 17.5, THREES = [0, 3, 6, 9, 12, 15, 18, 21, 24]
const line = (a, b) => {
  let p = `M${hx(a).toFixed(1)} ${hy(tide(a)).toFixed(1)}`; for (let i = floor(a * 6) + 1; i / 6 < b; i++) p += `L${hx(i / 6).toFixed(1)} ${hy(heights[i * 10]).toFixed(1)}`
  return p + `L${hx(b).toFixed(1)} ${hy(tide(b)).toFixed(1)}`
}
const two = n => String(n).padStart(2, '0'), clock = t => { const m = round(t * 60); return `${two(floor(m / 60))}:${two(m % 60)}` }
/** The thread from the knob to the hours: it stops where it would cross a word. */
const WORDS = [[18, 45, 455, 468], ...TURNS.filter(e => !e.high).map(e => [hx(e.t) - 38, hx(e.t) + 38, 504, 522]), ...THREES.map(h => [hx(h) - 9, hx(h) + 9, 526, 541]), [0, 380, 543, 543]]
const fall = (x, y) => { let d = ''; for (const [a, b, y0, y1] of WORDS) if (x > a && x < b) { if (y0 - y > 5) d += `M${x.toFixed(1)} ${y.toFixed(1)}V${y0}`; y = max(y, y1) } return d }
const ARROW = 'M0-4.6V4.6M-2.7 1.9L0 4.6L2.7 1.9' // points to where the wind goes

export const app = {
  id: 'tides', name: { en: 'Tides', fr: 'Marées' }, width: W, height: H, glow: '#A7838F',
  html: t => {
    const m = v => String(v === NEED ? v : v.toFixed(2)).replace('.', t.point) + ' ' + t.unit, quarters = Array.from({ length: 96 }, (_, i) => i / 4).filter(q => q > LEAVE.from && q <= LEAVE.to), day = WIND.slice(0, 24)
    return `<canvas class="view" aria-hidden="true"></canvas><canvas class="post" aria-hidden="true"></canvas>
<header><svg viewBox="0 0 48 12" width="48" height="12" aria-hidden="true"><circle cx="6" cy="6" r="5.5"/><circle cx="24" cy="6" r="5.5"/><circle cx="42" cy="6" r="5.5"/></svg><b>${t.place}</b><span>${t.day}</span></header>
<i class="body sun"></i><i class="body moon"></i>
<div class="moment"><strong></strong><p></p></div>
<div class="wind"><b></b><span></span></div>
<div class="level"><b></b><span></span></div>
${EVENTS.map(e => [e.body + (e.up ? 'rise' : 'set'), clock(e.t)]).map(([k, h]) => `<p class="event ${k}"><span>${t[k]}</span><b>${h}</b></p>`).join('')}
<div class="plot" role="slider" tabindex="0" aria-label="${t.hour}" aria-valuemin="0" aria-valuemax="1440"></div>
<svg class="chart" viewBox="0 380 380 240" width="380" height="240" aria-hidden="true">
<path class="cap" d="${quarters.map(q => `M${hx(q).toFixed(1)} ${hy(NEED)}V${hy(tide(q)).toFixed(1)}`).join('')}"/><line class="need" x1="${X0}" x2="${X0 + 344}" y1="${hy(NEED)}" y2="${hy(NEED)}"/>
<path class="past"/><path class="next"/><path class="leave" d="${line(LEAVE.from, LEAVE.to)}"/>
${day.map(([a, kn], i) => `<path class="gust" data-t="${i}" d="${ARROW}" transform="translate(${hx(i).toFixed(1)} 553) rotate(${a}) scale(${(.55 + kn / 50).toFixed(2)})"/>`).join('')}
<path class="cursor"/><circle class="here" r="3"/><circle class="knob" r="6.5"/><circle class="ring" r="9"/></svg>
${TURNS.map(e => `<button type="button" class="turn ${e.high ? 'high' : 'low'}" data-t="${e.t}" style="left:${max(47, hx(e.t)).toFixed(1)}px" aria-label="${t[e.high ? 'high' : 'low']}, ${clock(e.t)}, ${m(e.h)}"><b>${clock(e.t)}</b> ${m(e.h)}</button>`).join('')}
<i class="sill">${m(NEED)}</i>
<div class="hours" aria-hidden="true">${THREES.map(h => `<i style="left:${hx(h).toFixed(1)}px">${two(h)}</i>`).join('')}</div>
<div class="forces" aria-hidden="true">${day.map(([, kn], i) => `<i data-t="${i}" style="left:${hx(i).toFixed(1)}px">${force(kn)}</i>`).join('')}</div>
<footer><button type="button" data-go="ask">${t.ask}</button><button type="button" data-go="now">${t.now}</button></footer>`
  },

  mount(el, changed, t) {
    const $ = s => el.querySelector(s), $$ = s => [...el.querySelectorAll(s)], still = matchMedia('(prefers-reduced-motion: reduce)').matches, P = painter()
    const view = $('.view'), post = $('.post'), v = view.getContext('2d'), x = post.getContext('2d'), pile = document.createElement('canvas'), wood = new ImageData(P.pile.out, P.pile.w, P.pile.h)
    const [sun, moon, clockEl, say, wind, knots, level, way, past, next, thread, knob, ring, here, plot, back] = ['.sun', '.moon', '.moment strong', '.moment p', '.wind b', '.wind span', '.level b', '.level span', '.past', '.next', '.cursor', '.knob', '.ring', '.here', '.plot', '[data-go=now]'].map($)
    const events = $$('.event'), hours = $$('.hours i'), marks = $$('[data-t]').map(e => [e, +e.dataset.t]), best = clamp(devicePixelRatio || 1, 1, 1.25)
    let hour = OPEN, now = OPEN, goal = OPEN, tween = null, S, drawn = -1, image, density // hours, and the picture
    let T = 40, raf = 0, last = 0, told = 0, cost = 6, rest = 0, calm = false, held = null, slid = false // seconds, frames, and what the hand does
    const size = k => { density = k; P.size(k); view.width = P.w; view.height = P.h; image = new ImageData(P.out, P.w, P.h); drawn = -1 }
    const put = (e, s) => { if (e.textContent !== s) e.textContent = s }, set1 = (e, o) => { for (const k in o) e.setAttribute(k, o[k]) }, num = n => n.toFixed(2).replace('.', t.point)

    /** The words and the chart for the current hour. */
    const write = () => {
      const h = tide(hour), rate = (tide(hour + .05) - tide(hour - .05)) * 10, [dir, kn, gust] = windAt(hour), blows = force(kn) >= BLOWS, lack = NEED - h, dry = lack > 0
      put(clockEl, clock(hour)); put(wind, `${t.points[round(dir / 45) % 8]}, ${t.force(force(kn))}`); put(knots, t.knots(round(kn), round(gust)))
      put(say, blows && dry ? t.both : blows ? t.blow : dry ? t.water(lack < 1 ? `${max(1, round(lack * 100))} cm` : `${num(lack)} ${t.unit}`) : t.go(t.time(clock(LEAVE.to))))
      put(level, `${num(h)} ${t.unit}`); put(way, abs(rate) < .12 ? t.slack : rate > 0 ? t.rising : t.falling); level.parentNode.style.top = levelY(h).toFixed(1) + 'px'
      set1(past, { d: hour > .01 ? line(0, hour) : '' }); set1(next, { d: hour < 23.99 ? line(hour, 24) : '' }); set1(thread, { d: fall(hx(hour), hy(h) + 6) })
      for (const c of [knob, ring]) set1(c, { cx: hx(hour).toFixed(1), cy: hy(h).toFixed(1) }); set1(here, { cx: hx(now).toFixed(1), cy: hy(tide(now)).toFixed(1) })
      for (const [e, a] of marks) { e.classList.toggle('gone', a < hour - .5); e.classList.toggle('good', a >= LEAVE.from - .3 && a <= LEAVE.to) }
      EVENTS.forEach((e, i) => { const o = step(.51, .43, abs(hour - e.t)); events[i].style.opacity = (o * .92).toFixed(2); events[i].style.visibility = o ? 'visible' : 'hidden' })
      for (const [e, p] of [[sun, S.sp], [moon, S.mp]]) { e.style.transform = `translate(${(p.x - 24).toFixed(1)}px,${(min(p.y, HOR) - 24).toFixed(1)}px)`; e.style.visibility = p.y < HOR + 4 || e === held ? 'visible' : 'hidden' }
      back.classList.toggle('done', abs(hour - now) < .01); set1(plot, { 'aria-valuenow': round(hour * 60), 'aria-valuetext': `${clock(hour)}, ${level.textContent}, ${way.textContent}. ${say.textContent}` })
    }

    /** One picture. The sky and the post are painted again only when the hour has moved. */
    const paint = () => {
      const t0 = performance.now(), fresh = abs(hour - drawn) > 6e-4
      if (fresh) { S = P.hour(hour); P.air(); P.sky(); P.post(); pile.getContext('2d').putImageData(wood, 0, 0); write(); drawn = hour }
      const swing = still ? 0 : (sin(T * 1.1) * .6 + sin(T * 1.9 + 1) * .4) * (.35 + S.kn / 22), foot = levelY(S.level) + swing, from = fresh ? 0 : floor((HOR - (S.boat ? 7 * S.boat.k : 0)) * density)
      P.sea(T, foot); v.putImageData(image, 0, 0, 0, from, P.w, P.h - from); if (S.boat) paintBoat(v, S, density, T)
      // the post, cut where the water goes round it
      const b = (foot - TOP) * FINE, y = b - (foot - HOR) / 26 * FINE, c = 1.3 * b - .3 * y, edge = () => { x.beginPath(); x.moveTo(24, y); x.bezierCurveTo(28, c, 60, c, 64, y) }
      x.globalCompositeOperation = 'copy'; x.drawImage(pile, 0, 0)
      x.globalCompositeOperation = 'destination-out'; edge(); for (const [px, py] of [[88, y], [88, 400], [0, 400], [0, y]]) x.lineTo(px, py); x.fill()
      x.globalCompositeOperation = 'source-over'; x.strokeStyle = S.brim; x.lineWidth = 1.2; edge(); x.stroke()
      cost = min(performance.now() - t0, cost * 1.04 + .05); return fresh // the lower edge of the last frames: what the painter takes, not what a busy machine takes from it
    }

    /** The loop: the sea is never still, but it takes at most a fifth of the time; the hour, when it moves, gets every frame. */
    const loop = w => {
      raf = requestAnimationFrame(loop); const moving = tween || abs(goal - hour) > 2e-4, dt = min(.1, (w - (last || w)) / 1000)
      if (!moving && (calm || w - last < clamp(cost * 5, 40, 125))) return
      last = w; T += dt
      if (tween) { const k = min(1, (w - (tween.at ||= w)) / tween.long); hour = goal = mix(tween.from, tween.to, k < .5 ? 4 * k ** 3 : 1 - (2 - 2 * k) ** 3 / 2); if (k === 1) tween = null }
      else if (moving) { hour += (goal - hour) * (1 - exp(-dt * 16)); if (abs(goal - hour) < 4e-4) hour = goal }
      else if (hour === now) hour = goal = now = min(23.9, now + dt / 3600) // left on now, it follows the visitor's own time
      const fresh = paint(); rest = moving ? 0 : rest + 1
      // too slow: a smaller picture, then a sea that only moves with the hour; when it goes well again, the full picture at the next rest
      const k = cost > 22 ? max(.8, density * .8) : rest > 25 && cost * (best / density) ** 2 < 15 ? best : density
      calm = cost > 45; if (k !== density) { cost *= (k / density) ** 2; rest = 0; size(k); paint() }
      if (fresh && moving || w - told > 140) { told = w; changed() }
    }
    const jump = to => { tween = null; hour = goal = clamp(to, 0, 24); paint(); changed() }, set = to => { if (still) jump(to); else { tween = null; goal = clamp(to, 0, 24) } }
    const go = to => { if (still) jump(to); else tween = { from: hour, to, long: clamp(900 + abs(to - hour) * 260, 900, 2600) } }

    // The hour under the pointer is read between the marks of the hours: it stays exact when the page scales or turns the window.
    const read = e => {
      const X = hours.map(m => { const r = m.getBoundingClientRect(); return r.left + r.width / 2 }); let i = 1; while (i < 8 && e.clientX > X[i]) i++
      return (i - 1 + (e.clientX - X[i - 1]) / (X[i] - X[i - 1])) * 3
    }
    const drag = (e, move, end) => { const h = e.currentTarget; h.setPointerCapture(e.pointerId); h.onpointermove = move; h.onpointerup = h.onpointercancel = () => { h.onpointermove = null; end?.() } }
    // On the chart the hour comes under the finger at once; on a high or low water, a press goes there and a pull drags.
    const hold = (e, at) => { if (e.button) return; const x = e.clientX; slid = at; if (at) set(read(e)); drag(e, m => { slid = slid || abs(m.clientX - x) > 3; if (slid) set(read(m)) }) }
    plot.onpointerdown = e => hold(e, true); for (const b of $$('.turn')) b.onpointerdown = e => hold(e, false)
    // The sun and the moon can be taken by hand too: they keep to their paths, and the hour follows them.
    for (const [b, at] of [[sun, sunAt], [moon, moonAt]]) b.onpointerdown = e => {
      if (e.button) return; let x = e.clientX; const k = el.getBoundingClientRect().width / el.offsetWidth; held = b; set(goal)
      drag(e, m => { const pace = (spot(at(goal + .05)).x - spot(at(goal - .05)).x) * 10; set(goal + (m.clientX - x) / k / max(8, pace)); x = m.clientX }, () => { held = null; write() })
    }
    plot.onkeydown = e => {
      const n = { ArrowRight: 1 / 6, ArrowUp: 1 / 6, ArrowLeft: -1 / 6, ArrowDown: -1 / 6, PageUp: 1, PageDown: -1 }[e.key], to = e.key === 'Home' ? 0 : e.key === 'End' ? 24 : n && round((goal + n * (e.shiftKey ? 6 : 1)) * 6) / 6
      if (to !== undefined) { e.preventDefault(); set(to) }
    }
    el.addEventListener('click', e => { const b = e.target.closest('button'), pulled = slid; slid = false; if (b && !(pulled && b.dataset.t)) go(b.dataset.go === 'ask' ? LEAVE.from : b.dataset.go ? now : +b.dataset.t) })
    for (const c of [view, post]) c.addEventListener('contextrestored', () => { drawn = -1; paint(); changed() }) // after a reset of the graphics card

    const run = () => { if (!raf && !still) { last = 0; raf = requestAnimationFrame(loop) } }
    pile.width = post.width = P.pile.w; pile.height = post.height = P.pile.h; size(best); paint(); run(); requestAnimationFrame(() => changed()) // not during mount: the page has its handle by then
    return { pause() { cancelAnimationFrame(raf); raf = 0 }, resume: run, go, set, jump, get hour() { return hour }, get glow() { return P.glow }, get cost() { return cost }, get density() { return density } }
  },
}

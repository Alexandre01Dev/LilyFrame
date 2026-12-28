// The four flights over the marsh. Each says where the camera is at any moment, and what the world does meanwhile: which lamps burn, where the
// friends' lily pads are. `aside` leaves room for the words of the first view: so much turned, or so much moved, to their side. gaming.js goes from one to the next without ever cutting.
import { LAMPS, WATER } from './world.js'
const { sin, cos, atan2, PI, min, max } = Math
export const clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, soft = t => { t = clamp(t, 0, 1); return t * t * t * (t * (6 * t - 15) + 10) }
export const near = a => atan2(sin(a), cos(a)), swing = (a, b, t) => a + near(b - a) * t
const ALL = [1, 1, 1, 1, 1]

/** The pads where the friends wait, beside their island. */
const waiting = time => LAMPS.map((l, i) => ({ who: l.who, x: l.stop[0], y: WATER - .09 + .015 * sin(time * 1.3 + i), z: l.stop[1], turn: atan2(l.x - l.stop[0], l.z - l.stop[1]) + PI, lean: .02 * sin(time + i), roll: .02 * cos(time * 1.2 + i), out: true, power: 1, way: -1 }))
export const START = -8, PACE = 6.4, FINISH = 60
/** The race: how far each of the five is, at a moment. The board is made from this, and from nothing else. */
export const racers = t => LAMPS.map((l, i) => { const own = [[1.9, .62, 0], [1.5, .8, 2.1], [2.2, .5, 4], [1.6, .71, 5.2], [1.3, .9, 1.2]][i], go = clamp(t / 1.6, 0, 1); return START + PACE * t + go * (own[0] * sin(t * own[1] + own[2]) + [.2, .9, -.4, .5, -.9][i]) })

/** In the first flight: from when to when the phone is out. */
export const PHONE = [11, 16.8]

export const FLIGHTS = {
  // Someone walks past the computer to the first lamp, and lights it; looks at the phone for a moment, and lets its page run under the thumb (yours.js, glance).
  // Meanwhile the flies come to the light, and a frog comes for the flies: it is there when one looks up.
  adventure: { time: 25, aside: [.32, 0], lamps: t => [+(t > 8.6), 0, 0, 0, 0], pads: (t, time) => { const p = waiting(time), k = 1 - (1 - clamp((t - 14.8) / 6.4, 0, 1)) ** 3, f = [38.4, 23.4]; p[0].x = mix(f[0], p[0].x, k); p[0].z = mix(f[1], p[0].z, k); return p }, at(t) { const k = soft(t / 7.6), go = sin(k * PI) > .02 && t < 7.4 ? 1 : 0; return { eye: [mix(23.5, 26.9, soft(t / 4.4)), 2.5 + go * .035 * sin(t * 8.2), mix(41.6, 33.5, k)], turn: mix(-.16, .5, soft((t - 2.4) / 5)) + .3 * soft((t - PHONE[1] - .1) / 3.4) + .01 * sin(t * .9), nod: mix(-.03, .1, soft((t - 4) / 4)) - .04 * soft((t - PHONE[1] - .1) / 3.4) - .1 * soft((t - PHONE[0] + .1) / .8) * (1 - soft((t - PHONE[1]) / .9)), zoom: 1 } } },
  // A drone goes around the marsh; the lamps light as it passes.
  flight: { time: 13, aside: [.36, 0], lamps: t => [1, +(t > 9.6), +(t > 7.2), +(t > 4.6), +(t > 2.4)], pads: (t, time) => waiting(time), at(t) {
    const a = .3 + 5.1 * mix(t / 13, soft(t / 13), .25), eye = [26 + 32 * sin(a), 7.5 + 3.4 * sin(a * 1.3 - .4), 20 + 28 * cos(a)], ahead = atan2(32 * cos(a), 28 * sin(a)), middle = atan2(26 - eye[0], eye[2] - 20)
    return { eye, turn: swing(ahead, middle, .62), nod: -.17 - .03 * sin(a * 1.3), zoom: 1 } } },
  // Five pads in a line, followed from the side.
  race: { time: 11.5, aside: [.26, 0], lamps: () => ALL, pads: (t, time) => racers(t).map((x, i) => ({ who: LAMPS[i].who, x, y: WATER - .08 + .03 * sin(time * 3 + i), z: 51.4 + i * 1.35, turn: -PI / 2 + .05 * sin(t * .8 + i * 2), lean: -.05 + .03 * sin(time * 3.4 + i), roll: .03 * sin(time * 2.2 + i * 2), out: true, power: 1, way: 1, chase: true })), at(t) { const xs = racers(t), x = xs.reduce((a, b) => a + b) / 5; return { eye: [x + mix(3.4, -1.6, soft(t / 11)), 2.5 + .25 * sin(t * .5), 62.4], turn: mix(-.34, .1, soft(t / 11)), nod: -.1, zoom: 1.12 } } },
  // The whole marsh from above. Two friends go from one island to another.
  board: { time: 12, aside: [0, 11], lamps: () => ALL, pads: (t, time) => { const p = waiting(time); for (const [i, to] of ROUTES) { const k = soft((t - 1.6) / 9), a = LAMPS[i].stop; p[i].x = mix(a[0], to[0], k); p[i].z = mix(a[1], to[1], k); p[i].turn = atan2(-(to[0] - a[0]), -(to[1] - a[1])) } return p }, at: t => ({ eye: [mix(29, 24, soft(t / 12)), mix(35, 31, soft(t / 12)), mix(58, 53, soft(t / 12))], turn: mix(-.05, .05, soft(t / 12)), nod: -.8, zoom: 1.06 }) },
  // Around the computer on its table: the camera sways, and what is in the scene turns with it.
  desk: { time: 1e9, aside: [.37, 0], lamps: null, pads: (t, time) => { const p = waiting(time); p[0].x = 19.7; p[0].z = 35.3; return p }, /* (a frog on the water beside it: a page too) */ at: t => { const a = .3 + .2 * sin(t * .42 - .6), o = [24.05, 2.13, 38.75], r = 1.72, eye = [o[0] + r * sin(a), o[1] + .42, o[2] + r * cos(a)]; return { eye, turn: atan2(o[0] - eye[0], eye[2] - o[2]), nod: -.2, zoom: 1 } } },
  // Quiet: a place on the first island, from where one sees the lamps.
  still: { time: 1e9, lamps: null, pads: (t, time) => waiting(time), at: t => ({ eye: [21.4 + .12 * sin(t * .3), 3.5 + .06 * sin(t * .5), 40.4], turn: -.02 + .014 * sin(t * .27), nod: -.075, zoom: 1.12 }) },
}
export const ROUTES = [[0, [44.6, 14]], [2, [3, 22]]], ISLANDS = [[25.5, 31.5, 6.4], [9, 27.5, 6.2], [15.5, 9, 7], [38, 9, 6.2], [43.5, 25.6, 5]]

// The light between the script and the page: one thin path that goes by V8 and by LilyFrame. It runs there and back, then stays drawn,
// still, on what was done last. Everything is measured on the page as it is laid out, side by side or one under the other.
import { perf } from '../../perf/perf.js'
const NS = 'http://www.w3.org/2000/svg'
const make = (name, more) => { const one = document.createElementNS(NS, name); for (const key in more) one.setAttribute(key, more[key]); return one }
const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches

/** A curve through points given as [x, y, the direction it goes there, how far it keeps it on leaving, on arriving]. Going up it stays
 *  between the heights of its two ends, so as not to cross the words beside it. */
function curve(points) {
  let d = `M${points[0][0]} ${points[0][1]}`
  for (let i = 1; i < points.length; i++) {
    const [ax, ay, au, av, leaving = .5] = points[i - 1], [bx, by, bu, bv, , arriving = .5] = points[i]
    const far = av ? 1.2 * Math.abs(by - ay) : Math.max(36, Math.abs(bx - ax), .62 * Math.abs(by - ay))
    d += `C${ax + au * far * leaving} ${ay + av * far * leaving} ${bx - bu * far * arriving} ${by - bv * far * arriving} ${bx} ${by}`
  }
  return d
}

/** `ends(link)`: where a link starts (the script) and ends (the page): `{ from: [x, y], to: [x, y], v8, lily, stacked }`; `pads`: the
 *  drawings of the two stations. */
export function light(place, { ends, pads }) {
  const svg = place.appendChild(make('svg', { class: 'light', 'aria-hidden': 'true' })), measure = make('path', {})
  let links = [], bed = null, laid = null

  /** From the script to the page. Side by side the light goes to the right, and keeps clear of LilyFrame's words, under its pad; one
   *  under the other it goes up, and the words are beside it. */
  const points = ({ from, to, v8, lily, stacked }) => (stacked
    ? [[...from, 0, -1], [...v8, 0, -1], [...lily, 0, -1], [...to, 0, -1]]
    : [[...from, 1, 0], [...v8, 1, 0], [...lily, 1, 0, .85], [...to, 1, 0, 0, .2]])
  /** The path of a link, and the shares of it at which the light meets V8 and LilyFrame. */
  function path(link) {
    const all = points(ends(link)), long = (some) => { measure.setAttribute('d', curve(some)); return measure.getTotalLength() }, whole = long(all)
    return { d: curve(all), at: [long(all.slice(0, 2)) / whole, long(all.slice(0, 3)) / whole] }
  }
  const draw = (link) => { const { d, at } = path(link); link.at = at; for (const one of link.group.children) one.setAttribute('d', d) }

  /** Lights a link: `back`, from the script to the page; otherwise from the page to the script. Resolves when the light has arrived. */
  function run(link, time) {
    link.group = make('g', {})
    link.group.append(...['trail', 'halo', 'ray'].map((name) => make('path', { class: name, pathLength: 1 })))
    svg.append(link.group); links.push(link); draw(link); bed?.classList.add('gone')
    if (still() || !time) { pads.forEach((pad) => pad.classList.add('lit')); return Promise.resolve() }
    if (perf.level !== 'high') return fly(link, time)
    const [trail, halo, ray] = link.group.children, on = link.back, how = { duration: time, easing: 'cubic-bezier(.45,.1,.55,.95)', fill: 'both' }
    trail.animate({ strokeDasharray: ['1 1', '1 1'], strokeDashoffset: [on ? 1 : -1, 0] }, how)
    for (const [one, long] of [[halo, .2], [ray, .13]]) one.animate({ strokeDasharray: [`${long} 3`, `${long} 3`], strokeDashoffset: on ? [long, -1] : [-1, long] }, how)
    pads.forEach((pad, i) => setTimeout(() => touch(pad), time * (on ? link.at[i] : 1 - link.at[i])))
    return new Promise((then) => setTimeout(then, time))
  }
  /** The same for a machine that has little: a point of light goes along the path, moved by its transform alone, and the path is drawn once, when it is there. */
  function fly(link, time) {
    const trail = link.group.firstChild, whole = trail.getTotalLength(), dot = Object.assign(document.createElement('i'), { className: 'spark' }), n = 14; link.group.style.visibility = 'hidden'; place.append(dot)
    const steps = Array.from({ length: n + 1 }, (_, i) => { const { x, y } = trail.getPointAtLength(whole * (link.back ? i / n : 1 - i / n)); return { transform: `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)` } })
    pads.forEach((pad, i) => setTimeout(() => pad.classList.add('lit'), time * (link.back ? link.at[i] : 1 - link.at[i])))
    return dot.animate(steps, { duration: time, easing: 'cubic-bezier(.45,.1,.55,.95)', fill: 'both' }).finished.catch(() => {}).then(() => { link.group.style.visibility = ''; dot.remove() })
  }
  /** A pad lights up as the light goes through it, and the water moves once around it. */
  function touch(pad) {
    pad.classList.add('lit')
    pad.querySelector('.ring').animate({ transform: ['scale(.7)', 'scale(1.75)'], opacity: [.9, 0] }, { duration: 900, easing: 'cubic-bezier(.2,.6,.4,1)' })
  }
  /** The path as it lies before anything has passed. */
  function rest(link) { laid = link; bed?.remove(); bed = make('path', { class: 'bed', d: path(link).d }); svg.prepend(bed) }

  return {
    rest,
    out: (link, time) => run({ ...link, back: false }, time),
    back: (link, time) => run({ ...link, back: true }, time),
    /** The links before leave as the new ones come. */
    clear() { for (const { group } of links) { group.classList.add('gone'); setTimeout(() => group.remove(), 400) } links = [] },
    size() { const { width, height } = place.getBoundingClientRect(); svg.setAttribute('viewBox', `0 0 ${width} ${height}`); links.forEach(draw); if (laid && !links.length) rest(laid) },
  }
}

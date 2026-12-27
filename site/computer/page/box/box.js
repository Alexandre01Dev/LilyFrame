// box.js: "Where to begin": what comes with a computer, on the planks at night: its manual, a disk, a card one sends back (../../night/, set `box`).
// Three fireflies give all the light; they go to the thing one points at, or whose link has the keyboard.
//   box(emptySection, { lang, to }) → { pause(), resume() }        to: { docs, home, firms }, the addresses; without one, the words stand there without a link
import { strings } from '../words.js'
import { stage, calm } from '../../night/stage.js'
import { axes, look } from '../../night/sums.js'
import { box as set } from '../../night/sets.js'
import { face, pad, paint } from '../../frogs/frogs.js'
const sheet = name => { const href = new URL(name, import.meta.url).href; if (![...document.styleSheets].some(s => s.href === href)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href })) }
const { sin, exp, min, max, abs } = Math, WARM = [1, .72, .34]
/** The upper face of the three things, in centimetres: half of its width and of its depth, its height over the planks; and where it is written on, if not everywhere. */
const FACES = { manual: { half: [7.6, 10.8], up: 1.42 }, disk: { half: [6.67, 6.67], up: .36, on: [-1.35, -4.55, 4.75, 1.55] }, card: { half: [8.1, 5.5], up: .24 } }, NAMES = Object.keys(FACES)
const CELLS = { manual: [0, 0, 760, 1080], disk: [784, 0, 950, 310], card: [784, 334, 1080, 733] }, SHEET = [1864, 1080]

/** Four corners of a face, in the world: left top, right top, right foot, left foot. `part`: only a part of it. */
function corners(v, name, part) {
  const [x, z, turn] = v[name], { half, up, on } = FACES[name], [mx, mz, w, d] = part && on || [0, 0, ...half], a = axes(turn), y = v.deck.at[1] + .02 + up
  return [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([i, j]) => { const X = mx + i * w, Z = mz + j * d; return [x + a.x[0] * X + a.z[0] * Z, y, z + a.x[2] * X + a.z[2] * Z] })
}

/** The part of the picture that is lit when one of them is chosen, in the frame of the set: left, top, width, height. */
export function around(v, name) { const q = corners(v, name).map(p => look(v, p)), xs = q.map(p => p[0]), ys = q.map(p => p[1]), m = 150; return [min(...xs) - m, min(...ys) - m, max(...xs) - min(...xs) + 2 * m, max(...ys) - min(...ys) + 2 * m].map(Math.round) }

/** What is written on them. */
function written(t) {
  const canvas = Object.assign(document.createElement('canvas'), { width: SHEET[0], height: SHEET[1] }), c = canvas.getContext('2d'), at = (name, draw) => { const [x, y, w, h] = CELLS[name]; c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip(); c.translate(x, y); draw(w, h); c.restore() }
  const say = (text, x, y, size, fill, weight = 500, most = 1e4) => { c.font = `${weight} ${size}px Fira, sans-serif`; const w = c.measureText(text).width; if (w > most) c.font = `${weight} ${size * most / w}px Fira, sans-serif`; c.fillStyle = fill; c.fillText(text, x, y) }
  at('manual', (w, h) => {
    say('Unbound', 118, 196, 118, '#F1E8CF', 500, 590); say(t.on.manual, 122, 262, 50, '#A9D3C0', 400, 580)
    c.save(); c.translate(424, 822); c.scale(2.6, 2.6); paint(c, pad({ r: 96, flower: 0, colours: undefined })); c.restore()
    c.save(); c.translate(404, 760); c.scale(4.6, 4.6); paint(c, face({ coat: 'lily', wears: ['flower'], head: 2 })); c.restore()
  })
  at('disk', () => { say('LilyFrame', 44, 132, 104, '#173D2B', 500, 860); c.fillStyle = '#C22E55'; c.fillRect(44, 168, 862, 7); say(t.on.disk, 44, 250, 58, '#3C5A4C', 400, 860) })
  at('card', () => { say(t.on.card, 78, 142, 92, '#173D2B', 500, 900); c.fillStyle = '#C22E55'; c.fillRect(78, 178, 924, 6); ['Froglet', 'LilyFrame', 'Unbound'].forEach((name, i) => { const y = 252 + i * 128; c.strokeStyle = '#173D2B'; c.lineWidth = 7; c.strokeRect(82, y, 66, 66); c.beginPath(); c.lineCap = c.lineJoin = 'round'; c.lineWidth = 12; c.strokeStyle = '#C22E55'; c.moveTo(94, y + 32); c.lineTo(112, y + 54); c.lineTo(152, y - 10); c.stroke(); say(name, 186, y + 56, 64, '#173D2B', 400) }) })
  return canvas
}

export function box(root, { lang = 'en', to = {} } = {}) {
  const t = (strings[lang] ?? strings.en).begin; sheet('../../night/night.css'); sheet('box.css'); root.classList.add('box')
  root.innerHTML = `<h2>${t.title}</h2><div class="box-place"><div class="box-scene" role="img" aria-label="${t.picture}"></div><div class="box-lights" aria-hidden="true"><b></b>${NAMES.map(() => '<img alt="" decoding="async">').join('')}${NAMES.map(() => '<i></i>').join('')}</div>
<ul>${t.ways.map(([name, text, key]) => `<li>${to[key] ? `<a href="${to[key]}">${name}</a>` : `<b>${name}</b>`}<p>${text}</p></li>`).join('')}</ul></div>`
  const lights = root.querySelector('.box-lights'), lit = [...lights.querySelectorAll('img')], sparks = [...lights.querySelectorAll('i')]
  const items = [...root.querySelectorAll('li')], flies = NAMES.map((_, i) => ({ at: null, speed: [0, 0], seed: i * 2.4 + 1 })); let chosen = -1, n = null
  const scene = stage(root.querySelector('.box-scene'), set, {
    narrow: '(max-width: 899px)', focus: { wide: [.5, .35], tall: [.5, .5] }, picture: name => `${name}-${lang}.webp`,
    options: (name, v) => ({ alone: true, levels: [64, 38], puts: NAMES.map(one => { const [x, y, w, h] = CELLS[one]; return { corners: corners(v, one, true), ink: one === 'manual' ? 7 : 1, cut: [x / SHEET[0], y / SHEET[1], (x + w) / SHEET[0], (y + h) / SHEET[1]] } }) }),
    made(night) {
      n = night; lights.hidden = !!n; if (!n) return still(); const c = Object.assign(document.createElement('canvas'), { width: 64, height: 38 }), x = c.getContext('2d', { alpha: false }); x.fillStyle = '#6E9C9A'; x.fillRect(0, 0, 64, 38); n.picture(c)
      document.fonts.load('500 40px Fira').catch(() => {}).then(() => { if (n === night) { n.words(written(t)); scene.wake() } })
    },
    step(past, time) {
      const v = scene.view, quiet = calm.matches; let lively = false
      flies.forEach((fly, i) => {
        const [x, z] = v[NAMES[chosen < 0 ? i : chosen]], apart = chosen < 0 ? 0 : i - 1, to = [x + apart * 4.6, z - abs(apart) * 1.8 + 1]; if (!fly.at || quiet || fly.view !== v) { fly.at = to; fly.speed = [0, 0]; fly.view = v; return }
        for (const k of [0, 1]) { fly.speed[k] += ((to[k] - fly.at[k]) * (26 - i * 4) - fly.speed[k] * 7.6) * past; fly.at[k] += fly.speed[k] * past; if (abs(to[k] - fly.at[k]) + abs(fly.speed[k]) > .1) lively = true }
      })
      const near = NAMES.map((one, j) => .12 + flies.reduce((all, fly) => all + exp(-(((fly.at[0] - v[one][0]) / 9) ** 2) - ((fly.at[1] - v[one][1]) / 9) ** 2), 0))
      const lights = near.map((k, i) => { const now = min(k, 2.7) * (quiet ? 1 : 1 + .07 * sin(time * 1.3 + i * 2.1) + .04 * sin(time * 3.7 + i)); return WARM.map(c => c * now * 3.4) })
      const seen = flies.map((fly, i) => { const [x, z] = fly.at, a = quiet ? 0 : time * .7 + fly.seed, p = scene.at([x + 2.2 * sin(a) + .8 * sin(a * 2.7), 15.5 + 1.1 * sin(a * 1.6 + 1), z + 1.6 * sin(a * 1.2 + 2)]), wide = scene.at([x + 1, 15.5, z])[0] - scene.at([x, 15.5, z])[0]; return [...p, max(3.6, wide * .46), 1.2] })
      return { lively, glow: .22, lights: [...lights, [.34, .44, .42]], dark: [.030, .047, .050], flies: scene.bare ? null : seen, flyc: [1, .74, .36], key: 11, mist: .1, bloom: .3, ends: scene.name === 'wide' ? [40, 130] : [30, 60] }
    },
  })
  scene.closed = () => { n = null }
  /** The words stand under their thing (beside it on a narrow screen), and the thing itself is part of the link. */
  scene.sized = () => {
    const v = scene.view; if (!v) return; for (const one of lit) if (scene.name !== lights.dataset.view) one.removeAttribute('src'); lights.dataset.view = scene.name; still()
    items.forEach((item, i) => { const q = corners(v, NAMES[i]).map(p => scene.at(p)), xs = q.map(p => p[0]), ys = q.map(p => p[1]), [l, r, u, d] = [min(...xs), max(...xs), min(...ys), max(...ys)]; for (const [k, value] of Object.entries({ l, r, u, d })) item.style.setProperty('--' + k, value.toFixed(1) + 'px') })
  }
  /** The still picture: the night goes down a little, the chosen thing is lit (a picture of it, made beforehand), and the three fireflies fly there. Transform and opacity only. */
  function still() {
    const v = scene.view, [k, x, y] = scene.frame; if (!v || n) return
    if (chosen >= 0 && !lit[chosen].src) lit[chosen].src = new URL(`${scene.name}-${lang}-${NAMES[chosen]}.webp`, scene.folder); lights.classList.toggle('on', chosen >= 0)
    lit.forEach((one, i) => { const [a, b, w, h] = around(v, NAMES[i]); one.width = w; one.height = h; one.style.transform = `translate(${x + a * k}px,${y + b * k}px) scale(${k})`; one.classList.toggle('on', i === chosen) })
    sparks.forEach((one, i) => { const [px, pz] = v[NAMES[chosen < 0 ? i : chosen]], apart = chosen < 0 ? 0 : i - 1, [a, b] = scene.at([px + apart * 4.6 + [1.4, -.8, 1.1][i], 15.5 + [.6, -.4, .9][i], pz - Math.abs(apart) * 1.8 + 1]); one.style.transform = `translate(${a.toFixed(1)}px,${b.toFixed(1)}px)` })
  }
  items.forEach((item, i) => { const on = () => { chosen = i; still(); scene.wake() }, off = () => { if (chosen === i) { chosen = -1; still(); scene.wake() } }; item.addEventListener('pointerenter', on); item.addEventListener('pointerleave', off); item.addEventListener('focusin', on); item.addEventListener('focusout', off) })
  return { pause: scene.pause, resume: scene.resume, scene, choose(i) { chosen = i; still(); scene.wake() } }
}

// C: one app on four screens. The water is the pond's own (home/pond/water.js), the devices are its own pictures (home/pond/still), the app is its run (home/pond/apps/run.js), here at four sizes.
import { pond as water } from '../../home/pond/water.js'
import { print, mirror } from '../../home/pond/print.js'
import { STANDS } from '../../home/pond/still/devices.js'
import run from '../../home/pond/apps/run.js'
import { nav } from '../../nav/nav.js'
nav({ lang: 'fr', here: 'home', root: '../../' })
const { min, max } = Math, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, still = n => new URL(`../../home/pond/still/${n}.webp`, import.meta.url).href
const root = document.querySelector('#pond'); root.className = 'pond'
root.innerHTML = '<canvas class="water" aria-hidden="true"></canvas><h1>Une app. Tous vos écrans.</h1><div class="screens"></div><div class="words"><p>Gardez votre HTML et votre CSS. LilyFrame les dessine avec son propre moteur, sans embarquer Chromium. Tirez la route sur un écran : les trois autres suivent.</p><p class="pond-links"><a class="first" href="../../home/?lang=fr#start">Modifier une page</a><a href="../../compare/?lang=fr">Voir ce que ça pèse</a></p></div>'
// a screen: its device, how tall it stands beside the others, and how much larger than on the watch the app is written
const LIST = [['watch', 250, 1, 'La montre'], ['phone', 352, 1.5, 'Le téléphone'], ['laptop', 356, 2, 'L’ordinateur'], ['web', 296, 1.12, 'Le navigateur']], PAGE = [430, 262]
const screens = LIST.map(([device, tall, big, name]) => {
  const d = STANDS[device], box = document.createElement('div'), app = document.createElement('section'), size = (d?.page ?? PAGE).map(v => v / big), [w, h] = size
  box.className = `screen ${device}`; app.className = 'app six run device'; app.setAttribute('aria-label', name); app.innerHTML = run.html(run.words.fr, name)
  Object.assign(app.style, { width: w + 'px', height: h + 'px' }); app.style.setProperty('--h', h)
  if (d) { app.style.transform = `${d.css} scale(${big})`; app.style.clipPath = d.clip.replace(/[\d.]+px/g, v => parseFloat(v) / big + 'px'); const img = new Image(); img.src = still(device + '-2'); img.alt = ''; const [x, y, a, b] = d.body; Object.assign(img.style, { left: x + 'px', top: y + 'px', width: a + 'px', height: b + 'px' }); box.append(app, img) }
  else { box.innerHTML = '<p><i></i><i></i><i></i><span>votre-site.fr</span></p>'; Object.assign(box.style, { width: PAGE[0] + 'px', height: PAGE[1] + 34 + 'px' }); app.style.transform = `scale(${big})`; box.append(app) }
  root.querySelector('.screens').append(box)
  const handle = run.mount(app, () => {}, run.words.fr, 'fr'); handle.shape('device'); handle.grow(1, w, h)
  return { device, d, box, app, big, handle, size, tall, picture: document.createElement('canvas'), whole: document.createElement('canvas') }
})
// ---- a hand on one screen: the others go to the same km
const km = s => +s.app.querySelector('.pull').getAttribute('aria-valuenow'); let sending = false
const follow = s => { if (sending) return; sending = true; const to = km(s); for (const o of screens) if (o !== s && Math.abs(to - km(o)) > .008) o.app.dispatchEvent(new WheelEvent('wheel', { deltaY: (to - km(o)) / .002, cancelable: true })); sending = false }
for (const s of screens) for (const n of ['pointermove', 'wheel', 'click', 'keydown', 'keyup']) s.app.addEventListener(n, e => { if (n === 'pointermove' && !e.buttons || sending) return; let left = n === 'pointermove' ? 2 : 90; const go = () => { follow(s); if (left-- > 0) requestAnimationFrame(go) }; requestAnimationFrame(go) }, { passive: true })
// ---- the place: the four side by side, on the water
let at = {}; const canvas = root.querySelector('.water'), view = await water(canvas), dots = min(2, devicePixelRatio)
const place = () => {
  const W = root.clientWidth, H = root.clientHeight, words = root.querySelector('.words').offsetTop, top = root.querySelector('h1').offsetTop + root.querySelector('h1').offsetHeight + 26, wide = s => s.d ? s.d.body[2] * s.tall / s.d.body[3] : PAGE[0] * s.tall / (PAGE[1] + 34)
  const few = W < 860 ? screens.slice(1, 3) : screens, gap = 34, S = min((W - 2 * max(18, W * .042)) / (few.reduce((a, s) => a + wide(s), 0) + gap * (few.length - 1)), (words - top - 96) / 356), Y = top + 356 * S - 22 * S; let x = (W - (few.reduce((a, s) => a + wide(s), 0) + gap * (few.length - 1)) * S) / 2
  for (const s of screens) { s.box.hidden = !few.includes(s); if (s.box.hidden) continue; const w = wide(s) * S, h = s.tall * S, foot = Y + (s.device === 'watch' || s.device === 'web' ? 10 : 24) * S; s.k = s.d ? h / s.d.body[3] : w / PAGE[0]; s.now = { left: x, foot, width: w, height: h, sink: s.d ? 0 : 5 * S }; s.box.style.transform = s.d ? `translate(${x}px,${foot - h}px) scale(${s.k}) translate(${-s.d.body[0]}px,${-s.d.body[1]}px)` : `translate(${x}px,${foot - h}px) scale(${s.k})`; x += w + gap * S }
  view?.size(W, H, dots); at = { W, H, Y, S, words, few }
}
const bodies = Object.fromEntries(await Promise.all(screens.filter(s => s.d).map(async s => { const i = new Image(); i.src = still(s.device + '-2'); await i.decode(); return [s.device, i] })))
/** What the water sees of a screen: the app on it, in the picture of its device. */
const see = s => {
  const { whole, d } = s, q = view.q * 1.2, w = whole.width = Math.ceil(s.now.width * q), h = whole.height = Math.ceil(s.now.height * q), x = whole.getContext('2d'), k = w / (d ? d.body[2] : PAGE[0]); print(s.app, s.picture, .9)
  if (d) { const m = d.css.match(/-?[\d.e-]+/g).slice(1).map(Number), z = m[15]; x.setTransform(k, 0, 0, k, -d.body[0] * k, -d.body[1] * k); x.transform(m[0] / z * .985, m[1] / z, m[4] / z, m[5] / z, m[12] / z, m[13] / z); x.drawImage(s.picture, 0, 0, d.page[0], d.page[1]); x.setTransform(1, 0, 0, 1, 0, 0); x.drawImage(bodies[s.device], 0, 0, w, h) }
  else { x.fillStyle = '#E4EEEA'; x.fillRect(0, 0, w, 34 * k); x.drawImage(s.picture, 0, 34 * k, w, h - 34 * k) }
}
const LAMPS = [[.045, 9, .9, .9], [.118, 15, .75, .5], [.332, 7, 1, .75], [.655, 11, .2, .55], [.742, 8, .95, 1], [.872, 13, .85, .6], [.958, 7, .1, .5]], light = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255), CUT = { x: 0, y: 0, x2: 0, y2: 0 }
let time = 40, seen = 0; const draw = () => {
  const { W, H, Y, S, words, few } = at, m = view.map, q = view.q; m.setTransform(1, 0, 0, 1, 0, 0); m.clearRect(0, 0, m.canvas.width, m.canvas.height); for (const s of few) { if (seen % 6 === 0) see(s); mirror(m, q, s.whole, s.now, CUT, 1) } seen++
  const box = [], glow = []; for (let i = 0; i < 6; i++) { const s = few[i]; if (s) { box.push(s.now.left + s.now.width / 2, s.now.foot - s.now.height / 2, s.now.width / 2, s.now.height / 2); glow.push(...light(s.handle.glow ?? '#FF8C6B'), 1) } else { box.push(0, 0, 0, 0); glow.push(0, 0, 0, 0) } }
  view.draw({ time, horizon: Y, scale: S, end: H + 2, near: 0, words: max(.42, (words - Y) / 430 * 1.22), front: [0, 0, 0, 0], win: box, glow, lamp: LAMPS.flatMap(([X, y, warm, k]) => [X * W, y * S, warm, k]) })
}
place(); new ResizeObserver(() => { place(); view && draw() }).observe(root); document.fonts.ready.then(() => { place(); view && draw() })
let last = 0, near = true; new IntersectionObserver(l => { near = l.at(-1).isIntersecting }).observe(root)
const loop = now => { if (near && now - last > 30) { time += last ? min(.05, (now - last) / 1000) : 0; last = now; draw() } if (!calm) requestAnimationFrame(loop) }
if (view) requestAnimationFrame(loop); window.done = true

// far.js: "Unbound Browser": the computer of the top of the page, small and lit, seen from the other side of the water (../../night/, set `far`).
//   far(emptySection, { lang, back }) → { pause(), resume() }        back: brings the reader to the computer
import { strings } from '../words.js'
import { stage } from '../../night/stage.js'
import { far as set } from '../../night/sets.js'
const sheet = name => { const href = new URL(name, import.meta.url).href; if (![...document.styleSheets].some(s => s.href === href)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href })) }


/** What is on its screen, as one sees it from there: the window of the browser, and in it the first page of LilyFrame. */
function picture() {
  const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 746 }), c = canvas.getContext('2d', { alpha: false }), box = (x, y, w, h, r, fill) => { c.fillStyle = fill; c.beginPath(); c.roundRect(x, y, w, h, r); c.fill() }
  const cards = [['#FFE4A8', 250, 252], ['#FDB92E', 256, 235], ['#1FB56E', 292, 236], ['#FF8E6B', 284, 212], ['#1CAFB4', 322, 214], ['#3B1C74', 288, 212]], sky = c.createLinearGradient(0, 130, 0, 746); sky.addColorStop(0, '#0B2029'); sky.addColorStop(.6, '#1A4C57'); sky.addColorStop(1, '#0A222B')
  c.fillStyle = sky; c.fillRect(0, 0, 1280, 746); c.fillStyle = '#1D2A30'; c.fillRect(0, 0, 1280, 120); box(400, 12, 180, 46, 10, '#3A4A50'); box(170, 66, 860, 42, 10, '#0E171B'); box(420, 28, 90, 12, 6, '#DDE8E5'); box(200, 82, 190, 12, 6, '#DDE8E5')
  let x = 24; cards.forEach(([fill, y, h], i) => { const w = [178, 142, 226, 196, 250, 250][i]; box(x, y, w, h, 14, fill); for (let k = 0; k < 9; k++) { c.globalAlpha = .62 - k * .062; box(x + 6 * Math.sin(k * 2.3 + i), 508 + k * 19, w - 10, 11, 5, fill) } c.globalAlpha = 1; x += w + 10 })
  const [petal, leaf, w] = ['#F76FA6', '#0E6E57', '#FFFFFF']; box(44, 296, 136, 150, 8, w); c.fillStyle = petal; for (let k = -2; k < 3; k++) { c.beginPath(); c.ellipse(112 + k * 15, 384, 15, 40, k * .42, 0, 7); c.fill() } c.strokeStyle = w; c.lineWidth = 12; c.beginPath(); c.arc(286, 330, 44, 2.4, 6.6); c.stroke()
  box(410, 312, 160, 116, 12, '#CFF1E2'); c.fillStyle = leaf; c.beginPath(); c.arc(486, 370, 46, .3, 5.6); c.lineTo(486, 370); c.fill(); c.fillStyle = '#1F4FD0'; c.beginPath(); c.ellipse(690, 494, 100, 62, 0, Math.PI, 0); c.fill(); box(720, 302, 60, 26, 8, w); c.fillStyle = '#12303A'; c.beginPath(); c.moveTo(896, 536); c.lineTo(956, 410); c.lineTo(1016, 536); c.fill(); box(930, 486, 54, 24, 8, w); box(1044, 400, 206, 60, 0, '#7B45C9'); box(1050, 458, 194, 34, 8, '#FFC24D')
  c.fillStyle = leaf; c.beginPath(); c.ellipse(1080, 628, 150, 40, 0, 0, 7); c.fill(); c.fillStyle = petal; for (let k = -2; k < 3; k++) { c.beginPath(); c.ellipse(1072 + k * 24, 590, 20, 46, k * .5, 0, 7); c.fill() }
  return canvas
}

export function far(root, { lang = 'en', back = () => scrollTo({ top: 0 }) } = {}) {
  const t = (strings[lang] ?? strings.en).browser, [first, ...rest] = t.text; sheet('../../night/night.css'); sheet('far.css'); root.classList.add('far')
  root.innerHTML = `<div class="far-scene" role="img" aria-label="${t.picture}"></div>
<div class="far-words"><h2>${t.title}</h2><p class="far-first">${first}</p><button type="button" class="night-other">${t.back}</button>${rest.map(text => `<p>${text}</p>`).join('')}</div>`
  root.querySelector('button').addEventListener('click', () => back())
  const scene = stage(root.querySelector('.far-scene'), set, {
    sharp: true,
    narrow: '(max-width: 899px)', focus: { wide: [.9, .3], tall: [.5, .2] }, options: () => ({ levels: [1280, 746] }), made(n) { n?.picture(picture()) },
    // the old tube is never quite still
    step: (past, time) => ({ glow: 1.5 + .03 * Math.sin(time * 9.1) * Math.sin(time * 2.7), key: 11, mist: .3, bloom: .7, round: 2.2, ends: scene.name === 'wide' ? [150, 130] : [30, 120] }),
  })
  return { pause: scene.pause, resume: scene.resume, scene }
}

// LilyFrame Nano. The thermostat is the chip's program itself, compiled to WebAssembly: the page gives it the two functions that a board
// would, a window to fill and its pixels (RGB565), and the finger.
import { bar } from '../home/bar.js'
import { MAIL, mail } from '../enterprise/words.js'
import { strings } from './words.js'

const lang = document.documentElement.lang, t = strings[lang] ?? strings.en, main = document.querySelector('main')
document.title = t.page; document.querySelector('meta[name=description]').content = t.about
bar(document.querySelector('.site-bar'), document.querySelector('.site-foot'), { lang, here: 'nano' })
main.innerHTML = `<section class="top"><div class="left"><div class="words"><h1>${t.title}</h1><p class="stage">${t.stage}</p><p class="lead">${t.lead}</p></div>
  <div class="facts"><dl>${t.facts.map(([a, b]) => `<div><dt>${a}</dt><dd>${b}</dd></div>`).join('')}<div><dt>${t.sent}</dt><dd class="sent" aria-live="polite"></dd></div></dl><p>${t.true}</p></div></div>
  <div class="right"><div class="device"><div class="glass"><canvas width="320" height="240" role="img" aria-label="${t.device}"></canvas><button type="button" class="less" aria-label="${t.less}"></button><button type="button" class="more" aria-label="${t.more}"></button></div></div><button type="button" class="again">${t.again}</button></div></section>
<section class="drawn"><h2>${t.drawn.title}</h2><p>${t.drawn.text}</p></section>
<section class="sizes"><h2>${t.sizes.title}</h2><ul>${t.sizes.rows.map(([a, b, c], i) => `<li><i class="chip c${i}" aria-hidden="true"></i><h3>${a}</h3><p>${b}</p><p class="state">${c}</p></li>`).join('')}</ul></section>
<section class="next"><h2>${t.next.title}</h2><p>${t.next.text}</p><p class="write"><a href="${mail(t.next.subject)}">${MAIL}</a></p></section>`

const $ = s => main.querySelector(s), screen = $('canvas'), g = screen.getContext('2d'), sent = $('.sent'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches
// `slow`: eight rows at a time, as a board would. Once by itself on arrival, then at each press of the button; a finger is always answered at once.
const ROWS = 50
let memory, chip, at, queue = [], bytes = 0, playing = false, slow = !calm
const env = {
  nano_window(x, y, w, h) { at = { x, y, filled: 0, picture: g.createImageData(w, h) }; queue.push(at) },
  nano_pixels(from, count) { const p = new Uint16Array(memory.buffer, from, count), to = at.picture.data; for (let i = 0; i < count; i++) { const c = p[i], o = 4 * at.filled++; to[o] = (c >> 11) * 255 / 31; to[o + 1] = (c >> 5 & 63) * 255 / 63; to[o + 2] = (c & 31) * 255 / 31; to[o + 3] = 255 } bytes += 2 * count },
}
const put = b => g.putImageData(b.picture, b.x, b.y)
function show() {
  if (!slow) { queue.forEach(put); queue = []; return }
  if (playing || !queue.length) return
  playing = true; let next = 0, last
  requestAnimationFrame(function step(now) { if (!queue.length || !slow) { if (last) put(last); playing = slow = false; return show() } if (now >= next) { if (last) put(last); next = now + ROWS; last = queue.shift(); put(last); g.fillStyle = '#F78BB666'; g.fillRect(last.x, last.y, last.picture.width, last.picture.height) } requestAnimationFrame(step) })
}
const say = () => { sent.textContent = t.bytes(bytes) }, finger = (x, y, down) => { if (!chip) return; slow = false; if (down) bytes = 0; chip.touch(x, y, down ? 1 : 0); if (down) say(); show() }
for (const [name, x] of [['less', 46], ['more', 274]]) { const b = $('.' + name), up = () => finger(x, 194, false)
  b.addEventListener('pointerdown', e => { b.setPointerCapture(e.pointerId); finger(x, 194, true) }); b.addEventListener('pointerup', up); b.addEventListener('pointercancel', () => finger(0, 0, false))
  b.addEventListener('keydown', e => { if ((e.key === 'Enter' || e.key === ' ') && !e.repeat) { e.preventDefault(); finger(x, 194, true) } }); b.addEventListener('keyup', e => { if (e.key === 'Enter' || e.key === ' ') up() }) }
$('.again').addEventListener('click', () => { if (!chip || playing) return; slow = true; bytes = 0; chip.start(); say(); show() })
try { const code = await (await fetch(new URL('thermostat.wasm', import.meta.url))).arrayBuffer(), { instance } = await WebAssembly.instantiate(code, { env }); chip = instance.exports; memory = chip.memory; chip.start(); say(); show() } catch (e) { sent.textContent = t.failed; console.warn('nano:', e) }

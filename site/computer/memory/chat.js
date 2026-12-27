// chat.js: what the window of the invented application shows: a team's chat, and its album over it. The photographs are pictures of the film of the same page (../motion/film/).
import { film as story } from '../motion/film/film.js'
import { scores } from '../motion/film/score.js'
import { face, paint } from '../frogs/frogs.js'
const WHO = { Lily: { wears: ['flower'] }, Mint: { coat: 'mint' }, Moss: { coat: 'courier', wears: ['cap'] } }

/** chat(words, lang) → { canvas, ready, paint(open) }; open: 0 to 1, the album over the chat. */
export function chat(t, lang) {
  const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 768 }), c = canvas.getContext('2d', { alpha: false }), f = story({ ...scores[lang], title: ' ', below: ' ' }), photos = []
  const font = (size, weight = 400) => { c.font = `${weight} ${size}px Fira, sans-serif` }, plate = (x, y, w, h, r, fill) => { c.fillStyle = fill; c.beginPath(); c.roundRect(x, y, w, h, r); c.fill() }
  const ready = Promise.all([f.ready, document.fonts.load('500 40px Fira'), document.fonts.load('400 40px Fira')]).catch(() => {}).then(() => { for (const n of [20, 53, 75, 84, 112, 149]) { const p = Object.assign(document.createElement('canvas'), { width: 480, height: 270 }); f.paint(p.getContext('2d'), n, 480); photos.push(p) } })
  function draw(open) {
    c.textBaseline = 'alphabetic'; c.fillStyle = '#E9F7F0'; c.fillRect(0, 0, 1280, 768); c.fillStyle = '#138A7A'; c.fillRect(0, 0, 1280, 92); c.fillStyle = '#FFFFFF'; font(40, 500); c.fillText(t.app, 44, 60)
    t.chat.forEach(([who, words], i) => { const y = 128 + i * 196; plate(44, y, 108, 108, 54, '#CDEBDF'); c.save(); c.translate(72, y + 74); c.scale(.86, .86); paint(c, face(WHO[who])); c.restore(); font(30, 500); c.fillStyle = '#1E5A4B'; c.fillText(who, 180, y + 30); font(46, 400); const w = c.measureText(words).width; plate(178, y + 46, w + 64, 92, 26, i === 2 ? '#FFD9E6' : '#FFFFFF'); c.fillStyle = '#173D2B'; c.fillText(words, 210, y + 108) })
    if (open > .001) {
      c.save(); c.globalAlpha = Math.min(1, open * 1.6); c.fillStyle = '#0B3B35'; c.globalAlpha *= .55; c.fillRect(0, 0, 1280, 768); c.globalAlpha = Math.min(1, open * 1.6); c.translate(640, 400 + 420 * (1 - open)); c.scale(.92 + .08 * open, .92 + .08 * open); plate(-560, -350, 1120, 700, 30, '#FFF3F7'); c.fillStyle = '#A8325F'; font(40, 500); c.fillText(t.album, -516, -284)
      photos.forEach((p, i) => { const x = -516 + i % 3 * 352, y = -250 + (i / 3 | 0) * 290; c.save(); c.beginPath(); c.roundRect(x, y, 328, 260, 18); c.clip(); c.drawImage(p, 75, 0, 330, 262, x, y, 328, 260); c.restore() }); c.restore()
    }
  }
  return { canvas, ready, paint: draw }
}

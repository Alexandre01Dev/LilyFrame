// Software: a program with an album on a laptop, and beside it the memory it takes, as a pile. The green block is the program; each picture that
// opens drops its slab on it. Closing the album should take them all away: two stay, and the pile grows each time, until someone frees them.
import { gadget } from '../../design/ecrans/gadgets.js'
import { slab, move, turnX, turnY, size, mul } from '../../home/pond/solid.js'
import { number } from '../../home/pond/apps/tools.js'
import { picture } from '../../scalpel/photos.js'
const { min, max, PI, exp, cos, round } = Math, APP = 103, ONE = 12, KEPT = 2, TALL = 1.4, THICK = ONE * TALL, INKS = ['#F78BB6', '#FF9E7C', '#FFB9D2', '#F2708F', '#FFC2A6', '#E97AA7']
const WORDS = {
  en: { title: 'Pond album', many: '6 pictures', open: 'Open', close: 'Close', app: 'The program', images: 'Pictures in memory', kept: 'Forgotten pictures', none: 'No picture in memory', free: 'Free them', mb: 'MB', laptop: 'A laptop: a program with an album' },
  fr: { title: 'Album de l’étang', many: '6 photos', open: 'Ouvrir', close: 'Fermer', app: 'Le logiciel', images: 'Photos en mémoire', kept: 'Photos oubliées', none: 'Aucune photo en mémoire', free: 'Les libérer', mb: 'Mo', laptop: 'Un ordinateur : un logiciel avec un album' },
}
export function album(stage, { lang, calm }) {
  const w = WORDS[lang], el = document.createElement('section'), over = document.createElement('div'); el.className = 'album'; over.className = 'pile'
  el.setAttribute('aria-label', w.laptop); el.innerHTML = `<header><b>${w.title}</b><span>${w.many}</span><button type="button">${w.open}</button></header><div class="wall" aria-hidden="true">${'<canvas width="450" height="340"></canvas>'.repeat(6)}</div>`
  over.innerHTML = `<p class="more"><b></b><span></span></p><button type="button">${w.free}</button><p class="own"><b>${APP} ${w.mb}</b><span>${w.app}</span></p><p class="aloud" aria-live="polite"></p>`
  const act = el.querySelector('button'), free = over.querySelector('button'), more = over.querySelector('.more'), own = over.querySelector('.own'), aloud = over.querySelector('.aloud'); let drawn = 0
  const paint = () => { if (drawn >= 6) return; const c = el.querySelectorAll('canvas')[drawn]; picture(c.getContext('2d'), [1, 0, 3, 4, 5, 6][drawn], 0, 0, 450, 340); drawn++; setTimeout(paint, 30) }
  // the pile: a solid that has no screen
  const FLAT = turnX(-PI / 2), base = { mesh: slab(214, 156, APP * TALL, 20, 6), colour: '#4FB36B', skin: [.46, 0, .28, 0], at: mul(move(0, APP * TALL / 2, 0), FLAT) }, leaf = slab(200, 142, THICK - 1.4, 17, 3)
  const heap = { page: [2, 2], tall: 430, wide: 300, lens: 2000, reach: { r: 175, top: 440 }, screen: { w: 2, h: 2, r: 0, y: 40, z: 0, lean: 0 }, body: [], around: [base] }, none = document.createElement('i')
  let slabs = [], open = false, mine = false, last = performance.now(), wait = 1.3, turn = 0, seen = ''
  const count = () => slabs.filter(s => !s.gone).length
  const say = loud => { const n = count(), key = n + '|' + open; if (key === seen) return; seen = key; more.querySelector('b').textContent = n ? `+ ${number(n * ONE, lang, 0)} ${w.mb}` : ''; more.querySelector('span').textContent = !n ? w.none : open ? w.images : w.kept; over.classList.toggle('lost', !open && n > 0); free.disabled = open || !n; act.textContent = open ? w.close : w.open; el.classList.toggle('open', open); if (loud) aloud.textContent = n ? `${w[open ? 'images' : 'kept']} : ${n * ONE} ${w.mb}` : w.none }
  const add = i => { const s = { t: calm ? 9 : -i * .13, twist: ((slabs.length * 37) % 11 - 5) * .011, dx: ((slabs.length * 53) % 7 - 3) * 1.6, part: { mesh: leaf, colour: INKS[slabs.length % 6], skin: [.42, 0, .3, .16] } }; slabs.push(s); heap.around.push(s.part) }
  const go = (list, from = 0) => list.forEach((s, i) => { s.gone = calm ? 9 : .0001 - (from + i) * .07 })
  const act_ = who => { if (who) mine = true; if (!open) { open = true; for (let i = 0; i < 6; i++) add(i) } else { open = false; go(slabs.filter(s => !s.gone).slice(-6 + (count() < 15 ? KEPT : 0)).reverse()) } settle(); say(who) }
  const clear = who => { if (who) mine = true; if (who) act.focus({ preventScroll: true }); go(slabs.filter(s => !s.gone).reverse()); settle(); say(who) }
  /** Where each slab is: it falls and bounces a little, or it lifts off and leaves. */
  const settle = () => {
    let y = APP * TALL; slabs = slabs.filter(s => { if (s.gone > .55) { heap.around.splice(heap.around.indexOf(s.part), 1); return false } return true })
    for (const s of slabs) {
      const rest = y + THICK / 2; if (!(s.gone > 0)) y += THICK; s.y = s.y === undefined || calm ? rest : s.y + (rest - s.y) * .22
      const t = s.t, fall = t < 0 ? 1 : t > 1.1 ? 0 : t < .34 ? 1 - (t / .34) ** 2 : Math.abs(Math.sin((t - .34) / .22 * PI)) * exp(-(t - .34) * 9) * .1, out = s.gone > 0 ? min(1, s.gone / .55) : 0, e = out * out
      s.part.at = t < 0 ? size(.0001) : mul(move(s.dx + 190 * e, s.y + fall * 270 + 130 * e, 0), turnY(s.twist + e * .9), size(max(.001, 1 - e)), FLAT)
    } return y
  }
  { let x = 0; el.addEventListener('pointerdown', e => { x = e.clientX }); el.addEventListener('click', e => { if (Math.abs(e.clientX - x) < 6 || !e.detail) act_(true) }) } free.addEventListener('click', () => clear(true)); if (calm) { act_(); act_(); act_(); act_() } settle(); say()
  const narrow = W => W < 760, c = (W, H) => narrow(W) ? min((W - 34) / 800, H * .52 / 500) : min((W - 230) / 1120, (H - 66) / 505, 1.12)
  // by itself: opened and closed three times, then freed
  const next = () => { const k = turn++ % 7; if (k < 6) act_(); else clear(); wait = k === 6 ? 3 : k % 2 ? 1.7 : 2.4 }
  const pileAt = (W, H) => narrow(W) ? { x: W * .3, foot: H - 26, c: min(.6, H * .36 / 330) } : { x: W / 2 - 50 + 372 * c(W, H), foot: H - 38, c: c(W, H) }
  return {
    over, things: [
      { dev: gadget('mac', [760, 475, 0, 7]), el, yaw: .12, swing: .7, at: (W, H) => ({ x: narrow(W) ? W / 2 - 8 : W / 2 - 50 - 238 * c(W, H), foot: narrow(W) ? H * .54 : H - 46, c: c(W, H) }), glow: () => open ? '#FFB48A' : '#8FC7C0' },
      { dev: heap, el: none, yaw: -.36, at: pileAt, glow: () => '#4FB36B', tick(h) { if (!mine && (wait -= h) < 0) { next(); stage.wake(2) } }, always: () => slabs.some(s => s.t < 1.2 || s.gone > 0),
        each() { const now = performance.now(), h = min(.05, (now - last) / 1000); last = now; if (calm) return; for (const s of slabs) { s.t += h; if (s.gone !== undefined) s.gone += h } heap.top = settle(); if (slabs.some(s => s.gone > .55)) settle() },
        placed(spot, c) { // the tags stand beside what they name, and never on one another
          const low = APP * TALL, top = low + max(1, count()) * THICK, [x, y] = spot(128, (low + top) / 2, 50), [X, Y] = spot(128, low / 2, 50), at = min(y, Y - 78), put = (e, v) => { e.style.transform = `translate(${X.toFixed(1)}px,${v.toFixed(1)}px)` }; put(more, at); put(own, Y); put(free, at - (innerWidth < 760 ? 70 : 88))
        } },
    ],
    resume() { last = performance.now(); paint() }, pause() {}, get fine() { return !slabs.some(s => s.t < 1.4 || s.gone > 0) },
  }
}

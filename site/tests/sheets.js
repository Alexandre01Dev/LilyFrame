// The light table: two pictures of the same screen slide over one another. Where they are the same, light cancels light; what is left is what
// changed. The two pictures are LilyFrame's; what is lit is counted here, on their own pixels.
import { choice } from '../design/choice/choice.js'
import { near, seen } from '../design/stage/stage.js'
const load = src => new Promise(ok => { const i = new Image; i.onload = () => ok(i); i.src = src })
export function sheets(root, { lang, calm, t, changed }) {
  const box = root.querySelector('.over'), [a, b] = box.querySelectorAll('.sheet'), light = box.querySelector('.light'), lit = box.querySelector('.lit'), tell = root.querySelector('.found'), kinds = Object.keys(t.kinds), src = n => `pictures/${lang}-${n}.webp`, inks = {}
  let kind = 'price', gap = calm ? 0 : 1, to = gap, mine = false, live = false, run = 0, then = 0, timer = 0, held = null, turn = 0
  const paint = async k => { if (inks[k]) return inks[k]; const [x, y] = await Promise.all([load(src('before')), load(src(k))]), c = document.createElement('canvas'), W = c.width = x.naturalWidth, H = c.height = x.naturalHeight, g = c.getContext('2d', { willReadFrequently: true }), read = i => { g.drawImage(i, 0, 0); return g.getImageData(0, 0, W, H) }, p = read(x).data, q = read(y), d = q.data
    for (let i = 0; i < d.length; i += 4) { const far = Math.max(Math.abs(d[i] - p[i]), Math.abs(d[i + 1] - p[i + 1]), Math.abs(d[i + 2] - p[i + 2])), on = Math.min(1, far / 7); d[i] = 247; d[i + 1] = 139 + 40 * on; d[i + 2] = 182 + 30 * on; d[i + 3] = far < 2 ? 0 : 90 + 165 * on } g.putImageData(q, 0, 0)
    // where it is, and how close one goes to see it
    let l = W, u = H, r = 0, o = 0; for (let j = 3, i = 0; j < d.length; j += 4, i++) if (d[j]) { const X = i % W, Y = i / W | 0; if (X < l) l = X; if (X > r) r = X; if (Y < u) u = Y; if (Y > o) o = Y }
    const zoom = Math.min(3.4, Math.max(1, Math.min(W * .62 / (r - l), H * .5 / (o - u)))), at = (a, b, all) => { const c = (a + b) / 2 / all; return zoom === 1 ? 50 : Math.max(0, Math.min(100, (c * zoom - .5) / (zoom - 1) * 100)) }
    const pad = 18 * W / 1520, side = zoom > 3 ? pad * 2.7 : pad, left = Math.max(0, l - side), top = Math.max(0, u - pad), wide = Math.min(W, r + side) - left, tall = Math.min(H, o + pad) - top, part = (v, all) => (v / all * 100).toFixed(2) + '%'
    const hole = document.createElement('div'); hole.className = 'hole'; Object.assign(hole.style, { left: part(left, W), top: part(top, H), width: part(wide, W), height: part(tall, H) }); hole.style.setProperty('--ring', (3 / zoom).toFixed(2) + 'px')
    for (const i of [x, y]) { Object.assign(i.style, { width: part(W, wide), height: part(H, tall), left: part(-left, wide), top: part(-top, tall) }); i.alt = ''; hole.append(i) }
    return inks[k] = { c, hole, zoom, at: `${at(l, r, W).toFixed(1)}% ${at(u, o, H).toFixed(1)}%` } }
  const own = () => { mine = true; tell.setAttribute('aria-live', 'polite') }
  const place = () => { box.style.setProperty('--gap', gap.toFixed(4)); const on = gap < .012; if (on !== box.classList.contains('met')) { box.classList.toggle('met', on); tell.classList.toggle('on', on) } box.setAttribute('aria-valuenow', Math.round((1 - gap) * 100)); box.setAttribute('aria-valuetext', on ? t.over : t.apart) }
  const step = now => { run = 0; const h = Math.min(.04, (now - then) / 1000 || .016); then = now; if (!held) gap = Math.abs(to - gap) < .002 ? to : near(gap, to, to ? 3.2 : 2.6, h); place(); if (live && (gap !== to || held)) run = requestAnimationFrame(step) }
  const go = v => { to = v; if (calm || !live) { gap = v; return place() } then = performance.now(); run ||= requestAnimationFrame(step) }, wait = (ms, f) => { clearTimeout(timer); timer = setTimeout(f, ms) }
  const told = new Set, show = async k => { kind = k; told.add(k); const { c, hole, zoom, at } = await paint(k); if (kind !== k) return; light.style.setProperty('--zoom', zoom.toFixed(2)); light.style.setProperty('--at', at); b.src = src(k); lit.replaceChildren(c, hole); const [name, say] = t.kinds[k]; b.alt = name; tell.textContent = say(changed[k]) }
  const round = () => { if (!live || calm) return; if (to) { go(0); wait(mine ? 9000 : 6200, round) } else { go(1); wait(1500, async () => { if (!mine) { const k = kinds[(kinds.indexOf(kind) + 1) % kinds.length]; const me = turn; await show(k); if (me !== turn) return; choice(pick, change, k); if (mine) return } wait(700, round) }) } }
  const pick = root.querySelector('.choice'), change = async v => { const me = ++turn; own(); clearTimeout(timer); if (calm) return show(v); go(1); wait(520, async () => { await show(v); if (me === turn) wait(420, () => go(0)) }) }
  choice(pick, change, kind); a.src = src('before'); show(kind).then(place)
  box.addEventListener('pointerdown', e => { if (e.button) return; held = { id: e.pointerId, x: e.clientX, from: gap, sign: e.clientX < box.getBoundingClientRect().left + box.clientWidth / 2 ? -1 : 1 }; box.setPointerCapture(e.pointerId); own(); clearTimeout(timer); box.classList.add('held') })
  box.addEventListener('pointermove', e => { if (held?.id !== e.pointerId) return; gap = Math.max(0, Math.min(1.12, held.from + held.sign * (e.clientX - held.x) / (box.clientWidth * .16))); to = gap; place() })
  for (const n of ['pointerup', 'pointercancel']) box.addEventListener(n, e => { if (held?.id !== e.pointerId) return; const still = Math.abs(gap - held.from) < .03; held = null; box.classList.remove('held'); go(still ? (gap > .5 ? 0 : 1) : gap < .55 ? 0 : 1) })
  box.addEventListener('keydown', e => { const v = { ArrowRight: 0, ArrowUp: 0, End: 0, ArrowLeft: 1, ArrowDown: 1, Home: 1 }[e.key]; if (v === undefined) return; e.preventDefault(); own(); clearTimeout(timer); go(v) })
  seen(box, v => { live = v; if (!v) { clearTimeout(timer); cancelAnimationFrame(run); run = 0; return } if (calm) return place(); if (!mine) wait(900, round); else go(to) }, '-20% 0px', () => !held && !to && !gap && (mine || told.size === kinds.length))
}

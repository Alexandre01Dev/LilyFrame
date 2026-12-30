// How close the engine is to a browser. A wall of small squares, one for each page of the tests: they light up from left to right, and those that are not alike
// yet stay at the end. Those of the mark of LilyFrame are lighter. Then what each engine knows of CSS, kind by kind. The mouse makes a ring on the wall, as it does on the water of the pond.
import { choice } from '../../../design/choice/choice.js'
import { keys } from '../../key.js'
import { WALLS, ENGINES, KNOWN, strings } from './words.js'
const { ceil, floor, min, max, round, sin, hypot } = Math, LIT = ['#2F8757', '#358F5D', '#2A7D50'], MARK = ['#7ED99A', '#8AE0A4', '#74D091'], DARK = '#CFE9E420', LEFT = '#F78BB6'
// the mark, in a square of 20: a lily pad without a quarter, and its flower
const mark = (x, y) => hypot(x - 10, y - 10) < 8.5 && !(x > 10 && y < 10) || hypot(x - 14.4, y - 5.6) < 2.9

export function css(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion:reduce)').matches || document.documentElement.dataset.level === 'still', number = v => v.toLocaleString(lang)
  const radios = (o, on) => Object.entries(o).map(([v, name]) => `<button type="button" role="radio" data-v="${v}" aria-checked="${v === on}">${name}</button>`).join('')
  root.classList.add('css-section')
  root.innerHTML = `<div class="words"><h2>${t.title}</h2><div class="choice" data-pick="wall" role="radiogroup" aria-label="${t.choose}">${radios(t.views, 'pages')}</div><p class="lead" aria-live="polite"></p><p class="links"><a href="../docs/${lang}/inside/fidelity.html">${t.how}</a></p></div>
  <div class="wall"><div class="panel"><canvas aria-hidden="true"></canvas></div><p class="count" aria-hidden="true"><b></b> <span></span></p><p class="rest"><i></i><span></span></p></div>
  <div class="known"><h3 id="css-known">${t.known}</h3><div class="choice" data-pick="kind" role="radiogroup" aria-label="${t.kind}">${radios(t.kinds, 'all')}</div>
    <ul aria-labelledby="css-known">${ENGINES.map(n => `<li${n === 'LilyFrame' ? ' class="ours"' : ''}><span>${n}</span><i><u></u></i><b></b></li>`).join('')}</ul></div>
  <div class="small"><p>${t.note} <a href="../docs/${lang}/reference/css/browsers.html">${t.list}</a></p></div>`
  const $ = s => root.querySelector(s), canvas = $('canvas'), pen = canvas.getContext('2d'), panel = $('.panel'), rows = [...root.querySelectorAll('.known li')]
  let view = 'pages', W = 0, H = 0, D = 1, grid = null, lit = null, dark = null, frame = 0, start = 0, seen = calm, rings = [], over = null

  // ---- the wall: as many squares as were compared, in columns
  const layer = () => Object.assign(document.createElement('canvas'), { width: canvas.width, height: canvas.height })
  const build = () => {
    W = panel.clientWidth; H = panel.clientHeight; if (!W || !H) return; D = min(3, devicePixelRatio || 1); canvas.width = round(W * D); canvas.height = round(H * D)
    // whole pixels of the screen, or the wall shimmers: of all the squares that fit, those that fill the panel best
    const { all, same } = WALLS[view], pad = round(min(26, W * .04) * D), w = canvas.width - 2 * pad, h = canvas.height - 2 * pad; let best = null
    for (let cw = 1; cw < 24; cw++) for (let ch = 1; ch < 24; ch++) { const down = floor(h / ch), across = down && ceil(all / down); if (!across || across * cw > w) continue; const fill = across * cw * down * ch / (w * h) - .35 * Math.abs(Math.log(cw / ch)); if (!best || fill > best.fill) best = { fill, cw, ch, down, across } }
    if (!best) return; const { cw, ch, down, across } = best, x0 = round((canvas.width - across * cw) / 2), y0 = round((canvas.height - down * ch) / 2), sw = cw < 2 ? 1 : cw - max(1, round(cw * .26)), sh = ch < 2 ? 1 : ch - max(1, round(ch * .26))
    grid = { all, same, x0, y0, down, across, cw, ch, sw, sh }; dark = layer(); lit = layer(); const a = dark.getContext('2d'), b = lit.getContext('2d'), side = down * ch * .8 / 20, mx = x0 + across * cw / 2 - side * 10, my = y0 + down * ch / 2 - side * 10
    a.fillStyle = DARK
    for (let i = 0; i < all; i++) { const c = i / down | 0, x = x0 + c * cw, y = y0 + (i % down) * ch; a.fillRect(x, y, sw, sh); if (i < same) { b.fillStyle = (mark((x - mx) / side, (y - my) / side) ? MARK : LIT)[(i * 7919 + c * 31) % 3]; b.fillRect(x, y, sw, sh) } else if (all - same > 50) { b.fillStyle = LEFT + 'A6'; b.fillRect(x, y, sw, sh) } }
    // the few that differ would be lost among so many: each is a dot, one above the other at the end of the wall
    if (all - same <= 50) { b.fillStyle = LEFT; for (let k = 0; k < all - same; k++) { b.beginPath(); b.arc(min(canvas.width - 9 * D, x0 + across * cw + 11 * D), y0 + down * ch - (5 + k * 12) * D, 3.4 * D, 0, 7); b.fill() } }
  }
  const say = at => { const { same } = WALLS[view]; $('.count b').textContent = number(round(same * at)) }
  const paint = now => {
    if (!grid) return; const { x0, y0, across, cw } = grid, go = seen ? min(1, max(0, (now - start) / 1700)) : 0, at = calm ? 1 : 1 - (1 - go) ** 2.2, front = at * 1.16
    pen.setTransform(1, 0, 0, 1, 0, 0); pen.clearRect(0, 0, canvas.width, canvas.height); pen.drawImage(dark, 0, 0)
    if (at >= 1) pen.drawImage(lit, 0, 0)
    else for (let c = 0; c < across; c++) { const k = max(0, min(1, (front - c / across) / .16 + .12 * sin(c * .19 + now / 210))); if (!k) continue; const x = c ? x0 + c * cw : 0, e = c === across - 1 ? canvas.width : x0 + (c + 1) * cw, h = round(canvas.height * k); if (e > x) pen.drawImage(lit, x, canvas.height - h, e - x, h, x, canvas.height - h, e - x, h) }
    // the rings that the mouse leaves: the squares they pass over are larger for an instant
    rings = rings.filter(r => now - r.t < 900);
    for (const r of rings) { const age = (now - r.t) / 900, R = (8 + 62 * age) * D, band = 5 * D, force = 1 - age, { ch, sw, sh, down, all } = grid, X = r.x * D, Y = r.y * D; pen.fillStyle = `rgba(239,247,242,${.85 * force})`
      for (let c = max(0, floor((X - R - band - x0) / cw)); c <= min(across - 1, (X + R + band - x0) / cw); c++) for (let l = max(0, floor((Y - R - band - y0) / ch)); l <= min(down - 1, (Y + R + band - y0) / ch); l++) { if (c * down + l >= all) continue; const x = x0 + c * cw, y = y0 + l * ch; if (Math.abs(hypot(x - X, y - Y) - R) < band) pen.fillRect(x, y, sw, sh) } }
    say(at); frame = seen && at < 1 || rings.length ? requestAnimationFrame(paint) : 0
  }
  const wake = () => { if (!frame) frame = requestAnimationFrame(paint) }
  const show = v => { view = v; const { all, same } = WALLS[v]; $('.lead').innerHTML = t.leads[v]; keys($('.lead')); $('.count span').textContent = t.same[v]; $('.rest span').textContent = `${number(all - same)} ${t.left[v]}. ${t.each[v]}`; build(); start = performance.now() + 60; cancelAnimationFrame(frame); frame = 0; calm ? paint(start) : wake() }
  if (!calm) panel.addEventListener('pointermove', e => { const r = panel.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top; if (over && hypot(x - over.x, y - over.y) < 26) return; over = { x, y }; rings.push({ x, y, t: performance.now() }); if (rings.length > 7) rings.shift(); wake() })
  choice($('[data-pick=wall]'), show, 'pages')

  // ---- what each engine knows
  const kind = k => rows.forEach((e, i) => { const v = KNOWN[k][i]; e.style.setProperty('--v', v); e.querySelector('b').textContent = t.percent(v) })
  choice($('[data-pick=kind]'), kind, 'all'); kind('all')
  let width = 0; new ResizeObserver(() => { if (panel.clientWidth === width) return; width = panel.clientWidth; build(); calm || !frame ? paint(performance.now() + (seen ? 1e6 : 0)) : 0 }).observe(panel); show('pages')
  if (calm) root.classList.add('seen')
  else { new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); seen = true; start = performance.now() + 100; wake() }, { threshold: .45 }).observe(panel); new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); root.classList.add('seen') }, { threshold: .4 }).observe($('.known ul')) }
  return {}
}

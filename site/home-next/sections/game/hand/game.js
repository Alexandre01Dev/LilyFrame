// The section: a small game that plays in the page, and over it our own HUD, a page of its own (hud/hud.html). The button lifts
// that page off the game: one points at a piece to read its lines, and changes its colours, its size and its side while it runs.
import { strings } from './strings.js'
import { build } from './world.js'
import { Picture } from './picture.js'
import { Play, KINDS } from './play.js'
import { html, rule, css } from './lines.js'
import { Phone } from './phone.js'
import { site } from '../pc/harbour/site.js'
export { strings }

const here = new URL('.', import.meta.url), { min, max, abs, hypot, round } = Math, clamp = (v, a, b) => max(a, min(b, v))
/** How many thirtieths of a second into the game the still picture is taken (still.jpg shows the same instant). */
const STILL = 102
/** The four sets of colours offered; each is a few properties of the page. */
const LOOKS = {
  pond: { '--deep': '#22154B', '--life': '#FF5C50', '--glow': '#FFC24D', '--sea': '#2F6BEA', '--text': '#FFFFFF' },
  lotus: { '--deep': '#5A1140', '--life': '#E2558E', '--glow': '#FFE3A6', '--sea': '#B0337A', '--text': '#FFFFFF' },
  sea: { '--deep': '#0B4A55', '--life': '#16C1C6', '--glow': '#FFE066', '--sea': '#0E8FA0', '--text': '#FFFFFF' },
  paper: { '--deep': '#FCEBCB', '--life': '#FF8A6B', '--glow': '#F0483E', '--sea': '#7CC4F2', '--text': '#2B2838' },
}
/** The pieces: what to look for in the page, and which rule of hud.css says most about it. */
const PIECES = { health: ['.health', '.health .level, .health img {\n'], task: ['.task', '.task .sea {\n'], map: ['.map', '.map .ground {\n'], bag: ['.bag', '.bag .on {\n'], news: ['.news', '.news article {\n'], aim: ['.aim', '.aim .part {\n'] }

export function game(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, P = t.panel, first = { look: 'paper', size: matchMedia('(max-width:860px)').matches ? 1 : 0.8 } // (as hud.css sets them)
  root.classList.add('game-section')
  root.innerHTML = `<header class="words"><h2>${t.title}</h2><p class="lead">${t.lead}</p></header>
<div class="stage"><div class="deck"><canvas class="picture" tabindex="0" role="application" aria-label="${t.frame}"></canvas><i class="thread"></i><i class="thread"></i><i class="thread"></i><i class="thread"></i><div class="glass"><iframe title="HUD" tabindex="-1" aria-hidden="true" loading="lazy" src="${here}hud/hud.html"></iframe><div class="spots"></div></div></div>
  <button type="button" class="start">${t.play}</button><button type="button" class="act" aria-label="${t.use}"><img alt="" src="${here}hud/art/lantern.svg"></button><button type="button" class="pocket" aria-label="${t.pocket}"><img alt="" src="${here}hud/art/phone.svg"></button><button type="button" class="leave" aria-label="${t.leave}"><svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M3 3L15 15M15 3L3 15"/></svg></button><i class="thumb walk"></i>
  <div class="about"><div class="names" role="group">${Object.keys(PIECES).map((k) => `<button type="button" data-piece="${k}" aria-pressed="false">${t.pieces[k]}</button>`).join('')}</div><div class="lines" aria-live="off"></div>
    <div class="panel"><span>${P.look}</span><div class="looks" role="radiogroup" aria-label="${P.look}">${Object.entries(LOOKS).map(([k, v]) => `<button type="button" role="radio" aria-checked="${k === first.look}" aria-label="${P.looks[k]}" data-look="${k}">${['--deep', '--life', '--glow'].map((n) => `<i style="background:${v[n]}"></i>`).join('')}</button>`).join('')}</div>
    <label for="game-size">${P.size}</label><input id="game-size" type="range" min="0.75" max="1.45" step="0.05" value="${first.size}"><span>${P.side}</span><div class="sides" role="radiogroup" aria-label="${P.side}"><button type="button" role="radio" aria-checked="false" data-side="left">${P.left}</button><button type="button" role="radio" aria-checked="true" data-side="right">${P.right}</button></div></div></div>
</div>
<div class="foot"><button type="button" class="go">${t.play}</button><button type="button" class="lift" aria-pressed="false">${t.lift}</button><span class="hands"></span></div>
<p class="state">${t.state} ${t.yours}</p>`
  const $ = (s) => root.querySelector(s), stage = $('.stage'), canvas = $('.picture'), frame = $('iframe'), start = $('.start'), spots = $('.spots'), lines = $('.lines')
  let phone, desk, harbour, world, picture, play, page, sheet = '', id = 0, last = 0, seen = false, stopped = false, lifted = false, piece = null, left = 0, look = first.look, size = first.size

  // ---- who plays: 'alone' (the game by itself), 'yours', or 'away' (the pointer was given back: everything waits)
  let mode = 'alone'
  const into = (m) => {
    if (phone && m !== 'alone') phone.out = false; mode = m; stage.classList.toggle('playing', m === 'yours'); play.alone = m === 'alone'; play.keys.clear(); play.stick = [0, 0]; left = 0; start.textContent = m === 'away' ? t.goOn : t.play
    if (m === 'yours') play.heading = play.turn; if (m !== 'yours' && document.pointerLockElement === canvas) document.exitPointerLock(); wake()
  }
  // (While the phone is out the pointer is its page's. The keys still walk, and one drags beside it to turn the head.)
  let asked = false; const lock = () => { if (asked || document.pointerLockElement === canvas) return; asked = true; const end = () => { asked = false }; let p; try { p = canvas.requestPointerLock() } catch {} if (p?.then) p.then(end, end); else setTimeout(end, 200) } // (asked for twice, a browser says that the pointer is lost)
  const hold = (on) => { if (phone) phone.out = on && !play.over }
  const given = (out) => { if (mode !== 'yours' || stage.classList.contains('touch')) return; if (!out) { canvas.focus({ preventScroll: true }); setTimeout(() => { if (mode === 'yours' && !phone.out && !desk?.on) lock() }) } else if (document.pointerLockElement === canvas) document.exitPointerLock() }
  const take = (touch) => { if (!play || !picture) return; own = true; clearTimeout(soon); const again = mode === 'alone'; stage.classList.toggle('touch', !!touch); into('yours'); if (again) play.begin(); canvas.focus({ preventScroll: true }); if (!touch) lock() }
  start.addEventListener('click', (e) => take(e.pointerType === 'touch')); $('.leave').addEventListener('click', () => { if (phone?.out) hold(false); else into('away') }); document.addEventListener('pointerlockchange', () => { if (document.pointerLockElement !== canvas && mode === 'yours' && !stage.classList.contains('touch') && !dragging && !phone?.out) into('away') })

  // ---- the hands: keys by their place on the keyboard, so that WASD is ZQSD on a French one
  const USED = new Set(['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'ShiftLeft', 'ShiftRight', 'Space', 'KeyE', 'KeyF', 'KeyG', 'KeyT', 'Enter', 'Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5'])
  const down = (e) => {
    if (mode !== 'yours') return; if (e.code === 'Escape') { if (phone?.out) hold(false); else into('away'); return } if (!USED.has(e.code) || e.metaKey || e.ctrlKey || e.altKey) return; e.preventDefault(); play.keys.add(e.code); if (e.repeat) return
    if (e.code === 'Space') play.jump(); if (e.code === 'KeyE' || e.code === 'Enter') act(); if (e.code === 'KeyF') page.call('pick', 0); if (e.code === 'KeyG') page.call('pick', 1); if (e.code === 'KeyT') hold(!phone?.out); if (e.code.startsWith('Digit')) { hold(false); play.take(+e.code[5] - 1) }
  }
  const up = (e) => play?.keys.delete(e.code), act = () => { if (phone?.out) { hold(false); if (!play.aim()) return } if (play.over && play.over.t > 1.2) play.begin(); else play.act() }
  addEventListener('keydown', down); addEventListener('keyup', up); addEventListener('blur', () => play?.keys.clear())
  canvas.addEventListener('keydown', (e) => { if (mode !== 'yours' && (e.code === 'Enter' || e.code === 'Space')) { e.preventDefault(); e.stopPropagation(); take() } })
  /** What the page has under a point of the picture, as a game asks it: the click is the page's there, the game's elsewhere. */
  const under = (x, y) => { const e = frame.contentDocument.elementFromPoint(x, y), b = e?.closest('button'), li = e?.closest('.bag li'); if (b) { b.click(); return true } if (li) { hold(false); play.take([...li.parentNode.children].indexOf(li)); return true } return false }
  const turn = (dx, dy, k) => { play.heading += dx * k; play.look = clamp(play.look - dy * k, -1.2, 1.2) }, thumbs = new Map(); let dragging = null
  canvas.addEventListener('pointerdown', (e) => {
    if (lifted || !play) return; const touch = e.pointerType === 'touch', r = canvas.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top
    if (mode !== 'yours') { if (!touch) { e.preventDefault(); take() } return }
    if (document.pointerLockElement === canvas) { if (e.button === 0) act(); else if (e.button === 2) play.next(1); return } if (under(x, y)) return; canvas.setPointerCapture(e.pointerId)
    if (touch) { const walk = x < r.width * 0.45 && ![...thumbs.values()].some((v) => v.walk); thumbs.set(e.pointerId, { walk, x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY, at: e.timeStamp }); if (walk) { const w = $('.walk'); w.style.cssText = `left:${x}px;top:${y}px`; w.classList.add('here') } } else { dragging = { x: e.clientX, y: e.clientY, far: 0 }; if (!phone?.out) lock() }
  })
  canvas.addEventListener('pointermove', (e) => {
    if (mode !== 'yours') return; if (document.pointerLockElement === canvas) { turn(e.movementX, e.movementY, 0.0024); return } const v = thumbs.get(e.pointerId) || (dragging && e.pointerType !== 'touch' ? dragging : null); if (!v) return
    if (v.walk) { const dx = e.clientX - v.x0, dy = e.clientY - v.y0, l = max(1, hypot(dx, dy) / 46); play.stick = [dx / l / 46, dy / l / 46]; $('.walk').style.setProperty('--x', `${dx / l}px`); $('.walk').style.setProperty('--y', `${dy / l}px`) } else { turn(e.clientX - v.x, e.clientY - v.y, v === dragging ? 0.0042 : 0.0062); v.far = (v.far || 0) + abs(e.clientX - v.x) + abs(e.clientY - v.y) } v.x = e.clientX; v.y = e.clientY
  })
  const tap = (e) => { if (!phone?.out) { act(); return } const r = canvas.getBoundingClientRect(); if (!phone.holds(e.clientX - r.left, e.clientY - r.top)) hold(false) }
  const lets = (e) => { const v = thumbs.get(e.pointerId); if (v) { thumbs.delete(e.pointerId); if (v.walk) { play.stick = [0, 0]; $('.walk').classList.remove('here') } else if ((v.far || 0) < 12 && e.timeStamp - v.at < 260) tap(e) } else if (dragging) { if (dragging.far < 6) tap(e); dragging = null } }; canvas.addEventListener('pointerup', lets); canvas.addEventListener('pointercancel', lets); canvas.addEventListener('contextmenu', (e) => { if (mode === 'yours') e.preventDefault() })
  let rolled = 0; canvas.addEventListener('wheel', (e) => { if (mode !== 'yours') return; e.preventDefault(); if (phone?.out) { phone.scroll(e.deltaY); return } rolled += e.deltaMode ? e.deltaY * 30 : e.deltaY; if (abs(rolled) >= 40) { play.next(Math.sign(rolled)); rolled = 0 } }, { passive: false }); $('.act').addEventListener('pointerdown', (e) => { e.preventDefault(); act() }); $('.pocket').addEventListener('pointerdown', (e) => { e.preventDefault(); hold(!phone?.out) })

  let shown = 'lantern'; const held = () => { const kind = KINDS[play.hand]; if (kind !== shown) $('.act img').src = `${here}hud/art/${shown = kind}.svg` }

  // ---- the page, lifted
  const show = (name) => { piece = name; stage.classList.toggle('one', !!name); for (const b of root.querySelectorAll('.names button')) b.setAttribute('aria-pressed', b.dataset.piece === name); for (const b of spots.children) b.classList.toggle('on', b.dataset.piece === name); write() }
  let written = ''; const file = (kind) => `<a href="${here}hud/hud.${kind}" target="_blank">hud.${kind}</a>`
  const write = () => {
    if (!lifted || !page) return; const rows = (all) => `<pre>${all.map((l) => `<span class="row">${l}</span>`).join('')}</pre>`
    if (!piece) { const own = { ...LOOKS[look], '--size': String(size) }; put(file('css') + rows(rule(sheet, ':root {\n').map((l) => { const n = /^\s*(--[\w-]+)/.exec(l)?.[1]; return css(n in own ? `  ${n}: ${own[n]};` : l) }))); return }
    const [where, start_] = PIECES[piece], e = frame.contentDocument.querySelector(where), text = (shut) => file('html') + rows(html(e, shut).map((l) => l[1])) + file('css') + rows(rule(sheet, start_).map(css))
    // (Without room for all of it, the answers of a message stay shut.)
    const whole = text('svg, .marks'); if (whole === written) return; if (put(whole)) { put(text('svg, .marks, .answers')); written = whole }
  }
  /** Shows the lines; true when they do not fit. */
  const put = (text) => { if (text !== written) lines.innerHTML = written = text; return lines.scrollHeight > lines.clientHeight + 2 }
  const settle = () => { if (!lifted || !page) return; const doc = frame.contentDocument, rem = parseFloat(frame.contentWindow.getComputedStyle(doc.documentElement).fontSize), around = max(2, rem * 0.6 - 7); for (const b of spots.children) { const r = doc.querySelector(b.dataset.piece === 'aim' ? '.aim svg' : PIECES[b.dataset.piece][0]).getBoundingClientRect(), k = b.dataset.piece === 'aim' ? around : 0; b.style.cssText = `left:${r.left - k}px;top:${r.top - k}px;width:${r.width + 2 * k}px;height:${r.height + 2 * k}px` } }
  spots.innerHTML = Object.keys(PIECES).map((k) => `<button type="button" tabindex="-1" data-piece="${k}" aria-label="${t.pieces[k]}"></button>`).join('')
  spots.addEventListener('pointerover', (e) => { const b = e.target.closest('button'); if (b) show(b.dataset.piece) }); spots.addEventListener('click', (e) => { const b = e.target.closest('button'); if (!b) return; show(b.dataset.piece); frame.contentDocument.elementFromPoint(b.offsetLeft + e.offsetX, b.offsetTop + e.offsetY)?.closest('button')?.click() })
  $('.names').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) show(b.dataset.piece === piece ? null : b.dataset.piece) })
  const lift = (on) => {
    if (!play || on === lifted) return; lifted = on; stage.classList.toggle('lifted', on); canvas.tabIndex = on ? -1 : 0; const b = $('.lift'); b.textContent = on ? t.land : t.lift; b.setAttribute('aria-pressed', on); say()
    if (on) { if (mode !== 'alone') into('alone'); settle(); show('aim'); if (phone) phone.owed = true } if (phone && calm) setTimeout(() => { phone.out = on; phone.step(1, play); play.step(0.001); paint() }, 60);
  }
  // The opening: first the game as one plays it, its page flat on it; a moment later the page comes off by itself. Once, and only if no hand decided before.
  let own = false, near = false, soon = 0
  const offer = () => { clearTimeout(soon); if (!own && near && play && !document.hidden) soon = setTimeout(() => { own = true; stage.classList.add('opening'); lift(true); setTimeout(() => stage.classList.remove('opening'), 2600) }, calm ? 0 : 2400) }
  $('.lift').addEventListener('click', () => { own = true; clearTimeout(soon); lift(!lifted) }); $('.go').addEventListener('click', (e) => { lift(false); take(e.pointerType === 'touch') })
  const pick = (all, b) => { for (const o of root.querySelectorAll(all)) o.setAttribute('aria-checked', o === b) }
  $('.looks').addEventListener('click', (e) => { const b = e.target.closest('button'); if (!b) return; look = b.dataset.look; pick('.looks button', b); for (const [n, v] of Object.entries(LOOKS[look])) page.style(n, v); show(null) })
  $('#game-size').addEventListener('input', (e) => { size = +e.target.value; page.style('--size', String(size)); show(null); settle() }); $('.sides').addEventListener('click', (e) => { const b = e.target.closest('button'); if (!b) return; pick('.sides button', b); page.set('side', b.dataset.side); show(null); settle() })

  // ---- time. It stops out of sight; the picture gets coarser by itself when it takes too long
  let tick = 0, count = 0, sum = 0, before = 0, settled = false
  const loop = (now) => {
    id = 0; if (!running()) return; id = requestAnimationFrame(loop); const gap = now - last, dt = min(0.05, gap / 1000); if (mode === 'alone' && gap < 12) return; last = now; if (mode === 'away') { if ((left += dt) > 25) into('alone'); return }
    phone?.step(dt, play); play.step(dt); if (play.again) { play.again = false; play.begin(); play.step(0.001) } picture.draw(play); if (++tick % 6 === 0) { settle(); write(); held(); stage.classList.toggle('ended', !!play.over && mode === 'alone') }
    // (Every 45 pictures: too slow, so a coarser one; and back again when that changed nothing.)
    if (settled || gap > 400) return; sum += gap; if (++count < 45) return; const mean = sum / 45; count = sum = 0
    if (before && mean > before * 0.92) { picture.fine /= 0.8; settled = true; fit() } else if (mean > 24 && picture.fine > 0.5) { before = mean; picture.fine *= 0.8; fit() } else before = 0
  }
  // (With reduced motion the picture stays still until one plays.)
  const running = () => play && picture && seen && !stopped && !document.hidden && (!calm || mode === 'yours')
  const wake = () => { if (page) frame.hidden = false; if (!id && running()) { last = performance.now(); id = requestAnimationFrame(loop) } }, sleep = () => { cancelAnimationFrame(id); id = 0; if (page && !seen) frame.hidden = true }
  /** One picture outside the loop; the first may have to wait for the graphics card. */
  const paint = () => { if (!picture || !play?.eye || id) return; picture.draw(play); if (!picture.set) setTimeout(paint, 60) }
  const fit = () => { if (!picture) return; { const w = stage.clientWidth, h = stage.clientHeight; picture.size(w, h, min(2, devicePixelRatio || 1, Math.sqrt(3.2e6 / (w * h)))) } if (play?.eye) picture.draw(play); settle() }
  /** Long work, a few milliseconds at a time, so that the page never stops; at least sixteen steps each time, for a busy machine. */
  const slowly = (work) => new Promise((done) => { const some = () => { const end = performance.now() + 7; for (let n = 0; n < 16 || performance.now() < end; n++) { const r = work.next(); if (r.done) { done(r.value); return } } setTimeout(some, 1) }; some() })
  let opened = false
  const open = async () => {
    if (opened) return; opened = true; world = await slowly(build())
    try { picture = new Picture(canvas, world) } catch (e) { console.warn('game:', e.message); stage.classList.add('still'); say() }
    while (!frame.contentWindow?.program) await new Promise((r) => { frame.addEventListener('load', r, { once: true }); setTimeout(r, 400) })
    page = frame.contentWindow.program; page.set('until', t.game.until); page.set('task', t.game.task); page.define('answer', (what, n) => { if (what === 'phone') hold(true); else play.answer(what, n) }); page.define('again', () => { if (mode === 'yours') play.begin(); else take() })
    if (picture) slowly(world.lighten()).then(() => { picture.relight(); paint() })
    harbour = site(t.game); play = new Play(world, harbour.over(page), t.game); harbour.play = play; if (picture) { phone = new Phone({ picture, stage, deck: $('.deck'), before: $('.glass'), src: `${here}../pc/harbour/harbour.html?lang=${lang}`, title: t.phone, calm, turn: given }); picture.extras.push(phone); harbour.show(phone.frame) }
    play.step(1 / 60); if (calm || !picture) for (let i = 0; i < STILL; i++) play.step(1 / 30); fit(); paint(); wake()
    sheet = await (await fetch(`${here}hud/hud.css`)).text(); root.dispatchEvent(new CustomEvent('ready')); offer()
  }
  new ResizeObserver(fit).observe(stage); document.addEventListener('visibilitychange', () => { if (document.hidden) sleep(); else wake(); offer() })
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) wake(); else { if (mode === 'yours') into('away'); sleep() } }).observe(stage)
  new IntersectionObserver(([e]) => { near = e.intersectionRatio >= 0.6; offer() }, { threshold: [0, 0.6] }).observe(stage); new IntersectionObserver(([e]) => e.isIntersecting && open(), { rootMargin: '900px' }).observe(stage)
  let walk = ''; const say = () => { $('.hands').innerHTML = lifted ? '' : opened && world && !picture ? t.still : walk + t.hands }, names = (...all) => { walk = all.map((k) => `<kbd>${k}</kbd>`).join('') + ' '; say() }; names(...(lang === 'fr' ? 'ZQSD' : 'WASD')); navigator.keyboard?.getLayoutMap?.().then((m) => names(...['KeyW', 'KeyA', 'KeyS', 'KeyD'].map((k) => m.get(k).toUpperCase())), () => {})
  return { pause() { stopped = true; sleep() }, resume() { stopped = false; wake() }, get test() { return { play, picture, page, world, phone, harbour, into, take, get mode() { return mode } } } }
}

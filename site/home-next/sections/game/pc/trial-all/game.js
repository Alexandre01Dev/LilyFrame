// The section: a small game that plays in the page, and over it our own HUD, a page of its own (hud/hud.html). The button lifts
// that page off the game: one points at a piece to read its lines, and changes its colours, its size and its side while it runs.
import { strings } from './strings.js'
export { strings }

const here = new URL('.', import.meta.url), { min, max, abs, hypot, round } = Math, clamp = (v, a, b) => max(a, min(b, v))
/** How many thirtieths of a second into the game the still picture is taken (still.jpg shows the same instant). */
const STILL = 102
/** The four sets of colours offered; each is a few properties of the page. (Behind white letters the glass is darker, behind dark ones paler.) */
const LOOKS = {
  pond: { '--deep': '#22154B', '--life': '#FF5C50', '--glow': '#FFC24D', '--pond': '#2F6BEA', '--text': '#FFFFFF', '--light': '.6' },
  lotus: { '--deep': '#5A1140', '--life': '#E2558E', '--glow': '#FFE3A6', '--pond': '#B0337A', '--text': '#FFFFFF', '--light': '.6' },
  sky: { '--deep': '#0B4A55', '--life': '#16C1C6', '--glow': '#FFE066', '--pond': '#0E8FA0', '--text': '#FFFFFF', '--light': '.6' },
  paper: { '--deep': '#FCEBCB', '--life': '#FF8A6B', '--glow': '#F0483E', '--pond': '#7CC4F2', '--text': '#2B2838', '--light': '3.5' },
}
/** The pieces: what to look for in the page, which rule of hud.css says most about it, and which one puts it in space. */
const LEFT = '.task, .health {\n', RIGHT = '.map, .news {\n', PIECES = { health: ['.health', '.health .level, .health img {\n', LEFT], task: ['.task', '.task .water {\n', '.glass {\n'], map: ['.map', '.map .ground {\n', RIGHT], bag: ['.bag', '.bag .on {\n', '.near {\n'], news: ['.news', '.glass {\n', RIGHT], aim: ['.aim', '.aim .part {\n', '.far {\n'] }

// The map, solids and lights use the same generator on either path. A
// browser without module workers can still build them in short intervals.
function prepareWorld() {
  if (typeof Worker === 'undefined' || location.protocol === 'file:') return null
  let worker
  try { worker = new Worker(new URL('./world-worker.js', import.meta.url), { type: 'module' }) }
  catch { return null }
  let initial, finish
  const ready = new Promise(done => { initial = done })
  const lit = new Promise(done => { finish = done })
  const stop = () => { clearTimeout(timeout); worker.terminate() }
  const fallback = () => { stop(); initial(null); finish(null) }
  const timeout = setTimeout(fallback, 12000)
  worker.onerror = e => { e.preventDefault(); fallback() }
  worker.onmessageerror = fallback
  worker.onmessage = ({ data }) => {
    if (data instanceof ArrayBuffer) { finish(data); stop() }
    else initial(data)
  }
  return { ready, lit, stop }
}

export function game(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, P = t.panel, narrow = matchMedia('(max-width:934px)').matches, first = { look: 'paper', size: narrow ? 1 : 0.8, clear: 12, bend: narrow ? 10 : 12, swing: 0.65 } // (as hud.css sets them; its page is narrower than this one by two margins, so its 860 pixels are 934 here)
  root.classList.add('game-section')
  root.innerHTML = `<header class="words"><h2>${t.title}</h2><p class="lead">${t.lead}</p></header>
<div class="stage"><div class="deck"><canvas class="picture" tabindex="0" role="application" aria-label="${t.frame}"></canvas></div><canvas class="sheet" hidden></canvas><iframe title="HUD" tabindex="-1" aria-hidden="true" data-src="${here}hud/hud.html"></iframe><div class="spots"></div><iframe class="signs" title="" tabindex="-1" aria-hidden="true" data-src="${here}hud/signs.html"></iframe>
  <button type="button" class="start">${t.play}</button><button type="button" class="act" aria-label="${t.use}"><img alt="" src="${here}hud/art/lantern.svg"></button><button type="button" class="pocket" aria-label="${t.pocket}"><img alt="" src="${here}hud/art/phone.svg"></button><button type="button" class="leave" aria-label="${t.leave}"><svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M3 3L15 15M15 3L3 15"/></svg></button><i class="thumb walk"></i>
  <div class="about"><div class="names" role="group">${Object.keys(PIECES).map((k) => `<button type="button" data-piece="${k}" aria-pressed="false">${t.pieces[k]}</button>`).join('')}</div><div class="lines" aria-live="off"></div>
    <div class="depths">${[['clear', 40, 1], ['bend', 32, 1], ['swing', 2.4, 0.05]].map(([k, most, step]) => `<label>${P[k]}<input type="range" min="0" max="${most}" step="${step}" value="${first[k]}" data-depth="${k}"></label>`).join('')}</div>
    <div class="panel"><span>${P.look}</span><div class="looks" role="radiogroup" aria-label="${P.look}">${Object.entries(LOOKS).map(([k, v]) => `<button type="button" role="radio" aria-checked="${k === first.look}" aria-label="${P.looks[k]}" data-look="${k}">${['--deep', '--life', '--glow'].map((n) => `<i style="background:${v[n]}"></i>`).join('')}</button>`).join('')}</div>
    <label for="game-size">${P.size}</label><input id="game-size" type="range" min="0.75" max="1.45" step="0.05" value="${first.size}"><span>${P.side}</span><div class="sides" role="radiogroup" aria-label="${P.side}"><button type="button" role="radio" aria-checked="false" data-side="left">${P.left}</button><button type="button" role="radio" aria-checked="true" data-side="right">${P.right}</button></div></div></div>
</div>
<div class="foot"><button type="button" class="go">${t.play}</button><button type="button" class="lift" aria-pressed="false">${t.lift}</button><span class="hands"></span></div>
<p class="state">${t.state} ${t.yours}</p>`
  const $ = (s) => root.querySelector(s), stage = $('.stage'), canvas = $('.picture'), frame = $('iframe'), start = $('.start'), spots = $('.spots'), lines = $('.lines')
  let KINDS, html, rule, css
  let phone, world, picture, play, page, desk, marsh, visor, signs, sheet = '', id = 0, last = 0, seen = false, stopped = false, lifted = false, piece = null, left = 0; const now = { ...first }

  // ---- who plays: 'alone' (the game by itself), 'yours', or 'away' (the pointer was given back: everything waits)
  let mode = 'alone'
  const into = (m) => {
    if (phone && m !== 'alone') phone.out = false; mode = m; if (m !== 'yours') desk?.leave(true); stage.classList.toggle('playing', m === 'yours'); play.alone = m === 'alone'; play.keys.clear(); play.stick = [0, 0]; left = 0; start.textContent = m === 'away' ? t.goOn : t.play
    if (m === 'yours') play.heading = play.turn; if (m !== 'yours' && document.pointerLockElement === canvas) document.exitPointerLock(); wake()
  }
  // (Before the old computer the pointer is its page's; standing up gives it back to the game.)
  const sat = (on) => { if (on) hold(false); stage.classList.toggle('seated', on); page.set('seat', on ? t.game.aim.rise : null); if (mode !== 'yours') return; if (on) { if (document.pointerLockElement === canvas) document.exitPointerLock() } else { canvas.focus({ preventScroll: true }); if (!stage.classList.contains('touch')) lock() } }
  // (While the phone is out the pointer is its page's. The keys still walk, and one drags beside it to turn the head.)
  let asked = false; const lock = () => { if (asked || document.pointerLockElement === canvas) return; asked = true; const end = () => { asked = false }; let p; try { p = canvas.requestPointerLock() } catch {} if (p?.then) p.then(end, end); else setTimeout(end, 200) } // (asked for twice, a browser says that the pointer is lost)
  const hold = (on) => { if (phone) phone.out = on && !play.over }
  const given = (out) => { if (mode !== 'yours' || stage.classList.contains('touch')) return; if (!out) { canvas.focus({ preventScroll: true }); setTimeout(() => { if (mode === 'yours' && !phone.out && !desk?.on) lock() }) } else if (document.pointerLockElement === canvas) document.exitPointerLock() }
  const take = (touch) => { if (!play || !picture) return; own = true; clearTimeout(soon); const again = mode === 'alone'; stage.classList.toggle('touch', !!touch); signs.keys = !touch; into('yours'); if (again) play.begin(); canvas.focus({ preventScroll: true }); if (!touch) lock() }
  start.addEventListener('click', (e) => take(e.pointerType === 'touch')); $('.leave').addEventListener('click', () => { if (phone?.out) hold(false); else into('away') }); document.addEventListener('pointerlockchange', () => { if (document.pointerLockElement !== canvas && mode === 'yours' && !stage.classList.contains('touch') && !dragging && !phone?.out && !desk?.on) into('away') })

  // ---- the hands: keys by their place on the keyboard, so that WASD is ZQSD on a French one
  const USED = new Set(['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'ShiftLeft', 'ShiftRight', 'Space', 'KeyE', 'KeyF', 'KeyG', 'KeyT', 'Enter', 'Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5'])
  const down = (e) => {
    if (mode !== 'yours') return; if (desk?.on && !/^Key[FG]$/.test(e.code)) { if (/^(Escape|KeyE|KeyS|ArrowDown)$/.test(e.code)) { e.preventDefault(); if (!e.repeat) desk.leave() } return } if (e.code === 'Escape') { if (phone?.out) hold(false); else into('away'); return } if (!USED.has(e.code) || e.metaKey || e.ctrlKey || e.altKey) return; e.preventDefault(); play.keys.add(e.code); if (e.repeat) return
    if (e.code === 'Space') play.jump(); if (e.code === 'KeyE' || e.code === 'Enter') act(); if (e.code === 'KeyF') page.call('pick', 0); if (e.code === 'KeyG') page.call('pick', 1); if (e.code === 'KeyT') hold(!phone?.out); if (e.code.startsWith('Digit')) { hold(false); play.take(+e.code[5] - 1) }
  }
  const up = (e) => play?.keys.delete(e.code), act = () => { if (phone?.out) { hold(false); if (!play.aim()) return } if (play.over && play.over.t > 1.2) play.begin(); else play.act() }
  addEventListener('keydown', down); addEventListener('keyup', up); addEventListener('blur', () => play?.keys.clear())
  canvas.addEventListener('keydown', (e) => { if (mode !== 'yours' && (e.code === 'Enter' || e.code === 'Space')) { e.preventDefault(); e.stopPropagation(); take() } })
  /** What the page has under a point of the picture, as a game asks it: the click is the page's there, the game's elsewhere. */
  const under = (x, y) => { const e = visor.under(x, y), b = e?.closest('button'), li = e?.closest('.bag li'); if (b) { b.click(); return true } if (li) { hold(false); play.take([...li.parentNode.children].indexOf(li)); return true } return false }
  const turn = (dx, dy, k) => { play.heading += dx * k; play.look = clamp(play.look - dy * k, -1.2, 1.2) }, thumbs = new Map(); let dragging = null
  canvas.addEventListener('pointerdown', (e) => {
    if (lifted || !play) return; const touch = e.pointerType === 'touch', r = canvas.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top
    if (mode !== 'yours') { if (!touch) { e.preventDefault(); take() } return }
    if (document.pointerLockElement === canvas) { if (e.button === 0) act(); else if (e.button === 2) play.next(1); return } if (under(x, y) || (desk?.on && !touch)) return; canvas.setPointerCapture(e.pointerId)
    if (touch) { const walk = x < r.width * 0.45 && ![...thumbs.values()].some((v) => v.walk); thumbs.set(e.pointerId, { walk, x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY, at: e.timeStamp }); if (walk) { const w = $('.walk'); w.style.cssText = `left:${x}px;top:${y}px`; w.classList.add('here') } } else { dragging = { x: e.clientX, y: e.clientY, far: 0 }; if (!phone?.out) lock() }
  })
  canvas.addEventListener('pointermove', (e) => {
    if (mode !== 'yours') return; if (document.pointerLockElement === canvas) { turn(e.movementX, e.movementY, 0.0024); return } const v = thumbs.get(e.pointerId) || (dragging && e.pointerType !== 'touch' ? dragging : null); if (!v) return
    if (v.walk) { const dx = e.clientX - v.x0, dy = e.clientY - v.y0, l = max(1, hypot(dx, dy) / 46); play.stick = [dx / l / 46, dy / l / 46]; $('.walk').style.setProperty('--x', `${dx / l}px`); $('.walk').style.setProperty('--y', `${dy / l}px`) } else { turn(e.clientX - v.x, e.clientY - v.y, v === dragging ? 0.0042 : 0.0062); v.far = (v.far || 0) + abs(e.clientX - v.x) + abs(e.clientY - v.y) } v.x = e.clientX; v.y = e.clientY
  })
  const tap = (e) => { if (!phone?.out) { act(); return } const r = canvas.getBoundingClientRect(); if (!phone.holds(e.clientX - r.left, e.clientY - r.top)) hold(false) }
  const lets = (e) => { const v = thumbs.get(e.pointerId); if (v) { thumbs.delete(e.pointerId); if (v.walk) { play.stick = [0, 0]; $('.walk').classList.remove('here') } else if ((v.far || 0) < 12 && e.timeStamp - v.at < 260) tap(e) } else if (dragging) { if (dragging.far < 6) tap(e); dragging = null } }; canvas.addEventListener('pointerup', lets); canvas.addEventListener('pointercancel', lets); canvas.addEventListener('contextmenu', (e) => { if (mode === 'yours') e.preventDefault() })
  let rolled = 0; canvas.addEventListener('wheel', (e) => { if (mode !== 'yours') return; e.preventDefault(); if (desk?.on) return; if (phone?.out) { phone.scroll(e.deltaY); return } rolled += e.deltaMode ? e.deltaY * 30 : e.deltaY; if (abs(rolled) >= 40) { play.next(Math.sign(rolled)); rolled = 0 } }, { passive: false }); $('.act').addEventListener('pointerdown', (e) => { e.preventDefault(); act() }); $('.pocket').addEventListener('pointerdown', (e) => { e.preventDefault(); hold(!phone?.out) })

  let shown = 'lantern'; const held = () => { const kind = KINDS[play.hand]; if (kind !== shown) $('.act img').src = `${here}hud/art/${shown = kind}.svg` }

  // ---- the page, lifted
  /** Where nothing else runs (reduced motion), the page still has to follow the sheets as they come apart. */
  let still = 0, after = 0; const follow = () => { cancelAnimationFrame(after); if (id || !visor) return; const moved = visor.pose(); visor.draw(play?.head.join()); settle(); if (moved || (picture && visor.moved())) paint(); if (moved || performance.now() < still) after = requestAnimationFrame(follow) }
  const show = (name) => { piece = name; stage.classList.toggle('one', !!name); for (const b of root.querySelectorAll('.names button')) b.setAttribute('aria-pressed', b.dataset.piece === name); for (const b of spots.children) b.classList.toggle('on', b.dataset.piece === name); write() }
  let written = '', said = ''; const file = (name) => `<a href="${here}hud/${name}" target="_blank">${name}</a>`, mirrored = { [LEFT]: '[data-side=left] :is(.task, .health) {\n', [RIGHT]: '[data-side=left] :is(.map, .news) {\n' }
  /** What the page's properties are now, as one would write them. With no transparency there is no glass either, and its rim goes. */
  const values = () => ({ ...LOOKS[now.look], '--size': String(now.size), '--clear': `${now.clear}%`, '--rim': `${+min(0.3, now.clear * 0.05).toFixed(2)}rem`.replace(/^0\./, '.'), '--bend': `${now.bend}deg`, '--swing': `${now.swing}deg` })
  /** The page has other lines: all its places are looked for again. */
  const anew = () => { visor.key = ''; if (id) settle(); else follow() }
  let worn = null; const dress = () => { const all = values(); for (const n in all) if (all[n] !== worn[n]) { page.style(n, all[n]); signs.style(n, all[n]) } worn = all; show(null); anew() }; worn = values()
  const write = () => {
    if (!lifted || !page) return; const rows = (all) => `<pre>${all.map((l) => `<span class="row">${l}</span>`).join('')}</pre>`
    if (!piece) { const own = values(); put(file('hud.css') + rows(rule(sheet, ':root {\n').map((l) => { const n = /^\s*(--[\w-]+)/.exec(l)?.[1]; return css(n in own ? `  ${n}: ${own[n]};` : l) }))); return }
    // The piece's own lines, then what draws it, then what puts it in space. For the aim, the sign in the world too: that is where its words are.
    const [where, own, space] = PIECES[piece], e = frame.contentDocument.querySelector(where), part = (name, e, shut) => file(name) + rows(html(e, shut).map((l) => l[1])), sign = piece === 'aim' && signs?.page?.querySelector('.sign')
    const there = rule(sheet, frame.contentDocument.documentElement.dataset.side === 'left' && mirrored[space] || space), text = (shut, rules) => part('hud.html', e, shut) + (sign ? part('signs.html', sign, 'svg') : '') + file('hud.css') + rules.map((r) => rows(r.map(css))).join('')
    // (Without room for all of it: the answers of a message stay shut, then one of the two rules goes.)
    const both = [rule(sheet, own), there], whole = text('svg, .marks', both); if (whole === said) return; said = whole; if (put(whole) && put(text('svg, .marks, .answers', both))) put(text('svg, .marks, .answers', [both[piece === 'aim' ? 0 : 1]]))
  }
  /** Shows the lines; true when they do not fit. */
  const put = (text) => { if (text !== written) lines.innerHTML = written = text; if (!piece) said = ''; return lines.scrollHeight > lines.clientHeight + 2 }
  /** Over each piece, a place to point at, bent and turned as the piece is. `one`: only the piece that is shown, which must not be left behind. */
  const settle = (one) => { if (!lifted || !visor?.main) return; for (const b of spots.children) if (!one || b.dataset.piece === piece) visor.cover(b, frame.contentDocument.querySelector(PIECES[b.dataset.piece][0]), b.dataset.piece === 'aim' ? 12 : 0) }
  spots.innerHTML = Object.keys(PIECES).map((k) => `<button type="button" tabindex="-1" data-piece="${k}" aria-label="${t.pieces[k]}"></button>`).join('')
  spots.addEventListener('pointerover', (e) => { const b = e.target.closest('button'); if (b) show(b.dataset.piece) }); spots.addEventListener('click', (e) => { const b = e.target.closest('button'); if (!b) return; show(b.dataset.piece); const r = stage.getBoundingClientRect(); visor.under(e.clientX - r.left, e.clientY - r.top)?.closest('button')?.click() })
  $('.names').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) show(b.dataset.piece === piece ? null : b.dataset.piece) })
  const lift = (on) => {
    if (!play || on === lifted) return; lifted = on; stage.classList.toggle('lifted', on); canvas.tabIndex = on ? -1 : 0; const b = $('.lift'); b.textContent = on ? t.land : t.lift; b.setAttribute('aria-pressed', on); say()
    if (on) { if (mode !== 'alone') into('alone'); show('aim'); if (phone) phone.owed = true } if (phone && calm) setTimeout(() => { phone.out = on; phone.step(1, play); play.step(0.001); paint() }, 60); still = performance.now() + 2600; if (!id) follow()
  }
  // The opening: first the game as one plays it, its page flat on it; a moment later the page comes off by itself. Once, and only if no hand decided before.
  let own = false, near = false, soon = 0
  const offer = () => { clearTimeout(soon); if (!own && near && play && !document.hidden) soon = setTimeout(() => { own = true; stage.classList.add('opening'); lift(true); setTimeout(() => stage.classList.remove('opening'), 2600) }, calm ? 0 : 2400) }
  $('.lift').addEventListener('click', () => { own = true; clearTimeout(soon); lift(!lifted) }); $('.go').addEventListener('click', (e) => { lift(false); take(e.pointerType === 'touch') })
  const pick = (all, b) => { for (const o of root.querySelectorAll(all)) o.setAttribute('aria-checked', o === b) }
  $('.looks').addEventListener('click', (e) => { const b = e.target.closest('button'); if (!b) return; now.look = b.dataset.look; pick('.looks button', b); dress() })
  $('#game-size').addEventListener('input', (e) => { now.size = +e.target.value; dress() }); $('.sides').addEventListener('click', (e) => { const b = e.target.closest('button'); if (!b) return; pick('.sides button', b); page.set('side', b.dataset.side); show(null); anew() })
  // (One moves the slider of the movement: the page gets a push, so that one sees at once what it does.)
  $('.depths').addEventListener('input', (e) => { const k = e.target.dataset.depth; now[k] = +e.target.value; dress(); if (k === 'swing' && !calm) play.hang.turn.pace += play.hang.turn.pace < 0 ? -9 : 9 })

  // ---- time. It stops out of sight; the picture gets coarser by itself when it takes too long
  let tick = 0, count = 0, sum = 0, before = 0, settled = false
  const loop = (at) => {
    id = 0; if (!running()) return; id = requestAnimationFrame(loop); const moved = visor.pose(); visor.draw(play?.head.join()); const gap = at - last, dt = min(0.05, gap / 1000); if (mode === 'alone' && gap < 12 && !moved) return; last = at; if (mode === 'away') { play.weigh(dt, true); play.share(); if (visor.moved()) shoot(); if ((left += dt) > 25) into('alone'); return }
    desk?.step(dt, play); phone?.step(dt, play); play.step(dt); if (play.again) { play.again = false; play.begin(); play.step(0.001) } signs.step(dt, play); shoot(); settle(true); if (++tick % 6 === 0) { settle(); write(); held(); stage.classList.toggle('ended', !!play.over && mode === 'alone') }
    // (Every 45 pictures: too slow, so a coarser one; and back again when that changed nothing.)
    if (settled || gap > 400) return; sum += gap; if (++count < 45) return; const mean = sum / 45; count = sum = 0
    if (before && mean > before * 0.92) { picture.fine /= 0.8; settled = true; fit() } else if (mean > 24 && picture.fine > 0.5) { before = mean; picture.fine *= 0.8; fit() } else before = 0
  }
  // (With reduced motion the picture stays still until one plays.)
  const running = () => play && picture && !picture.lost && seen && !stopped && !document.hidden && (!calm || mode === 'yours')
  const wake = () => { if (page) frame.hidden = !seen && !close; if (!id && running()) { last = performance.now(); id = requestAnimationFrame(loop) } }, sleep = () => { cancelAnimationFrame(id); id = 0; if (page && !seen && !close) frame.hidden = true }
  /** One picture of the game, with the glass under the pieces of the page, where they are at this moment. */
  const shoot = () => picture.draw(desk ? desk.view(play) : play, now.clear && !(phone?.out && stage.classList.contains('touch')) ? visor.panes() : [])
  /** One picture outside the loop; the first may have to wait for the graphics card. */
  const paint = () => { if (parked || !picture || !play?.eye || id) return; shoot(); if (!picture.set) setTimeout(paint, 60) }
  const fit = () => { if (parked) return; if (visor?.main) { visor.fit(); visor.pose(); visor.draw(play?.head.join()) } said = ''; if (!picture) return; { const w = stage.clientWidth, h = stage.clientHeight; picture.size(w, h, min(2, devicePixelRatio || 1, Math.sqrt((document.documentElement.dataset.level === "high" ? 3.2e6 : 8e5) / (w * h)))) } if (play?.eye) shoot(); settle() }
  /** Long work, a few milliseconds at a time, so that the page never stops; at least sixteen steps each time, for a busy machine. */
  const slowly = (work) => new Promise((done) => { const some = () => { const end = performance.now() + 7; for (let n = 0; n < 16 || performance.now() < end; n++) { const r = work.next(); if (r.done) { done(r.value); return } } setTimeout(some, 1) }; some() })
  let opened = false, onGameReady = null
  {
    stage.classList.add('waiting')
    const prepare = e => {
      if (play && !stage.classList.contains('waiting')) return
      e.stopImmediatePropagation()
      if (onGameReady) return
      own = true
      const liftPage = e.currentTarget.matches('.lift'), touch = e.pointerType === 'touch'
      root.setAttribute('aria-busy', 'true')
      onGameReady = () => {
        root.removeAttribute('aria-busy')
        if (liftPage) lift(true)
        else if (seen) take(touch)
      }
      open()
    }
    canvas.addEventListener('pointerdown', e => { if (!play && e.pointerType !== 'touch') prepare(e) }, true)
    for (const button of [start, $('.go'), $('.lift')]) button.addEventListener('click', prepare, true)
    canvas.addEventListener('keydown', e => { if (!play && ['Enter','Space'].includes(e.code)) { e.preventDefault(); start.click() } })
  }
  canvas.addEventListener('webglcontextlost', () => { sleep(); stage.classList.add('still') })
  // Picture rebuilds its buffers in its own restoration handler before we ask for a frame.
  canvas.addEventListener('webglcontextrestored', () => requestAnimationFrame(() => { stage.classList.remove('still'); fit(); wake() }))
  const open = async () => {
    if (opened) return
    opened = true
    const preparing = pending ?? prepareWorld()
    pending = null
    // Put the actual objective on the overlay as soon as its document is
    // ready. This does not start the clock or wait for the renderer.
    const labels = () => {
      const hud = frame.contentWindow?.program
      hud?.set('until', t.game.until); hud?.set('task', t.game.task)
    }
    frame.addEventListener('load', labels, { once: true })
    for (const pane of [frame, $('.signs')]) pane.src = pane.dataset.src
    // The poster needs neither the game engine nor three more device screens.
    const modules = await Promise.all([
        import('./world.js'),
        import('./picture.js'),
        import('./play.js'),
        import('./visor.js'),
        import('./signs.js'),
        import('./lines.js'),
        import('./phone.js'),
        import('./laptop.js'),
        import('./marsh/site.js'),
        import('./screen.js'),
        import('./computer.js')
    ]).catch(error => {
      preparing?.stop(); opened = false; onGameReady = null
      root.removeAttribute('aria-busy')
      $('.hands').textContent = lang === 'fr' ? 'Chargement interrompu. Réessayez.' : 'Loading interrupted. Try again.'
      console.warn('game:', error)
    })
    if (!modules) return
    const [{ build, heightOf }, { Picture }, { Play, KINDS: kinds }, { Visor }, { Signs, things }, lines, { Phone }, { LAPTOP, several, shining }, { site }, { Screen }, { SCREEN, caps }] = modules
    KINDS = kinds
    ;({ html, rule, css } = lines)
    const prepared = await preparing?.ready
    if (prepared) { world = prepared; world.high = heightOf(world.top) }
    else world = await slowly(build({ things }))
    try { picture = new Picture(canvas, world) } catch (e) { console.warn('game:', e.message); stage.classList.add('still'); $('.go').disabled = true; say() }
    while (!frame.contentWindow?.program || frame.contentDocument.readyState === 'loading') await new Promise((r) => { frame.addEventListener('load', r, { once: true }); setTimeout(r, 400) }) // (the whole HUD, not only its first script)
    page = frame.contentWindow.program; visor = new Visor(stage, $('.deck'), frame, $('.sheet')); visor.open(); new MutationObserver(() => { if (!id) { still = performance.now() + 600; follow() } }).observe(frame.contentDocument.querySelector('.news'), { childList: true, subtree: true, attributeFilter: ['class'] }); labels(); page.define('answer', (what, n) => { if (what === 'phone') hold(true); else play.answer(what, n) }); page.define('leave', () => desk.leave()); page.define('again', () => { if (mode === 'yours') play.begin(); else take() })
    if (picture) {
      const illuminate = async () => {
        if (prepared) {
          const lit = await preparing.lit
          if (lit) world.mesh.data = lit
          else {
            // A worker can also fail after the first message.
            const copy = await slowly(build({ things }))
            await slowly(copy.lighten())
            world.mesh.data = copy.mesh.data
          }
        } else await slowly(world.lighten())
        if (!picture.lost) { picture.relight(); paint() }
      }
      illuminate()
    } else preparing?.stop()
    signs = new Signs($('.signs'), t.game.aim.lamp, calm); picture?.extras.push(signs); marsh = site(t.game); play = new Play(world, marsh.over(page), t.game); marsh.play = play
    if (picture) { desk = new Screen({ ...SCREEN, picture, canvas, src: `${here}marsh/marsh.html?lang=${lang}`, title: t.computer, letters: caps(lang), calm, turn: sat, again: () => paint(), over: under }); picture.extras.push(desk); play.wants.push((p) => desk.wants(p)); marsh.show(desk.frame)
      const lid = shining(new Screen({ ...LAPTOP, picture, canvas, src: `${here}marsh/marsh.html?lang=${lang}`, title: t.laptop, calm, turn: sat, again: () => paint(), over: under })); picture.extras.push(lid); marsh.show(lid.frame); desk = several(desk, lid)
    }
    play.calm = calm; if (picture) { phone = new Phone({ picture, stage, deck: $('.deck'), src: `${here}marsh/marsh.html?lang=${lang}`, title: t.phone, calm, turn: given }); picture.extras.push(phone); marsh.show(phone.frame) }
    play.step(1 / 60); if (calm || !picture) for (let i = 0; i < STILL; i++) play.step(1 / 30); fit(); paint(); wake()
    signs.ready().then(() => { $('.signs').contentDocument.querySelectorAll('.flag').forEach((flag,i) => { flag.textContent = t.game.names[world.lamps[i].who] }); signs.old = true; if (id) return; signs.step(1, play); signs.step(1, play); paint() }) // (where nothing runs, the words of the world come a little later, by themselves)
    sheet = await (await fetch(`${here}hud/hud.css`)).text(); stage.classList.remove('waiting'); root.dispatchEvent(new CustomEvent('ready')); buffers(); onGameReady?.(); offer()
  }
  new ResizeObserver(fit).observe(stage); document.addEventListener('visibilitychange', () => { if (document.hidden) sleep(); else wake(); offer() })
  // (A busy browser may tell "out" and "in" in one call: the last one counts.)
  // The page starts at "still" while the GPU check is pending, even on a fast
  // machine. Only an explicit still preview or a motion preference suppresses
  // the introduction. Light mode already caps the size of the drawing buffer.
  const fixed = new URLSearchParams(location.search).get('level') === 'still'
  // Start the world and its HTML overlays before any part enters the
  // viewport. Only the animation and the timed lift depend on visibility.
  const preview = () => {
    if (!opened && !document.hidden && close && !calm && !fixed && (seen || scrollY > 0)) open()
  }
  // A long way from the stage, retain the world, controls, shaders and
  // HUD state. Only the resolution-dependent scratch buffers can go.
  // The worker can prepare the landscape as the pond appears. Delay
  // allocating the game canvas until a reader actually approaches it.
  let pending = !calm && !fixed && !document.hidden && !navigator.connection?.saveData ? prepareWorld() : null
  // The reader can stay on the hero indefinitely. A downwards scroll
  // inside the preparation margin starts the graphics context immediately.
  if (!calm && !fixed) {
    const approach = () => {
      if (scrollY <= 0) return
      removeEventListener('scroll', approach)
      preview()
    }
    addEventListener('scroll', approach, { passive: true })
  }
  let close = false, parked = false, release
  function buffers() {
    clearTimeout(release)
    if (close || seen) {
      if (parked) { parked = false; frame.hidden = false; fit(); paint() }
      return
    }
    if (!play || !picture || parked) return
    release = setTimeout(() => {
      if (close || seen || id || picture.lost) return
      parked = true
      picture.size(1, 1, 1)
      visor.sheet.width = visor.sheet.height = 1
    }, 750)
  }
  const scout = new IntersectionObserver(entries => {
    close = entries.at(-1).isIntersecting
    if (page) frame.hidden = !close && !seen
    buffers(); preview()
  }, { rootMargin: '3040px 0px' })
  scout.observe(stage)
  new IntersectionObserver(events => {
    const e = events.at(-1)
    seen = e.isIntersecting
    buffers()
    near = seen && e.intersectionRect.height >= Math.min(e.boundingClientRect.height, innerHeight) * .6
    if (seen) { wake(); preview() }
    else { if (mode === 'yours') into('away'); sleep() }
    offer()
  }, { threshold: [0, .25, .4, .5, .6, .75] }).observe(stage)
  document.addEventListener('visibilitychange', preview)
  let walk = ''; const say = () => { $('.hands').innerHTML = lifted ? '' : opened && world && !picture ? t.still : walk + t.hands }, names = (...all) => { walk = all.map((k) => `<kbd>${k}</kbd>`).join('') + ' '; say() }; names(...(lang === 'fr' ? 'ZQSD' : 'WASD')); navigator.keyboard?.getLayoutMap?.().then((m) => names(...['KeyW', 'KeyA', 'KeyS', 'KeyD'].map((k) => m.get(k).toUpperCase())), () => {})
  return { pause() { stopped = true; sleep() }, resume() { stopped = false; wake() }, get test() { return { play, picture, page, world, phone, desk, marsh, visor, signs, shoot, into, take, get mode() { return mode } } } }
}

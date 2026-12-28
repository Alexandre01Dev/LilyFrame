// The game, for whoever plays it: the same world in the same window, and the adventure's own interface over it. The rules (home/sections/game,
// play.js) know nothing of this page: they set values and call functions, as any game would. What the page can do is in `sees` and `calls`.
import { Play, KINDS } from '../../home/sections/game/pc/frogs/play.js'
import { strings } from '../../home/sections/game/pc/frogs/strings.js'
import { LAMPS, WATER } from './world.js'
import { huds } from './huds.js'
import { clamp, mix, soft, swing } from './flights.js'
// (whole and between quotes, for tools/publish.mjs, which follows the files that a page names)
const PART = '../../home/sections/game/pc/frogs/hud/art/${n}.svg'
const ROOT = document.documentElement.dataset.root ?? '../../', art = n => `<img src="${PART.replace('../../', ROOT).replace('${n}', n)}" alt="">`
const { sin, PI, abs, hypot, min, max } = Math, FACE = { lamp: 'lamp', water: 'wave', wisp: 'wisp' }, ARROWS = ['ArrowUp', 'ArrowLeft', 'ArrowDown', 'ArrowRight'], WALK = { KeyW: 0, KeyA: 1, KeyS: 2, KeyD: 3 }
/** How long the camera takes to come into the player's eyes, in seconds. */
const COME = 1.9

/** The lily pads on their way from where they were to where they are. */
export const drift = (was, now, k) => now.map((p, i) => was[i] ? { ...p, x: mix(was[i].x, p.x, k), z: mix(was[i].z, p.z, k), turn: swing(was[i].turn, p.turn, k) } : p)

/** `page`: the pane that the interface lies on. `rig`: the window. `leave()`: asked when one goes. */
export function yours({ world, t, lang, calm, page, canvas, rig, leave }) {
  const words = strings[lang].game, hud = huds.adventure({ ...t, names: LAMPS.map(l => words.names[l.who]) }), e = hud.e; e.classList.add('yours')
  e.querySelector('.task p').insertAdjacentHTML('afterend', `<p class="tide">${words.until} <b></b></p>`)
  e.insertAdjacentHTML('beforeend', `<button type="button" class="prompt" hidden><kbd>E</kbd><span></span></button><ul class="caps" aria-hidden="true">${['M10 4v12M5 9l5-5 5 5', 'M16 10H4M9 5l-5 5 5 5', 'M10 16V4M5 11l5 5 5-5', 'M4 10h12M11 5l5 5-5 5'].map(d => `<li><svg viewBox="0 0 20 20"><path d="${d}"/></svg></li>`).join('')}</ul><i class="thumb"></i><button type="button" class="leave"><svg viewBox="0 0 18 18" aria-hidden="true"><path d="M4 4l10 10M14 4L4 14"/></svg><span>${t.leave}</span></button><ol class="letters" aria-live="polite"></ol><section class="result" hidden><h2></h2><p></p><div></div><button type="button" class="button main"></button></section>`); page.append(e)
  const $ = s => e.querySelector(s), items = [...e.querySelectorAll('.bag li')], caps = [...e.querySelectorAll('.caps li')], prompt = $('.prompt'), letters = $('.letters'), result = $('.result'), thumb = $('.thumb'), tide = $('.tide b')
  let play = null, on = false, way = 1, from = null, walked = 0, count = 0, shut = 0, thin = false, last = null

  // ---- what the game tells the page, and what it asks of it
  const sees = {
    hand: n => items.forEach((li, i) => li.classList.toggle('held', i === n)),
    left: s => { tide.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; $('.task').classList.toggle('soon', s <= 30) },
    aim: a => { prompt.hidden = !a; if (a) { prompt.lastElementChild.textContent = a.text; prompt.style.setProperty('--part', a.part) } },
    over: end => { result.hidden = !end; e.classList.toggle('ended', !!end); if (!end) return; $('.result h2').textContent = end.title; $('.result p').textContent = end.text; $('.result div').innerHTML = end.friends.map(art).join(''); $('.result button').textContent = end.again },
  }
  const gone = li => { if (li.classList.contains('gone')) return; li.classList.add('gone'); setTimeout(() => li.remove(), 320) }, asks = () => [...letters.children].find(li => li.matches('.asks:not(.gone)'))
  const chart = (s, n = -2) => { hud.chart(true); clearTimeout(shut); shut = setTimeout(() => hud.chart(false), s * 1000); hud.call(n) }
  const calls = {
    notify({ kind, id, title, text, who, what, answers }) {
      const li = document.createElement('li'); li.className = kind; li.innerHTML = `${art(who || what || FACE[kind])}<div><b></b><p></p></div>`; li.querySelector('b').textContent = title; li.querySelector('p').textContent = text
      if (answers) { li.classList.add('asks'); const row = document.createElement('div'); row.className = 'answers'; answers.forEach((a, n) => { const b = document.createElement('button'); b.type = 'button'; b.innerHTML = `<span></span><kbd>${'FG'[n]}</kbd>`; b.firstChild.textContent = a; b.addEventListener('click', () => { gone(li); play.answer(id, n); back() }); row.append(b) }); li.append(row) }
      letters.prepend(li); [...letters.children].filter(l => !l.matches('.gone')).slice(thin ? 1 : 2).forEach(gone)
      // (one that the pointer is on stays to be read)
      const end = () => li.matches(':hover') ? setTimeout(end, 900) : gone(li); setTimeout(end, answers ? 14000 : 5200)
    },
    pick: n => asks()?.querySelectorAll('button')[n]?.click(), hurt() { page.classList.add('low'); setTimeout(() => page.classList.remove('low'), 420) }, seek: n => chart(5, n), clear: () => letters.replaceChildren(),
    blink() { if (!calm) canvas.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 700, easing: 'ease-out' }) },
  }
  const told = { set: (k, v) => sees[k]?.(v), call: (k, ...all) => calls[k]?.(...all) }, back = () => { if (on) canvas.focus({ preventScroll: true }) }, again = () => { play.begin(); play.step(1 / 60); back() }
  const act = () => { if (way < 1) return; if (play.over) { if (play.over.t > 1.2) again() } else play.act() }
  prompt.addEventListener('click', () => { act(); back() }); $('.leave').addEventListener('click', () => leave()); $('.result button').addEventListener('click', again)
  items.forEach((li, i) => li.addEventListener('click', () => { if (!on) return; if (play.bag[KINDS[i]]) play.take(i); back() })); $('.compass').addEventListener('pointerup', ev => { if (on && ev.pointerType === 'touch') hud.chart(!hud.open) })
  // (a second finger, while the first one walks: browsers make no click of it)
  e.addEventListener('pointerup', ev => { if (on && !ev.isPrimary) ev.target.closest('button,.bag li')?.click() })
  e.querySelectorAll('.task li').forEach((li, i) => li.addEventListener('pointerenter', () => { if (on) chart(2.4, i) }))

  // ---- the hands: arrows or the four letters to walk, the mouse held to look around, a click or E to act. On a phone, the left thumb walks and the right one looks
  addEventListener('keydown', ev => {
    const a = document.activeElement; if (on && ev.metaKey) still(); if (!on || ev.metaKey || ev.ctrlKey || ev.altKey || (a && a !== document.body && !rig.contains(a))) return
    if (ev.code === 'Escape') { ev.preventDefault(); return leave() } if (a?.matches?.('button') && /^(Enter|Space)$/.test(ev.code)) return
    const { code } = ev; if (!/^(Arrow\w+|Space|Enter|Shift\w+|Key[WASDEFGM]|Digit[1-5])$/.test(code)) return; ev.preventDefault(); play.keys.add(code); caps[code in WALK ? WALK[code] : ARROWS.indexOf(code)]?.classList.add('down'); if (ev.repeat) return
    if (code === 'Space') { if (way === 1) play.jump() } else if (code === 'KeyE' || code === 'Enter') act(); else if (code === 'KeyF') calls.pick(0); else if (code === 'KeyG') calls.pick(1); else if (code === 'KeyM') hud.chart(!hud.open); else if (code.startsWith('Digit')) { const i = +code[5] - 1; if (play.bag[KINDS[i]]) play.take(i) }
  })
  // (a key that goes up while Cmd is down, or in another window, is never heard)
  const still = () => { play?.keys.clear(); caps.forEach(c => c.classList.remove('down')) }
  addEventListener('keyup', ev => { if (ev.key === 'Meta') still(); play?.keys.delete(ev.code); caps[ev.code in WALK ? WALK[ev.code] : ARROWS.indexOf(ev.code)]?.classList.remove('down') }); addEventListener('blur', still)
  const fingers = new Map
  canvas.addEventListener('pointerdown', ev => {
    if (!on || ev.button) return; ev.preventDefault(); back(); canvas.setPointerCapture(ev.pointerId); const touch = ev.pointerType === 'touch', r = canvas.getBoundingClientRect(), walk = touch && ev.clientX - r.left < r.width * .45 && ![...fingers.values()].some(f => f.walk)
    fingers.set(ev.pointerId, { walk, touch, x: ev.clientX, y: ev.clientY, x0: ev.clientX, y0: ev.clientY, far: 0, at: ev.timeStamp }); e.classList.toggle('by-thumb', touch)
    if (walk) { const k = r.width / rig.offsetWidth; thumb.style.left = (ev.clientX - r.left) / k + 'px'; thumb.style.top = (ev.clientY - r.top) / k + 'px'; thumb.classList.add('here') }
  })
  canvas.addEventListener('pointermove', ev => {
    const f = fingers.get(ev.pointerId); if (!f || !on) return; const dx = ev.clientX - f.x, dy = ev.clientY - f.y; f.far += abs(dx) + abs(dy); f.x = ev.clientX; f.y = ev.clientY
    if (f.walk) { const a = f.x - f.x0, b = f.y - f.y0, l = max(1, hypot(a, b) / 46); play.stick = [a / l / 46, b / l / 46]; thumb.style.setProperty('--x', a / l + 'px'); thumb.style.setProperty('--y', b / l + 'px') }
    else { const k = f.touch ? .0062 : .0042; play.heading += dx * k; play.look = clamp(play.look - dy * k, -1.2, 1.2); rig.classList.toggle('looks', f.far > 6) }
  })
  for (const n of ['pointerup', 'pointercancel']) canvas.addEventListener(n, ev => { const f = fingers.get(ev.pointerId); if (!f) return; fingers.delete(ev.pointerId); rig.classList.remove('looks'); if (f.walk) { play.stick = [0, 0]; thumb.classList.remove('here') } if (on && n === 'pointerup' && f.far < (f.touch ? 12 : 6) && ev.timeStamp - f.at < 400) act() })

  return {
    get on() { return on }, get here() { return way === 1 }, get head() { return play.head }, get state() { return play }, hud,
    /** From where the camera is, into the player's eyes. */
    start(was) {
      const fresh = play === null; if (fresh) { play = new Play(world.world, told, words); play.calm = calm } from = was; play.alone = false; play.time = world.play.time; play.begin(); play.heading = play.turn; play.step(1 / 60); play.clock = 0; on = true; way = calm ? 1 : 0; walked = 0; e.classList.remove('knows', 'by-thumb')
      if (matchMedia('(pointer:coarse)').matches) e.classList.add('by-thumb'); canvas.tabIndex = 0; canvas.setAttribute('role', 'application'); canvas.setAttribute('aria-label', t.window); back()
    },
    /** Out of it. Answers what the flights need, so that they go on from here. */
    stop() {
      on = false; clearTimeout(shut); hud.chart(false); fingers.clear(); thumb.classList.remove('here'); still(); play.stick = [0, 0]; page.classList.remove('low'); rig.classList.remove('looks'); e.classList.remove('on'); hud.on = false; letters.replaceChildren(); canvas.removeAttribute('tabindex'); canvas.removeAttribute('role'); canvas.removeAttribute('aria-label')
      const { eye, turn, nod, zoom = 1, lamps, pads, water } = last ?? play, { time } = play; last = null; for (const i of play.laid) { world.world.top[i.cell] = i.was; world.world.kind[i.cell] = i.kind } play.laid = []; play.decks = []; world.play.time = time
      return { eye: eye.slice(), turn, nod, zoom, lamps: lamps.slice(), pads: pads.map(p => ({ ...p })), water }
    },
    step(s, W, H, narrow) {
      count++; thin = narrow; way = min(1, way + s / COME); let shown = play
      if (way === 1) { play.step(s); if (play.again) { play.again = false; again() } }
      else { play.time += s; const k = soft(way), far = hypot(...play.eye.map((v, i) => v - from.eye[i])); shown = Object.assign(Object.create(play), { eye: play.eye.map((v, i) => mix(from.eye[i], v, k) + (i === 1 ? sin(k * PI) * min(9, far * .14) : 0)), turn: swing(from.turn, play.turn, k), nod: mix(from.nod, play.nod, k) - sin(k * PI) * min(.25, far * .004), zoom: mix(from.zoom, 1, k), held: null, glow: play.glow * k, water: mix(WATER, play.water, k), lamps: from.lamps.map((v, i) => mix(v, play.lamps[i], k)), pads: drift(from.pads, play.pads, k) }) }
      last = shown; world.eye = shown.eye; world.picture.draw(shown)
      if (hud.on !== (way > .8)) { hud.on = way > .8; e.classList.toggle('on', hud.on) }
      if (way === 1 && !e.classList.contains('knows') && (play.moved || play.keys.size) && (walked += s) > 1.3) e.classList.add('knows')
      // the nearest lamp that is still dark
      let goal = -1, near = 1e9; LAMPS.forEach((l, i) => { if (play.lit.includes(i) || play.over) return; const d = hypot(l.x + .5 - play.x, l.z + .5 - play.z); if (d < near) { near = d; goal = i } })
      hud.health = play.health; hud.draw({ scene: 'yours', t: 0, W, H, narrow, spot: p => world.spot(p), eye: shown.eye, turn: shown.turn, nod: shown.nod, lamps: shown.lamps, bag: play.bag, goal, part: play.busy ? min(1, play.busy.t / play.busy.all) : 0, tick: count % 8 === 0 })
    },
  }
}

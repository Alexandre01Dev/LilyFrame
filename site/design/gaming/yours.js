// The game, for whoever plays it: the same world in the same window, and the adventure's own interface over it. The rules (home/sections/game,
// play.js) know nothing of this page: they set values and call functions, as any game would. What the page can do is in `sees` and `calls`.
import { Play, KINDS } from '../../home/sections/game/pc/frogs/play.js'
import { strings } from '../../home/sections/game/pc/frogs/strings.js'
import { LAMPS, WATER } from './world.js'
import { huds } from './huds.js'
import { site } from '../../home/sections/game/pc/frogs/marsh/site.js'
import { Phone } from '../../home/sections/game/pc/frogs/phone.js'
import { Screen } from '../../home/sections/game/pc/frogs/screen.js'
import { SCREEN, caps as letters_ } from '../../home/sections/game/pc/frogs/computer.js'
import { LAPTOP, several, shining } from '../../home/sections/game/pc/frogs/laptop.js'
import { clamp, mix, soft, swing } from './flights.js'
import { codes } from './codes.js'
// (whole and between quotes, for tools/publish.mjs, which follows the files that a page names)
const PART = '../../home/sections/game/pc/frogs/hud/art/${n}.svg'
const ROOT = document.documentElement.dataset.root ?? '../../', art = n => `<img src="${PART.replace('../../', ROOT).replace('${n}', n)}" alt="">`
const MARSH = new URL('../../home/sections/game/pc/frogs/marsh/marsh.html', import.meta.url).href
const { sin, PI, abs, hypot, min, max } = Math, FACE = { lamp: 'lamp', water: 'wave', wisp: 'wisp' }, ARROWS = ['ArrowUp', 'ArrowLeft', 'ArrowDown', 'ArrowRight'], WALK = { KeyW: 0, KeyA: 1, KeyS: 2, KeyD: 3 }
/** How long the camera takes to come into the player's eyes, in seconds. */
const COME = 1.9

/** The lily pads on their way from where they were to where they are. */
export const drift = (was, now, k) => now.map((p, i) => was[i] ? { ...p, x: mix(was[i].x, p.x, k), z: mix(was[i].z, p.z, k), turn: swing(was[i].turn, p.turn, k) } : p)

/** `page`: the pane that the interface lies on. `rig`: the window. `old`: what the old computer shows while nobody plays. `leave()`: asked when one goes.
 *  `loose`: this window tells the mouse's movements but does not hold the system's pointer (FrogLight, 28 December): the page hides it, and at an edge the head goes on turning. */
export function yours({ world, t, lang, calm, page, canvas, rig, old = null, loose = false, leave }) {
  const words = strings[lang].game, hud = huds.adventure({ ...t, names: LAMPS.map(l => words.names[l.who]) }), e = hud.e; e.classList.add('yours')
  e.querySelector('.task p').insertAdjacentHTML('afterend', `<p class="tide">${words.until} <b></b></p>`)
  e.insertAdjacentHTML('beforeend', `<button type="button" class="prompt" hidden><kbd>E</kbd><span></span></button><ul class="caps" aria-hidden="true">${['M10 4v12M5 9l5-5 5 5', 'M16 10H4M9 5l-5 5 5 5', 'M10 16V4M5 11l5 5 5-5', 'M4 10h12M11 5l5 5-5 5'].map(d => `<li><svg viewBox="0 0 20 20"><path d="${d}"/></svg></li>`).join('')}</ul><i class="thumb"></i><button type="button" class="pocket" aria-label="${strings[lang].pocket}">${art('phone')}</button><button type="button" class="leave"><svg viewBox="0 0 18 18" aria-hidden="true"><path d="M4 4l10 10M14 4L4 14"/></svg><kbd>${t.escape}</kbd><span>${t.leave}</span><span class="rest">${t.rest}</span></button><ol class="letters" aria-live="polite"></ol><section class="result" hidden><h2></h2><p></p><div></div><button type="button" class="button main"></button></section><section class="result pause" hidden><h2>${t.rest}</h2><button type="button" class="button main">${t.resume}</button><button type="button" class="button">${t.leave}</button></section>`); page.append(e)
  const $ = s => e.querySelector(s), items = [...e.querySelectorAll('.bag li')], caps = [...e.querySelectorAll('.caps li')], prompt = $('.prompt'), letters = $('.letters'), result = $('.result'), thumb = $('.thumb'), pause = $('.pause'), tide = $('.tide b')
  let play = null, on = false, way = 1, from = null, walked = 0, count = 0, shut = 0, thin = false, last = null, halt = false, held = 0, tells = 0

  // ---- what the game tells the page, and what it asks of it
  const sees = {
    hand: n => { items.forEach((li, i) => { li.classList.toggle('held', i === n); li.classList.remove('tells') }); if (!on || way < 1 || n === held) { held = n; return } held = n; items[n].classList.add('tells'); clearTimeout(tells); tells = setTimeout(() => items[n].classList.remove('tells'), 2200) },
    left: s => { tide.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; $('.task').classList.toggle('soon', s <= 30) },
    aim: a => { prompt.hidden = !a; mid.classList.toggle('can', !!a); mid.lastElementChild.lastElementChild.style.strokeDashoffset = 1 - (a?.part ?? 0); if (a) { prompt.querySelector('span').textContent = a.text; prompt.style.setProperty('--part', a.part) } },
    over: end => { result.hidden = !end; e.classList.toggle('ended', !!end); if (!end) return; shows.set(false); if (locked()) free(); $('.result h2').textContent = end.title; $('.result p').textContent = end.text; $('.result div').innerHTML = end.friends.map(art).join(''); $('.result button').textContent = end.again },
  }
  const gone = li => { if (li.classList.contains('gone')) return; li.classList.add('gone'); setTimeout(() => li.remove(), 320) }, asks = () => [...letters.children].find(li => li.matches('.asks:not(.gone)'))
  const chart = (s, n = -2) => { hud.chart(true); clearTimeout(shut); shut = setTimeout(() => hud.chart(false), s * 1000); hud.call(n) }
  const calls = {
    notify({ kind, id, title, text, who, what, answers }) {
      const li = document.createElement('li'); li.className = kind; li.innerHTML = `${art(who || what || FACE[kind])}<div><b></b><p></p></div>`; li.querySelector('b').textContent = title; li.querySelector('p').textContent = text
      if (answers) { li.classList.add('asks'); const row = document.createElement('div'); row.className = 'answers'; answers.forEach((a, n) => { const b = document.createElement('button'); b.type = 'button'; b.innerHTML = `<span></span><kbd>${'FG'[n]}</kbd>`; b.firstChild.textContent = a; b.addEventListener('click', () => { gone(li); if (id === 'phone') phone.out = true; else play.answer(id, n); back() }); row.append(b) }); li.append(row) }
      letters.prepend(li); [...letters.children].filter(l => !l.matches('.gone')).slice(thin ? 1 : 2).forEach(gone)
      // (one that the pointer is on stays to be read)
      const end = () => li.matches(':hover') || halt || shows.on ? setTimeout(end, 900) : gone(li); setTimeout(end, answers ? 14000 : 5200)
    },
    pick: n => asks()?.querySelectorAll('button')[n]?.click(), hurt() { if (shows.on) return; page.classList.add('low'); setTimeout(() => page.classList.remove('low'), 420) }, seek: n => chart(5, n), clear: () => letters.replaceChildren(),
    blink() { if (!calm) canvas.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 700, easing: 'ease-out' }) },
  }
  // ---- what one takes out or sits down at. The phone, the old computer and the laptop show the same page, the marsh's; what one does there is done in the game too
  const { picture } = world, stand = canvas.parentNode, free = () => { if (!locked()) return; if (loose) grab(false); else document.exitPointerLock() }; let phone = null, seat = null, marsh = null, mine = [], alive = false
  // the middle of the picture: a dot; a ring when the hand can do something, which fills while it does (on the world, so that it stays there when the interface leans)
  const mid = Object.assign(document.createElement('i'), { className: 'mid', hidden: true, innerHTML: '<svg viewBox="-20 -20 40 40"><circle r="15"/><circle class="part" r="15" pathLength="1"/></svg>' }); stand.append(mid)
  const sat = v => { e.classList.toggle('seated', v); if (!on) return; if (v) { phone.out = false; free() } else { back(); take() } }
  const given = v => { e.classList.toggle('reads', v); if (!on) return; if (v) free(); else { back(); setTimeout(() => take()) } }
  // (until a page answers from its frame, nothing here is offered: an engine may not let one read it)
  const src = `${MARSH}?lang=${lang}`, joins = v => marsh.show(v.frame).then(() => { alive = true; e.classList.add('alive') })
  /** The phone alone: the film takes it out too. */
  const pocket = () => { if (phone) return; marsh = site(words); phone = new Phone({ picture, stage: stand, deck: stand, src, title: strings[lang].phone, calm, turn: given }); mine = [phone]; joins(phone) }
  const prepare = () => {
    pocket(); if (seat) return; const s = strings[lang], all = { picture, canvas, src, calm, turn: sat }, desk = new Screen({ ...SCREEN, ...all, title: s.computer, letters: letters_(lang) }), lid = shining(new Screen({ ...LAPTOP, ...all, title: s.laptop }))
    seat = several(desk, lid); mine = [desk, lid, phone]; joins(desk); joins(lid)
  }
  // ---- in the film nobody plays, and the phone comes out all the same: the thumb pushes its page up, lets go, and it runs on
  const film = { alone: false, over: null, busy: true, lit: [], clock: 0, floor: true, vy: 0, sway: 0, way: 0, turn: 0, nod: 0 }, PUSH = [.95, 2.15, 3.4], LOW = [92, -150], LONG = 205; let since = 0, runs = 0, top = 0
  /** `c`: where one looks from; `now`: is it the moment. Answers whether the phone is out. */
  const glance = (s, c, now) => {
    if (!phone || !alive || !(now || picture.extras.includes(phone))) return false; const first = !picture.extras.includes(phone), page = phone.frame.contentWindow
    if (first) { picture.extras = [...picture.extras, phone]; since = runs = top = 0; const { world: w } = world; marsh.set('ground', w.map); for (const n of [-1, 0]) marsh.set('lamps', LAMPS.map((l, i) => [l.x + .5, l.z + .5, i === n])); marsh.set('place', [c.eye[0], c.eye[2], c.turn]); marsh.set('water', .3); marsh.set('left', 104); marsh.set('pads', LAMPS.map(l => l.stop)); marsh.set('said', {}) }
    const { known } = phone; phone.out = now; phone.hand.inert = true; film.turn = c.turn; film.nod = c.nod; since += s
    const n = PUSH.findIndex(p => since > p - .42 && since < p + .3), u = n < 0 ? -1 : (since - PUSH[n]) / .3, on = u >= 0; phone.aim = n < 0 ? [LOW[0] + 24, LOW[1] + 70, 44] : on ? [LOW[0] - 6 * u, LOW[1] + LONG * soft(u), 15] : [...LOW, 34]
    const was = phone.tip[1]; phone.step(s, film); phone.known = known; if (stand.clientWidth < 700) phone.self = true
    if (s) { if (on) runs = mix(runs, (phone.tip[1] - was) * phone.page[1] / 620 / s, .5); else runs *= Math.exp(-s * 3.2); const { scrollHeight: h, clientHeight: v } = page.document.documentElement; top = clamp(top + max(0, runs) * s, 0, max(0, h - v)); if (phone.on) page.scrollTo({ top, behavior: 'instant' }) }
    if (!now && phone.p === 0) { picture.extras = picture.extras.filter(v => v !== phone); phone.hand.hidden = true; page.scrollTo(0, 0) } return now
  }
  // (while the names are there the pointer is free: one walks with the keys, and turns by drawing the picture)
  const shows = codes({ e, stand, world, words: t.code, seat: () => seat, phone: () => phone, back: () => back(), turn: v => { if (!on) return; if (v) { wait(false); free() } else { back(); take() } } })
  const told = { set: (k, v) => sees[k]?.(v), call: (k, ...all) => calls[k]?.(...all) }, back = () => { if (on) canvas.focus({ preventScroll: true }) }, again = () => { play.begin(); play.step(1 / 60); back(); take() }
  const act = () => { if (way < 1 || halt) return; if (phone.out) { phone.out = false; if (!play.aim()) return } if (play.over) { if (play.over.t > 1.2) again() } else play.act() }
  prompt.addEventListener('click', () => { act(); back() }); $('.leave').addEventListener('click', () => { if (phone.out && thin) phone.out = false; else leave() }); $('.pocket').addEventListener('click', () => { if (on && way === 1 && !halt && alive) phone.out = !phone.out }); $('.result button').addEventListener('click', again)
  items.forEach((li, i) => li.addEventListener('click', () => { if (!on || halt) return; if (play.bag[KINDS[i]]) play.take(i); back() })); $('.compass').addEventListener('pointerup', ev => { if (on && ev.pointerType === 'touch') hud.chart(!hud.open) })
  // (a second finger, while the first one walks: browsers make no click of it)
  e.addEventListener('pointerup', ev => { if (on && !ev.isPrimary) ev.target.closest('button,.bag li')?.click() })
  e.querySelectorAll('.task li').forEach((li, i) => li.addEventListener('pointerenter', () => { if (on) chart(2.4, i) }))

  // ---- the mouse, taken as long as one plays: it turns the head. Escape gives it back, and the game waits. Where it cannot be taken, it looks around while it is held
  let mouse = false, tries = 0, lost = -1e9, turned = 0, spun = 0
  let mine_ = false, at = null; const grab = v => { mine_ = v; at = null; changed() }
  const locked = () => loose ? mine_ : !!canvas.requestPointerLock && document.pointerLockElement === canvas
  const take = () => { if (mouse && on && !play.over && !phone.out && !seat.on && !shows.on && !locked() && (loose || canvas.requestPointerLock)) try { if (loose) return grab(true); canvas.requestPointerLock()?.catch?.(() => {}) } catch { tries = 2 } }
  const wait = v => { if (halt === v) return; halt = v; pause.hidden = !v; e.classList.toggle('waits', v); rig.classList.toggle('waits', v); if (v) { still(); if (rig.contains(document.activeElement)) pause.querySelector('button').focus({ preventScroll: true }) } else back() }
  const changed = () => {
    const l = locked(); if (l && !on) return free(); e.classList.toggle('locked', l); rig.classList.toggle('taken', l)
    if (l) { tries = 0; fingers.clear(); rig.classList.remove('looks'); wait(false) } else { lost = performance.now(); if (on && !play.over && !phone.out && !seat.on && !shows.on) wait(true) }
  }
  document.addEventListener('pointerlockchange', changed)
  // (a browser refuses it for a second after Escape: asked once more)
  document.addEventListener('pointerlockerror', () => { if (tries++ === 0) setTimeout(() => { if (!halt) take() }, 1400) })
  addEventListener('pointerdown', ev => { mouse = ev.pointerType === 'mouse' }, true); addEventListener('keydown', () => { if (!on) mouse = false }, true)
  addEventListener('mousemove', ev => { let { movementX: x, movementY: y } = ev; if (loose) { [x, y] = at ? [ev.clientX - at[0], ev.clientY - at[1]] : [0, 0]; at = [ev.clientX, ev.clientY] } if (!on || halt || way < 1 || play.over || !locked() || abs(x) + abs(y) > 600) return; play.heading += x * .0023; play.look = clamp(play.look - y * .0023, -1.2, 1.2) })
  addEventListener('wheel', ev => { if (!on || !(locked() || ((phone.out || seat.on || shows.on) && rig.contains(ev.target)))) return; ev.preventDefault(); if (phone.out) return phone.scroll(ev.deltaY); if (seat.on) return; if (ev.timeStamp - spun < 160) return; turned += ev.deltaY; if (abs(turned) > 30) { play.next(turned > 0 ? 1 : -1); turned = 0; spun = ev.timeStamp } }, { passive: false })
  const [resume, quit] = pause.querySelectorAll('button'); resume.addEventListener('click', () => { wait(false); tries = 0; take() }); quit.addEventListener('click', () => leave())

  // ---- the hands: arrows or the four letters to walk, the mouse to look around, a click or E to act. On a phone, the left thumb walks and the right one looks
  addEventListener('keydown', ev => {
    const a = document.activeElement; if (on && ev.metaKey) still(); if (!on || ev.metaKey || ev.ctrlKey || ev.altKey || (a && a !== document.body && !rig.contains(a))) return
    if (ev.code === 'KeyC') { if (!thin && way === 1 && !play.over) { ev.preventDefault(); if (!ev.repeat) shows.toggle() } return }
    // (a browser gives the mouse for a key or a click, but not for Escape: the game waits for one)
    if (ev.code === 'Escape' && shows.on) { ev.preventDefault(); if (ev.repeat) return; if (shows.open) return shows.fold(); const m = mouse; if (!loose) mouse = false; shows.set(false); mouse = m; if (!loose && m && tries < 2 && canvas.requestPointerLock && !phone.out && !seat.on) wait(true); return }
    if (seat.on && !/^Key[FG]$/.test(ev.code)) { if (/^(Escape|KeyE|KeyS|ArrowDown)$/.test(ev.code)) { ev.preventDefault(); if (!ev.repeat) seat.leave() } return }
    if (ev.code === 'Escape') { ev.preventDefault(); if (phone.out) { phone.out = false; return } if (locked()) return free(); return performance.now() - lost < 300 ? undefined : leave() } if (halt) return; if (a?.matches?.('button') && /^(Enter|Space)$/.test(ev.code)) return
    const { code } = ev; if (!/^(Arrow\w+|Space|Enter|Shift\w+|Key[WASDEFGMT]|Digit[1-5])$/.test(code)) return; ev.preventDefault(); play.keys.add(code); caps[code in WALK ? WALK[code] : ARROWS.indexOf(code)]?.classList.add('down'); if (ev.repeat) return
    if (code === 'Space') { if (way === 1) play.jump() } else if (code === 'KeyE' || code === 'Enter') act(); else if (code === 'KeyF') calls.pick(0); else if (code === 'KeyG') calls.pick(1); else if (code === 'KeyM') hud.chart(!hud.open); else if (code === 'KeyT') { if (way === 1 && !play.over && alive) phone.out = !phone.out } else if (code.startsWith('Digit')) { const i = +code[5] - 1; phone.out = false; if (play.bag[KINDS[i]]) play.take(i) }
  })
  // (a key that goes up while Cmd is down, or in another window, is never heard)
  const still = () => { play?.keys.clear(); caps.forEach(c => c.classList.remove('down')) }
  addEventListener('keyup', ev => { if (ev.key === 'Meta') still(); play?.keys.delete(ev.code); caps[ev.code in WALK ? WALK[ev.code] : ARROWS.indexOf(ev.code)]?.classList.remove('down') }); addEventListener('blur', still)
  const fingers = new Map
  canvas.addEventListener('pointerdown', ev => {
    if (!on || ev.button) return; ev.preventDefault(); if (locked()) return act(); if (seat.on && ev.pointerType !== 'touch') return; wait(false); back(); canvas.setPointerCapture(ev.pointerId); const touch = ev.pointerType === 'touch', held = !touch && !phone.out && !shows.on && (loose || canvas.requestPointerLock) && tries < 2; if (held) take(); const r = canvas.getBoundingClientRect(), walk = touch && ev.clientX - r.left < r.width * .45 && ![...fingers.values()].some(f => f.walk)
    fingers.set(ev.pointerId, { walk, touch, held, x: ev.clientX, y: ev.clientY, x0: ev.clientX, y0: ev.clientY, far: 0, at: ev.timeStamp }); e.classList.toggle('by-thumb', touch)
    if (walk) { const k = r.width / rig.offsetWidth; thumb.style.left = (ev.clientX - r.left) / k + 'px'; thumb.style.top = (ev.clientY - r.top) / k + 'px'; thumb.classList.add('here') }
  })
  canvas.addEventListener('pointermove', ev => {
    const f = fingers.get(ev.pointerId); if (!f || !on || halt || locked()) return; const dx = ev.clientX - f.x, dy = ev.clientY - f.y; f.far += abs(dx) + abs(dy); f.x = ev.clientX; f.y = ev.clientY
    if (f.walk) { const a = f.x - f.x0, b = f.y - f.y0, l = max(1, hypot(a, b) / 46); play.stick = [a / l / 46, b / l / 46]; thumb.style.setProperty('--x', a / l + 'px'); thumb.style.setProperty('--y', b / l + 'px') }
    else { const k = f.touch ? .0062 : .0042; play.heading += dx * k; play.look = clamp(play.look - dy * k, -1.2, 1.2); rig.classList.toggle('looks', f.far > 6) }
  })
  for (const n of ['pointerup', 'pointercancel']) canvas.addEventListener(n, ev => { const f = fingers.get(ev.pointerId); if (!f) return; fingers.delete(ev.pointerId); rig.classList.remove('looks'); if (f.walk) { play.stick = [0, 0]; thumb.classList.remove('here') } if (on && n === 'pointerup' && !(f.held && tries < 2 && !play.over) && f.far < (f.touch ? 12 : 6) && ev.timeStamp - f.at < 400) { const r = canvas.getBoundingClientRect(), k = r.width / rig.offsetWidth, at = [(ev.clientX - r.left) / k, (ev.clientY - r.top) / k]; if (shows.on && (shows.pick(...at) || !phone.out)) return; if (!phone.out) return act(); if (!phone.holds(...at)) phone.out = false } })

  /** The game's own step. While one reads the code the water waits, and nothing hurts. */
  const turn_ = s => { if (!shows.on) return play.step(s); const { clock, health } = play, whole = max(health, 50); play.health = whole; play.step(s); if (play.over) return; play.clock = clock; play.health = min(100, health + max(0, play.health - whole)) }

  return {
    get on() { return on }, get here() { return way === 1 }, get head() { return play.head }, get state() { return play }, get phone() { return phone }, get seat() { return seat }, hud, prepare, pocket, glance,
    /** From where the camera is, into the player's eyes. */
    start(was) {
      prepare(); if (!play) { play = new Play(world.world, marsh.over(told), words); marsh.play = play; play.calm = calm; play.wants.push(p => alive ? seat.wants(p) : null) } picture.extras = [...picture.extras.filter(v => v !== old && !mine.includes(v)), ...mine]; if (phone.out) phone.out = false; phone.frame.contentWindow?.scrollTo(0, 0); from = was; play.alone = false; play.time = world.play.time; play.begin(); play.heading = play.turn; play.step(1 / 60); play.clock = 0; on = true; way = calm ? 1 : 0; walked = 0; e.classList.remove('knows', 'by-thumb')
      if (matchMedia('(pointer:coarse)').matches) e.classList.add('by-thumb'); canvas.tabIndex = 0; canvas.setAttribute('role', 'application'); canvas.setAttribute('aria-label', t.window); halt = true; wait(false); tries = 0; take()
    },
    /** Out of it. Answers what the flights need, so that they go on from here. */
    stop() {
      on = false; shows.set(false); mid.hidden = true; phone.out = false; phone.p = phone.v = phone.on = 0; phone.hand.hidden = true; seat.leave(true); picture.extras = [...picture.extras.filter(v => !mine.includes(v)), ...(old ? [old] : [])]; if (locked()) free(); halt = true; wait(false); e.classList.remove('locked'); clearTimeout(shut); hud.chart(false); fingers.clear(); thumb.classList.remove('here'); still(); play.stick = [0, 0]; page.classList.remove('low'); rig.classList.remove('looks'); e.classList.remove('on'); hud.on = false; letters.replaceChildren(); canvas.removeAttribute('tabindex'); canvas.removeAttribute('role'); canvas.removeAttribute('aria-label')
      const { eye, turn, nod, zoom = 1, lamps, pads, water } = last ?? play, { time } = play; last = null; for (const i of play.laid) { world.world.top[i.cell] = i.was; world.world.kind[i.cell] = i.kind } play.laid = []; play.decks = []; world.play.time = time
      return { eye: eye.slice(), turn, nod, zoom, lamps: lamps.slice(), pads: pads.map(p => ({ ...p })), water }
    },
    step(s, W, H, narrow) {
      count++; thin = narrow; way = min(1, way + s / COME); let shown = play; if (!halt && alive) { seat.step(s, play); phone.step(s, play) }
      if (way === 1) { if (!halt) { if (mine_ && at) play.heading += s * 2.2 * ((at[0] > innerWidth - 30) - (at[0] < 30)); turn_(s) } if (play.again) { play.again = false; again() } shown = seat.view(play) }
      else { play.time += s; const k = soft(way), far = hypot(...play.eye.map((v, i) => v - from.eye[i])); shown = Object.assign(Object.create(play), { eye: play.eye.map((v, i) => mix(from.eye[i], v, k) + (i === 1 ? sin(k * PI) * min(9, far * .14) : 0)), turn: swing(from.turn, play.turn, k), nod: mix(from.nod, play.nod, k) - sin(k * PI) * min(.25, far * .004), zoom: mix(from.zoom, 1, k), held: null, glow: play.glow * k, water: mix(WATER, play.water, k), lamps: from.lamps.map((v, i) => mix(v, play.lamps[i], k)), pads: drift(from.pads, play.pads, k) }) }
      const none = way < 1 || halt || !!play.over || phone.out || seat.on || shows.on; if (mid.hidden !== none) mid.hidden = none
      last = shown; world.eye = shown.eye; world.picture.draw(shown)
      if (hud.on !== (way > .8)) { hud.on = way > .8; e.classList.toggle('on', hud.on) }
      if (way === 1 && !e.classList.contains('knows') && (play.moved || play.keys.size) && (walked += s) > 1.3) e.classList.add('knows')
      // the nearest lamp that is still dark
      let goal = -1, near = 1e9; LAMPS.forEach((l, i) => { if (play.lit.includes(i) || play.over) return; const d = hypot(l.x + .5 - play.x, l.z + .5 - play.z); if (d < near) { near = d; goal = i } })
      hud.health = play.health; hud.draw({ scene: 'yours', t: 0, W, H, narrow, spot: p => world.spot(p), eye: shown.eye, turn: shown.turn, nod: shown.nod, lamps: shown.lamps, bag: play.bag, goal, part: play.busy ? min(1, play.busy.t / play.busy.all) : 0, tick: count % 8 === 0 })
      if (shows.on && narrow) shows.set(false); shows.step(W, H, s)
    },
  }
}

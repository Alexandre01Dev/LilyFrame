// A kiosk at the entrance of a company: one says whom one comes to see, the badge comes out of the printer, that person's phone rings. One page on the
// kiosk, one on the badge, one on the phone. It plays by itself until someone touches it.
import { gadget } from '../../design/ecrans/gadgets.js'
import { near } from '../../design/stage/stage.js'
import { slab, move, turnX, mul } from '../../home/pond/solid.js'
const { min, max, PI } = Math, part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box }), LIE = turnX(-PI / 2)
const BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, WHITE = { colour: '#E9EAEE', skin: [.42, .05, .3, 0] }, GREY = { colour: '#8E97A3', skin: [.3, .9, .1, 0] }, DARK = { colour: '#23272F', skin: [.5, .3, .15, 0] }
const WORDS = {
  en: { hello: 'Welcome', ask: 'Who are you here to see?', sent: n => `${n} has been told`, wait: 'Your badge is printing.', new: 'New visitor', comes: n => `${n} is on the way`, sit: 'Please have a seat.', badge: 'Visiting', room: n => `Room ${n}`, ring: 'A visitor for you', at: 'At the front desk', go: 'On my way', gone: 'The front desk knows', calm: 'No visitor yet', kiosk: 'The kiosk at the entrance', phone: 'The phone of the person visited', card: 'The visitor’s badge' },
  fr: { hello: 'Bienvenue', ask: 'Qui venez-vous voir ?', sent: n => `Message envoyé à ${n}`, wait: 'Votre badge s’imprime.', new: 'Nouvelle visite', comes: n => `${n} arrive`, sit: 'Installez-vous, je vous en prie.', badge: 'En visite chez', room: n => `Salle ${n}`, ring: 'Une visite pour vous', at: 'À l’accueil', go: 'J’arrive', gone: 'L’accueil est prévenu', calm: 'Pas encore de visite', kiosk: 'La borne de l’entrée', phone: 'Le téléphone de la personne visitée', card: 'Le badge de la visite' },
}
const WHO = [['Karim', 'KB', '#4456C7', 2], ['Inès', 'IR', '#B4508F', 5], ['Paul', 'PL', '#2C8A7B', 1], ['Mei', 'MT', '#C26A25', 3]], BOX = 92 // the height of the printer
const kiosk = () => ({ page: [480, 640], tall: 500, wide: 350, lens: 2600, eye: 260, screen: { w: 315, h: 420, r: 8, y: 272, z: 0, lean: .13 },
  body: [part(slab(325, 430, 8, 13, 3), BLACK, [0, 0, -5]), part(slab(347, 452, 26, 22, 8), WHITE, [0, 0, -20]), part(slab(170, 250, 34, 20, 10), GREY, [0, -30, -42])],
  around: [{ mesh: slab(120, 180, 26, 12, 6), ...GREY, at: mul(move(0, 96, -78), turnX(-.1)) }, { mesh: slab(300, 210, 14, 26, 5), ...WHITE, at: mul(move(0, 8, -40), LIE) }] })
const printer = () => ({ page: [10, 10], tall: BOX, wide: 270, lens: 2600, eye: 260, screen: { w: 10, h: 10, r: 1, y: 40, z: -40, lean: 0 }, body: [],
  around: [{ mesh: slab(256, BOX - 8, 150, 22, 9), ...WHITE, at: move(0, BOX / 2 + 2, 0) }, { mesh: slab(222, 14, 4, 6, 1.5), ...DARK, at: mul(move(0, BOX - 1, 0), LIE) }, { mesh: slab(236, 6, 3, 2, 1), ...DARK, at: move(0, 30, 76) }, { mesh: slab(16, 5, 3, 2, 1), colour: '#7A8CF2', skin: [.4, 0, .3, .8], at: move(98, 62, 76) }] })
const card = () => ({ page: [300, 190], tall: 130, wide: 206, lens: 2600, eye: 260 - BOX, screen: { w: 200, h: 126.67, r: 7, y: 70, z: 0, lean: 0 }, body: [part(slab(204, 131, 3, 9, 1), { colour: '#FFFFFF', skin: [.7, 0, .1, 0] }, [0, 0, -2.5])], around: [] })
const hand = () => { const d = gadget('iphone', [132, 276, 0, 20]); return { ...d, page: [300, 627], lens: 2600, eye: 260, body: d.body.slice(0, 2).map((p, i) => i ? { ...p, colour: '#5A6472' } : p), screen: { ...d.screen, y: d.screen.y + 12, lean: .16 }, around: [{ mesh: slab(130, 16, 96, 8, 5), ...DARK, at: move(0, 8, -32) }, { mesh: slab(76, 190, 12, 10, 5), ...GREY, at: mul(move(0, 100, -66), turnX(.18)) }] } }
const face = i => `<i class="face" style="--own:${WHO[i][2]}">${WHO[i][1]}</i>`

export function kiosks(stage, { lang, calm }) {
  const w = WORDS[lang], make = (name, label, html) => { const e = document.createElement('section'); e.className = 'gate ' + name; e.setAttribute('aria-label', label); e.innerHTML = html; return e }
  const post = make('post', w.kiosk, `<div class="ask"><h4>${w.hello}</h4><p>${w.ask}</p><ul>${WHO.map((p, i) => `<li><button type="button" data-i="${i}">${face(i)}<b>${p[0]}</b></button></li>`).join('')}</ul></div><div class="told" tabindex="-1"></div><p class="said" aria-live="polite"></p>`)
  const pass = make('pass', w.card, ''), ring = make('ring', w.phone, ''), slot = document.createElement('i'), badge = card()
  let who = -1, stateOf = 0, rise = 0, out = 0, mine = false, clock = 2.2, turnOf = 0, last = performance.now()
  // 0: the question; 1: that person has been told, the badge comes out; 2: that person is on the way
  const show = () => {
    const p = WHO[who], keep = post.contains(document.activeElement); post.classList.toggle('asked', stateOf > 0); post.querySelector('.ask').inert = stateOf > 0
    const told = post.querySelector('.told'); told.inert = !stateOf; if (stateOf) told.innerHTML = `${face(who)}<h4>${stateOf === 2 ? w.comes(p[0]) : w.sent(p[0])}</h4><p>${stateOf === 2 ? w.sit : w.wait}</p>${stateOf === 2 ? `<button type="button">${w.new}</button>` : ''}`
    if (mine) post.querySelector('.said').textContent = stateOf ? told.querySelector('h4').textContent : ''
    if (keep) (stateOf ? told : post.querySelector('.ask button')).focus({ preventScroll: true })
    if (p) pass.innerHTML = `<p>${w.badge}</p><b>${p[0]}</b><span>${w.room(p[3])}</span>${face(who)}`
    ring.innerHTML = p && stateOf ? `<div class="call">${face(who)}<h4>${w.ring}</h4><p>${w.at}</p>${stateOf === 1 ? `<button type="button">${w.go}</button>` : `<p class="fine">${w.gone}</p>`}</div>` : `<p class="none">${w.calm}</p>`; stage.wake(4)
  }
  const choose = i => { who = i; stateOf = 1; out = 1; clock = mine ? 7 : 2.8; if (calm) rise = 1; place(); show() }, come = () => { stateOf = 2; clock = 5; show() }, again = () => { stateOf = 0; out = 0; clock = 2.4; if (calm) rise = 0; place(); show() }
  const place = () => { badge.screen.y = -66 + 128 * rise; pass.style.clipPath = `inset(0 0 ${(100 * (1 - min(1, max(0, (badge.screen.y + 63.3) / 126.7)))).toFixed(1)}% 0)` }
  const press = (b, then) => { const own = mine; b.classList.add('pressed'); setTimeout(() => { b.classList.remove('pressed'); if (own === mine) then() }, 260) }
  for (const e of [post, ring]) for (const n of ['click', 'focusin']) e.addEventListener(n, v => { if (v.isTrusted) mine = true }, true)
  post.addEventListener('click', e => { const b = e.target.closest('button'); if (b) b.dataset.i ? choose(+b.dataset.i) : again() }); ring.addEventListener('click', e => { if (e.target.closest('button')) come() })
  place(); show()
  const narrow = W => W < 760, k = (W, H) => min((W - 60) / 1010, (H - 70) / 500, 1.16), row = (W, H) => narrow(W) ? min((W - 24) / 620, .62) : k(W, H), c0 = (W, H) => narrow(W) ? min((W - 40) / 350, H * .56 / 500) : k(W, H)
  const box = (W, H) => narrow(W) ? { x: W * .33, foot: H - 40, c: row(W, H) } : { x: W / 2 + 40 * k(W, H), foot: H - 40, c: k(W, H) }
  const step = () => {
    const now = performance.now(), h = min(.05, (now - last) / 1000); last = now; if (calm) return
    const was = rise; rise = out ? min(1, rise + h * .62) : near(rise, 0, 7, h); if (rise < .002 && !out) rise = 0; if (rise !== was) place()
    // for a visitor, the person answers after a while; the question comes back when they ask for it
    if (stateOf === 1 || !mine) { clock -= h; if (clock < 0) { clock = 99; if (stateOf === 0) press(post.querySelectorAll('button')[turnOf % 4], () => { choose(turnOf++ % 4) }); else if (stateOf === 1) press(ring.querySelector('button'), come); else again() } }
  }
  return {
    get high() { return innerWidth < 760 ? 640 : 470 }, things: [
      { dev: kiosk(), el: post, yaw: .16, at: (W, H) => narrow(W) ? { x: W / 2, foot: H * .585, c: c0(W, H) } : { x: W / 2 - 300 * k(W, H), foot: H - 48, c: k(W, H) }, glow: () => '#A9B4F0', tick: step, always: () => out ? rise < 1 : rise > 0 },
      { dev: printer(), el: slot, yaw: -.06, at: box, glow: () => '#A9B4F0' },
      { dev: badge, el: pass, yaw: -.06, at: (W, H) => { const b = box(W, H); return { ...b, foot: b.foot - BOX * b.c } }, glow: () => '#DDE2FF' },
      { dev: hand(), el: ring, yaw: -.2, at: (W, H) => narrow(W) ? { x: W * .8, foot: H - 30, c: min(W * .32 / 262, .52) } : { x: W / 2 + 400 * k(W, H), foot: H - 34, c: k(W, H) * .76 }, glow: () => '#A9B4F0' },
    ],
    resume() { last = performance.now() }, pause() {}, /** The person is told, and the badge is out; or the question waits for a visitor. */ get fine() { return stateOf === 2 ? rise === 1 && clock > .4 && clock < 4.4 : mine && !stateOf && !rise },
  }
}

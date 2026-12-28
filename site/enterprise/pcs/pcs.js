// The top of the Enterprise page: the computers a company already has, an office PC and an old laptop. They wake up, and the software on them is new.
// Three cases follow one another on the same two machines: a program made in-house (apps.js), an Electron app (chat.js), a program one sells (till.js).
// The end of the title and its reason change with them. It plays by itself until someone chooses a case or touches a computer, then it waits for them.
import { choice } from '../../design/choice/choice.js'
import { near, seen, stage as table } from '../../design/stage/stage.js'
import { slab, lathe, join, move, turnX, mul, sweep, round } from '../../home/pond/solid.js'
import { mail } from '../words.js'
import { orders } from './apps.js'
import { chat } from './chat.js'
import { till } from './till.js'
const { min, max, cos, sin, PI, round: whole } = Math, part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box }), LIE = turnX(-PI / 2)
const BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, SHELL = { colour: '#B9BFC1', skin: [.42, .45, .15, 0] }, FRONT = { colour: '#30373B', skin: [.5, .2, .15, 0] }, DARK = { colour: '#1D2327', skin: [.6, .1, .1, 0] }, STEEL = { colour: '#D3D6D4', skin: [.25, 1, 0, 0] }
// the three programs as one finds them on a computer: a parcel, a conversation, a receipt
const ICON = {
  'in-house': '<rect width="40" height="40" rx="10" fill="#2C7480"/><path d="M8 16l4-6h16l4 6z" fill="#E8B77C"/><path d="M8 16h24v14a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2z" fill="#C98F55"/><path d="M17.500 10h5l1 6v5h-7v-5z" fill="#F6E7CF"/>',
  electron: '<rect width="40" height="40" rx="10" fill="#3A66DB"/><path d="M12 9h16a4 4 0 0 1 4 4v8a4 4 0 0 1-4 4h-9l-6 5v-5h-1a4 4 0 0 1-4-4v-8a4 4 0 0 1 4-4z" fill="#fff"/><g fill="#3A66DB"><circle cx="14.500" cy="17" r="1.900"/><circle cx="20" cy="17" r="1.900"/><circle cx="25.500" cy="17" r="1.900"/></g>',
  sell: '<rect width="40" height="40" rx="10" fill="#A8492F"/><path d="M11 8h18v24l-3-2.200-3 2.200-3-2.200-3 2.200-3-2.200-3 2.200z" fill="#FFF6E4"/><path d="M15 14h10M15 18.500h6" stroke="#C9A98A" stroke-width="2" stroke-linecap="round"/><path d="M19 24h6" stroke="#A8492F" stroke-width="3" stroke-linecap="round"/>',
}
const STAY = 16 // how long a case is there at least, in seconds: the time to read its words
const LAMP = '#6FE39A', TOP = 118, FACE = 66, BUTTON = [-246, 64] // the height of the case, where its front is, where its power button is
const keys = (cols, w, h, gap) => { const l = []; for (let r = 0; r < 5; r++) for (let i = 0; i < cols; i++) { if (r === 4 && i > 2 && i < cols - 4) { if (i === 3) l.push([slab((cols - 7) * (w + gap) - gap, h, 5, 3, 1.2, 3), move(((3 + cols - 5) / 2 - (cols - 1) / 2) * (w + gap), (2 - r) * (h + gap), 0)]); continue } l.push([slab(w, h, 5, 3, 1.2, 3), move((i - (cols - 1) / 2) * (w + gap), (2 - r) * (h + gap), 0)]) } return join(l) }

/** The office PC: a flat case, the screen standing on it, the keyboard and the mouse in front. */
function desktop() {
  const lamp = { colour: '#6FE39A', skin: [.4, 0, .4, 0] }, knob = { mesh: lathe([[0, 7], [15, 7], [18, 4], [18, 0]], 40), ...STEEL }, ring = { mesh: lathe([[19, 3], [23, 3], [24, 0]], 40), ...lamp }
  const w = 512, h = 410, y = TOP + 62 + h / 2, on = (x, Y, z = 0) => move(x, Y, FACE + z)
  const dev = { page: [800, 640], tall: y + h / 2 + 24, wide: 600, lens: 3000, eye: 400, screen: { w, h, r: 4, y, z: 20, lean: .02 },
    body: [part(slab(w + 10, h + 10, 8, 7, 2), BLACK, [0, 0, -5]), part(slab(w + 44, h + 44, 30, 10, 6), FRONT, [0, -2, -18]), part(slab(w - 60, h - 70, 44, 30, 18), FRONT, [0, 0, -42]), part(slab(26, 5, 3, 2, 1), { ...lamp }, [w / 2 - 16, -h / 2 - 13, -2])],
    around: [{ mesh: slab(596, 104, 440, 9, 6), ...SHELL, at: move(0, 64, FACE - 224) }, { mesh: slab(572, 82, 12, 6, 3), ...FRONT, at: on(0, 64, -2) }, { mesh: slab(214, 26, 5, 3, 1.5), ...SHELL, at: on(-92, 82, 4) }, { mesh: slab(28, 5, 5, 2, 1), ...DARK, at: on(-10, 75, 6) },
      { mesh: join(Array.from({ length: 17 }, (_, i) => [slab(6, 50, 3, 3, 1, 3), move(i * 13, 0, 0)])), ...DARK, at: on(52, 64, 4) }, { mesh: join([[slab(26, 10, 3, 1.5, .5), move(-186, 0, 0)], [slab(26, 10, 3, 1.5, .5), move(-150, 0, 0)], [slab(110, 5, 3, 2, .5), move(-46, 0, 0)]]), ...DARK, at: on(0, 44, 4) },
      { ...knob, at: on(...BUTTON, 4) }, { ...ring, at: on(...BUTTON, 4) }, { mesh: join([[slab(50, 12, 60, 5, 3), move(-230, 6, 0)], [slab(50, 12, 60, 5, 3), move(230, 6, 0)]]), ...DARK, at: move(0, 0, 10) },
      { mesh: slab(250, 190, 16, 60, 6), ...SHELL, at: mul(move(0, TOP + 8, -60), LIE) }, { mesh: slab(110, 120, 54, 18, 10), ...SHELL, at: mul(move(0, TOP + 62, -70), turnX(-.05)) },
      { mesh: slab(500, 162, 16, 12, 6), ...SHELL, at: mul(move(-34, 11, 214), turnX(-PI / 2 + .05)) }, { mesh: keys(15, 25, 22, 5), ...DARK, at: mul(move(-34, 22, 212), turnX(-PI / 2 + .05)) },
      { mesh: slab(62, 104, 30, 30, 13), ...SHELL, at: mul(move(284, 14, 214), LIE) }, { mesh: slab(7, 20, 6, 3, 2), ...DARK, at: mul(move(284, 30, 186), LIE) }] }
  return { dev, lamps: [dev.around.find(p => p.mesh === ring.mesh), dev.body[3]], knob: dev.around.find(p => p.mesh === knob.mesh), rest: on(...BUTTON, 4) }
}
/** The old laptop: thick, its screen with a wide edge. */
function portable() {
  const w = 480, h = 300, lean = .24, H = h / 2 + 30, back = H * sin(lean), top = 40, led = { colour: '#6FE39A', skin: [.4, 0, .4, 0] }, base = (x, z, up = 0) => mul(move(x, top + up, back + z), LIE)
  const dev = { page: [640, 400], tall: 380, wide: 580, lens: 3000, eye: 400, screen: { w, h, r: 3, y: top + 4 + H * cos(lean), z: 0, lean },
    body: [part(slab(w + 8, h + 8, 6, 5, 2), BLACK, [0, 0, -4]), part(slab(w + 54, h + 54, 18, 13, 5), DARK, [0, 0, -12])],
    around: [{ mesh: slab(560, 390, 38, 15, 8), ...DARK, at: mul(move(0, 21, back + 195), LIE) }, { mesh: slab(546, 376, 3, 11, 1), ...FRONT, at: base(0, 195) }, { mesh: keys(15, 28, 25, 5), colour: '#14191C', skin: [.6, 0, .1, 0], at: base(0, 128, 4) }, { mesh: slab(150, 86, 2, 6, .6), ...DARK, at: base(-10, 300, 2) }, { mesh: join([[slab(66, 20, 3, 4, 1), move(-52, 0, 0)], [slab(66, 20, 3, 4, 1), move(32, 0, 0)]]), ...DARK, at: base(0, 358, 2) }, { mesh: slab(5, 12, 3, 2, 1), ...led, at: base(236, 372, 2) }, { mesh: sweep(round(9, 14), [[-190, top, back - 2], [-110, top, back - 2]]), ...DARK }, { mesh: sweep(round(9, 14), [[110, top, back - 2], [190, top, back - 2]]), ...DARK }] }
  return { dev, lamps: [dev.around[5]] }
}

export function pcs(root, { lang, calm, t }) {
  root.insertAdjacentHTML('beforeend', `<div class="pcs-room" aria-hidden="true"><i></i></div><div class="cases" role="radiogroup" aria-label="${t.which}">${t.cases.map((c, i) => `<button type="button" role="radio" data-v="${c.id}" aria-checked="${!i}"><svg viewBox="0 0 40 40" aria-hidden="true">${ICON[c.id]}</svg><span>${c.name}</span></button>`).join('')}</div><div class="pcs-things"></div><p class="pcs-note">${t.drawn}</p><p class="pcs-said" aria-live="polite"></p>`)
  const $ = q => root.querySelector(q), all = q => [...root.querySelectorAll(q)], small = () => root.clientWidth < 760, under = () => root.clientWidth < 1200, stage = table($('.pcs-things'), { calm }), pick = $('.cases'), write = $('.ways .first')
  // mine: a hand is on the computers, the story waits; chosen: this case plays once and stays; reading: someone is on the words; seen: the computers are in view
  let mine = false, chosen = false, reading = false, inView = false, clock = 1.4, age = 0, begun = false, now = -1, rest = false, mix = 1, from = ['#BFD8CE', '#A9C9D2']
  const say = text => { if (mine) $('.pcs-said').textContent = text }, shops = [orders, chat, till].map(f => f(lang, { tell: say })), desks = [0, 1].map(i => { const d = document.createElement('div'); d.className = 'desk'; d.append(...shops.map(s => s.els[i])); d.insertAdjacentHTML('beforeend', '<i class="dark" aria-hidden="true"></i>'); return d })
  const pc = { ...desktop(), light: 0, on: false, late: .5 }, old = { ...portable(), light: 0, on: false, late: 1.5 }, both = [pc, old], power = document.createElement('button')
  power.type = 'button'; power.className = 'pcs-power'; power.setAttribute('aria-label', t.power)
  /** How bright a machine is: its lamps first, its screen after, and a little more light in the room. */
  const lit = () => { both.forEach((m, i) => { for (const l of m.lamps) { l.skin[3] = m.on ? .9 : 0; l.colour = m.on ? LAMP : '#3C4446' } desks[i].inert = !m.on; desks[i].style.setProperty('--dark', (1 - m.light).toFixed(3)) }); root.style.setProperty('--day', ((pc.light + old.light) / 2).toFixed(3)); power.setAttribute('aria-pressed', pc.on) }
  const set = (m, on) => { m.on = on; if (calm) { m.light = +on; lit(); stage.draw() } }
  /** Another case: the same computers, another program on them, and the words that go with it. */
  const show = i => {
    if (now >= 0) { from = tint(); mix = 0 } for (const s of shops) s.stop?.(); now = i; rest = false; clock = 2.2; age = 0; shops[i].reset(calm); choice(pick, choose, t.cases[i].id); write.href = mail(t.cases[i].subject)
    shops.forEach((s, j) => s.els.forEach(e => { e.classList.toggle('here', j === i); e.inert = j !== i })); for (const q of ['.turns b', '.leads p']) all(q).forEach((e, j) => { e.classList.toggle('here', j === i); e.setAttribute('aria-hidden', j !== i) })
    if (calm) { mix = 1; stage.draw() }
  }
  const keep = id => history.replaceState(history.state, '', '#' + id)
  const choose = id => { chosen = true; mine = false; $('.pcs-said').textContent = pc.on || now < 0 ? '' : t.on; if (!pc.on && now >= 0) { pc.late = 0; set(pc, true) } keep(id); show(t.cases.findIndex(c => c.id === id)) }
  for (const n of ['click', 'focusin']) pick.addEventListener(n, () => { chosen = true; if (n === 'click') keep(t.cases[now].id) })
  power.addEventListener('click', () => { hold(); pc.late = 0; pc.down = .16; set(pc, !pc.on); say(t[pc.on ? 'on' : 'off']); stage.wake(4) })
  const moving = () => mix < 1 || both.some(m => Math.abs(m.light - m.on) > .002) || pc.down > 0
  const tick = h => {
    for (const m of both) { if (!m.on && m.late > 0 && (m.late -= h) <= 0) m.on = true; if (Math.abs(m.light - m.on) > .002) m.light = near(m.light, +m.on, m.on ? 2.6 : 9, h); else m.light = +m.on }
    if (pc.down > 0) pc.down -= h; pc.knob.at = pc.down > 0 ? mul(pc.rest, move(0, 0, -5)) : pc.rest; if (moving() || !begun) { begun = true; lit() } mix = min(1, mix + h / .8)
    pick.style.setProperty('--gone', mine || chosen ? 1 : min(1, age / STAY).toFixed(3)); if (mine || old.light < .9 || !inView) return; age += h; if ((clock -= h) > 0) return; const wait = shops[now].next()
    if (wait) clock = wait; else if (!rest) { rest = true; clock = 3.2 } else if (chosen || reading || age < STAY) clock = .4; else show((now + 1) % shops.length)
  }
  // the first real gesture stops the story: a key that arrives here, the mouse that presses, a finger that taps
  const hold = () => { if (!mine) { mine = true; shops[now].free?.() } }, hand = e => { if (e.isTrusted) hold() }; $('.pcs-things').addEventListener('click', hand); $('.pcs-things').addEventListener('focusin', hand); $('.pcs-things').addEventListener('pointerdown', e => { if (e.pointerType === 'mouse') hand(e) })
  const words = $('.words'); words.addEventListener('pointerenter', e => { reading = e.pointerType === 'mouse' }); words.addEventListener('pointerleave', () => { reading = false })
  words.addEventListener('focusin', () => { reading = true }); words.addEventListener('focusout', () => { reading = false }); words.addEventListener('pointerdown', () => { chosen = true })
  // beside the words, under them, or one above the other
  const edge = W => max(24, W * .035), k = (W, H) => min((W - (under() ? 0 : max(420, W * .325)) - 2 * edge(W)) / 872, (H - (under() ? 104 : 200)) / 596, 1.25), right = (W, H) => under() ? (W + 872 * k(W, H)) / 2 : W - edge(W), foot = () => under() ? 92 : 84
  const place = [
    (W, H) => small() ? { x: W / 2, foot: H * .495, c: min((W - 20) / 690, (H * .495 - 24) / 614) } : { x: right(W, H) - 584 * k(W, H), foot: H - foot(), c: k(W, H) * .93 },
    (W, H) => small() ? { x: W / 2, foot: H - 104, c: min((W - 20) / 672, .8) } : { x: right(W, H) - 180 * k(W, H), foot: H - foot() + 18, c: k(W, H) * .665 }]
  const shade = (a, b, t) => '#' + [1, 3, 5].map(i => whole(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b.slice(i, i + 2), 16) * t).toString(16).padStart(2, '0')).join(''), tint = () => shops[now].glow.map((g, i) => shade(from[i], g, mix))
  // on a phone the PC shows less at a time, larger
  const narrow = matchMedia('(max-width:560px)'), lay = () => { pc.dev.page = narrow.matches ? [560, 448] : [760, 608]; for (const s of shops) s.els[0].classList.toggle('alone', narrow.matches); stage.set(both.map((m, i) => ({ dev: m.dev, el: desks[i], yaw: small() ? [.05, -.05][i] : [.1, -.18][i], swing: [.55, .8][i], at: place[i], glow: () => shade('#0A1114', tint()[i], m.light), always: moving, tick: i ? undefined : tick,
    placed: i ? undefined : (spot, c) => { const [x, y] = spot(BUTTON[0], BUTTON[1], FACE + 10), W = root.clientWidth, H = root.clientHeight; power.style.cssText = `left:${x.toFixed(1)}px;top:${y.toFixed(1)}px;width:${max(44, 54 * c).toFixed(1)}px`; root.style.setProperty('--from', whole(right(W, H) - 838 * k(W, H)) + 'px') } }))) }
  // the address may ask for one case (#electron, #sell): it comes first, and stays
  const asked = () => t.cases.findIndex(c => c.id === location.hash.slice(1)); chosen = asked() >= 0; show(max(0, asked())); addEventListener('hashchange', () => { if (asked() >= 0 && asked() !== now) choose(t.cases[asked()].id) })
  lay(); for (const w of [760, 561]) matchMedia(`(min-width:${w}px)`).addEventListener('change', lay)
  $('.pcs-things').append(power); if (calm) { for (const m of both) { m.on = true; m.light = 1 } } lit(); stage.draw()
  // on a small screen the words are read first: the story waits until the computers are in view
  new IntersectionObserver(l => { inView = l.at(-1).intersectionRatio >= .3 }, { threshold: [0, .3, .6] }).observe($('.pcs-things'))
  seen(root, v => { if (v) stage.resume(); else stage.pause() })
}

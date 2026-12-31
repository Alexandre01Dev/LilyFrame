// The car: the dashboard of the first page, with its road that lives, and its three steel knobs that work: the air on the driver's side, how
// strongly it blows, the sound. Until someone takes one, they move by themselves from time to time.
import { THINGS } from '../../design/ecrans/things.js'
import { near, pull } from '../../design/stage/stage.js'
import { slab, move, mul, turnZ, size } from '../../home/pond/solid.js'
import { shade, number } from '../../home/pond/apps/tools.js'
const { min, max, round } = Math, clamp = (v, a, b) => max(a, min(b, v)), { app, device } = THINGS.drive, WARM = [[16, '#4C9DFF'], [19, '#4FE0EE'], [21, '#FFC24D'], [24, '#FF8A3D']], SWEEP = 2.3, PI = Math.PI
const WORDS = { en: { air: 'Driver’s side', fan: 'Fan', sound: 'Volume', dash: 'A car’s dashboard: a map, the speed, the music' }, fr: { air: 'Côté conducteur', fan: 'Ventilation', sound: 'Volume', dash: 'Le tableau de bord d’une voiture : une carte, la vitesse, la musique' } }

export function car(stage, { lang, calm }) {
  const w = WORDS[lang], narrow = innerWidth < 760, hand = {}, dev = device(hand, narrow), el = document.createElement('section'), knobs = document.createElement('div'); knobs.className = 'car-knobs'
  el.className = `app six ${app.id} device${narrow ? ' tall' : ''}`; el.setAttribute('role', 'img'); el.setAttribute('aria-label', w.dash); el.innerHTML = app.html(app.words[lang]) + `<div class="set" aria-hidden="true"><canvas width="488" height="504"></canvas><b></b><span></span></div>`
  const page = app.mount(el, () => {}, app.words[lang], lang), $ = q => el.querySelector(q), [set, view, big, name] = ['.set', '.set canvas', '.set b', '.set span'].map($), [air, fan] = el.querySelectorAll('.air b'), beat = $('.beat')
  const KNOBS = [
    { id: 'air', x: 60, from: 16, to: 26, step: .5, v: 20.5, say: v => number(v, lang, v % 1 ? 1 : 0, 1) + '°', hue: v => shade(WARM, v) },
    { id: 'fan', x: 132, from: 0, to: 5, step: 1, v: 3, say: v => String(v), hue: () => '#4FE0EE' },
    { id: 'sound', x: 380, from: 0, to: 10, step: 1, v: 6, say: v => String(v), hue: () => '#F78BB6' },
  ].filter(k => !narrow || k.id === 'fan').map((k, i) => ({ ...k, x: narrow ? 96 : k.x, i, raw: k.v, a: null }))
  // the three knobs are the last solids but those of the wheel: each a head, its ribs, its light. A white mark tells how far one is turned
  const first = 7; for (const k of KNOBS) { k.ribs = dev.around[first + k.i * 3 + 1]; k.mark = { mesh: slab(4, 12, 2.4, 1.6, .8), colour: '#FFFFFF', skin: [.4, 0, .3, .7] }; dev.around.push(k.mark) }
  const angle = k => -SWEEP + 2 * SWEEP * (k.v - k.from) / (k.to - k.from)
  knobs.innerHTML = KNOBS.map(k => `<div class="knob" role="slider" tabindex="0" data-hold aria-label="${w[k.id]}" aria-valuemin="${k.from}" aria-valuemax="${k.to}"></div>`).join('')
  let shown = null, till = 0, mine = false, last = performance.now(), next = 3.2, turn = 0
  const write = () => { if (air) air.textContent = number(KNOBS[0].id === 'air' ? KNOBS[0].v : 20.5, lang, 1) + '°'; const f = KNOBS.find(k => k.id === 'fan'); if (fan) fan.textContent = f.say(f.v); beat.style.scale = `1 ${(KNOBS[2]?.v ?? 6) / 6}`; for (const k of KNOBS) { const e = knobs.children[k.i]; e.setAttribute('aria-valuenow', k.v); e.setAttribute('aria-valuetext', k.say(k.v)) } }
  const show = k => { shown = k; till = performance.now() + 1900; el.classList.add('setting'); name.textContent = w[k.id]; big.textContent = k.say(k.v); stage.wake() }
  const put = (k, v, own) => { if (!own) mine = true; k.raw = clamp(v, k.from, k.to); const s = round(k.raw / k.step) * k.step; if (s !== k.v || !own) { k.v = s; write(); show(k) } if (calm) { k.a = angle(k); place(k); cabin(0) } }
  const place = k => { const t = mul(move(k.x, 30, 21), turnZ(-k.a)); k.ribs.at = t; k.mark.at = mul(move(k.x, 30, 16), turnZ(-k.a), move(0, 12, 17.6)) }
  // what a knob changes, as one would see it from above: the two seats, the air that comes to them, its warmth and its strength; or the sound
  const pen = view.getContext('2d'), box = (x, y, a, b, r) => { pen.beginPath(); pen.roundRect(x, y, a, b, r); pen.fill() }, of = id => KNOBS.find(k => k.id === id); let time = 0
  const seat = (x, tint, lit) => { pen.fillStyle = '#16333D'; box(x - 43, 164, 86, 74, 20); pen.fillStyle = tint; pen.globalAlpha = lit; box(x - 43, 164, 86, 74, 20); pen.globalAlpha = 1; pen.fillStyle = '#24505D'; box(x - 47, 222, 94, 26, 13); box(x - 24, 240, 48, 12, 6) }
  const cabin = h => {
    pen.setTransform(2, 0, 0, 2, 0, 0); pen.clearRect(0, 0, 244, 252)
    if (shown?.id === 'sound') { const v = shown.a_ = shown.a_ === undefined ? shown.v : near(shown.a_, shown.v, 9, h || 1); time += h; for (let i = 0; i < 15; i++) { const tall = 6 + v * 13 * (.42 + .58 * Math.abs(Math.sin(i * 1.7 + time * (2.1 + i % 4 * .7)))) * (1 - ((i - 7) / 11) ** 2); pen.fillStyle = i / 15 < .5 ? '#F78BB6' : '#FF9E7C'; box(6 + i * 15.6, 176 - tall / 2, 9, tall, 4.5) } return }
    const warm = of('air')?.v ?? 20.5, fan = of('fan'), force = fan.f_ = fan.f_ === undefined ? fan.v : near(fan.f_, fan.v, 5, h || 1), tint = shade(WARM, warm); time += h * (.32 + force * .22)
    seat(62, tint, .78); seat(182, '#4FE0EE', .2); pen.lineCap = 'butt'; pen.strokeStyle = '#3F6B77'; pen.lineWidth = 6; pen.beginPath(); pen.ellipse(62, 132, 25, 8, 0, 0, 2 * PI); pen.stroke()
    for (const [at, to, hue, much] of [[26, 46, tint, 1], [98, 78, tint, 1], [146, 166, '#4FE0EE', .5], [218, 198, '#4FE0EE', .5]]) {
      pen.fillStyle = '#5C8794'; box(at - 17, 92, 34, 5, 2.5); if (force < .05) continue; pen.strokeStyle = hue
      pen.lineWidth = 5; for (const side of [-11, 0, 11]) { const p = q => { const e = q * q * (3 - 2 * q); return [at + side * (1 - q * .35) + (to - at) * e + Math.sin(q * 6 + side + time * 2.4) * 3.4 * q, 103 + q * 104] }; for (let i = 0; i < 26; i++) { const q = i / 26, wave = (.5 + .5 * Math.sin((q * 1.9 - time * 1.5 + side * .13) * 2 * PI)) ** 2; pen.globalAlpha = much * min(1, .25 + force / 4) * Math.sin(PI * min(1, q * 1.05)) * wave * .9; pen.beginPath(); pen.moveTo(...p(q)); pen.lineTo(...p(q + .04)); pen.stroke() } } pen.globalAlpha = 1
    }
  }
  for (const k of KNOBS) { k.mark.come = dev.around[first].come; k.a = angle(k); place(k); const e = knobs.children[k.i], wide = k.to - k.from
    pull(e, d => put(k, k.raw + d / 150 * wide), () => put(k, k.v >= k.to ? k.from : k.v + k.step), () => { k.raw = k.v })
    e.addEventListener('keydown', v => { const d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 2, PageDown: -2 }[v.key], to = v.key === 'Home' ? k.from : v.key === 'End' ? k.to : d && k.v + d * k.step; if (to === undefined) return; v.preventDefault(); put(k, to) }) }
  // what a hand would do, one knob after the other
  const PLAN = narrow ? [['fan', 5], ['fan', 1], ['fan', 3]] : [['fan', 5], ['air', 23.5], ['sound', 9], ['fan', 2], ['air', 18.5], ['sound', 5], ['air', 20.5], ['fan', 3], ['sound', 6]]
  write()
  const thing = {
    dev, el, yaw: narrow ? -.08 : -.1, peel: 'cockpit', always: true, glow: () => '#38C6D6', picture: () => $('canvas'),
    at: (W, H) => { const c = narrow ? min((W - 18) / dev.wide, (H - 46) / dev.tall) : min((W - 60) / dev.wide, (H - 58) / (dev.tall + 6), 1.42); return { x: W / 2, foot: H - (narrow ? 26 : 44), c } },
    placed(spot, c) { for (const k of KNOBS) { const [x, y] = spot(k.x, 30, 28), e = knobs.children[k.i]; e.style.cssText = `left:${x.toFixed(1)}px;top:${y.toFixed(1)}px;width:${max(44, 58 * c).toFixed(1)}px` } },
    each() {
      const now = performance.now(), h = min(.05, (now - last) / 1000); last = now; for (const k of KNOBS) { const a = angle(k); if (Math.abs(a - k.a) > .001) { k.a = calm ? a : near(k.a, a, 9, h); place(k) } } if (shown || now < till + 260) cabin(calm ? 0 : h)
      if (shown && now > till) { shown = null; el.classList.remove('setting') } if (!mine && !calm && (next -= h) < 0) { const [id, v] = PLAN[turn++ % PLAN.length], k = KNOBS.find(k => k.id === id); next = 3.4; put(k, v, true); k.raw = k.v }
    },
  }
  return { things: [thing], over: knobs, high: 440, get fine() { return !shown }, resume() { last = performance.now(); page.resume() }, pause() { page.pause() }, calm() { page.resume() } , hand }
}

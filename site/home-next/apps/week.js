// Almanac: the club's calendar for the week of the launch. Behind the hours of each day run its real light and its real water.
import { sunAt, moonAt, tide } from './tides.js'
const { sin, min, max, floor, ceil, round, abs, PI } = Math, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t

// ---- The words
export const strings = {
  en: {
    days: ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'], short: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'], month: 'December 2026', sunrise: 'Sunrise', high: 'High water', undo: 'Undo', redo: 'Redo', to: (a, b) => `${a} to ${b}`,
    say: { plank: 'The new plank', hose: 'Hose test', seal: 'Seal the plank', samples: 'Three greens', first: 'First coat', vote: 'The vote closes', second: 'Second coat', oars: 'Varnish the oars', call: 'Call: Saturday’s route', name: 'Paint the name', slip: 'The slip is ours', launch: 'Heron goes in', sail: 'First sail', soup: 'Soup' },
  },
  fr: {
    days: ['Lundi', 'Mardi', 'Mercredi', 'Jeudi', 'Vendredi', 'Samedi', 'Dimanche'], short: ['Lun', 'Mar', 'Mer', 'Jeu', 'Ven', 'Sam', 'Dim'], month: 'Décembre 2026', sunrise: 'Lever', high: 'Pleine mer', undo: 'Annuler', redo: 'Rétablir', to: (a, b) => `${a} à ${b}`,
    say: { plank: 'La planche neuve', hose: 'Essai au tuyau', seal: 'Reprendre la planche', samples: 'Trois verts', first: 'Première couche', vote: 'Fin du vote', second: 'Deuxième couche', oars: 'Vernir les rames', call: 'Appel : la route', name: 'Peindre le nom', slip: 'La cale est à nous', launch: 'Heron à l’eau', sail: 'Première sortie', soup: 'Soupe' },
  },
}

// ---- The story, day by day: day of the week, from, to, colour, title, who. The other windows tell the same hours.
const STORY = [
  [0, 14, 16.75, 'pink', 'plank', 'theo'], [0, 17, 18, 'aqua', 'hose', 'basile mint'], [1, 7, 7.75, 'pink', 'seal', 'you'], [1, 16.5, 18.25, 'pink', 'samples', 'theo'], [2, 13.5, 16.5, 'pink', 'first', 'nour'],
  [3, 12, 12.5, 'gold', 'vote', ''], [3, 13, 16, 'pink', 'second', 'nour you'], [3, 14, 16.5, 'fire', 'oars', 'theo mint'], [4, 17, 17.5, 'pale', 'call', 'nour basile ines you'], [4, 18, 19.5, 'pink', 'name', 'ines'],
  [5, 9, 10, 'aqua', 'slip', ''], [5, 10, 11, 'gold', 'launch', 'nour basile theo mint ines you'], [5, 11, 13.75, 'pink', 'sail', 'you nour basile ines'], [5, 12, 13.25, 'fire', 'soup', 'ines'],
]
const NOW = 8 + 10 / 60, NEED = 2.4 // Saturday, ten past eight, as in Tides; the water Heron needs on the slip

// ---- The light. For each height of the sun, the colour of the sky before noon, then after it: dawn is pink, dusk is orange.
const SKIES = {
  a: [[-18, '140A36', '140A36'], [-13, '1B0F4A', '1B0F48'], [-9, '32207C', '33196A'], [-6, '6A3C9E', '6E2F86'], [-3.5, 'AE5CA6', 'B24C82'], [-1, 'E67F9E', 'EE7658'], [1, 'F2A19A', 'FA9A54'], [3.5, 'DDA0B8', 'EBA57A'], [7, 'B49AD8', 'C29CB8'], [11, '9A88DC', '9C88D6'], [16, '8E7CDA', '8E7CDA']],
  b: [[-18, '140A36', '140A36'], [-13, '1B0F4A', '1B0F48'], [-9, '32207C', '33196A'], [-6, '6A3C9E', '6E2F86'], [-3.5, 'B262A8', 'B84E84'], [-1, 'EE8CA8', 'F47E5E'], [1, 'FBB3A6', 'FFAE68'], [3.5, 'F0C0C8', 'F8C49C'], [7, 'D4C2EE', 'E2C4D0'], [11, 'C2B6F2', 'C6B8EC'], [16, 'BAAEF0', 'BAAEF0']],
  c: [[-18, '140A36', '140A36'], [-13, '1A0E48', '1A0E46'], [-9, '2A1A6A', '2C165E'], [-6, '552F8C', '5A2878'], [-3.5, '964A9A', '9A4078'], [-1, 'D8708E', 'E06A50'], [1, 'E58A8A', 'EE8A48'], [3.5, 'BC7CA8', 'C87E78'], [7, '8264BA', '8A64AC'], [11, '6248B2', '6448AE'], [16, '5840AC', '5840AC']],
}
const SKY = SKIES[new URLSearchParams(globalThis.query ?? '').get('sky') ?? 'a'].map(([a, ...c]) => [a, ...c.map(s => [0, 2, 4].map(i => parseInt(s.slice(i, i + 2), 16)))])
const light = t => {
  const alt = sunAt(t).alt, side = ((t % 24) + 24) % 24 > 12.07 ? 2 : 1; let i = 1; while (i < SKY.length - 1 && alt > SKY[i][0]) i++
  const a = SKY[i - 1], b = SKY[i], k = clamp((alt - a[0]) / (b[0] - a[0]), 0, 1), m = moonAt(t), moon = clamp(-4 - alt, 0, 8) / 8 * m.lit * clamp(sin(m.alt * PI / 180) * 1.25, 0, 1) // the moon, nearly full that week
  return `rgb(${[46, 48, 92].map((v, n) => round(mix(a[side][n], b[side][n], k) + v * moon * .62)).join()})`
}

// ---- Hours are decimal, counted from Saturday 0 h; a day of the week is 0 for Monday.
const two = n => String(n).padStart(2, '0'), clock = h => { const m = round((((h % 24) + 24) % 24) * 60); return `${two(floor(m / 60) % 24)}:${two(m % 60)}` }
const start = d => (d - 5) * 24, dayOf = h => floor(h / 24 + 1e-6) + 5, WIDE = .1 // WIDE: the part of a day's width that one metre of water takes
const FACES = {}

export const app = {
  id: 'week', name: { en: 'Almanac', fr: 'Almanach' }, width: 960, height: 600, small: { width: 216, height: 256 }, glow: '#7A4BB0',
  html: t => `<div class="days">${t.short.map((d, i) => `<div class="day" data-d="${i}"><svg class="sea" aria-hidden="true"><path class="water"/><path class="slip"/><path class="edge"/></svg></div>`).join('')}<div class="hand" aria-hidden="true"><b></b></div></div>
<div class="hours" aria-hidden="true">${Array.from({ length: 23 }, (_, i) => `<i style="top:${((i + 1) / 24 * 100).toFixed(3)}%">${i + 1}</i>`).join('')}</div>
<div class="heads">${t.days.map((d, i) => `<div class="head" data-d="${i}"><b>${21 + i}</b><span>${d}</span><i>${t.short[i]}</i></div>`).join('')}</div>
<header><svg class="wins" viewBox="0 0 48 12" aria-hidden="true"><circle cx="6" cy="6" r="5.5"/><circle cx="24" cy="6" r="5.5"/><circle cx="42" cy="6" r="5.5"/></svg><strong>${t.month}</strong><p class="facts"><span>${t.sunrise} <b>08:06</b></span><span>${t.high} <b>12:58</b></span></p><button type="button" class="undo" data-do="undo">${t.undo}</button><button type="button" class="redo" data-do="redo">${t.redo}</button></header>`,

  mount(el, changed, t) {
    const $ = s => el.querySelector(s), days = [...el.querySelectorAll('.day')], hand = $('.hand'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches
    let list = STORY.map(([d, a, b, hue, key, who], id) => ({ id, a: start(d) + a, b: start(d) + b, hue, title: t.say[key], who: who.split(' ').filter(Boolean), slip: key === 'launch' })), serial = list.length
    let past = [], next = [], shape = 'small', told = 0, last = 0, timer = 0, hour = NOW, held = null, W = 0, H = 0, day = 5
    const nodes = new Map()
    const tell = () => { told ||= requestAnimationFrame(function go(now) { if (now - last < 32) { told = requestAnimationFrame(go); return } told = 0; last = now; changed() }) }

    // ---- one day: its light, then its water, from the right edge
    const backdrop = () => {
      for (const e of el.querySelectorAll('[data-d]')) e.classList.toggle('on', +e.dataset.d === day)
      const shown = days.find(d => d.offsetWidth); W = shown.offsetWidth; H = shown.offsetHeight
      days.forEach((e, i) => {
        const o = start(i), K = W * WIDE, X = m => (W - m * K).toFixed(1), Y = n => (n / 144 * H).toFixed(1), sea = Array.from({ length: 145 }, (_, n) => tide(o + n / 6)), line = sea.map((m, n) => `${n ? 'L' : 'M'}${X(m)} ${Y(n)}`).join('')
        e.style.backgroundImage ||= `linear-gradient(${Array.from({ length: 73 }, (_, n) => light(o + n / 3)).join()})`
        const s = e.firstElementChild, p = s.children; s.setAttribute('width', W); s.setAttribute('height', H); p[0].setAttribute('d', `${line}L${W} ${H}L${W} 0Z`); p[2].setAttribute('d', line)
        p[1].setAttribute('d', `M${X(NEED)} 0${sea.map((m, n) => `L${X(max(NEED, m))} ${Y(n)}`).join('')}L${X(NEED)} ${H}Z`)
      })
    }

    // ---- the events: side by side when they share an hour
    const lanes = all => {
      const out = new Map(), sorted = [...all].sort((p, q) => p.a - q.a || q.b - p.b || p.id - q.id); let group = [], end = -1e9
      const close = () => { const n = max(0, ...group.map(g => g.lane + 1)); for (const g of group) { let w = 1; while (g.lane + w < n && !group.some(o => o.lane === g.lane + w && o.e.a < g.e.b && o.e.b > g.e.a)) w++; out.set(g.e.id, [g.lane / n, w / n]) } group = [] }
      for (const e of sorted) { if (e.a >= end) { close(); end = -1e9 } let lane = 0; while (group.some(g => g.lane === lane && g.e.b > e.a)) lane++; group.push({ e, lane }); end = max(end, e.b) } close(); return out
    }
    const node = e => {
      let n = nodes.get(e.id); if (n) return n
      n = document.createElement('div'); n.className = 'event'; n.dataset.id = e.id; n.tabIndex = 0; n.setAttribute('role', 'button'); n.innerHTML = '<svg class="wet" aria-hidden="true"><path class="deep"/><path class="glint"/><path class="edge"/></svg><b></b><span></span><i class="grip"></i>'; nodes.set(e.id, n); return n
    }
    const draw = () => {
      const seen = new Set()
      days.forEach((day, d) => {
        const o = start(d), all = list.filter(e => dayOf(e.a) === d), L = lanes(all), gap = shape === 'small' ? 1.5 : 1, room = W - (shape === 'small' ? 34 + 6 : 3 + 5), left = shape === 'small' ? 34 : 3
        for (const e of all.sort((p, q) => p.a - q.a)) {
          const n = node(e), [l, w] = L.get(e.id), x = left + room * l, wide = room * w - (l + w < .999 ? 2 : 0), y = (e.a - o) / 24 * H + gap, tall = (e.b - e.a) / 24 * H - gap * 2; seen.add(e.id)
          n.className = `event ${e.hue}${tall < 32 ? ' line' : ''}${e.b <= NOW ? ' done' : ''}${held?.e.id === e.id ? ' held' : ''}`; n.style.cssText = `left:${x.toFixed(1)}px;width:${wide.toFixed(1)}px;top:${y.toFixed(1)}px;height:${tall.toFixed(1)}px`
          n.children[1].textContent = e.title; n.children[2].textContent = tall < 32 ? clock(e.a) : wide > 100 ? t.to(clock(e.a), clock(e.b)) : clock(e.a); n.setAttribute('aria-label', `${e.title}, ${t.days[d]}, ${t.to(clock(e.a), clock(e.b))}`)
          // the sea passes over it too: the same curve, seen through the block
          const K = W * WIDE, right = x + wide, at = v => clamp(W - tide(o + (v + y) / H * 24) * K - x, -2, wide + 3), pts = []; for (let v = 0; v < tall + 4; v += 4) pts.push([at(min(v, tall)), min(v, tall)])
          const path = n.firstElementChild.children, curve = pts.map(([a, b], i) => `${i ? 'L' : 'M'}${a.toFixed(1)} ${b.toFixed(1)}`).join(''); n.firstElementChild.setAttribute('width', wide); n.firstElementChild.setAttribute('height', tall)
          path[0].setAttribute('d', `${curve}L${wide + 2} ${tall}L${wide + 2} 0Z`); path[2].setAttribute('d', curve); let g = ''
          for (let v = 3; v < tall; v += 3) { const a = at(v), s = sin((v + y) * 1.7) * .5 + .5; if (a < wide - 3) g += `M${(a + 2 + s * 9).toFixed(1)} ${v}h${max(2, (wide - a) * (.25 + .5 * (sin((v + y) * 2.9) * .5 + .5))).toFixed(1)}` } path[1].setAttribute('d', g || 'M0 0')
          if (n.parentNode !== day) day.append(n)
        }
      })
      for (const [id, n] of nodes) if (!seen.has(id)) { n.remove(); nodes.delete(id) }
      const at = shape === 'small' ? hour : NOW; hand.style.top = `${(at / 24 * H).toFixed(2)}px`; hand.firstElementChild.textContent = clock(at)
      $('.undo').disabled = !past.length; $('.redo').disabled = !next.length
    }

    // ---- what the hand does: take an event, move it, stretch it by its foot
    const keep = () => { past.push(list.map(e => ({ ...e }))); next = []; if (past.length > 100) past.shift() }
    const back = (from, to) => { if (!from.length) return; to.push(list); list = from.pop(); draw(); tell() }
    const where = e => { const r = days.map(d => d.getBoundingClientRect()), d = max(0, r.findIndex((q, i) => q.width && e.clientX < q.right || i === 6)), q = r[d]; return start(d) + clamp((e.clientY - q.top) / q.height, 0, 1) * 24 }
    const QUARTER = h => round(h * 4) / 4
    $('.days').addEventListener('pointerdown', p => {
      const n = p.target.closest('.event'); if (!n || p.button) return; const e = list.find(e => e.id === +n.dataset.id), foot = p.target.closest('.grip'); held = { e: { ...e }, grab: where(p), foot, moved: false, x: p.clientX, y: p.clientY, before: list.map(e => ({ ...e })) }; n.setPointerCapture(p.pointerId); n.focus({ preventScroll: true }); p.preventDefault()
      n.onpointermove = m => {
        if (!held.moved && abs(m.clientX - held.x) + abs(m.clientY - held.y) < 4) return; held.moved = true; const long = held.e.b - held.e.a, h = where(m), it = list.find(q => q.id === held.e.id)
        if (foot) it.b = clamp(QUARTER(h), it.a + .25, start(dayOf(it.a)) + 24)
        else { const d = dayOf(min(h, start(6) + 23.99)), inDay = h - start(d) - (held.grab - held.e.a); it.a = start(d) + clamp(QUARTER(inDay), 0, 24 - long); it.b = it.a + long }
        draw(); tell()
      }
      n.onpointerup = n.onpointercancel = () => { n.onpointermove = n.onpointerup = n.onpointercancel = null; if (held?.moved) { past.push(held.before); next = [] } held = null; draw(); tell() }
    })
    el.addEventListener('keydown', k => {
      if ((k.metaKey || k.ctrlKey) && k.key.toLowerCase() === 'z') { k.preventDefault(); k.shiftKey ? back(next, past) : back(past, next); return }
      const n = k.target.closest?.('.event'); if (!n) return; const e = list.find(e => e.id === +n.dataset.id), s = { ArrowUp: -.25, ArrowDown: .25, ArrowLeft: -24, ArrowRight: 24 }[k.key]; if (!s) return; k.preventDefault()
      const day = start(dayOf(e.a)); if (k.shiftKey) { if (abs(s) > 1) return; const b = clamp(e.b + s, e.a + .25, day + 24); if (b === e.b) return; keep(); list.find(q => q.id === e.id).b = b }
      else { const a = abs(s) > 1 ? e.a + s : clamp(e.a + s, day, day + 24 - (e.b - e.a)); if (a === e.a || a < start(0) || a >= start(7)) return; keep(); const it = list.find(q => q.id === e.id), long = it.b - it.a; it.a = a; it.b = a + long } draw(); n.focus({ preventScroll: true }); tell()
    })
    el.addEventListener('click', c => { const b = c.target.closest('[data-do]'), h = c.target.closest('.head'); if (h) { day = +h.dataset.d; backdrop(); draw(); tell() } if (b) b.dataset.do === 'undo' ? back(past, next) : back(next, past) })

    // ---- on the pond the hand goes down the day, slowly
    const tick = () => { hour += .014; if (hour > 13.95) hour = NOW; hand.style.top = `${(hour / 24 * H).toFixed(2)}px`; const s = clock(hour); if (hand.firstElementChild.textContent !== s) hand.firstElementChild.textContent = s; hand.style.opacity = clamp(min((hour - NOW) * 5, (13.95 - hour) * 5), 0, 1).toFixed(2); tell() }
    const live = on => { clearInterval(timer); timer = on && shape === 'small' && !calm ? setInterval(tick, 100) : 0; if (shape !== 'small') hand.style.opacity = 1 }
    const wear = name => { shape = name; backdrop(); draw(); live(true); tell() }
    shape = el.classList.contains('full') ? 'full' : el.classList.contains('narrow') ? 'narrow' : 'small'; if (shape === 'small') hour = 10.4; backdrop(); draw(); live(true); requestAnimationFrame(tell)
    return { pause() { live(false) }, resume() { live(true) }, shape: wear, get list() { return list } }
  },
}

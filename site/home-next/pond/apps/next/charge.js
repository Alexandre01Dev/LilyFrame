// The charging post: what goes into the car battery. Three steps and large things to touch: one stands in front of it with cold hands
import { $, $$, sin, min, max, round, floor, clamp, mix, calm, number, clock, face } from '../tools.js'

const FLOW = [0, .1, .42, .78, .95, 1, .99, 1, .97, .99, .94, .97, .92, .95, .9, .93, .91, .88, .9, .86], N = 40
const FULL = 20, KW = 7, DAY = .32, NIGHT = .19 // the battery in kWh, what goes in, the price of one kWh
const W = {
  en: {
    other: 'Français', on: 'Charging', off: 'Stopped', full: 'Charged', wait: 'Charging tonight', stop: 'Stop', start: 'Start now', fresh: 'New charge', limit: 'Limit', left: m => `${m} left`, to: p => `up to ${p}`, all: p => `${p} in all`,
    how: 'How far to charge', next: 'Next', when: 'When?', soon: 'Now', ready: h => `ready at ${h}`, night: 'Tonight', after: 'from 23:00', badge: 'Badge', show: 'Show your badge', hello: 'Hello', yes: 'Badge accepted', span: (a, b) => `${a} to ${b}`, battery: 'Battery', bye: 'Fair wind.',
  },
  fr: {
    other: 'English', on: 'En charge', off: 'Arrêtée', full: 'Chargée', wait: 'Recharge cette nuit', stop: 'Arrêter', start: 'Commencer', fresh: 'Nouvelle charge', limit: 'Limite', left: m => `encore ${m}`, to: p => `jusqu’à ${p}`, all: p => `${p} en tout`,
    how: 'Jusqu’où charger', next: 'Suivant', when: 'Quand ?', soon: 'Maintenant', ready: h => `prête à ${h}`, night: 'Cette nuit', after: 'dès 23:00', badge: 'Badge', show: 'Présentez votre badge', hello: 'Bonjour', yes: 'Badge accepté', span: (a, b) => `${a} à ${b}`, battery: 'Batterie', bye: 'Bon vent.',
  },
}
const press = (does, inside, kind, name) => `<button type="button" class="${kind}" data-do="${does}"${name ? ` aria-label="${name}"` : ''}>${inside}</button>`
const SLIP = `<svg class="slip" viewBox="0 0 236 200" aria-hidden="true"><path d="M0 0H236V190${Array.from({ length: 12 }, (_, i) => `L${(226.2 - i * 19.67).toFixed(1)} 199L${(216.3 - i * 19.67).toFixed(1)} 190`).join('')}V0Z"/></svg>`
const EYE = '<svg class="eye" viewBox="0 0 96 96" aria-hidden="true"><circle cx="48" cy="48" r="46"/><path d="M47 24Q27 48 47 72M59 32Q46 48 59 64M71 40Q65 48 71 56"/></svg>'

export default {
  id: 'charge', device: 'post', near: 0, small: [262, 228], glow: '#8F6BFF', name: { en: 'Charging', fr: 'Recharge' }, words: W,
  html: t => `<b class="sum" data-key></b><span class="told" data-key></span><div class="plot" data-key="box"><svg viewBox="0 0 306 150" preserveAspectRatio="none" aria-hidden="true"><path class="area" fill="#5A3490"/><path class="ridge"/></svg><i class="spot"></i></div><p class="left"><span></span><span></span></p><button type="button" class="go" data-do="go" data-key="box">${t.stop}</button>${press('far', '', 'how')}<div class="step" role="group"></div>${press('tongue', '', 'tongue')}`,

  mount(e, changed, t, lang) {
    const [sum, told, left, go, how, step, tongue] = ['.sum', '.told', '.left', '.go', '.how', '.step', '.tongue'].map(s => $(s, e)), P = Array.from({ length: N }, (_, i) => { const a = i / (N - 1) * (FLOW.length - 1), k = floor(a); return mix(FLOW[k], FLOW[min(k + 1, FLOW.length - 1)], a - k) })
    const t0 = Date.now(), poster = { P, power: P[N - 1], sum: 2.38, base: .52, from: 7.82, run: 'on' } // what the poster tells never stops; what one does on the post is `own`
    let own = null, s = poster, l = lang, w = t, mine = lang, at = '', to = 80, night = false, time = 8.17, n = 0, hold = 0, small = true, timer = 0, drag = false, lean = 0, was = 0, back = false
    const pc = v => v + (l === 'fr' ? '\u00a0%' : '%'), euro = v => l === 'fr' ? number(v, l, 2) + '\u00a0€' : '€' + number(v, l, 2), mins = h => round(h * 60), long = m => m < 60 ? `${max(1, m)}\u00a0min` : `${floor(m / 60)}\u00a0h\u00a0${String(m % 60).padStart(2, '0')}`
    const level = (c = s) => min(1, c.base + c.sum / FULL), need = () => max(0, to / 100 - level()) * FULL, rest = () => mins(need() / KW), speak = v => { l = e.lang = v; w = W[v]; tongue.lang = v === 'fr' ? 'en' : 'fr' }

    // the first view: the curve of the poster, and under it how long still
    const X = i => i / (N - 1) * 276, Y = v => 146 - v * 128, draw = () => {
      const { P, run } = s, on = run === 'on', wait = run === 'wait', [a, b] = left.children; let d = `M0 ${Y(P[0]).toFixed(1)}`; for (let i = 1; i < P.length; i++) d += `L${X(i).toFixed(1)} ${Y(P[i]).toFixed(1)}`; $('.ridge', e).setAttribute('d', d); $('.area', e).setAttribute('d', d + 'V150H0Z')
      $('.spot', e).style.cssText = wait ? '' : `left:${X(P.length - 1) / 306 * 100}%;top:${(Y(P.at(-1)) / 150 * 100).toFixed(2)}%`; sum.textContent = wait ? '23:00' : number(s.sum, l, 2) + ' kWh'; told.textContent = on ? `${w.on}, ${number(s.power * 7.4, l)} kW` : s.done ? w.full : w[run]
      go.textContent = on ? w.stop : wait ? w.start : w.fresh; how.innerHTML = `<em>${w.limit}</em>${pc(to)}`; tongue.textContent = w.other; a.textContent = on ? w.left(long(rest())) : wait ? w.ready(clock(23 + rest() / 60)) : `${w.battery}, ${pc(round(level() * 100))}`; b.textContent = euro(wait ? need() * NIGHT : s.sum * DAY)
      e.classList.toggle('stopped', !on); e.classList.toggle('wait', wait); e.classList.toggle('off', run === 'off'); if (at === 'far') pull(to); changed()
    }

    // the steps, one over the other in the same place: how far, when, the badge; and the receipt
    const views = {
      far: () => `<b class="sum"></b><span class="told"></span><div class="tank" role="slider" tabindex="0" aria-label="${w.how}" aria-valuemax="100"><i class="cell"><u></u><u></u></i><i class="bolt"><svg viewBox="82 22 142 128" aria-hidden="true"><path d="M164 24L101 97H146L131 148L204 72H159Z" fill="#FFD35C" stroke="#342748" stroke-width="6" stroke-linejoin="round"/></svg></i></div><p class="foot">${level() < .79 ? press('to 80', pc(80), '') : ''}${press('to 100', pc(100), '')}${press('next', s.run === 'off' ? w.next : 'OK', 'yes')}</p>`,
      when: () => `<b class="sum">${w.when}</b>${press('far', w.to(pc(to)), 'told')}${press('soon', `<span>${w.soon}<em>${w.ready(clock((mins(time) + rest()) / 60))}</em></span>${euro(need() * DAY)}`, 'pick yes')}${press('night', `<span>${w.night}<em>${w.after}</em></span>${euro(need() * NIGHT)}`, 'pick')}`,
      badge: () => `<b class="sum">${w.badge}</b>${press('when', `${night ? w.night : w.soon}, ${euro(need() * (night ? NIGHT : DAY))}`, 'told')}${press('show', `${EYE}<i class="card you">${face('you')}</i><span>${w.show}</span>`, 'read')}`,
      paper: () => {
        const from = clock(s.from), till = clock(s.till), a = round(s.base * 100), b = round(level() * 100) // the same hour, the same level: said once
        return `<div class="paper">${SLIP}<b class="sum">${euro(s.sum * DAY)}</b><span class="told">${number(s.sum, l, 2)} kWh</span><dl><dt>${from === till ? from : w.span(from, till)}</dt><dd>${long(mins(s.till) - mins(s.from))}</dd><dt>${w.battery}</dt><dd>${a === b ? pc(b) : w.span(a, pc(b))}</dd></dl><p class="bye">${w.bye}</p></div><p class="foot">${press('far', w.fresh, 'yes')}</p>`
      },
    }
    const open = (v, stay) => { at = e.dataset.at = v; go.inert = how.inert = !!v; step.inert = !v; if (v) { step.className = 'step'; step.innerHTML = views[v](); if (v === 'far') pull(to); step.setAttribute('aria-label', $('.sum', step).textContent) } if (!stay) (v ? $('.yes,.read', step) : s.run === 'off' ? go : how).focus({ preventScroll: true }); changed() }
    const pull = v => {
      const now = round(level() * 100), tank = $('.tank', step), [a, b] = $('.cell', tank).children; to = clamp(round(v), min(99, now + 1), 100); $('.sum', step).textContent = pc(to); $('.told', step).textContent = `${long(rest())}, ${w.all(euro(s.run === 'on' ? (s.sum + need()) * DAY : need() * (s.run === 'wait' ? NIGHT : DAY)))}`
      tank.style.cssText = `--to:${(to * 1.94).toFixed(1)}px;--in:${(level() * 194).toFixed(1)}px;--lean:${lean.toFixed(1)}deg`; b.textContent = `${w.battery}, ${pc(now)}`; tank.setAttribute('aria-valuemin', now + 1); tank.setAttribute('aria-valuenow', to); tank.setAttribute('aria-valuetext', `${pc(to)}, ${$('.told', step).textContent}`); for (const b of $$('[data-do^=to]', step)) b.setAttribute('aria-pressed', b.dataset.do === 'to ' + to); changed()
    }
    const end = done => { own ??= { ...poster, P: [...P] }; Object.assign(own, { run: 'off', done, till: time }); if (!small) { s = own; draw(); open('paper') } }
    const begin = () => { s = own = { P: night ? Array(N).fill(0) : [0], power: 0, sum: 0, base: level(), from: time, run: night ? 'wait' : 'on' }; draw(); open('') }

    /** Once in 800 ms. Both charges go on, the poster's and one's own, also while the post is closed; after a pause they catch up. What waits (the badge that is read) waits here too. */
    const beat = () => {
      if (calm && small) return; const now = 8.17 + (Date.now() - t0) / 36e5, h = now - time; time = now; n++
      for (const c of [poster, own]) if (c?.run === 'on') { c.power += (.93 + .05 * sin(n * .7) - c.power) * .4; c.P.push(c.power); if (c.P.length > N) c.P.shift(); c.sum += c.power * 7.4 * h }
      if (hold && !back && !--hold) begin(); else if ((own ? own.run === 'on' : !small && !back) && level(own ?? poster) * 100 >= to) end(true); else if (s.run === 'on') draw(); else changed()
    }

    const DO = {
      go: () => { if (s.run === 'on') end(); else if (s.run === 'wait') { Object.assign(s, { run: 'on', from: time, P: [0] }); draw() } else DO.far() }, far: () => { if (s.run === 'off' && level() > .98) Object.assign(s, { base: .52, sum: 0 }); if (to <= level() * 100) to = level() < .79 ? 80 : 100; open('far') }, // a full car goes out, and comes back
      when: () => open('when'), to: v => pull(v), next: () => { open(s.run === 'off' ? 'when' : ''); draw() }, soon: () => { night = false; open('badge') }, night: () => { night = true; open('badge') },
      show: () => { if (hold) return; hold = 2; step.className = 'step ok'; $('.sum', step).textContent = w.hello; $('.told', step).outerHTML = `<span class="told" role="status">${w.yes}</span>`; changed() }, tongue: () => { speak(mine = l === 'fr' ? 'en' : 'fr'); if (at && !hold) open(at, true); draw(); tongue.focus({ preventScroll: true }) },
    }
    e.onclick = v => { const b = v.target.closest('button'); if (b && v.detail < 2) { const [k, n] = b.dataset.do.split(' '); DO[k](+n) } } // the second half of a double click would send the receipt away
    e.onkeydown = v => {
      const k = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[v.key], o = v.target, l = $$('button', step); if (v.key === 'Escape' && at) { hold = 0; open({ when: 'far', badge: 'when' }[at] ?? ''); draw() } else if (k && o.className === 'tank') pull(to + k); else if (k && l.includes(o)) l.at((l.indexOf(o) + (v.key === 'ArrowDown' ? 1 : v.key === 'ArrowUp' ? -1 : k)) % l.length).focus(); else return
      v.preventDefault(); v.stopPropagation()
    }
    const move = v => { let p = (v.offsetX - 14) / 1.94; for (const k of [80, 100]) if (Math.abs(p - k) < 3) p = k; lean = clamp((p - to) * 5, -16, 16); pull(p) } // 80 and 100 hold a little
    e.onpointerdown = v => { if (v.target.className === 'tank') { drag = true; v.target.setPointerCapture(v.pointerId); move(v) } }; e.onpointermove = v => { if (drag) move(v) }; e.onlostpointercapture = () => { drag = false; lean = 0; if (at === 'far') pull(to) }

    const wear = v => { s = v ? poster : own ?? poster; speak(v ? lang : mine); draw() }; open('', true); wear(true)
    return {
      shape(mode) { small = mode === 'small'; if (small) { hold = 0; open('', true) } back = small; was = small ? 0 : was; wear(small) },
      /** While the post goes away it already tells what the poster will tell. */
      grow(o) { e.style.setProperty('--o', o.toFixed(3)); if (o !== was && o < was !== back) wear(back = !back); was = o },
      pause() { clearInterval(timer); timer = 0 }, resume() { if (!timer) timer = setInterval(beat, 800) },
    }
  },
}

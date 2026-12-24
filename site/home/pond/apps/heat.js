// The thermostat: its colour is the warmth. The page becomes the wall, its dial the thermostat on it
import { $, $$, PI, sin, cos, round, atan2, clamp, shade, number } from './tools.js'
const WARMTH = [[14, '#4C8DFF'], [17, '#56C5E8'], [19, '#9AD268'], [21.5, '#FFB534'], [24, '#FF8038'], [28, '#EE4035']]
const turn = (r, a, b) => { const p = t => `${(84 + r * sin(t)).toFixed(2)} ${(84 - r * cos(t)).toFixed(2)}`; return `M${p(a)}A${r} ${r} 0 ${b - a > PI ? 1 : 0} 1 ${p(b)}` }
export default {
  id: 'heat', device: 'wall', near: 0, small: [160, 256], glow: '#FFB534', name: { en: 'Thermostat', fr: 'Thermostat' },
  words: { en: { dial: 'Temperature', on: 'The heating is on', off: 'Nothing to do', cool: 'The room is cooling down', less: 'Cooler', more: 'Warmer', rooms: ['Living room', 'Kitchen', 'Bedroom'] }, fr: { dial: 'Température', on: 'Le chauffage tourne', off: 'Rien à faire', cool: 'La pièce refroidit', less: 'Moins chaud', more: 'Plus chaud', rooms: ['Salon', 'Cuisine', 'Chambre'] } },
  html: t => `<i class="glass"></i><div class="dial" data-key role="slider" tabindex="0" aria-label="${t.dial}" aria-valuemin="14" aria-valuemax="28"><svg viewBox="0 0 168 168" aria-hidden="true"><path class="track" d="${turn(68, -2.36, 2.36)}"/><path class="warm"/><circle class="knob" r="11"/></svg><b></b></div><div class="told"><strong data-key></strong><span data-key></span></div><div class="rooms">${t.rooms.map((r, i) => `<button type="button" data-room="${i}"><b></b><span>${r}</span></button>`).join('')}</div>`,
  mount(e, changed, t, lang) {
    const T = [21.5, 19, 17], dial = $('.dial', e), rooms = $$('.rooms button', e), at = v => -2.36 + (v - 14) / 14 * 4.72, handle = { glow: '#FFB534' }; let on = 0
    const draw = () => {
      const v = T[on], a = at(v), text = number(v, lang) + '°'; handle.glow = shade(WARMTH, v); e.style.setProperty('--warm', handle.glow); $('.warm', e).setAttribute('d', v > 14.05 ? turn(68, -2.36, a) : ''); $('.knob', e).setAttribute('cx', 84 + 68 * sin(a)); $('.knob', e).setAttribute('cy', 84 - 68 * cos(a)); $('.dial b', e).textContent = text; $('strong', e).textContent = t.rooms[on]; $('.told span', e).textContent = v > 20 ? t.on : v < 17 ? t.cool : t.off
      dial.setAttribute('aria-valuenow', v); dial.setAttribute('aria-valuetext', `${t.rooms[on]}, ${text}`); rooms.forEach((b, i) => { $('b', b).textContent = number(T[i], lang) + '°'; b.setAttribute('aria-pressed', i === on) }); handle.tint?.(handle.glow); changed()
    }
    const pull = m => { const a = atan2(m.offsetX - dial.clientWidth / 2, -(m.offsetY - dial.clientHeight / 2)); T[on] = round(clamp(14 + (clamp(a, -2.36, 2.36) + 2.36) / 4.72 * 14, 14, 28) * 2) / 2; draw() }
    dial.addEventListener('pointerdown', m => { dial.setPointerCapture(m.pointerId); pull(m); dial.onpointermove = pull }); for (const n of ['pointerup', 'pointercancel']) dial.addEventListener(n, () => { dial.onpointermove = null })
    dial.addEventListener('keydown', m => { const d = { ArrowUp: .5, ArrowRight: .5, ArrowDown: -.5, ArrowLeft: -.5 }[m.key]; if (d) { m.preventDefault(); T[on] = clamp(T[on] + d, 14, 28); draw() } }); $('.rooms', e).addEventListener('click', m => { const b = m.target.closest('button'); if (b) { on = +b.dataset.room; draw() } }); draw(); return handle
  },
}

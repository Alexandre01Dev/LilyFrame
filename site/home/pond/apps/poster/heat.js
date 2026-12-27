// The poster of the thermostat: its closed window alone, for the opening of the page. Nothing moves in it. On the wall: ../heat.js
import { sin, cos } from '../tools.js'
const point = a => `${(84 + 68 * sin(a)).toFixed(2)} ${(84 - 68 * cos(a)).toFixed(2)}`, turn = (a, b, far) => `M${point(a)}A68 68 0 ${far} 1 ${point(b)}`, AT = -2.36 + 7.5 / 14 * 4.72 // 21.5, between 14 and 28
export default {
  id: 'p-heat', device: 'wall', near: 0, small: [160, 256], glow: '#FFB534', name: { en: 'Thermostat', fr: 'Thermostat' },
  words: { en: { now: '21.5°', room: 'Living room', on: 'The heating is on' }, fr: { now: '21,5°', room: 'Salon', on: 'Le chauffage tourne' } },
  html: t => `<div class="dial"><svg viewBox="0 0 168 168" aria-hidden="true"><path class="track" d="${turn(-2.36, 2.36, 1)}"/><path class="warm" d="${turn(-2.36, AT, 0)}"/><circle class="knob" cx="${84 + 68 * sin(AT)}" cy="${84 - 68 * cos(AT)}" r="11"/></svg><b>${t.now}</b></div><div class="told"><strong>${t.room}</strong><span>${t.on}</span></div>`,
  mount: () => ({ pause() {}, resume() {} }),
}

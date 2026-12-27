// Compiled before, open sooner: one small interface opened twice, side by side, on one clock. At rest both are open and say what was
// measured; the clock runs once when the section arrives, then at each press of the button. The interface is that of the measure.
import { FIGURES, strings } from './words.js'

const SLOW = 15, LAST = 231, mid = ([a, b]) => (a + b) / 2
const hud = h => `<div class="hud"><p class="life"><span>${h.health}</span><b>72</b></p><i></i><ul>${h.items.map(([name, n, rank]) => `<li class="${rank}"><span>${name}</span><b>${n}</b></li>`).join('')}</ul></div>`

export function race(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, range = f => `${f.open[0]} ${t.to} ${f.open[1]}`
  root.classList.add('race-section')
  root.innerHTML = `<div class="words"><h2>${t.title.map(s => `<span>${s}</span>`).join(' ')}</h2><p class="lead">${t.lead}</p>${calm ? '' : `<button type="button" class="again">${t.again}</button>`}<p class="js">${t.js} <a href="../computer/page/?lang=${lang}">${t.unbound}</a></p></div>
  <div class="sides"><p class="aloud">${t.aloud}</p>${FIGURES.map((f, i) => `<div class="side s${i}" aria-hidden="true"><p class="name">${t.sides[i]}</p><div class="screen">${hud(t.hud)}</div>
    <p class="clock"><b>${range(f)}</b> ${t.ms}</p><div class="track"><i style="--at:${mid(f.open) / LAST}"></i></div><p class="memory">${t.memory(f.memory)}</p></div>`).join('')}<p class="slow" aria-hidden="true">${t.slow}</p></div>
  <div class="small"><p>${t.note}</p></div>`
  const both = root.querySelector('.sides'), sides = [...root.querySelectorAll('.side')], clocks = sides.map(s => s.querySelector('.clock b')), bars = sides.map(s => s.querySelector('.track i'))
  let start = 0, frame = 0
  const put = ms => sides.forEach((s, i) => { const at = mid(FIGURES[i].open), open = ms >= at; s.classList.toggle('opening', !open); clocks[i].textContent = open ? range(FIGURES[i]) : Math.max(0, Math.floor(ms)); bars[i].style.setProperty('--now', Math.min(1, ms / at)) })
  const turn = now => { const ms = (now - start) / SLOW; put(ms); frame = ms < LAST ? requestAnimationFrame(turn) : 0; if (!frame) both.classList.remove('running') }
  const play = () => { cancelAnimationFrame(frame); start = performance.now() + 250; both.classList.add('running'); put(0); frame = requestAnimationFrame(n => { start = Math.max(start, n); turn(n) }) }
  root.querySelector('.again')?.addEventListener('click', play)
  // once by itself, when the two screens are in view
  if (!calm) new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); if (!frame) play() }, { threshold: .7 }).observe(both)
  return {}
}

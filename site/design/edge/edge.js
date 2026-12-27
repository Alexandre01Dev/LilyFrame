// The pink line between two contents. The hidden slider is the real control for the keyboard and screen readers; the hand pulls the line.
export function edge(root) {
  const slide = root.querySelector('.slide'), line = root.querySelector('.edge'), parts = ['.before', '.after'].map(s => root.querySelector(s))
  const rest = parseFloat(root.style.getPropertyValue('--cut')) || 46, calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  let at = rest, goal = rest, frame = 0, mine = false, box, hold
  const put = v => { at = Math.max(0, Math.min(100, v)); root.style.setProperty('--cut', at + '%'); parts[0].inert = at < 30; parts[1].inert = at > 70 }
  const go = (to, ms, ease, late = 0) => { cancelAnimationFrame(frame); goal = to; if (calm) return put(to); const from = at, start = performance.now() + late
    frame = requestAnimationFrame(function step(now) { const k = Math.max(0, Math.min(1, (now - start) / ms)); put(from + (to - from) * ease(k)); if (k < 1) frame = requestAnimationFrame(step) }) }
  // the words are read where they are shown, under the box, so they are always in the language of the page
  const tell = () => { const [a, b] = parts.map(p => document.getElementById(p.getAttribute('aria-labelledby')).innerText.trim()), n = Math.round(goal), of = v => v + (document.documentElement.lang === 'fr' ? '\u00a0%' : '%')
    slide.setAttribute('aria-valuetext', n < 1 ? b : n > 99 ? a : `${a} ${of(n)}, ${b} ${of(100 - n)}`) }
  const settle = () => { goal = at; slide.value = at; tell() }
  slide.addEventListener('focus', tell)
  slide.addEventListener('input', () => { mine = true; go(+slide.value, 160, k => 1 - (1 - k) ** 3); tell() })
  root.addEventListener('pointerdown', () => { mine = true; cancelAnimationFrame(frame); settle() }, true)
  line.addEventListener('pointerdown', e => { if (e.button) return; e.preventDefault(); line.setPointerCapture(e.pointerId); line.classList.add('held'); box = root.getBoundingClientRect(); hold = e.clientX - box.width * at / 100 })
  line.addEventListener('pointermove', e => { if (line.hasPointerCapture(e.pointerId)) put((e.clientX - hold) / box.width * 100) })
  line.addEventListener('lostpointercapture', () => { line.classList.remove('held'); settle() })
  slide.value = rest; tell()
  // the first time it is seen the line glides once to its place, to say that it moves; the first gesture stops it
  if (calm) return
  put(parseFloat(root.dataset.from) || 70)
  new IntersectionObserver((seen, eye) => { if (!seen.some(e => e.isIntersecting)) return; eye.disconnect(); if (!mine) go(rest, 1500, k => k * k * (3 - 2 * k), 500) }, { threshold: .6 }).observe(root)
}

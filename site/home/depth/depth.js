// For the browsers without scroll timelines: how far one is from the pond to the section under it, 0 to 1 (depth.css).
if (!CSS.supports('animation-timeline', 'scroll()') && !matchMedia('(prefers-reduced-motion:reduce)').matches) {
  const root = document.documentElement; let asked = 0, last = -1
  const tell = () => { asked = 0; const go = Math.min(1, scrollY / Math.max(innerHeight, 660)); if (go !== last) root.style.setProperty('--go', last = go) }
  addEventListener('scroll', () => { asked ||= requestAnimationFrame(tell) }, { passive: true }); tell()
}

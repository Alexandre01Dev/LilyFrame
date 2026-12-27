// panel.js: what ?perf shows, for a photograph: the level and why, the pictures of the last ten seconds, the work of this page, the memory. Brought only then.
const { max, round } = Math
export function panel(perf, inside) {
  const box = document.createElement('pre'); box.setAttribute('aria-hidden', 'true'); box.style.cssText = 'position:fixed;z-index:99999;right:8px;top:8px;margin:0;padding:12px 14px;background:#000;color:#fff;font:15px/1.45 monospace;border-radius:6px;white-space:pre;pointer-events:none;contain:strict;width:390px;height:330px'
  document.body.append(box); const times = [], long = []; let before = 0, worst = 0, seen = 0, missed = 0, wide = 0
  try { new PerformanceObserver(l => { for (const e of l.getEntries()) long.push(e.duration) }).observe({ type: 'longtask', buffered: true }) } catch {}
  addEventListener('scroll', () => { wide = max(wide, scrollY) }, { passive: true })
  const turn = t => { requestAnimationFrame(turn); if (before && t - before < 1500) { const past = t - before; times.push([t, past]); seen++; if (past > 20) missed++; worst = max(worst, past); while (times[0][0] < t - 1e4) times.shift() } before = t }; requestAnimationFrame(turn)
  setInterval(() => {
    const { active, scenes, beat } = inside(), list = times.map(t => t[1]), late = list.filter(v => v > 20).length, all = list.reduce((a, b) => a + b, 0), g = document.createElement('canvas'), m = performance.memory, n = navigator
    box.textContent = [`level   ${perf.level}${perf.scale < 1 ? ' x' + perf.scale.toFixed(2) : ''}`, `why     ${perf.why}`, `test    processor ${perf.facts.sum ?? '-'} ms, card ${perf.facts.card ?? '-'} ms`,
      `10 s    ${all ? (list.length / all * 1000).toFixed(1) : '-'} pictures a second`, `        ${late} late of ${list.length} (${(late / max(1, list.length) * 100).toFixed(1)} %), worst ${max(0, ...list).toFixed(0)} ms`,
      `since   ${missed} late of ${seen} (${(missed / max(1, seen) * 100).toFixed(1)} %), worst ${worst.toFixed(0)} ms`, `tasks   ${long.length} long, the longest ${round(max(0, ...long))} ms`,
      `scenes  ${[...scenes].filter(s => s.there).length} made of ${scenes.size}, ${active?.there && active.lively ? 'one moves' : 'none moves'}`, m ? `memory  ${round(m.usedJSHeapSize / 1048576)} MB of scripts` : 'memory  not said by this browser',
      `machine ${n.hardwareConcurrency ?? '?'} cores, ${n.deviceMemory ?? '?'} GB, ${innerWidth} x ${innerHeight} at ${devicePixelRatio}`, `rhythm  ${beat.toFixed(1)} ms   page read to ${round((wide + innerHeight) / document.documentElement.scrollHeight * 100)} %`,
      `${(/(Edg|OPR|Firefox|Chrome|Version)\/[\d.]+/.exec(n.userAgent) ?? [''])[0]} ${/Windows NT [\d.]+|CrOS|Linux|Mac OS X [\d_]+|Android [\d.]+/.exec(n.userAgent)?.[0] ?? ''}`, new Date().toLocaleString()].join('\n')
  }, 1000)
}

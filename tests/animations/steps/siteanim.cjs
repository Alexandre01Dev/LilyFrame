// What the animations and transitions of a real page give at the same instants, for both engines.
module.exports = async ({ run, sleep, say, move }) => {
  const lib = `
    const path = (e) => { const out = []; for (; e && e.nodeType === 1 && out.length < 7; e = e.parentElement) {
      if (e.id && !/\\d{3,}/.test(e.id)) { out.unshift('#' + e.id); break; }
      let k = 1; for (let s = e.previousElementSibling; s; s = s.previousElementSibling) if (s.localName === e.localName) k++;
      out.unshift(e.localName + ':' + k); } return out.join('>'); };
    const kebab = (p) => p.startsWith('--') ? p : p.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()).replace(/^css-/, '').replace(/^webkit-/, '-webkit-');
    const seen = globalThis.__seen ||= new Set();
    const read = (tag, most) => { const lines = [];
      const all = document.getAnimations().filter((a) => a.effect && a.effect.target);
      let n = 0;
      for (const a of all) {
        const t = a.effect.target, timing = a.effect.getComputedTiming(), name = a.animationName || a.transitionProperty || a.id || 'script';
        const key = [a.constructor.name, name, path(t), a.effect.pseudoElement || ''].join('|');
        if (seen.has(key) || n >= most) continue; seen.add(key); n++;
        const frames = a.effect.getKeyframes();
        const props = [...new Set(frames.flatMap((f) => Object.keys(f)))].filter((p) => !['offset', 'computedOffset', 'easing', 'composite'].includes(p)).sort();
        lines.push(['K', key, tag, timing.duration, timing.delay, timing.iterations, timing.direction, frames.map((f) => (+f.computedOffset).toFixed(3) + ' ' + f.easing).join('/'), props.join(',')].join('\\t'));
        if (!(timing.duration > 0)) continue;
        const was = [a.playState, a.currentTime];
        try { a.pause(); } catch { continue; }
        for (const f of [0.1, 0.35, 0.6, 0.85]) {
          a.currentTime = timing.delay + f * timing.duration;
          const c = getComputedStyle(t, a.effect.pseudoElement || null);
          for (const p of props) lines.push(['V', key, f, kebab(p), c.getPropertyValue(kebab(p))].join('\\t'));
          if (!a.effect.pseudoElement) { const b = t.getBoundingClientRect(); lines.push(['B', key, f, 'box', [b.width, b.height].map((v) => v.toFixed(1)).join('x')].join('\\t')); }
        }
        a.currentTime = was[1]; if (was[0] === 'running') a.play();
      }
      return lines.join('\\n'); };`;
  await sleep(3500);
  say('\n' + await run(lib + `return read('load', 150);`));
  for (let k = 1; k <= 8; k++) {
    await run(`window.scrollTo(0, ${k * 700}); return 1;`);
    await sleep(350);
    say('\n' + await run(lib + `return read('scroll', 60);`));
  }
  await run('window.scrollTo(0, 0); return 1;');
  await sleep(600);
  // Things that say what they do when pointed at.
  const spots = JSON.parse(await run(`const out = []; for (const e of document.querySelectorAll('a, button, [role=button], summary, input, li')) {
      const c = getComputedStyle(e), b = e.getBoundingClientRect();
      if (!c.transitionDuration.split(',').some((d) => parseFloat(d) > 0) || b.width < 8 || b.height < 8 || b.top < 0 || b.bottom > innerHeight || b.left < 0 || b.right > innerWidth) continue;
      const x = Math.round(b.left + b.width / 2), y = Math.round(b.top + b.height / 2), at = document.elementFromPoint(x, y);
      if (at && (e.contains(at)) && out.length < 25) out.push([x, y]); } return JSON.stringify(out);`));
  for (const [x, y] of spots) {
    await move(x, y);
    // (Up to half a second for the first of them: a loaded machine gives its frames late.)
    for (let k = 0; k < 16; k++) {
      await sleep(30);
      const got = await run(lib + `return read('hover', 20);`);
      if (got) { say('\n' + got); break; }
    }
  }
  say('\nEND ' + spots.length);
};

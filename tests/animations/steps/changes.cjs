module.exports = async ({ run, sleep, say }) => {
  await sleep(500);
  const text = await run(`
    const out = [];
    CASES.forEach((c, i) => {
      const box = document.getElementById('c' + i);
      const reads = c.slice(4).map((r) => (r.length === 1 ? ['', '', r[0]] : r));
      const of = (r) => getComputedStyle(r[0] ? box.querySelector(r[0]) : box, r[1] || undefined);
      reads.forEach((r) => of(r).getPropertyValue(r[2]));
      new Function('e', c[3])(box);
      const start = reads.map((r) => of(r).getPropertyValue(r[2]));
      const list = box.getAnimations({ subtree: true });
      const names = list.map((a) => a.transitionProperty + '@' + a.effect.getComputedTiming().duration).sort().join(' ');
      for (const a of list) { a.pause(); a.currentTime = 3000; }
      const now = reads.map((r) => of(r).getPropertyValue(r[2]));
      reads.forEach((r, k) => out.push([out.length, c[0], r[2], names, start[k], now[k]].join('\\t')));
    });
    return out.join('\\n');`);
  say('\n' + text);
};

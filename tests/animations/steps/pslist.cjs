module.exports = async ({ run, sleep, say }) => { await sleep(400); say('\n' + await run(`const of = (l) => l.map((a) => a.effect.target.id + ' ' + a.effect.pseudoElement).join(); const o = document.getElementById('o');
  return 'L ' + of(document.getAnimations()) + '\\nL ' + of(o.getAnimations()) + '\\nL ' + of(o.getAnimations({subtree: true}));`)); };

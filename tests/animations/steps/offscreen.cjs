module.exports = async ({ run, sleep, say }) => { await sleep(500);
  say('\n' + await run(`const w = (id) => Math.round(document.getElementById(id).getBoundingClientRect().width);
  const out = ['L rest ' + ['p1','w1','p2','w2'].map(w).join(' ')];
  out.push('L list ' + document.getAnimations().map((a) => a.constructor.name + ':' + (a.animationName || a.transitionProperty) + '@' + a.effect.target.id).join(' '));
  for (const id of ['a1', 'a2']) { const a = document.getElementById(id).getAnimations()[0]; a.pause(); const got = []; for (const t of [0, 2500, 5000]) { a.currentTime = t; got.push(w(id)); } out.push('L ' + id + ' ' + got.join(' ')); }
  return out.join('\\n');`));
  await sleep(200); say('\n' + await run(`const w = (id) => Math.round(document.getElementById(id).getBoundingClientRect().width); return 'L later ' + w('a1') + ' ' + w('a2');`)); };

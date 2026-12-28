// Times small things: `measure([[name, how many a turn, what], ...])`. Each is done in short turns, one kind after the other,
// since a page's script that never ends is stopped, and since a page's clock goes by whole milliseconds: only a mean over
// many turns says anything. The first turns are left out. The result, in microseconds each, is said in the console.
function measure(all, rounds = 65) {
  const found = all.map(() => []);
  let turn = 0;
  const next = () => {
    const [, count, what] = all[turn % all.length], from = performance.now();
    for (let k = 0; k < count; k++) what(k + turn);
    found[turn % all.length].push((performance.now() - from) * 1000 / count);
    if (++turn < all.length * rounds) return setTimeout(next, 0);
    const mean = (list) => list.slice(5).reduce((a, b) => a + b, 0) / (list.length - 5);
    console.log('BENCH ' + all.map(([name], k) => name + ' ' + mean(found[k]).toFixed(2)).join(' | '));
  };
  setTimeout(next, 300);
}

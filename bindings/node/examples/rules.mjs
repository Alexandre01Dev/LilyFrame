// The rules of a fight, written in Froglet (../../examples/rules.flet) and called by a program.
//   node --experimental-ffi examples/rules.mjs
import { Script } from '../lilyframe.mjs';

using rules = await Script.open(new URL('../../examples/rules.flet', import.meta.url));
rules.define('random', (most) => Math.floor(Math.random() * most));

for (let level = 1; level <= 3; level++) {
  const strikes = [];
  for (let i = 0; i < 8; i++) {
    const { damage, critical } = await rules.call('strike', 10, 3);
    strikes.push(critical ? `${damage}!` : damage);
  }
  console.log(`level ${rules.get('level')} strikes: ${strikes.join(', ')}`);
  await rules.call('levelUp');
}

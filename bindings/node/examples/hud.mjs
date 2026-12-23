// A health bar and a bag, written in Froglet and MOSS (../../examples/hud.fletx). The bag is this program's: a click on a slot uses
// the item. No window: the pictures before and after are two PNG files.
//   node --experimental-ffi examples/hud.mjs
import { writeFileSync } from 'node:fs';
import { Page } from '../lilyframe.mjs';
import { png } from './png.mjs';

/** The program's own data, which knows nothing of the page. */
const prices = { Sword: 250, Potion: 12 };
const bag = [{ name: 'Sword', count: 1, rank: 'epic' }, { name: 'Potion', count: 2, rank: 'common' }];

function take(name) {
  const at = bag.findIndex((item) => item.name === name);
  if (--bag[at].count === 0) bag.splice(at, 1);
}

using hud = await Page.open(new URL('../../examples/hud.fletx', import.meta.url), { width: 292, height: 170, scale: 2, transparent: true });

// What the page may ask of this program.
hud.define('price', (name) => prices[name]);
hud.define('use', (name) => {
  take(name);
  hud.set('items', bag);
  hud.send('heal', 20);
});
hud.on('change', ({ name, value }) => console.log(`${name} is now ${value}`));

// What this program gives the page.
hud.set('items', bag);
hud.set('health', 25);
await hud.wait();
writeFileSync('hud-before.png', png(hud.picture()));

// A click on the first slot, as a window would pass it on.
hud.click(40, 80);
await hud.wait();
console.log('the bag holds', bag.map(({ name, count }) => `${count} ${name}`).join(', '));

console.log('heal gives', await hud.call('heal', 10));
hud.setStyle('color.accent', '#2f9e44');
await hud.wait();
writeFileSync('hud-after.png', png(hud.picture()));

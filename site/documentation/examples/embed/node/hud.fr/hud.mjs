// Une barre de santé et un sac, en Froglet et MOSS (../../examples/hud.fletx). Le sac est à ce programme : un clic sur une case
// utilise l'objet. Pas de fenêtre : les images d'avant et d'après sont deux fichiers PNG.
//   node --experimental-ffi examples/hud.mjs
import { writeFileSync } from 'node:fs';
import { Page } from '../lilyframe.mjs';
import { png } from './png.mjs';

/** Les données du programme, qui ignorent tout de la page. */
const prices = { Sword: 250, Potion: 12 };
const bag = [{ name: 'Sword', count: 1, rank: 'epic' }, { name: 'Potion', count: 2, rank: 'common' }];

function take(name) {
  const at = bag.findIndex((item) => item.name === name);
  if (--bag[at].count === 0) bag.splice(at, 1);
}

using hud = await Page.open(new URL('../../examples/hud.fletx', import.meta.url), { width: 292, height: 170, scale: 2, transparent: true });

// Ce que la page peut demander à ce programme.
hud.define('price', (name) => prices[name]);
hud.define('use', (name) => {
  take(name);
  hud.set('items', bag);
  hud.send('heal', 20);
});
hud.on('change', ({ name, value }) => console.log(`${name} vaut maintenant ${value}`));

// Ce que ce programme donne à la page.
hud.set('items', bag);
hud.set('health', 25);
await hud.wait();
writeFileSync('hud-before.png', png(hud.picture()));

// Un clic sur la première case, comme le passerait une fenêtre.
hud.click(40, 80);
await hud.wait();
console.log('le sac contient', bag.map(({ name, count }) => `${count} ${name}`).join(', '));

console.log('heal rend', await hud.call('heal', 10));
hud.setStyle('color.accent', '#2f9e44');
await hud.wait();
writeFileSync('hud-after.png', png(hud.picture()));

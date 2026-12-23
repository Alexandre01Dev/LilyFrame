// A settings menu in HTML, CSS and JavaScript (../../examples/menu.html), bound to the program as a page in Froglet is.
//   node --experimental-ffi examples/menu.mjs
import { writeFileSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { Page } from '../lilyframe.mjs';
import { png } from './png.mjs';

using menu = await Page.open(new URL('../../examples/menu.html', import.meta.url), { width: 294, height: 230, scale: 2 });

menu.set('name', 'Ada');
menu.set('volume', 40);
menu.setStyle('--accent', '#2f9e44');
menu.on('change', ({ name, value }) => console.log(`${name} is now ${value}`));
let saved;
menu.define('save', () => {
  saved = writeFile('settings.json', JSON.stringify({ name: menu.get('name'), volume: menu.get('volume') }));
  return saved;
});
await menu.wait();

// The user turns the sound up, then saves: clicks as a window would pass them on.
menu.click(264, 105);
menu.click(247, 146);
await menu.wait();
writeFileSync('menu.png', png(menu.picture()));

await saved;
console.log('settings.json holds', await readFile('settings.json', 'utf8'));

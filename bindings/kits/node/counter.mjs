// A page with a button that calls this program. No window here: the program presses the button itself, then keeps the picture.
import { writeFileSync } from 'node:fs';
import { Page } from 'lilyframe';
import { png } from './png.mjs';

let count = 0;
using page = await Page.open('counter.html', { width: 320, height: 220, scale: 2 });
page.define('add', () => { // what <button data-call="add"> calls
  page.set('count', ++count);
  console.log(`the page called add: ${count}`);
});
await page.wait();
for (let i = 0; i < 3; i++) {
  page.click(160, 150);
  await page.wait();
}
writeFileSync('counter.png', png(page.picture()));
console.log('counter.png');

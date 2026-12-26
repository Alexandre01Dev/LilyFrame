// A site bound to the program, without a window: it spends the program's gold, and the program makes its prices fall.
//   python3 ../site/serve.py
//   node --experimental-ffi examples/bound.mjs http://127.0.0.1:8123/shop.html
import { writeFileSync } from 'node:fs';
import process from 'node:process';
import { Page } from '../lilyframe.mjs';
import { png } from './png.mjs';

const address = process.argv[2] ?? 'http://127.0.0.1:8123/shop.html';
// What counts is here, not in the site: what a thing costs, and the purse.
const prices = new Map([['Potion', 12], ['Sword', 90]]);
let gold = 100;

using page = new Page({ width: 420, height: 270, scale: 2 });

function buy(item) {
  const price = prices.get(item); // (The site may send anything: a name is looked up.)
  if (price === undefined) throw new Error(`nothing here is called ${item}`);
  if (price > gold) return 'Not enough gold';
  gold -= price;
  page.set('gold', gold);
  console.log(`${item} bought for ${price}, ${gold} gold left`);
  return `Sold: ${item}`;
}

page.allow(new URL(address).origin, { buy }, ['gold']);
page.show(address);
page.set('gold', gold);
await page.wait('loaded');

page.click(100, 105); // The site's button for a potion, as a user of the program presses it.
await page.wait();
for (const [item, price] of prices) prices.set(item, Math.round(price * 0.75));
await page.call('discount', 25); // What the site gives the program.
page.click(100, 105);
await page.wait();

writeFileSync('bound.png', png(page.picture()));
console.log(`${page.address} is in bound.png`);

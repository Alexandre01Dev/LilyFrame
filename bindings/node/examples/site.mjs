// A page of the web, without a window: its picture in site.png, whose page it is, and its title.
//   node --experimental-ffi examples/site.mjs https://example.com
import { writeFileSync } from 'node:fs';
import process from 'node:process';
import { Page } from '../lilyframe.mjs';
import { png } from './png.mjs';

// (Where no page of the web can be shown, the error says what is missing.)
using page = await Page.open(process.argv[2] ?? 'https://example.com', { width: 900, height: 600, scale: 2 });
// (A page that moves is never idle: its picture is then the one after five seconds.)
await page.wait('idle', 5000).catch(() => {});

writeFileSync('site.png', png(page.picture()));
const title = [...page.events()].findLast(({ type }) => type === 'loaded' || type === 'title').text;
console.log(`${page.address} is in site.png: ${title}`);

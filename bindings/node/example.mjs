// A site that knows nothing of its program (../page), without a window: a click, a name typed, and its picture in a PNG file.
//   node --experimental-ffi example.mjs page.png
//   deno run --allow-ffi --allow-env --allow-read --allow-write example.mjs page.png
import { writeFileSync } from 'node:fs';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { png } from './examples/png.mjs';
import { View } from './lilyframe.mjs';

const file = process.argv[2] ?? 'page.png';

using view = new View({ width: 480, height: 400, scale: 2 });
view.loadFolder(fileURLToPath(new URL('../page', import.meta.url)));
view.post({ host: globalThis.Deno ? 'Deno' : 'Node' });
await view.wait();

view.click(100, 130);
view.click(200, 180);
view.text('Zoë');
await view.wait();

for (const event of view.events()) {
  if (event.type === 'message') console.log(event.data);
}
writeFileSync(file, png(view.picture()));
console.log(`${file} is written`);

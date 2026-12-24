# LilyFrame in Node and Deno

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a JavaScript program: laid out, run and
drawn in memory. One module, [`lilyframe.mjs`](lilyframe.mjs), with its types in [`lilyframe.d.ts`](lilyframe.d.ts). No dependency,
nothing to compile, and no window: for pictures of pages, tests, a page sent elsewhere, and scripts.

```js
import { Page } from './lilyframe.mjs';

const prices = { Sword: 250, Potion: 12 };

using hud = await Page.open('../examples/hud.fletx', { width: 300, height: 260 });  // its .moss comes with it
hud.define('price', (item) => prices[item]);                   // its `extern "app" fun price(item: String): Int`
hud.define('use', (item) => console.log(`${item} is used`));
hud.on('change', ({ name, value }) => console.log(name, value));   // when the page changes a value
hud.set('health', 25);                                         // a value of its `store`
hud.set('items', [{ name: 'Sword', count: 1, rank: 'epic' }]);
console.log(await hud.call('heal', 10));                       // its `export fun heal(amount: Int): Int`
hud.setStyle('color.low', '#2f9e44');                          // a MOSS token

await hud.wait();                                              // until nothing moves
hud.click(40, 80);                                             // on the sword: the page calls `use`
await hud.wait();
const { width, height, pixels } = hud.picture();               // RGBA, premultiplied by alpha
```

A wrong name or type is an error at the call: `the page has no value helth: health?`. The page is
[`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78.

**Froglet without a page**, for rules, tools and mods: `const rules = await Script.open('mods/rules.flet')`, then `define`, `set`,
`get` and `call` as above ([`examples/rules.mjs`](examples/rules.mjs)).

**Edit and see**: with `watch: true` the page is loaded again when one of its files is saved, with the values it had. A mistake
goes to `console.error` with its file, line and column, and the page stays. This is done inside `update` or `wait`: a program that
watches calls one of them again and again, or has a `threaded` page and calls `poll`.

**An HTML page** opens with the same call, `Page.open('menu.html', ...)`, and is bound the same way: `lilyframe.values`,
`lilyframe.provide({ heal })` and `await lilyframe.app.price('Sword')` in its scripts, or `data-value="health"` and
`data-call="use"` without a script ([`examples/menu.mjs`](examples/menu.mjs)). `Page.open` also takes texts: `{ 'hud.fletx':
'...', 'hud.moss': '...' }`.

**A page of the web** opens with the same call, by its address:

```js
using site = await Page.open('https://example.com', { width: 900, height: 600, scale: 2 });
console.log(site.address);                                     // whose page it is: show it; also the event 'address'
site.show('https://example.org');                              // another one, or a page of the program's own
```

Input, pictures and events are those of any page. Where no page of the web can be shown the error says what is missing (status
`UNSUPPORTED`): for now they are shown on macOS on Apple silicon only, and need the folder `web` beside the library.
[`examples/site.mjs`](examples/site.mjs) makes a picture of one.

It runs in a process of its own and has nothing of the program's but what `allow` gives its site:

```js
page.allow('https://docs.example.com', { open: (sample) => editor.open(samples[sample]) }, ['theme']);
page.show('https://docs.example.com/start');                   // there: await lilyframe.app.open('Ball')
page.set('theme', 'dark');                                     // there: lilyframe.values.theme
page.send('highlight', 12);                                    // what the site gives to lilyframe.provide
const title = await page.run('document.title', 'https://docs.example.com');  // a script, for that site alone
if (page.canGoBack) page.go('back');
page.disallow('https://docs.example.com');                     // all is taken back
```

Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is as true as it
wants: what counts stays in the program ([`examples/bound.mjs`](examples/bound.mjs)). What the program says goes to the page whose
`address` event it was given last: a program that calls `poll` does it at each turn.

**Functions of the program's.** What one returns is the page's answer; what it throws goes to `console.error` and is the page's
error (a site hears only `open failed`). An `async` one answers later. A Froglet function that returns a value, as `price` does, is
the exception: the page waits for it on the spot, so it cannot be `async`. A page that calls the program in its first drawing needs
its functions before: `new Page(options)`, `define`, `show(file)`, then `await wait('loaded')`.

**`call` is a promise**, because the page's function may itself wait for an `async` function of the program's: a call that held the
only thread until then would never end. `send` does not wait at all.

**Input** goes in by `click`, `pointer`, `wheel`, `key`, `text` and `compose`, named as in the web's events (`shiftKey`,
`KeyboardEvent.code`), so a browser's events can be passed on. **Pixels** come out by `picture()`: null when nothing changed, and
else the same bytes as before, where only the rectangles in `dirty` were written. `View` is a page without the bindings:
`loadFolder`, `loadFile`, `loadHtml`, `post` and the events ([`example.mjs`](example.mjs)).

A page that goes on living is polled:

```js
const hud = await Page.open('hud.fletx', { width: 300, height: 260 });
setInterval(() => {
  hud.update();                                                // its turn: your functions are called from here
  const picture = hud.picture();
  if (picture) send(picture.pixels, picture.dirty);
}, 16);
```

With `threaded: true` a thread of the library runs the page and its scripts do not hold up the event loop: `poll` in place of
`update`. Your functions are then called from `poll`, so a Froglet page cannot have an answer on the spot (`price`).

## Run

Node 26 with `--experimental-ffi`, or Deno 2.9 with `--allow-ffi --allow-env --allow-read --allow-write`. From this folder, after
`bash ../build.sh`:

```bash
node --experimental-ffi examples/hud.mjs      # Froglet: a bag, a click that uses the sword; hud-before.png and hud-after.png
node --experimental-ffi examples/rules.mjs    # a Froglet script alone
node --experimental-ffi examples/menu.mjs     # HTML: menu.png and settings.json
node --experimental-ffi example.mjs page.png  # a site that knows nothing of its program
node --experimental-ffi examples/site.mjs https://example.com  # a page of the web: site.png, its address and its title
node --experimental-ffi examples/bound.mjs    # a site bound to the program, after python3 ../site/serve.py: bound.png
node --experimental-ffi check.mjs             # 0 when all is right; with Deno, --allow-run --allow-net=127.0.0.1 as well
```

The files go to the folder you are in. Froglet's compiler `frog` is needed to open a `.fletx` or a `.flet` that changed: from
`$LILYFRAME_FROG`, the `PATH`, or `open({ frog })`. Everything else works without it.

**What you ship**: the module, `lilyframe_embed` and `lilyframe_jsbridge` from `../lib`, and your pages. For pages in Froglet,
that is the folder that `frog embed --release ui` leaves; no compiler goes with it, and `open({ frog: '' })` makes sure that none
is looked for. For pages of the web, the folder `web` of `../lib` as well, whole, beside the library or where `open({ pageHost })`
says. The library is looked for where `open({ library })` says, in `$LILYFRAME_EMBED` (the file), beside the module, then
in `../lib`.

## What was run

On 2026-12-24, on a Mac (Apple silicon, macOS 27), with Node 26.5.0 and Deno 2.9.5 and a development build of Froglet's
compiler: `check.mjs`, 206 checks on each, none failed; with Node, 170 without a `frog` and 140 with a library that shows no
page of the web. The sites of these checks are on the machine itself: no page of the internet was opened. The types with `deno
check`. The picture of `bound.mjs` was looked at. On 2026-12-23 the pictures of the other examples were looked at. Not run:
Windows, Linux, Bun (its `bun:ffi` is not written here), a page built with `--release`.

## Limits

- `node:ffi` is experimental. In Node 26.5.0 it passes wrong arguments, once V8 has compiled a call, to a function that takes a
  buffer and something else; the module declares its functions in a way that avoids this, and the check makes 20,000 turns of a
  page to see that it still does. Run it when you change Node.
- Neither runtime takes calls from the library's threads, so its wake is not used: `wait` and `call` ask every 4 ms.
- `wait('idle')` never comes while a mouse button is held.
- From inside a function that the page calls, the page can be told things (`set`, `send`), not updated or closed.
- A whole number past 2^53 is a `bigint`, both ways: Froglet's `Int` has 64 bits.
- An error thrown by a Froglet script that is not built ahead does not say its file and line yet; a mistake of the build does.
- The library's shared textures and surfaces are not in this module.

// Uses the binding as an application does, without a window, and says what is wrong; 0 when nothing is.
//   node --experimental-ffi check.mjs
//   deno run --allow-ffi --allow-env --allow-read --allow-write --allow-run --allow-net=127.0.0.1 check.mjs
import { execFile, execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { inspect, isDeepStrictEqual, promisify } from 'node:util';
import { inflateSync } from 'node:zlib';
import { LilyFrameError, open, Page, Script, View } from './lilyframe.mjs';

const site = fileURLToPath(new URL('../page', import.meta.url));
let checks = 0, failures = 0;

function check(ok, what) {
  checks++;
  if (ok) return;
  failures++;
  console.log(`  failed: ${what}`);
}

function same(value, wanted, what) {
  check(isDeepStrictEqual(value, wanted), `${what}: ${inspect(value)}, not ${inspect(wanted)}`);
}

async function fails(status, what, run, ...words) {
  try {
    await run();
    check(false, `${what} is an error`);
  } catch (error) {
    const right = error instanceof LilyFrameError && error.status === status && error.message;
    check(right && words.every((word) => error.message.includes(word)), `${what} is ${status} (${words}), not ${error}`);
  }
}

/** What goes to console.error meanwhile. */
async function errors(run) {
  const before = console.error, written = [];
  console.error = (...values) => written.push(values.map((value) => (typeof value === 'string' ? value : inspect(value))).join(' '));
  try {
    await run();
  } finally {
    console.error = before;
  }
  return written.join('\n');
}

const later = (milliseconds, value) => new Promise((resolve) => setTimeout(resolve, milliseconds, value));

/** The page's messages and other events since the last time, by their types, once it is idle. */
async function said(view) {
  await view.wait('idle');
  return Object.groupBy(view.events(), (event) => event.type);
}

/** The colour at a point, in the page's own pixels. */
function colour({ pixels, stride, scale }, x, y) {
  const at = Math.floor(y * scale) * stride + Math.floor(x * scale) * 4;
  return pixels.subarray(at, at + 4).join();
}

async function used(threaded) {
  console.log(threaded ? 'a page on a thread of the library' : 'a page on this thread');
  const view = new View({ width: 480, height: 400, threaded });
  view.loadFolder(site);
  view.post({ host: 'a check' });
  let events = await said(view);
  check(events.loaded?.[0].text === 'LilyFrame anywhere', 'the title comes with the page');
  check(events.message?.[0].data.kind === 'ready', 'the page says it is ready');
  const first = view.picture();
  check(first.width === 480 && first.height === 400 && first.dirty.length === 1 && first.dirty[0].width === 480, 'the first picture');
  check(view.picture() === null, 'the same picture is given once');

  view.click(100, 130);
  events = await said(view);
  check(events.message?.some(({ data }) => data.kind === 'count' && data.count === 1), 'the button counts');
  const second = view.picture();
  check(second.number > first.number && second.dirty.length >= 1, 'another picture, and what changed in it');

  view.pointer('move', 57, 141);
  check((await said(view)).cursor?.at(-1).text === 'pointer', 'the pointer over a button');
  view.click(200, 180);
  view.key('down', 'KeyZ', { shiftKey: true, text: 'Z' });
  view.key('up', 'KeyZ', { shiftKey: true });
  view.text('oë');
  events = await said(view);
  check(events.message?.at(-1).data.name === 'Zoë', 'a name is typed');
  check(events.cursor?.at(-1).text === 'text', 'the pointer over a field');
  check(events.caret?.at(-1).value === 1 && events.caret.at(-1).height > 0, 'the caret of a field');

  view.compose('ありが', 1, 2);
  await view.wait('idle');
  view.compose('');
  view.compose('あ');
  view.text('亜');
  check((await said(view)).message?.at(-1).data.name === 'Zoë亜', 'a composed text');

  const command = process.platform === 'darwin' ? { metaKey: true } : { ctrlKey: true };
  view.key('down', 'KeyA', { ...command, text: 'a' });
  view.key('down', 'KeyC', { ...command, text: 'c' });
  check((await said(view)).clipboard?.[0].text === 'Zoë亜', 'a copy');
  view.clipboard('Grace');
  view.key('down', 'KeyV', { ...command, text: 'v' });
  check((await said(view)).message?.at(-1).data.name === 'Grace', 'a paste');

  view.wheel(200, 300, 0, 40);
  view.dark();
  view.visible(false);
  view.visible();
  view.focus(false);
  view.focus();
  view.resize(600, 300, 2);
  await view.wait('idle');
  const large = view.picture();
  check(large.width === 1200 && large.height === 600 && large.scale === 2 && large.dirty[0].width === 1200, 'the size asked for');
  check(colour(large, 57, 141) === '47,111,222,255', `the button is #2f6fde, not ${colour(large, 57, 141)}`);
  check(view.alphaAt(57, 141) === 255, 'the button is opaque');

  if (threaded) await fails('UNSUPPORTED', 'an update of a page that has its thread', () => view.update());
  else check(typeof view.update() === 'number', 'an update says when the next is wanted');
  view.close();
  view.close();
  await fails('INVALID_VIEW', 'a call after the end', () => view.text('a'));
  await fails('INVALID_VIEW', 'a wait after the end', () => view.wait());
}

async function refused() {
  console.log('what is refused');
  using view = new View({ width: 200, height: 100, transparent: true, format: 'bgra' });
  view.loadFolder('/no/such/folder');
  await fails('LOAD_FAILED', 'a folder that does not exist', () => view.wait('loaded'));
  check([...view.events()].some((event) => event.type === 'load-failed' && event.text), 'the page says why');
  await fails('INVALID_ARGUMENT', 'a view without a size', () => new View({}));
  await fails('ALREADY_SET', 'a library opened too late', () => open());
  view.loadHtml('<script>setInterval(() => { document.title = Math.random() }, 1)</script>');
  await fails('TIMEOUT', 'a page that is never idle', () => view.wait('idle', 100));
  // More than the first buffer for a text holds, and bytes blue first.
  view.loadHtml("<style>html{background:#102030}</style><script>lilyframe.postMessage('é'.repeat(50000))</script>");
  check((await said(view)).message?.[0].data === 'é'.repeat(50000), 'a long message');
  check(colour(view.picture(), 5, 5) === '48,32,16,255', 'a picture in BGRA');
}

/** The colour at a point of a page, once it is still: '#rrggbb'. */
async function seen(page, x, y) {
  await page.wait();
  const picture = page.picture() ?? page.last;
  page.last = picture;
  const at = Math.floor(y * picture.scale) * picture.stride + Math.floor(x * picture.scale) * 4;
  return `#${Buffer.from(picture.pixels.subarray(at, at + 3)).toString('hex')}`;
}

const MENU = `<!doctype html><style>:root{--accent:#f00} body{margin:0} b{display:block;height:20px;background:var(--accent)}
  button{position:absolute;left:0;top:60px}</style>
  <b data-value="health"></b><i data-show="alive">alive</i><button data-call="use" data-with='["Sword"]'>Use</button>
  <script>
  lilyframe.values.level = 3;
  lilyframe.provide({
    heal(amount) { return lilyframe.values.health += amount; },
    async cost(item) { return (await lilyframe.app.price(item)).gold; },
    ask(name) { return lilyframe.app[name](); },
    fail() { throw new Error('no luck'); },
  });
  </script>`;

async function bound(threaded) {
  console.log(`an HTML page bound to the program${threaded ? ', on a thread of the library' : ''}`);
  using page = await Page.open({ 'menu.html': MENU }, { width: 300, height: 200, threaded });
  const healths = [];
  page.on('change', ({ name, value }) => name === 'health' && healths.push(value));
  page.set('health', 10);
  same(await page.call('heal', 5), 15, "a function of the page's");
  same(page.get('health'), 15, 'the value it changed');
  await page.wait();
  same(healths, [15], "the page's change is told, the program's own is not");
  same(page.get('level'), 3, 'a value the page gave');
  same(page.get('nobody'), undefined, 'a value nobody gave');
  for (const value of [null, true, 2.5, 'é"\n\u0001', [1, { a: [] }], 9007199254740993n]) {
    page.set('any', value);
    same(page.get('any'), value, 'a value comes back as it went');
  }
  page.set('any', 'x'.repeat(100_000));
  same(page.get('any').length, 100_000, 'a long value');

  page.define('price', (item) => ({ gold: item.length }));
  globalThis.gc?.();
  same(await page.call('cost', 'Sword'), 5, "a function of the program's");
  page.define('price', async (item) => ({ gold: (await later(30, item)).length + 2 }));
  same(await page.call('cost', 'Sword'), 7, 'one that answers later');
  const said = await errors(async () => {
    page.define('price', () => { throw new RangeError('sold out'); });
    await fails('CALL_FAILED', 'a function that fails', () => page.call('cost', 'Sword'), 'RangeError: sold out');
    page.define('price', async () => { throw new RangeError(await later(5, 'lost')); });
    await fails('CALL_FAILED', 'one that fails later', () => page.call('cost', 'Sword'), 'RangeError: lost');
  });
  check(said.includes('RangeError: sold out') && said.includes('check.mjs'), `the program's own error says where: ${said}`);
  await fails('CALL_FAILED', "a function of the page's that throws", () => page.call('fail'), 'no luck');
  await fails('CALL_FAILED', 'a function the page does not have', () => page.call('nothing'), 'nothing');

  const used = [];
  page.define('use', (item) => { used.push(item); });
  page.click(10, 70);
  await page.wait();
  if (threaded) await later(50).then(() => page.wait());
  same(used, ['Sword'], 'an attribute calls the program');
  page.define('use', async (item) => { used.push(await later(5, `later ${item}`)); });
  page.click(10, 70);
  await page.wait();
  await later(50);
  same(used, ['Sword', 'later Sword'], 'it may take its time when no answer is wanted');
  [...page.events()];
  page.define('use', null);
  page.click(10, 70);
  await page.wait();
  same([...page.events()].filter(({ type }) => type === 'call').map(({ name, data }) => [name, data]), [['use', ['Sword']]],
    'a function taken back is an event');
  await fails('CALL_FAILED', 'one that nobody defined', () => page.call('ask', 'nobody'), 'no function nobody');

  same(await seen(page, 150, 5), '#ff0000', 'a custom property');
  page.setStyle('--accent', '#0000ff');
  same(await seen(page, 150, 5), '#0000ff', 'set by the program');
  page.setStyle('--accent', '');
  same(await seen(page, 150, 5), '#ff0000', 'given back');
  same(page.describe(), null, 'it has no types');
  if (threaded) return;

  let refused;
  page.define('use', () => {
    try { page.close(); } catch (error) { refused = error.status; }
  });
  page.click(10, 70);
  await page.wait();
  same(refused, 'BUSY', 'a page closed from inside its own call');
  // V8 compiles a call once it was made often enough: it must still pass what it is given, and come back into JavaScript.
  let calls = 0;
  page.define('price', (item) => ({ gold: ++calls && item.length }));
  for (let i = 0; i < 20_000; i++) {
    page.update();
    page.picture();
  }
  for (let i = 0; i < 500; i++) await page.call('cost', 'Sword');
  same(calls, 500, 'many calls');
}

// (An empty $LILYFRAME_FROG says that there is none.)
const frog = process.env.LILYFRAME_FROG
  ?? process.env.PATH.split(delimiter).some((folder) => existsSync(join(folder, process.platform === 'win32' ? 'frog.exe' : 'frog')));

async function froglet(pages) {
  console.log('a page in Froglet');
  const sword = { name: 'Sword', count: 1, rank: 'epic' }, potion = { name: 'Potion', count: 5, rank: 'common' };
  using hud = await Page.open(join(pages, 'hud.fletx'), { width: 300, height: 260, transparent: true });
  same([hud.get('health'), hud.get('items')], [100, []], 'its values as it starts');
  const used = [], changed = [];
  hud.define('price', (item) => item.length);
  hud.define('use', (item) => { used.push(item); });
  hud.on('change', ({ name, value }) => changed.push([name, value]));
  hud.set('health', 25);
  hud.set('items', [sword, potion]);
  same(await seen(hud, 20, 49), '#f5a524', 'the bar is low');
  hud.setStyle('color.low', '#00ff00');
  same(await seen(hud, 20, 49), '#00ff00', 'a MOSS token set by the program');
  same(await hud.call('heal', 50), 75, "a function of the page's");
  same(await seen(hud, 20, 49), '#e5484d', 'the bar is not low any more');
  same(changed, [['health', 75]], "the page's change is told");
  hud.click(40, 80);
  await hud.wait();
  same(used, ['Sword'], 'the page calls the program');
  hud.define('use', async (item) => { used.push(await later(5, item)); });
  same((await errors(async () => { hud.click(40, 118); await hud.wait(); await later(50); })), '', 'an async function of no answer');
  same(used, ['Sword', 'Potion'], 'and it is called');
  same(hud.get('items'), [sword, potion], 'a list of records comes back');
  same(hud.describe().name, 'hud', 'it says its types');
  await fails('INVALID_ARGUMENT', 'a wrong name', () => hud.set('helth', 1), 'the page has no value helth: health?');
  await fails('INVALID_ARGUMENT', 'a wrong type', () => hud.set('health', 'x'), 'health', 'Int');
  await fails('INVALID_ARGUMENT', 'a wrong rank', () => hud.set('items', [{ ...sword, rank: 'gold' }]), 'items[0].rank', 'gold');
  await fails('INVALID_ARGUMENT', 'too few arguments', () => hud.call('heal'), 'heal(amount: Int)');
  await fails('INVALID_ARGUMENT', 'a wrong function', () => hud.send('hel', 1), 'heal?');
  await fails('INVALID_ARGUMENT', 'a wrong token', () => hud.setStyle('color.lo', 'red'), 'color.low');
}

const SHOP = `include std.dom;
store { item: String = "Bow" }
extern "app" fun price(item: String): Int;
export fun App(): Node { return <p>{price(item())}</p>; }
`;

async function firstDrawing() {
  console.log('a page that asks the program in its first drawing');
  using shop = new Page({ width: 200, height: 60 });
  const asked = [];
  shop.define('price', (item) => asked.push(item));
  shop.show({ 'shop.fletx': SHOP });
  await shop.wait('loaded', 60_000);
  same(asked, ['Bow'], 'a function defined before the page is shown');
  shop.define('price', async () => 3);
  const said = await errors(async () => {
    shop.set('item', 'Axe');
    await shop.wait();
  });
  check(said.includes('the page waits for this answer'), `it wants its answer now, and is not told later: ${said}`);
}

async function script(pages) {
  console.log('a script in Froglet');
  using rules = await Script.open(join(pages, 'rules.flet'));
  rules.define('random', () => 1);
  same(await rules.call('strike', 10, 3), { damage: 7, critical: false }, "a script's function");
  same(await rules.call('strike', 10), { damage: 10, critical: false }, 'an argument that has a default');
  rules.define('random', () => 0);
  rules.set('level', 2);
  same(await rules.call('strike', 10, 3), { damage: 34, critical: true }, "with the program's value and function");
  same([await rules.call('levelUp'), rules.get('level')], [3, 3], "and the script's");
  check([...rules.events()].some(({ type, text }) => type === 'console' && text === 'level 3'), 'what it prints');

  const broken = 'export fun half(of: Int): Int {\n    return off / 2;\n}\n';
  await fails('LOAD_FAILED', 'a script that does not compile', () => Script.open({ 'broken.flet': broken }), 'broken.flet:2:12', 'off');
  using half = await Script.open({ 'half.flet': `export fun half(of: Int): Int {
    if (of < 0) { throw Error("Half", "below zero"); }
    return of / 2;
}
` });
  await fails('CALL_FAILED', 'a script that throws', () => half.call('half', -1), 'below zero');
  same(await half.call('half', 9007199254740994n * 2n), 9007199254740994n, 'and it goes on, with 64 bits');
}

async function saved(pages) {
  console.log('a page whose files are saved');
  const style = join(pages, 'hud.moss'), file = join(pages, 'hud.fletx'), good = readFileSync(file, 'utf8');
  using hud = await Page.open(file, { width: 300, height: 260, watch: true });
  /** The next event of a type, waited for. */
  const heard = async (type) => {
    for (const until = performance.now() + 60_000; performance.now() < until; await later(20)) {
      hud.update();
      for (const event of hud.events()) if (event.type === type) return event;
    }
  };
  hud.set('health', 25);
  await hud.wait();
  [...hud.events()];
  writeFileSync(style, readFileSync(style, 'utf8').replace('#f5a524', '#0000ff'));
  check(await heard('loaded'), 'a saved style reloads the page');
  same([await seen(hud, 20, 49), hud.get('health')], ['#0000ff', 25], 'with its values');
  const said = await errors(async () => {
    writeFileSync(file, good.replace('{health()}', '{helth()}'));
    check(await heard('diagnostic'), 'a mistake is told');
  });
  check(/hud\.fletx:\d+:\d+: .*helth/.test(said), `with its place: ${said}`);
  same(await hud.call('heal', 1), 26, 'and the page goes on');
  writeFileSync(file, good);
  check(await heard('loaded'), 'until it is mended');
}

/** The colour at a point of a file made by examples/png.mjs, whose rows have no filter. */
function drawn(file, x, y) {
  const bytes = readFileSync(file), width = bytes.readUInt32BE(16);
  const rows = inflateSync(bytes.subarray(41, 41 + bytes.readUInt32BE(33)));
  const at = y * (width * 4 + 1) + 1 + x * 4;
  return `#${rows.subarray(at, at + 3).toString('hex')}`;
}

/** How this runtime runs an example. */
const run = globalThis.Deno ? ['run', '--allow-ffi', '--allow-env', '--allow-read', '--allow-write'] : process.execArgv;

/** The examples, each in a process of its own, in a folder of their own. */
function examples(folder) {
  const example = (name) => {
    console.log(`the example ${name}`);
    return execFileSync(process.execPath, [...run, join(folder, 'node/examples', name)], { cwd: folder, encoding: 'utf8', timeout: 120_000 });
  };
  const at = (name) => join(folder, name);
  check(example('menu.mjs').includes('settings.json holds {"name":"Ada","volume":50}'), 'the menu saves');
  same(drawn(at('menu.png'), 450, 340), '#2f9e44', "the menu's picture");
  if (!frog) return;
  check(example('hud.mjs').includes('the bag holds 2 Potion\nhealth is now 55\nheal gives 55'), 'the sword is used');
  same([drawn(at('hud-before.png'), 40, 98), drawn(at('hud-after.png'), 40, 98)], ['#f5a524', '#2f9e44'], "the hud's pictures");
  check(example('rules.mjs').startsWith('level 1 strikes: '), 'the fight');
}

const SITE = `<!doctype html><title>Shop</title><body style="margin:0;background:#c80000" onclick="
  document.body.style.background = '#00c800'; fetch('/clicked')"><script>window.lilyframe && fetch('/given')</script>`;

/** A small server, the same page at every path: each is a site of its own. */
async function serve(html) {
  const asked = [];
  const server = createServer(({ url }, response) => {
    asked.push(url);
    response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(html);
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const close = () => {
    server.closeAllConnections();
    server.close();
  };
  return { origin: `http://127.0.0.1:${server.address().port}`, asked, close };
}

/** A page of the web; true when the library shows them. */
async function web(folder) {
  const { origin, asked, close } = await serve(SITE);
  const shown = `${origin}/shop?q=%C3%A9#top`, address = shown.replace('http', 'HTTP');
  try {
    using page = new Page({ width: 480, height: 400 });
    try {
      page.show(address);
    } catch (error) {
      check(error.status === 'UNSUPPORTED', `why there is none: ${error}`);
      console.log(`a page of the web: not checked further, ${error.message}`);
      return false;
    }
    console.log('a page of the web');
    await page.wait('loaded', 60_000);
    const told = [...page.events()].filter(({ type }) => type === 'address' || type === 'loaded').map(({ type, text }) => [type, text]);
    same(told, [['address', shown], ['loaded', 'Shop']], 'its address and its title');
    same(page.address, shown, 'whose page it is');
    same(await seen(page, 150, 100), '#c80000', 'its colour');
    page.set('secret', 1);
    page.click(150, 100);
    for (const until = performance.now() + 60_000; performance.now() < until; await later(20)) {
      if (await seen(page, 150, 100) === '#00c800' && asked.includes('/clicked')) break;
    }
    same(await seen(page, 150, 100), '#00c800', 'it answers a click');
    check([...page.events()].some(({ type, text }) => type === 'console' && text.includes("nothing of the application's"))
      && asked.includes('/clicked') && !asked.includes('/given'), `nothing of the program's reaches it: ${asked}`);
    page.show(join(site, 'index.html'));
    await page.wait('loaded', 60_000);
    same([await seen(page, 57, 141), page.address], ['#2f6fde', ''], "a page of the program's after it");
    page.show(new URL('http://127.0.0.1:1/'));
    await fails('LOAD_FAILED', 'an address where nobody answers', () => page.wait('loaded', 60_000), '127.0.0.1');
    check([...page.events()].some(({ type }) => type === 'load-failed'), 'which is told too');

    console.log('the example site.mjs');
    same((await lines(folder, 'site.mjs', address)).at(-1), `${shown} is in site.png: Shop`, 'what it says');
    same(drawn(join(folder, 'site.png'), 900, 600), '#c80000', 'its picture');
    return true;
  } finally {
    close();
  }
}

/** What an example prints, while the servers here answer. */
async function lines(folder, name, address) {
  const { stdout } = await promisify(execFile)(process.execPath, [...run, join(folder, 'node/examples', name), address], { cwd: folder });
  return stdout.trimEnd().split('\n');
}

const BOUND_SITE = `<!doctype html><title>Bound</title><body style="margin:0">
  <button style="position:absolute;left:0;top:0;width:100px;height:100px">Buy</button>
  <a href="AWAY" style="position:absolute;left:0;top:200px;width:100px;height:100px">Away</a>
  <script>
  const L = globalThis.lilyframe;
  fetch(L ? '/bound' : '/free');
  if (L) {
    L.provide({ twice: (n) => n * 2 });
    L.onmessage = (m) => L.postMessage({ echo: m });
    document.querySelector('button').onclick = () => L.app.buy('Sword', 2).then((v) => L.postMessage(v));
  }
  </script>`;

/** The next event of a type, waited for; one before it is passed over. */
async function heard(page, type, part = '') {
  for (const until = performance.now() + 60_000; performance.now() < until; await later(10)) {
    await page.wait('idle', 50).catch(() => {});
    for (const event of page.events()) if (event.type === type && event.text.includes(part)) return event;
  }
}

/** Two servers are two sites: one is bound to the program, and the user goes to the other. */
async function boundSite(threaded) {
  console.log(`a site bound to the program${threaded ? ', on a thread of the library' : ''}`);
  const other = await serve(BOUND_SITE), away = `${other.origin}/away`, mine = await serve(BOUND_SITE.replace('AWAY', away));
  const { origin } = mine, golds = [], bought = [];
  const buy = (item, count) => {
    bought.push(`${count} ${item}`);
    return { left: 3 };
  };
  try {
    using page = new Page({ width: 480, height: 400, threaded });
    page.define('own', () => bought.push('own'));
    page.on('change', ({ name, value }) => golds.push([name, value]));
    page.allow(origin, { buy, fail: () => { throw new Error('/a/file'); } }, ['gold']);
    page.show(`${origin}/shop`);
    page.set('gold', 40);
    page.set('secret', 1);
    check(await heard(page, 'loaded'), 'the site is there');
    same(await page.call('twice', 21), 42, 'a function the site gives');
    page.click(50, 50);
    same([(await heard(page, 'message'))?.data, bought], [{ left: 3 }, ['2 Sword']], 'the site calls the program');
    page.post(['a', 1]);
    same((await heard(page, 'message'))?.data, { echo: ['a', 1] }, 'a message, there and back');
    same(await page.run("[lilyframe.values.gold, 'secret' in lilyframe.values, location.pathname]", origin), [40, false, '/shop'],
      'the values that are named, and no other');
    await page.run('lilyframe.values.gold = 7; undefined');
    await page.wait('idle', 60_000);
    same([golds, page.get('gold')], [[['gold', 7]], 7], 'a value the site writes');
    await fails('CALL_FAILED', 'a function that is not named', () => page.run('lilyframe.app.own()'), 'own');
    let told;
    const printed = await errors(async () => (told = await page.run('lilyframe.app.fail().catch((e) => e.message)')));
    same([told, printed.includes('/a/file')], ['fail failed', true], 'a site is told that it failed, and no more');
    same((await heard(page, 'console', '/a/file'))?.value, 2, 'the program is told why');
    await fails('NOTHING', 'a script for another site', () => page.run('1', other.origin));
    same([page.canGoBack, page.go('back')], [false, false], 'nowhere to go back to');

    // The user follows a link: what the program says before it has polled where to is not for that page.
    page.click(50, 250);
    for (const until = performance.now() + 60_000; performance.now() < until && other.asked.length < 2;) {
      await page.wait('idle', 50).catch(() => {});
      await later(10);
    }
    await page.wait('idle', 60_000);
    same(page.address, `${origin}/shop`, 'the program is not told by the way');
    await fails('CALL_FAILED', 'a call for the page that was there', () => page.call('twice', 1), 'replaced');
    same((await heard(page, 'address'))?.text, away, 'then it is');
    same([page.address, page.canGoBack, page.canGoForward], [away, true, false], 'whose page it is, and a way back');
    same(other.asked, ['/away', '/free'], 'the other site has nothing');
    await fails('NOTHING', 'a script for the site that was there', () => page.run('1', origin));
    same([page.go('back'), (await heard(page, 'address'))?.text, page.canGoForward], [true, `${origin}/shop`, true], 'back');
    same(await page.call('twice', 4), 8, 'and bound again');

    // One table of functions, for the program's own pages and for all sites.
    let refused = 0;
    for (const again of [() => page.define('buy', () => 1), () => page.allow(other.origin, { own: () => 1 })]) {
      try {
        again();
      } catch (error) {
        if (error.message.includes('another function already')) refused++;
      }
    }
    let wrong;
    try {
      page.define('own', undefined);
    } catch (error) {
      wrong = error;
    }
    check(wrong instanceof TypeError, `what is no function: ${wrong}`);
    // (A name with a space in it would be two, and the site would have what is meant for the program's own pages.)
    for (const names of [[{ 'buy own': buy }], [{ buy }, ['gold secret']]]) {
      try {
        page.allow(origin, ...names);
      } catch (error) {
        if (error.message.includes('is not the name')) refused++;
      }
    }
    await fails('CALL_FAILED', 'nor by half a name', () => page.run('lilyframe.app.own()'), 'own');
    page.allow(other.origin, { buy });
    page.disallow(other.origin);
    same([refused, await page.run("lilyframe.app.buy('Potion', 1)")], [4, { left: 3 }], 'two functions of one name are refused, one for two sites is not');

    await page.run("lilyframe.values.gold = 8; lilyframe.postMessage('still'); 0");
    await page.wait('idle', 60_000);
    page.allow(origin.replace('http://127.0.0.1', 'HTTP://127.1'), { buy });
    same([...page.events()].filter(({ type }) => type === 'change' || type === 'message').map(({ text }) => text), ['"still"'],
      'a value the site is not given any more is not heard, and its messages are');
    await page.run("lilyframe.postMessage('late'); 0");
    await page.wait('idle', 60_000);
    page.disallow(origin);
    check(![...page.events()].some(({ type }) => type === 'message'), 'a site that has nothing any more is not heard');
    await fails('CALL_FAILED', 'nor called', () => page.call('twice', 4));
    page.define('buy', () => 1);
    await fails('INVALID_ARGUMENT', 'what is no origin', async () => page.allow(`${origin}/shop`));
    page.show(join(site, 'index.html'));
    same([(await heard(page, 'address'))?.text, page.address, page.canGoBack], ['', '', false], "a page of the program's after it");
  } finally {
    mine.close();
    other.close();
  }
}

/** The program goes on while a site talks without end, on the library's thread, faster than it is listened to. */
async function endless() {
  const { origin, close } = await serve('<script>setInterval(() => { try { for (;;) lilyframe.postMessage(1); } catch {} }, 0)</script>');
  try {
    using page = new Page({ width: 100, height: 100, threaded: true });
    page.allow(origin);
    page.show(origin);
    await page.wait('loaded', 60_000);
    let heard = 0;
    page.on('message', () => {
      if (++heard > 30_000) throw new Error('the program does nothing but listen to it');
      for (const until = performance.now() + 0.2; performance.now() < until;);
    });
    const end = await page.wait('idle', 100).catch((error) => error);
    check(heard > 0 && end?.status === 'TIMEOUT', `a site that talks without end: ${end}`);
  } finally {
    close();
  }
}

async function boundExample(folder) {
  console.log('the example bound.mjs');
  const { origin, close } = await serve(readFileSync(new URL('../site/shop.html', import.meta.url), 'utf8'));
  try {
    same(await lines(folder, 'bound.mjs', `${origin}/shop.html`),
      ['Potion bought for 12, 88 gold left', 'Potion bought for 9, 79 gold left', `${origin}/shop.html is in bound.png`], 'what it says');
    // (A button of the site's, white on its paper.)
    same(drawn(join(folder, 'bound.png'), 500, 210), '#ffffff', 'its picture');
  } finally {
    close();
  }
}

await used(false);
await used(true);
await refused();
await bound(false);
await bound(true);

// The shared pages are copied first: a page in Froglet leaves its build beside it, and the check changes one.
const folder = mkdtempSync(join(tmpdir(), 'lilyframe-'));
try {
  const here = fileURLToPath(new URL('.', import.meta.url)), pages = join(folder, 'examples');
  mkdirSync(join(folder, 'node'));
  for (const name of ['lilyframe.mjs', 'examples']) cpSync(join(here, name), join(folder, 'node', name), { recursive: true });
  cpSync(join(here, '../examples'), pages, { recursive: true, filter: (name) => !name.endsWith('.lily') });
  if (existsSync(join(here, '../lib'))) symlinkSync(join(here, '../lib'), join(folder, 'lib'), 'junction');
  examples(folder);
  if (await web(folder)) {
    await boundSite(false);
    await boundSite(true);
    await endless();
    await boundExample(folder);
  }
  if (frog) {
    await froglet(pages);
    await firstDrawing();
    await script(pages);
    await saved(pages);
  } else {
    console.log('the pages and scripts in Froglet: not checked, there is no frog here ($LILYFRAME_FROG, or on the PATH)');
  }
} finally {
  rmSync(folder, { recursive: true, force: true });
}
console.log(`${checks} checks, ${failures} failed`);
process.exitCode = failures ? 1 : 0;

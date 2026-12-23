'use strict';
// scalpel's window: its name, its icon and its title (tools/scalpel-window, tools/scalpel-ui.cjs's iconArgs).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const zlib = require('node:zlib');
const ui = require('../tools/scalpel-ui.cjs');
const icon = require('../tools/scalpel-window/make-icon.cjs');

const WINDOW = path.join(__dirname, '..', 'tools', 'scalpel-window');

/** A PNG's size and its pixels (RGBA, filter 0 rows only, as make-icon writes them). */
function readPng(buffer) {
  assert.deepEqual([...buffer.subarray(0, 8)], [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a], 'the PNG signature');
  let at = 8;
  let width = 0;
  let height = 0;
  const data = [];
  while (at < buffer.length) {
    const length = buffer.readUInt32BE(at);
    const type = buffer.toString('ascii', at + 4, at + 8);
    const body = buffer.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') {
      width = body.readUInt32BE(0);
      height = body.readUInt32BE(4);
      assert.deepEqual([body[8], body[9]], [8, 6], '8 bits a channel, RGBA');
    }
    if (type === 'IDAT') data.push(body);
    at += 12 + length;
  }
  const raw = zlib.inflateSync(Buffer.concat(data));
  const rgba = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y++) {
    assert.equal(raw[y * (width * 4 + 1)], 0, 'no filter');
    raw.copy(rgba, y * width * 4, y * (width * 4 + 1) + 1, (y + 1) * (width * 4 + 1));
  }
  return { width, height, rgba };
}

test('the committed icons are what make-icon draws, at every size, with their corners clear', () => {
  assert.deepEqual(icon.SIZES, [16, 32, 64, 128, 256, 512]);
  for (const [i, size] of icon.SIZES.entries()) {
    const file = fs.readFileSync(icon.ICONS[i]);
    const { width, height, rgba } = readPng(file);
    assert.deepEqual([width, height], [size, size], `${path.basename(icon.ICONS[i])} is ${size} square`);
    assert.ok(rgba.equals(icon.draw(size)), `${path.basename(icon.ICONS[i])} is make-icon's drawing (run it again after a change)`);
    // (Its compressed bytes are those of the zlib that wrote them, macOS's Node: another's may pack the same rows otherwise.)
    assert.ok(readPng(icon.png(size, icon.draw(size))).rgba.equals(rgba), 'what it writes is that picture');
    if (process.platform === 'darwin') assert.ok(icon.png(size, icon.draw(size)).equals(file), 'and its bytes, so the files only change with the picture');
    // The system's margin: the corners transparent, the middle opaque.
    assert.equal(rgba[3], 0, 'top-left corner transparent');
    assert.equal(rgba[(size * size - 1) * 4 + 3], 0, 'bottom-right corner transparent');
    const middle = ((size >> 1) * size + (size >> 2)) * 4;
    assert.equal(rgba[middle + 3], 255, 'the body opaque');
  }
});

test('the manifest names every icon file with its size, and the page links it', () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(WINDOW, 'manifest.json'), 'utf8'));
  assert.equal(manifest.name, 'Scalpel');
  assert.deepEqual(
    manifest.icons.map((i) => [i.src, i.sizes, i.type]),
    icon.SIZES.map((s) => [`icons/scalpel-${s}.png`, `${s}x${s}`, 'image/png'])
  );
  for (const i of manifest.icons) assert.ok(fs.existsSync(path.join(WINDOW, i.src)), `${i.src} exists`);
  const html = fs.readFileSync(path.join(WINDOW, 'index.html'), 'utf8');
  assert.match(html, /<title>Scalpel<\/title>/);
  assert.match(html, /<link rel="manifest" href="manifest\.json">/);
  assert.match(html, /<img class="mark" src="icons\/scalpel-64\.png" alt="">Scalpel/, 'the icon in the title bar, beside the name');
  assert.match(html, /document\.title = title/, 'the title follows the screen');
});

test("the app's name and the window's icon, as Electron takes them", () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(WINDOW, 'package.json'), 'utf8'));
  assert.equal(pkg.productName, 'Scalpel', "the app's name (app.getName(): the menu bar's on macOS)");
  assert.equal(pkg.name, 'scalpel', 'the package keeps its name');
  const main = fs.readFileSync(path.join(WINDOW, 'main.cjs'), 'utf8');
  assert.match(main, /const ICON = path\.join\(__dirname, 'icons', 'scalpel-512\.png'\)/);
  assert.match(main, /title: 'Scalpel',\r?\n\s+icon: ICON,/);
  assert.match(main, /app\.dock\.setIcon\(ICON\)/);
});

test('iconArgs: one --icon a size for a FrogLight that takes them, nothing for one that does not', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-identity-'));
  try {
    const knows = path.join(dir, 'froglight-new');
    const old = path.join(dir, 'froglight-old');
    const half = path.join(dir, 'froglight-half');
    // (Their refusals, as the identity's FrogLight words them: "--icon: 32 files at most", "--app-id dev..: 1 to 128".)
    fs.writeFileSync(knows, Buffer.concat([Buffer.from([0, 1, 2]), Buffer.from('--icon:  files at most\0--app-id : 1 to'), Buffer.from([3])]));
    fs.writeFileSync(old, '--exit-after\0--shot\0--app-name --icon'); // the flags' names alone say nothing
    fs.writeFileSync(half, '--icon: \0'); // one refusal without the other: not the identity's
    const icons = [path.join(WINDOW, 'icons', 'scalpel-16.png'), path.join(dir, 'missing.png'), path.join(WINDOW, 'icons', 'scalpel-512.png')];
    assert.deepEqual(ui.iconArgs(knows, icons), ['--icon', icons[0], '--icon', icons[2]], 'the files that exist, in order');
    assert.deepEqual(ui.iconArgs(old, icons), [], 'an older FrogLight would refuse them');
    assert.deepEqual(ui.iconArgs(half, icons), []);
    assert.deepEqual(ui.iconArgs(path.join(dir, 'none'), icons), [], 'no binary there');
    assert.deepEqual(ui.iconArgs(null, icons), []);
    assert.deepEqual(ui.iconArgs(knows).filter((a) => a !== '--icon'), icon.ICONS, 'by default the six sizes');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('withFrogLightArgs: what UNBOUND_ELECTRON_FROGLIGHT_ARGS says already, then the icons, as a JSON array', () => {
  const more = ['--icon', '/a b/scalpel-16.png'];
  assert.equal(ui.withFrogLightArgs(undefined, more), JSON.stringify(more));
  assert.equal(ui.withFrogLightArgs('', more), JSON.stringify(more));
  assert.equal(ui.withFrogLightArgs('--hidden --exit-after 6', more), JSON.stringify(['--hidden', '--exit-after', '6', ...more]));
  assert.equal(ui.withFrogLightArgs('["--type-text", "echo hi"]', more), JSON.stringify(['--type-text', 'echo hi', ...more]));
  const { extraArgs } = require('../lib/froglight.cjs');
  assert.deepEqual(extraArgs(ui.withFrogLightArgs('--hidden', more)), ['--hidden', ...more], 'and the runtime reads it back whole');
});

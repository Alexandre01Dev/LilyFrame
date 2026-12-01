'use strict';
// Pictures of a third origin drawn in a page from the web and in its iframe of another origin, as Claude's sign-in
// challenge draws its tiles (test/fixtures/other-origin-pictures), in a real FrogLight window: a div's background a
// script sets once the picture is preloaded (a challenge's tile), an <img>, a canvas the picture is drawn into, a div
// whose background the HTML names, an <img> of an SVG, a div whose background is a blob: URL of the picture fetched; in
// a window, and in a WebContentsView covering it (as Claude's desktop app shows claude.ai). Checked in the window's
// capture: each box shows its picture's colour. Before bd468f53, only the canvas did (it draws the bytes the page's
// script was given): the Electron app's main process keeps another origin's file in that origin's folder, and the host
// read a page's pictures from the page's own folder only, so the others stayed white, though every picture was
// fetched. Before the bridge gave the host a Blob's image as its URL is made (URL.createObjectURL), the blob: URL's
// background stayed white: only an img loading the URL gave the host its bytes. Each picture shown must also be asked
// as the realm's own (its Referer that realm's origin): the picture server refuses one that is not, as a server keeping
// its pictures to its own pages may. Before the host asked for an iframe's files as its frame's (the pictures its HTML
// names, the background its script sets), they went with the page's Referer and were refused, though its script's
// preload of the same picture was answered; before the bridge asked a page's img and Image of another origin of the
// host's network first, they went over the bridge's own, with no Referer. macOS only (the capture); skipped when
// FrogLight, the engine or the JS bridge is not built. Only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');

const built = (() => {
  try {
    return !!(froglightPath() && enginePath() && bridgePath());
  } catch {
    return false;
  }
})();
const skip = process.platform !== 'darwin' ? 'macOS only' : !built && 'FrogLight, the engine or the JS bridge is not built';

/** A BMP's pixel at (x, y) from its top-left corner, as [r, g, b] (24 or 32 bits a pixel, either row order). */
function bmpPixel(bytes, x, y) {
  const start = bytes.readUInt32LE(10);
  const width = bytes.readInt32LE(18);
  const height = bytes.readInt32LE(22);
  const bpp = bytes.readUInt16LE(28);
  const stride = Math.ceil((width * bpp) / 32) * 4;
  const row = height > 0 ? height - 1 - y : y;
  const at = start + row * stride + x * (bpp / 8);
  return [bytes[at + 2], bytes[at + 1], bytes[at]];
}
const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 12);
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

// Each box's picture's colour, and its centre's x in the window's points (the frame's row at y = 60, the page's at 190).
const BOXES = [
  ['tile (a background a script sets)', 60, '#dc2626'],
  ['img', 170, '#16a34a'],
  ['canvas', 280, '#2563eb'],
  ['background the HTML names', 390, '#c026d3'],
  ['img of an SVG', 500, '#ea580c'],
  ['background a blob: URL names', 610, '#0d9488'],
];
// The window's width in points (the capture is scaled by it).
const WIDTH = 720;

/** The fixture's run (`env` added to its environment): its report and the colours of its boxes in its capture. */
async function pictures(env) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'other-origin-pictures-test-'));
  const shot = path.join(dir, 'window.bmp');
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(__dirname, 'fixtures', 'other-origin-pictures')], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: JSON.stringify(['--hidden', '--wait', '9000', '--shot', shot]), ...env },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let out = '';
  let err = '';
  child.stdout.on('data', (d) => (out += d));
  child.stderr.on('data', (d) => (err += d));
  try {
    const code = await new Promise((resolve) => {
      const timer = setTimeout(() => (child.kill('SIGKILL'), resolve('timeout')), 60000);
      const done = setInterval(() => {
        if (out.includes('PICTURES ') && fs.existsSync(shot)) child.kill('SIGTERM');
      }, 200);
      child.on('exit', (c) => (clearTimeout(timer), clearInterval(done), resolve(c)));
    });
    const line = out.split('\n').find((l) => l.startsWith('PICTURES '));
    assert.ok(line, `no report (exit ${code})\n${out}\n${err.slice(-4000)}`);
    const r = JSON.parse(line.slice('PICTURES '.length));
    const tail = `\n${JSON.stringify(r)}\n${err.slice(-3000)}`;
    assert.equal(r.error, undefined, r.error);
    for (const realm of ['page', 'frame']) {
      assert.deepEqual(r[realm], { tile: 100, canvas: 'drawn', img: 100, svg: 100, blob: 'image/png' }, `${realm}: what loaded${tail}`);
    }
    // (Each request said the realm it was for: the server refuses one that does not.)
    const refused = r.asked.filter((a) => a.answered !== 200).map((a) => `${a.by}'s ${a.name} asked with the Referer ${a.referrer || '(none)'}`);
    assert.deepEqual(refused, [], `pictures refused:\n${refused.join('\n')}${tail}`);
    assert.ok(fs.existsSync(shot), `no capture (exit ${code})${tail}`);

    const bytes = fs.readFileSync(shot);
    const scale = bytes.readInt32LE(18) / WIDTH;
    const at = (x, y) => bmpPixel(bytes, Math.round(x * scale), Math.round(y * scale));
    const wrong = [];
    for (const [realm, y] of [['frame', 60], ['page', 190]]) {
      for (const [name, x, colour] of BOXES) {
        if (!near(at(x, y), hex(colour))) wrong.push(`${realm}'s ${name} at ${x}, ${y}: ${at(x, y)}, not ${colour}`);
      }
    }
    assert.deepEqual(wrong, [], `boxes not drawn:\n${wrong.join('\n')}${tail}`);
  } finally {
    if (child.exitCode === null) child.kill('SIGKILL');
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test("a window's page from the web and its iframe draw a third origin's pictures: backgrounds (a blob: URL's too), imgs, an SVG and a canvas", { skip, timeout: 90000 }, async () => {
  await pictures({});
});

test("a WebContentsView's page from the web and its iframe draw a third origin's pictures", { skip, timeout: 90000 }, async () => {
  await pictures({ REMOTE_PAGE_VIEW: '1' });
});

'use strict';
// Two WebContentsViews side by side in a real FrogLight window (test/fixtures/two-views): each view's page drawn in
// the window at its view's bounds, the right one moved and made smaller once both loaded; each with its own preload
// and IPC; a scripted press on each heard by that page alone, at its own client point, and answered over its IPC.
// The window's picture is read back: each page's colour where its view is, the window's own page around them.
// Skipped when FrogLight, the engine or the JS bridge is not built.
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

/**
 * Whether a BMP file is whole: as long as the rows its header announces. FrogLight's `--shot` writes the file in place,
 * so a file that exists, and is not empty, may still be growing: the app quit as soon as one had a few bytes, and the
 * picture read back lacked its top rows (stored last), its header's pixels read past the end.
 */
function bmpComplete(file) {
  let fd;
  try {
    fd = fs.openSync(file, 'r');
    const head = Buffer.alloc(30);
    if (fs.readSync(fd, head, 0, head.length, 0) < head.length || head.toString('latin1', 0, 2) !== 'BM') return false;
    const start = head.readUInt32LE(10);
    const width = head.readInt32LE(18);
    const height = Math.abs(head.readInt32LE(22));
    const bpp = head.readUInt16LE(28);
    return fs.fstatSync(fd).size >= start + Math.ceil((width * bpp) / 32) * 4 * height;
  } catch {
    return false;
  } finally {
    if (fd !== undefined) fs.closeSync(fd);
  }
}

/** Whether two colours are the same but for a little blending. */
const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 6);
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

test('two WebContentsViews drawn side by side in their window, each pressed at its own point, each with its own IPC', { skip: !built && 'FrogLight is not built' }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'two-views-test-'));
  const shot = path.join(dir, 'window.bmp');
  // (Window points: the left view at (12, 56), the right one moved to (430, 80) once both pages loaded.)
  const steps = ['--hidden', '--wait', '3500', '--click', '100,200', '--wait', '400', '--click', '600,200', '--wait', '1200', '--shot', shot];
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(__dirname, 'fixtures', 'two-views')], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: JSON.stringify(steps), TWO_VIEWS_QUIT_MS: '15000', TWO_VIEWS_USER_DATA: path.join(dir, 'user-data') },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let out = '';
  let err = '';
  child.stdout.on('data', (d) => (out += d));
  child.stderr.on('data', (d) => (err += d));
  try {
    // (Ended once it has reported and its picture is written whole.)
    const code = await new Promise((resolve) => {
      const timer = setTimeout(() => (child.kill('SIGKILL'), resolve('timeout')), 60000);
      const done = setInterval(() => {
        if (out.includes('TWOVIEWS ') && bmpComplete(shot)) child.kill('SIGTERM');
      }, 200);
      child.on('exit', (c) => (clearTimeout(timer), clearInterval(done), resolve(c)));
    });
    const line = out.split('\n').find((l) => l.startsWith('TWOVIEWS '));
    assert.ok(line, `no report (exit ${code})\n${out}\n${err.slice(-4000)}`);
    const report = JSON.parse(line.slice('TWOVIEWS '.length));
    assert.equal(report.timedOut, undefined, `the presses did not all come: ${line}\n${err.slice(-4000)}`);
    // Each page loaded with its own preload, its IPC coming from its own view's contents, at its view's size.
    for (const side of ['left', 'right']) {
      assert.deepEqual(report.ready[side], { name: side, preload: side, width: 392, height: 472, sender: side });
    }
    assert.deepEqual(report.moved, { x: 430, y: 80, width: 370, height: 300 });
    // Each press heard by the page under it alone, at its point in that page, answered over its own IPC.
    assert.deepEqual(
      report.clicks.map(({ name, x, y, preload, sender }) => ({ name, x, y, preload, sender })),
      [
        { name: 'left', x: 88, y: 144, preload: 'left', sender: 'left' },
        { name: 'right', x: 170, y: 120, preload: 'right', sender: 'right' },
      ],
    );
    // The picture: each page where its view is, the right one where it was moved to, the window's page around them.
    assert.ok(fs.existsSync(shot), `no picture\n${err.slice(-4000)}`);
    assert.ok(bmpComplete(shot), `the picture is not whole (${fs.statSync(shot).size} bytes)\n${err.slice(-4000)}`);
    const bytes = fs.readFileSync(shot);
    const scale = bytes.readInt32LE(18) / 820;
    const at = (x, y) => bmpPixel(bytes, Math.round(x * scale), Math.round(y * scale));
    const colours = {
      header: at(400, 10),
      left: at(200, 450),
      right: at(780, 360),
      rightBefore: at(780, 450),
      between: at(410, 300),
    };
    assert.ok(near(colours.header, hex('#1c1917')), `the window's page's header: ${colours.header}`);
    assert.ok(near(colours.left, hex('#dbeafe')), `the left view's page at its bounds: ${colours.left}`);
    assert.ok(near(colours.right, hex('#fef3c7')), `the right view's page where it was moved: ${colours.right}`);
    assert.ok(near(colours.rightBefore, hex('#e7e5e4')), `the window's page where the right view no longer is: ${colours.rightBefore}`);
    assert.ok(near(colours.between, hex('#e7e5e4')), `the window's page between the views: ${colours.between}`);
  } finally {
    if (child.exitCode === null) child.kill('SIGKILL');
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a picture is whole only once every row its header announces is written', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'two-views-bmp-'));
  try {
    // A 5x3 picture of 24 bits a pixel: rows of 16 bytes (15 rounded up to 4), after a 54-byte header.
    const head = Buffer.alloc(54);
    head.write('BM', 0, 'latin1');
    head.writeUInt32LE(54 + 16 * 3, 2);
    head.writeUInt32LE(54, 10);
    head.writeUInt32LE(40, 14);
    head.writeInt32LE(5, 18);
    head.writeInt32LE(3, 22);
    head.writeUInt16LE(1, 26);
    head.writeUInt16LE(24, 28);
    const file = path.join(dir, 'shot.bmp');
    assert.equal(bmpComplete(file), false, 'no file yet');
    fs.writeFileSync(file, head.subarray(0, 20));
    assert.equal(bmpComplete(file), false, 'half a header');
    fs.writeFileSync(file, Buffer.concat([head, Buffer.alloc(16 * 2)]));
    assert.equal(bmpComplete(file), false, 'two rows of three');
    fs.appendFileSync(file, Buffer.alloc(16));
    assert.equal(bmpComplete(file), true, 'every row');
    // (Rows stored top-down, a negative height, the same.)
    head.writeInt32LE(-3, 22);
    fs.writeFileSync(file, Buffer.concat([head, Buffer.alloc(16 * 3)]));
    assert.equal(bmpComplete(file), true, 'top-down, every row');
    fs.writeFileSync(file, Buffer.from('not a picture at all, just text'));
    assert.equal(bmpComplete(file), false, 'not a BMP');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

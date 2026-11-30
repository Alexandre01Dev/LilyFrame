'use strict';
// A WebContentsView's page kept alive as Electron keeps it (test/fixtures/views-alive), in a real FrogLight window:
// - the counter view's page, loaded in no window, put in the window, moved to another window and back, is the same
//   page throughout (one load, one process, its count never restarted);
// - the busy view's page blocks its script for two seconds when pressed, and the counter's page goes on ticking and
//   hears a press meanwhile (each view's page has a process of its own);
// - the busy view's contents are zoomed by setZoomFactor, the counter's are not;
// - a press on the counter's `-webkit-app-region: drag` bar is the window's (the page hears nothing of it), one on its
//   `no-drag` button is the page's;
// - the wheel, a sideways trackpad scroll and a pinch reach the page under the pointer;
// - the picture: each page at its view's bounds, a plain View's colour over the busy view.
// macOS only (the page hosts' frames are IOSurfaces); skipped when FrogLight, the engine or the JS bridge is not built.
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
const skip = process.platform !== 'darwin' ? 'macOS only' : !built && 'FrogLight is not built';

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
const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 6);
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

/**
 * The window's steps (its points; the counter view at (12, 56), the busy one at (416, 56), both 392 by 472), once the
 * counter's page has been through both windows: a press on the counter's drag bar, then on its no-drag button; a press
 * on the busy page (which blocks it two seconds) and, during that, one on the counter's page; the wheel over the
 * counter, a sideways trackpad scroll and a pinch over the busy view; the picture.
 */
function steps(shot) {
  return [
    '--hidden', '--pinch-at', '612,300',
    '--wait', '5000',
    '--click', '150,76', '--wait', '200',
    '--click', '374,76', '--wait', '300',
    '--click', '612,300', '--wait', '500',
    '--click', '200,400', '--wait', '2200',
    '--wheel-at', '200,300,3', '--wait', '200',
    '--move', '612,300', '--trackpad', '30,4,x', '--wait', '300',
    '--pinch', '1.3,4', '--wait', '1200',
    '--shot', shot,
  ];
}

test('a view’s page lives on through moves between windows, is not held up by a busy page, and takes its zoom, drag bar, wheel and pinch', { skip }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'views-alive-test-'));
  const shot = path.join(dir, 'window.bmp');
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(__dirname, 'fixtures', 'views-alive')], {
    env: {
      ...process.env,
      UNBOUND_ELECTRON_QUIET: '1',
      UNBOUND_ELECTRON_FROGLIGHT_ARGS: JSON.stringify(steps(shot)),
      VIEWS_ALIVE_REPORT_MS: '13500',
      VIEWS_ALIVE_QUIT_MS: '17000',
      VIEWS_ALIVE_USER_DATA: path.join(dir, 'user-data'),
    },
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
        if (out.includes('VIEWSALIVE ') && fs.existsSync(shot)) child.kill('SIGTERM');
      }, 200);
      child.on('exit', (c) => (clearTimeout(timer), clearInterval(done), resolve(c)));
    });
    const line = out.split('\n').find((l) => l.startsWith('VIEWSALIVE '));
    assert.ok(line, `no report (exit ${code})\n${out}\n${err.slice(-4000)}`);
    const r = JSON.parse(line.slice('VIEWSALIVE '.length));
    const tail = `\n${err.slice(-3000)}`;

    // One page for the counter view through it all: loaded once, in one process, counting on.
    const readies = r.ready.filter((x) => x.role === 'counter');
    assert.equal(readies.length, 1, `the counter's page loaded once: ${JSON.stringify(readies)}${tail}`);
    const born = readies[0].born;
    assert.deepEqual(r.steps.map((s) => s.name), ['loaded in no window', 'put in the window', 'moved to another window', 'moved back', 'busy zoomed']);
    assert.ok(r.steps.every((s) => s.pid === r.pids.counter), `the counter's process through its moves: ${JSON.stringify(r.steps)}`);
    assert.notEqual(r.pids.counter, r.pids.window, 'a process of its own, not its window’s');
    assert.notEqual(r.pids.counter, r.pids.busy);
    assert.ok(r.ticks.every((t) => t.born === born), 'every tick from that page');
    const counts = r.ticks.map((t) => t.count);
    assert.deepEqual(counts, counts.map((_, i) => i + 1), 'its count never started again nor skipped a message');
    for (const s of r.steps.slice(1, 4)) {
      assert.ok(r.ticks.some((t) => t.t > s.t + 300), `it ticks on after “${s.name}”`);
    }

    // The busy page blocked two seconds; the counter's went on, and heard a press meanwhile.
    assert.equal(r.blocked.length, 1, `the busy page blocked once: ${JSON.stringify(r.blocked)}${tail}`);
    const { from, to } = r.blocked[0];
    assert.ok(to - from >= 2000);
    const during = r.ticks.filter((t) => t.t > from + 100 && t.t < to - 100).length;
    assert.ok(during >= 12, `the counter ticked ${during} times while the busy page was blocked`);
    const counterPresses = r.pointer.filter((p) => p.role === 'counter');
    const pressDuring = counterPresses.find((p) => p.type === 'mousedown' && p.on === 'page');
    assert.ok(pressDuring && pressDuring.t > from && pressDuring.t < to, `the counter heard its press during the block: ${JSON.stringify(counterPresses)} (block ${from}..${to})`);

    // The drag bar is the window's; its no-drag button is the page's.
    assert.deepEqual(counterPresses.filter((p) => p.on !== 'page').map((p) => `${p.type} on the ${p.on}`), ['mousedown on the button', 'mouseup on the button']);

    // The busy view's contents zoomed, its own zoom: its page laid out 1.5 times smaller; the counter's not.
    assert.equal(r.zoom.busy, 1.5);
    assert.equal(r.zoom.counter, 0);
    assert.ok(r.size.some((s) => s.role === 'busy' && Math.abs(s.width - 392 / 1.5) <= 1), `the busy page at its zoom: ${JSON.stringify(r.size)}`);
    assert.ok(!r.size.some((s) => s.role === 'counter' && s.width !== 392), `the counter's page kept its width: ${JSON.stringify(r.size)}`);

    // The wheel over the counter; a sideways trackpad scroll and a pinch (Chromium's wheel with Ctrl) over the busy one.
    assert.ok(r.wheel.some((w) => w.role === 'counter' && w.dy > 0 && !w.ctrl), `the counter's wheel: ${JSON.stringify(r.wheel)}`);
    assert.ok(r.wheel.some((w) => w.role === 'busy' && w.dx !== 0 && w.dy === 0 && !w.ctrl), `the busy page's sideways scroll: ${JSON.stringify(r.wheel)}`);
    assert.ok(r.wheel.some((w) => w.role === 'busy' && w.ctrl), `the busy page's pinch: ${JSON.stringify(r.wheel)}`);

    // The picture: each page at its view's bounds, the plain View's colour over the busy one, the window's page around.
    const bytes = fs.readFileSync(shot);
    const scale = bytes.readInt32LE(18) / 820;
    const at = (x, y) => bmpPixel(bytes, Math.round(x * scale), Math.round(y * scale));
    const want = {
      header: [[400, 20], '#1c1917'],
      counterBar: [[60, 90], '#1e3a8a'],
      counterPage: [[200, 470], '#dbeafe'],
      busyPage: [[760, 400], '#fef3c7'],
      // (Its bar 60 points tall at its zoom of 1.5, and not magnified by the pinch: Electron's visual zoom is off.)
      busyBar: [[500, 100], '#78350f'],
      strip: [[600, 515], '#16a34a'],
      between: [[410, 300], '#e7e5e4'],
      below: [[200, 534], '#e7e5e4'],
    };
    for (const [name, [[x, y], colour]] of Object.entries(want)) {
      assert.ok(near(at(x, y), hex(colour)), `${name} at ${x}, ${y}: ${at(x, y)}, not ${colour}`);
    }
  } finally {
    if (child.exitCode === null) child.kill('SIGKILL');
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

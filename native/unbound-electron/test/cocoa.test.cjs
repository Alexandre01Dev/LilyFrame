'use strict';
// macOS: Cocoa in the main process, as Electron has it (lib/cocoa.cjs). An app's native addon presents its own UI over
// getNativeWindowHandle(), an NSView* of the main process in Electron, and sends work to the main dispatch queue, which
// Electron's main thread runs. Claude desktop's addon threw "null native window handle" on unbound's eight zero bytes and
// signed in through the system browser instead, whose callback macOS gave to the installed Claude, not to the run.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');
const COCOA = path.join(__dirname, '..', 'lib', 'cocoa.cjs');
const FIXTURE = path.join(__dirname, 'fixtures', 'web-auth-probe.m');

const mac = process.platform === 'darwin';
const cocoa = require(COCOA);
const skip = !mac ? 'macOS only' : !cocoa.hasCompiler() ? 'no compiler to build the addon (xcode-select -p)' : false;

function probe(body, env = {}) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
const cocoa = require(${JSON.stringify(COCOA)});
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  return JSON.parse(
    execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], {
      encoding: 'utf8',
      timeout: 60000,
      env: { ...process.env, UNBOUND_ELECTRON_COCOA: '', ...env },
    }),
  );
}

/** The fixture addon, signing in as Claude desktop's does (ASWebAuthenticationSession over the handle's window). */
function fixture() {
  return cocoa.build({ source: FIXTURE, include: cocoa.SOURCE_DIR, frameworks: ['AppKit', 'AuthenticationServices'] });
}

test('a loaded Cocoa addon reports the same system version and global theme as macOS', { skip }, () => {
  const out = probe(`
    cocoa.load();
    return { version: cocoa.systemVersion(), dark: cocoa.systemDark(), running: cocoa.running() };`, {
    UNBOUND_ELECTRON_COCOA: cocoa.build(),
  });
  const version = execFileSync('/usr/bin/sw_vers', ['-productVersion'], { encoding: 'utf8' }).trim();
  const style = require('node:child_process').spawnSync('/usr/bin/defaults', ['read', '-g', 'AppleInterfaceStyle'], { encoding: 'utf8' });
  assert.deepEqual(out, { version, dark: style.stdout.trim() === 'Dark', running: false });
});

test("a window's socket takes a whole body before its window reads, once one goes to it", { skip }, () => {
  const out = probe(`
    const net = require('node:net'), { Server, WindowLink } = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'transport.cjs'))});
    const server = await new Server(() => {}).listen();
    const taken = async (link) => {
      let sent = false;
      link.socket.write(Buffer.alloc(512 * 1024), () => (sent = true));
      await new Promise((r) => setTimeout(r, 200));
      return sent;
    };
    // (Its other end reads nothing: what the socket takes is what fits in it.)
    const pair = () => new Promise((resolve) => {
      const at = net.createServer((socket) => (resolve(new WindowLink(socket, null)), at.close())).listen(server.endpoint.slice(5) + '.pair', () => new net.Socket().connect(at.address()).pause());
    });
    const before = await taken(await pair());
    const link = await pair();
    link.replyBytes(Buffer.alloc(8), '{}', Buffer.alloc(1));
    const after = await taken(link);
    server.closeSync();
    return { before, after, running: cocoa.running() };`, { UNBOUND_ELECTRON_COCOA: cocoa.build() });
  assert.deepEqual(out, { before: false, after: true, running: false });
});

test('screen uses NSScreen logical points, scale and maximum refresh without starting the run loop', { skip }, () => {
  const out = probe(`
    const { screen } = require('electron');
    const displays = screen.getAllDisplays();
    const native = cocoa.displays();
    await new Promise(setImmediate);
    return { displays, native, running: cocoa.running() };`, { UNBOUND_ELECTRON_SCREEN: '', UNBOUND_ELECTRON_COCOA: cocoa.build() });
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.running, false);
  assert.ok(out.native.length > 0);
  assert.equal(out.displays.length, out.native.length);
  for (const [i, d] of out.native.entries()) {
    assert.equal(d.main, i === 0);
    assert.ok(d.width > 0 && d.height > 0 && d.scale > 0 && d.hz > 0);
    const display = out.displays[i];
    assert.deepEqual(display.size, { width: d.width, height: d.height });
    assert.deepEqual([display.scaleFactor, display.displayFrequency, display.label], [d.scale, d.hz, d.name]);
  }
});

test('screen respects an explicit size and falls back to system_profiler without Cocoa', { skip: !mac }, () => {
  const read = (override) => probe(`
    let queries = 0;
    require('node:child_process').spawnSync = (file) => {
      if (file !== '/usr/sbin/system_profiler') throw Error(file);
      queries++;
      const spdisplays_ndrvs = [
        { _name: 'Other', _spdisplays_resolution: '1024 x 768' },
        { _name: 'Main', spdisplays_main: 'spdisplays_yes', _spdisplays_resolution: '1440 x 900 @ 120Hz', _spdisplays_pixels: '2880 x 1800' },
      ];
      return { status: 0, stdout: JSON.stringify({ SPDisplaysDataType: [{ spdisplays_ndrvs }] }) };
    };
    const { screen } = require('electron');
    const all = screen.getAllDisplays().map(d => [d.label, d.size.width, d.size.height, d.scaleFactor, d.displayFrequency]);
    screen.getPrimaryDisplay();
    return { all, queries };`, { UNBOUND_ELECTRON_SCREEN: override, UNBOUND_ELECTRON_COCOA: '0' });
  assert.deepEqual(read('1234x900@1.5'), { all: [['', 1234, 900, 1.5, 60]], queries: 0 });
  assert.deepEqual(read(''), { all: [['Main', 1440, 900, 2, 120], ['Other', 1024, 768, 1, 60]], queries: 1 });
});

test('getNativeWindowHandle() is an NSView of the main process, in a window over the window’s bounds, as Electron’s', { skip }, () => {
  const out = probe(`
    const { BrowserWindow } = require('electron');
    const win = new BrowserWindow({ show: false, x: 120, y: 90, width: 640, height: 480 });
    const handle = win.getNativeWindowHandle();
    const seen = { length: handle.length, zero: handle.every((b) => b === 0) };
    const addon = cocoa.load();
    seen.described = addon.describeHandle(handle);
    win.setBounds({ x: 300, y: 200, width: 500, height: 400 });
    const again = win.getNativeWindowHandle();
    seen.same = Buffer.compare(handle, again) === 0;
    seen.moved = addon.describeHandle(again).frame;
    seen.running = cocoa.running();
    win.destroy();
    seen.closed = addon.describeHandle(handle);
    return seen;`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.length, 8, 'a pointer’s 8 bytes');
  assert.equal(out.zero, false, 'not a null handle');
  assert.equal(out.described.view, 'NSView');
  assert.equal(out.described.inWindow, true, 'its window is what ASWebAuthenticationSession presents over');
  assert.equal(out.described.visible, false, 'a hidden window’s stands hidden');
  assert.deepEqual(out.described.frame, { x: 120, y: 90, width: 640, height: 480 }, 'over the window’s bounds (Electron’s coordinates)');
  assert.equal(out.same, true, 'one view for a window, as Electron’s');
  assert.deepEqual(out.moved, { x: 300, y: 200, width: 500, height: 400 }, 'it follows the window');
  assert.equal(out.running, true, 'asking for it starts Cocoa’s run loop');
  assert.equal(out.closed, null, 'gone with its window');
});

// A shown window's anchor is put at its FrogLight window's frame, found by that process in the window server's list,
// just above it. AppKit's `isVisible` is not the window server's word: this asks the window server, once the run loop
// has turned (the anchor reaches it then).
test('a shown window’s anchor is on screen, at the frame of its FrogLight process’s window', { skip }, () => {
  const out = probe(`
    const { spawn } = require('node:child_process');
    const addon = cocoa.load();
    const file = cocoa.buildPlan().out;
    // (Another process with a window on screen, standing for a FrogLight: an anchor of its own, shown.)
    const other = spawn(process.execPath, ['-e', \`const a = require(\${JSON.stringify(file)}); const id = a.anchorCreate(0);
      a.anchorPlace(id, 150, 120, 500, 300); a.anchorShow(id); setInterval(() => a.pump(), 20); process.stdout.write('up');\`]);
    await new Promise((r) => other.stdout.once('data', r));
    await new Promise((r) => setTimeout(r, 300));
    const id = addon.anchorCreate(other.pid);
    addon.anchorPlace(id, 10, 10, 100, 100);
    addon.anchorShow(id);
    for (let i = 0; i < 5; i++) { addon.pump(); await new Promise((r) => setTimeout(r, 20)); }
    const shown = addon.describeHandle(addon.anchorHandle(id));
    addon.anchorHide(id);
    for (let i = 0; i < 5; i++) { addon.pump(); await new Promise((r) => setTimeout(r, 20)); }
    const hidden = addon.describeHandle(addon.anchorHandle(id));
    other.kill();
    return { shown, hidden };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.shown.onScreen, true, 'shown by the window server');
  assert.deepEqual(out.shown.frame, { x: 150, y: 120, width: 500, height: 300 }, 'at the other process’s window');
  assert.deepEqual([out.hidden.visible, out.hidden.onScreen], [false, false]);
});

test('Cocoa’s run loop runs what an addon sends to the main dispatch queue', { skip }, () => {
  const out = probe(`
    const addon = cocoa.load();
    addon.mainQueueProbe();
    const before = addon.mainQueueProbes();
    await new Promise((r) => setTimeout(r, 300));
    const without = addon.mainQueueProbes();
    cocoa.startRunLoop();
    await new Promise((r) => setTimeout(r, 300));
    return { before, without, after: addon.mainQueueProbes() };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual([out.before, out.without], [0, 0], 'Node alone never runs it');
  assert.equal(out.after, 1);
});

test('an app loading a native addon starts Cocoa’s run loop, as Electron’s runs before any', { skip }, () => {
  const addon = fixture();
  const out = probe(`
    const before = cocoa.running();
    require(${JSON.stringify(addon)});
    for (let i = 0; i < 100 && !cocoa.running(); i++) await new Promise((r) => setTimeout(r, 50));
    return { before, after: cocoa.running() };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { before: false, after: true });
  const off = probe(`require(${JSON.stringify(addon)}); await new Promise((r) => setTimeout(r, 500)); return { running: cocoa.running() };`, {
    UNBOUND_ELECTRON_COCOA: '0',
  });
  assert.deepEqual(off, { running: false }, 'UNBOUND_ELECTRON_COCOA=0 turns it off');
});

// It signs in on a page of its own (127.0.0.1), as Claude desktop's addon does: macOS opens it in the default browser's
// sign-in window for a few seconds, so it runs only when asked. An ephemeral session: macOS asks the user nothing first.
test(
  'an addon signs in over getNativeWindowHandle(), and the callback comes back to this process',
  { skip: skip || (process.env.UNBOUND_ELECTRON_TEST_WEB_AUTH !== '1' && 'opens a sign-in window for a few seconds: UNBOUND_ELECTRON_TEST_WEB_AUTH=1 runs it') },
  () => {
    const addon = fixture();
    const out = probe(`
    const http = require('node:http');
    const { BrowserWindow } = require('electron');
    const auth = require(${JSON.stringify(addon)});
    const server = http.createServer((req, res) => { res.writeHead(302, { Location: 'unboundtest://done?code=42' }); res.end(); });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const url = 'http://127.0.0.1:' + server.address().port + '/sign-in';
    const nullHandle = auth.start(url, 'unboundtest', Buffer.alloc(8), true);
    const win = new BrowserWindow({ show: false, width: 800, height: 600 });
    const started = auth.start(url, 'unboundtest', win.getNativeWindowHandle(), true);
    let outcome = null;
    for (let i = 0; i < 400 && !outcome; i++) {
      await new Promise((r) => setTimeout(r, 50));
      outcome = auth.outcome();
    }
    if (!outcome) auth.cancel();
    server.close();
    return { nullHandle, started, outcome };`);
    assert.equal(out.error, undefined, out.error);
    assert.equal(out.nullHandle, 'null native window handle', 'eight zero bytes: what Claude desktop’s addon said');
    assert.equal(out.started, 'started');
    assert.equal(out.outcome, 'unboundtest://done?code=42');
  },
);

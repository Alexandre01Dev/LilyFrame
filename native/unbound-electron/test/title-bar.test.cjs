'use strict';
// lib/electron/title-bar.cjs: what a BrowserWindow's title bar options ask of FrogLight's window, as Electron gives them
// on each platform, and BrowserWindow's setters that change it (each change a `titleBar` command to the window).
const test = require('node:test');
const assert = require('node:assert/strict');
const { titleBarState, overlayOf, describe, macMetrics } = require('../lib/electron/title-bar.cjs');

const SEQUOIA = '24.6.0'; // macOS 15: buttons 16 tall, title bar 28
const TAHOE = '25.1.0'; // macOS 26: buttons 14 tall, title bar 32
const mac = (options, release = SEQUOIA) => describe(titleBarState(options), 'darwin', release);

test("the system's title bar unless the style is another or the window frameless", () => {
  for (const options of [{}, { titleBarStyle: 'default' }, { titleBarStyle: 'nonsense' }, { frame: true }, { titleBarOverlay: true }]) {
    assert.equal(mac(options), null, JSON.stringify(options));
    assert.equal(describe(titleBarState(options), 'win32'), null, JSON.stringify(options));
  }
  // (An overlay is for a window without the system's title bar only.)
  assert.equal(titleBarState({ titleBarOverlay: { height: 40 } }).overlay, null);
});

test("macOS: a hidden title bar keeps the system's buttons, where the system puts them; a frameless window has none", () => {
  assert.deepEqual(mac({ titleBarStyle: 'hidden' }), { buttons: true, bar: 28, position: null, overlay: null });
  assert.deepEqual(mac({ titleBarStyle: 'hidden' }, TAHOE), { buttons: true, bar: 32, position: null, overlay: null });
  assert.deepEqual(mac({ titleBarStyle: 'customButtonsOnMac' }), { buttons: true, bar: 28, position: null, overlay: null });
  assert.deepEqual(mac({ frame: false }), { buttons: false, bar: 28, position: null, overlay: null });
  assert.equal(mac({ frame: false, titleBarStyle: 'hidden' }).buttons, true);
  // hiddenInset: Electron's margin of 12, 11 (bar 2 × 11 + the buttons' 16).
  assert.deepEqual(mac({ titleBarStyle: 'hiddenInset' }), { buttons: true, bar: 38, position: null, overlay: null });
  assert.deepEqual(macMetrics('27.0.0'), { button: 14, titleBar: 32 });
  assert.deepEqual(macMetrics('23.4.0'), { button: 16, titleBar: 28 });
});

test('macOS: the buttons centred in the taller of the overlay and their margin; only the margin the app gave is said', () => {
  // VS Code: titleBarOverlay true, then setWindowButtonPosition(getMacOSWindowControlsPosition(35)): {x: 11, y: 10} on
  // macOS 26, the buttons centred in a bar of 34 (10 above and below their 14).
  assert.deepEqual(mac({ titleBarStyle: 'hidden', titleBarOverlay: true, trafficLightPosition: { x: 11, y: 10 } }, TAHOE), {
    buttons: true,
    bar: 34,
    position: { x: 11, y: 10 },
    overlay: { color: null, symbolColor: null, height: null },
  });
  assert.equal(mac({ titleBarStyle: 'hidden', titleBarOverlay: { height: 50 }, trafficLightPosition: { x: 20, y: 10 } }).bar, 50);
  assert.equal(mac({ titleBarStyle: 'hidden', titleBarOverlay: { height: 20 }, trafficLightPosition: { x: 20, y: 10 } }).bar, 36);
  assert.equal(mac({ titleBarStyle: 'hidden', titleBarOverlay: { height: 44 } }).bar, 44);
  assert.equal(mac({ titleBarStyle: 'hidden', trafficLightPosition: { x: 1, y: Number.NaN } }).position, null, 'not a point');
  assert.equal(mac({ titleBarStyle: 'hidden', trafficLightPosition: { x: 0, y: -5 } }).bar, 16, 'a margin above the window is none');
});

test('Windows and Linux: buttons only with an overlay, its height and colours as given; the macOS styles are hidden', () => {
  assert.deepEqual(describe(titleBarState({ titleBarStyle: 'hidden' }), 'win32'), { buttons: false, bar: null, position: null, overlay: null });
  assert.deepEqual(describe(titleBarState({ frame: false }), 'linux'), { buttons: false, bar: null, position: null, overlay: null });
  assert.deepEqual(describe(titleBarState({ titleBarStyle: 'hiddenInset', trafficLightPosition: { x: 5, y: 5 } }), 'win32').position, null);
  // VS Code on Windows: frame false, titleBarStyle hidden, an overlay 29 tall in the theme's colours.
  const vscode = { frame: false, titleBarStyle: 'hidden', titleBarOverlay: { height: 29, color: '#1f1f1f', symbolColor: '#FFFFFF' } };
  assert.deepEqual(describe(titleBarState(vscode), 'win32'), {
    buttons: true,
    bar: null,
    position: null,
    overlay: { color: '#1f1f1f', symbolColor: '#FFFFFF', height: 29 },
  });
});

test("an overlay's options: true, or each of its colours and its height, the others kept", () => {
  assert.deepEqual(overlayOf(true), { color: null, symbolColor: null, height: null });
  assert.equal(overlayOf(false), null);
  assert.equal(overlayOf('red'), null);
  const base = { color: '#fff', symbolColor: '#000', height: 30 };
  // (setTitleBarOverlay with a colour undefined keeps it, as Electron's; a height rounded; a nonsense height ignored.)
  assert.deepEqual(overlayOf({ color: undefined, symbolColor: ' #123 ', height: 34.6 }, base), { color: '#fff', symbolColor: '#123', height: 35 });
  assert.deepEqual(overlayOf({ height: -1, color: '' }, base), base);
  assert.notEqual(overlayOf({}, base), base, 'a copy');
});

test("BrowserWindow: the INIT's title bar, then each setter a titleBar command; a window with the system's bar sends none", () => {
  const { BrowserWindow } = require('../lib/electron/windows.cjs');
  const sent = [];
  const link = { sendJson: (kind, value) => sent.push(value) };
  const win = new BrowserWindow({ show: false, titleBarStyle: 'hidden', titleBarOverlay: true });
  try {
    assert.deepEqual(win._titleBar, { custom: true, style: 'hidden', buttons: true, position: null, overlay: { color: null, symbolColor: null, height: null } });
    // Not linked yet: nothing sent (the INIT will say it).
    win.setWindowButtonPosition({ x: 11, y: 10 });
    assert.deepEqual(sent, []);
    assert.deepEqual(win.getWindowButtonPosition(), process.platform === 'darwin' ? { x: 11, y: 10 } : null);
    win._link = link;
    win.setTitleBarOverlay({ color: '#202020', height: 40 });
    const last = () => sent[sent.length - 1];
    assert.equal(last().op, 'titleBar');
    assert.deepEqual(last().titleBar.overlay, { color: '#202020', symbolColor: null, height: 40 });
    if (process.platform === 'darwin') {
      win.setWindowButtonVisibility(false);
      assert.equal(last().titleBar.buttons, false);
      win.setTrafficLightPosition({ x: 0, y: 0 });
      assert.equal(win.getWindowButtonPosition(), null);
      assert.deepEqual(win.getTrafficLightPosition(), { x: 0, y: 0 });
    }
    win._link = null;

    const plain = new BrowserWindow({ show: false });
    plain._link = link;
    const before = sent.length;
    assert.throws(() => plain.setTitleBarOverlay({ color: '#000' }), /Titlebar overlay is not enabled/);
    plain.setWindowButtonVisibility(false);
    plain.setWindowButtonPosition({ x: 3, y: 3 });
    assert.equal(sent.length, before, 'nothing for a window with the system’s title bar');
    plain._link = null;
    plain.destroy();
  } finally {
    win.destroy();
  }
});

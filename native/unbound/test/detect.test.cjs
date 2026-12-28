'use strict';
// unbound-detect's rules on folders made to look like each kind of app, and its PE reader on a real Windows file.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { detect, describe, scan } = require('../lib/detect.cjs');
const { readPe } = require('../lib/pe.cjs');
const { main } = require('../bin/unbound.js');

const made = [];
function app(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-detect-'));
  made.push(dir);
  for (const [rel, content] of Object.entries(files)) {
    const p = path.join(dir, rel);
    fs.mkdirSync(path.dirname(p), { recursive: true });
    fs.writeFileSync(p, content);
  }
  return dir;
}
test.after(() => {
  for (const d of made) fs.rmSync(d, { recursive: true, force: true });
});

test('an Electron archive requires preparation', () => {
  const v = detect(app({ 'MyApp.exe': 'MZ', 'resources/app.asar': 'x', version: '33.2.1\n', 'chrome_100_percent.pak': '' }));
  assert.equal(v.engine, 'electron');
  assert.equal(v.backend, 'unbound-electron');
  assert.equal(v.version, '33.2.1');
  assert.equal(v.can, true);
  assert.equal(v.ready, false);
  const unpacked = detect(app({ 'resources/app/package.json': '{}', 'resources/app/index.js': '' }));
  assert.equal(unpacked.ready, true);
  assert.equal(unpacked.appDir, path.join(unpacked.dir, 'resources', 'app'));
  assert.equal(detect(app({ 'resources/app/package.json': '{}' })).ready, false);
});

test('NW.js and CEF can be unbound once their backends are built', () => {
  const nw = detect(app({ 'nw.exe': 'MZ', 'nw.dll': '', 'package.nw': '' }));
  assert.equal(nw.engine, 'nwjs');
  assert.deepEqual([nw.can, nw.ready, nw.backend], [true, false, 'unbound-nwjs']);
  const cef = detect(app({ 'Tool.exe': 'MZ', 'libcef.dll': '', 'CefSharp.Core.Runtime.dll': '' }));
  assert.equal(cef.engine, 'cef');
  assert.equal(cef.flavor, 'CefSharp (.NET)');
  assert.deepEqual([cef.can, cef.ready, cef.backend], [true, false, 'cef-shim']);
});

test('Qt WebEngine and a whole Chromium cannot, and say why', () => {
  const qt = detect(app({ 'Viewer.exe': 'MZ', 'Qt6WebEngineCore.dll': '', 'QtWebEngineProcess.exe': 'MZ' }));
  assert.equal(qt.engine, 'qtwebengine');
  assert.equal(qt.can, false);
  assert.match(qt.why, /ABI/);
  const browser = detect(app({ 'brave.exe': 'MZ', '1.0.0/chrome.dll': '', '1.0.0/chrome_elf.dll': '' }));
  assert.equal(browser.engine, 'chromium');
  assert.equal(browser.can, false);
});

test('a WebView2 app is the shim\'s; a Tauri app is unbound-tauri\'s', () => {
  const wv = detect(app({ 'Tool.exe': 'MZ', 'WebView2Loader.dll': '' }));
  assert.equal(wv.engine, 'webview2');
  assert.deepEqual([wv.can, wv.ready, wv.backend], [true, false, 'webview2-shim']);
  const tauri = detect(app({ 'tauri-app': 'ELF....window.__TAURI_INTERNALS__ = {}....tauri://localhost' }));
  assert.equal(tauri.engine, 'tauri');
  assert.equal(tauri.backend, 'unbound-tauri');
  assert.equal(tauri.can, true);
  assert.equal(tauri.ready, false);
});

test('an app that starts Chrome with --app is unbound-chromium\'s; with CDP, not yet ready', () => {
  const launcher = detect(app({ 'main.js': "spawn(process.env.CHROME_PATH || 'chrome.exe', ['--app=' + url])" }));
  assert.equal(launcher.engine, 'chrome-launcher');
  assert.deepEqual([launcher.can, launcher.ready, launcher.backend], [true, false, 'unbound-chromium']);
  const cdp = detect(app({ 'run.py': "eel.start('index.html')\nargs = ['--app=x', '--remote-debugging-port=9222']" }));
  assert.equal(cdp.engine, 'chrome-launcher');
  assert.equal(cdp.ready, false);
});

test('nothing found is said so; a missing path too', () => {
  const none = detect(app({ 'tool.exe': 'MZ', 'readme.txt': 'hello' }));
  assert.equal(none.engine, 'none');
  assert.equal(none.can, false);
  const missing = detect(path.join(os.tmpdir(), 'no-such-app-unbound'));
  assert.equal(missing.can, false);
  assert.match(missing.why, /not found/);
  assert.match(describe(none), /cannot be unbound/);
});

test('scan finds ASCII and UTF-16 markers across chunk edges', () => {
  const dir = app({});
  const file = path.join(dir, 'big.bin');
  const pad = Buffer.alloc(4 * 1024 * 1024 - 3, 0x41);
  fs.writeFileSync(file, Buffer.concat([pad, Buffer.from('__TAURI_INTERNALS__'), Buffer.from('Electron/', 'utf16le')]));
  assert.deepEqual([...scan(file, ['__TAURI_INTERNALS__', 'Electron/', 'absent'])].sort(), ['Electron/', '__TAURI_INTERNALS__']);
});

test('the PE reader reads a system DLL\'s exports and version', { skip: process.platform !== 'win32' }, () => {
  const k = readPe(path.join(process.env.WINDIR || 'C:\\Windows', 'System32', 'kernel32.dll'));
  assert.ok(k, 'kernel32 is a PE');
  assert.equal(k.dll, true);
  assert.ok(k.exports.includes('CreateFileW'));
  assert.match(k.version.FileVersion || '', /^10\./);
  const n = readPe(path.join(process.env.WINDIR || 'C:\\Windows', 'System32', 'notepad.exe'));
  assert.ok(n.imports.some((i) => /^user32\.dll$/i.test(i)));
  assert.equal(readPe(__filename), null);
});

test('unbound asks unbound-detect first, and attempts nothing it cannot run', () => {
  const lines = [];
  const write = process.stderr.write;
  process.stderr.write = (s) => (lines.push(String(s)), true);
  let codes;
  try {
    codes = [
      main([app({ 'Viewer.exe': 'MZ', 'Qt6WebEngineCore.dll': '' })]),
      main([app({ 'Tool.exe': 'MZ', 'libcef.dll': '' })]),
      main([app({ 'MyApp.exe': 'MZ', 'resources/app.asar': 'x' }), '--detect-only']),
    ];
  } finally {
    process.stderr.write = write;
  }
  assert.deepEqual(codes, [1, 2, 2]);
  const text = lines.join('');
  assert.match(text, /qtwebengine — cannot be unbound/);
  assert.match(text, /unbound: not attempted/);
  assert.match(text, /cef-shim cannot start/);
  assert.match(text, /electron — needs preparation/);
});

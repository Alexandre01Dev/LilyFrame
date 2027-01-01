'use strict';
// A page that failed in a window that goes on (FrogLight's `render-process-gone`, native/lilyframe-host/src/failed.rs):
// the app and the contents told as Electron tells them, what was asked of the page refused, another page welcome. No
// window is loaded: what FrogLight would say is said by the test.
const test = require('node:test');
const assert = require('node:assert/strict');
const { probe } = require('./helpers.cjs');

const SETUP = `
  const { app, BrowserWindow } = require('electron');
  const win = new BrowserWindow({ show: false }), wc = win.webContents, log = [];
  const sent = [];
  win._toPage = (m) => sent.push(m.t);
  app.on('render-process-gone', (e, from, d) => log.push(['app', from === wc, d.reason, d.exitCode, typeof e.preventDefault]));
  wc.on('render-process-gone', (e, d) => log.push(['contents', d.reason, d.exitCode, wc.isCrashed()]));
  for (const e of ['did-stop-loading', 'destroyed']) wc.on(e, () => log.push([e]));
  win.on('closed', () => log.push(['closed']));
  const fail = () => win._windowEvent({ ev: 'render-process-gone', reason: 'crashed', exitCode: 101 });
  const refused = (p) => p.then(() => 'answered', (e) => e.message);`;
const TOLD = [['app', true, 'crashed', 101, 'function'], ['contents', 'crashed', 101, true]];

test('a page that fails is told as a renderer gone, and its window stays', () => {
  const out = probe(`${SETUP}
    const asked = refused(wc.executeJavaScript('1'));
    const before = wc.isCrashed();
    fail();
    fail();
    return [before, log, wc.isCrashed(), wc.isDestroyed(), win.isDestroyed(), await asked, await refused(wc.executeJavaScript('2')), sent];`);
  assert.deepEqual(out, [false, TOLD, true, false, false, 'unbound-electron: the page failed', 'unbound-electron: the page failed', ['exec']]);
});

test('a load under way fails with it', () => {
  const out = probe(`${SETUP}
    wc._loading = true;
    const load = new Promise((resolve, reject) => (win._navigating = { resolve, reject }));
    fail();
    return [log, wc.isLoading(), await load.then(() => 'loaded', (e) => e.code)];`);
  assert.deepEqual(out, [[...TOLD, ['did-stop-loading']], false, 'ERR_FAILED']);
});

test('a page loaded after it is no longer crashed', () => {
  const out = probe(`${SETUP}
    const { EventEmitter } = require('node:events');
    fail();
    const link = Object.assign(new EventEmitter(), { send() {}, write() {}, close() {} });
    try { win._attach(link, {}); } catch {}
    return wc.isCrashed();`);
  assert.equal(out, false);
});

test('a process ended for a script that nothing stopped says why: its time, its memory', () => {
  const out = probe(`${SETUP}
    const { EventEmitter } = require('node:events');
    const said = [];
    for (const [code, signal] of [[102, null], [103, null], [101, null], [null, 'SIGSEGV']]) {
      const win = new BrowserWindow({ show: false }), child = new EventEmitter();
      win.webContents.on('render-process-gone', (e, d) => said.push([d.reason, d.exitCode]));
      win._watchRenderer(child);
      child.emit('exit', code, signal);
    }
    return said;`);
  assert.deepEqual(out, [['killed', 102], ['oom', 103], ['crashed', 101], ['killed', -1]]);
});

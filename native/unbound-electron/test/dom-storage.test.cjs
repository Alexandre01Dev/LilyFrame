'use strict';
// localStorage and sessionStorage from one page of a window to the next (lib/electron/dom-storage.cjs): the main
// process keeps them, as Chromium's browser process does; a page lost both at each navigation. The probes ask it what a
// window's page host asks (`storage-get`, `storage-set`); the live test (skipped when FrogLight, the engine or the JS
// bridge has not been built) runs test/fixtures/dom-storage, twice with the same user data.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const { appReport, built, probe } = require('./helpers.cjs');
const { DomStorage, QUOTA } = require('../lib/electron/dom-storage.cjs');

/** `body` with a folder of its own, deleted after it. */
async function withFolder(body) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-dom-storage-'));
  try {
    return await body(folder);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
}

test('an origin keeps its items in the order they were set, up to the quota, and says what a change replaced', () => {
  const store = new DomStorage();
  assert.deepEqual(store.change('https://a.example', 'b', '1'), { old: null });
  assert.deepEqual(store.change('https://a.example', 'a', '2'), { old: null });
  assert.deepEqual(store.change('https://a.example', 'b', '3'), { old: '1' });
  assert.equal(store.change('https://a.example', 'b', '3'), null, 'the value it has');
  assert.equal(store.change('https://a.example', 'none', null), null);
  assert.deepEqual(store.items('https://a.example'), [['b', '3'], ['a', '2']]);
  assert.deepEqual(store.items('https://b.example'), [], "another origin's");
  assert.equal(store.change('https://a.example', 'big', 'x'.repeat(QUOTA)), null, 'over the quota');
  assert.deepEqual(store.change('https://a.example', 'big', 'x'.repeat(QUOTA - 7)), { old: null }, 'just under it');
  assert.equal(store.change('https://a.example', 'c', ''), null);
  assert.deepEqual(store.change('https://a.example', null, null), { old: null });
  assert.equal(store.change('https://a.example', null, null), null, 'nothing left to clear');
  assert.deepEqual(store.items('https://a.example'), []);
});

test("a persistent session's is in a file for each origin, the user's alone to read, read again by the next run", () =>
  withFolder((folder) => {
    const at = path.join(folder, 'storage');
    const store = new DomStorage(() => at);
    store.change('https://a.example', '__proto__', 'é😀\ud800');
    store.change('https://b.example', 'k', 'v');
    assert.equal(fs.existsSync(at), false, 'written later');
    store.flush();
    const files = fs.readdirSync(at);
    assert.equal(files.length, 2);
    if (process.platform !== 'win32') for (const f of files) assert.equal(fs.statSync(path.join(at, f)).mode & 0o777, 0o600);
    const next = new DomStorage(() => at);
    assert.deepEqual(next.items('https://a.example'), [['__proto__', 'é😀\ud800']]);
    next.change('https://a.example', null, null);
    next.flush();
    assert.equal(fs.readdirSync(at).length, 1, 'nothing kept: no file');
    next.clear();
    assert.equal(fs.existsSync(at), false);
    assert.deepEqual(next.items('https://b.example'), []);
    // (A file that is not one of its own is none.)
    fs.mkdirSync(at);
    for (const f of files) fs.writeFileSync(path.join(at, f), '{"origin":"https://c.example","items":[["k","v"]]}');
    assert.deepEqual(new DomStorage(() => at).items('https://b.example'), []);
  }));

test("a window's page has its own origin's storage only, sessionStorage its window's, and the other pages are told", () => {
  const out = probe(`
    const { BrowserWindow, session } = require('electron');
    const open = (url, partition) => { const w = new BrowserWindow({ show: false }); w.webContents.session = session.fromPartition(partition); w.webContents._url = url; w.told = []; w._toPage = (m) => w.told.push(m); return w; };
    const a = open('https://a.example/one', 'x'), b = open('https://a.example/two', 'x'), c = open('https://a.example/', 'y'), d = open('https://d.example/', 'x'), blank = open('about:blank', 'x');
    const get = (w, kind, url) => { let r; w._request({ t: 'storage-get', kind, url: url || w.webContents._url }, (t) => (r = JSON.parse(t))); return r.items ? r.items.map((i) => i.join('=')).join('&') : r.error; };
    const set = (w, kind, key, value, url) => w.webContents._fromPage({ t: 'storage-set', change: { kind, url: url || w.webContents._url, key, value } });
    set(a, 'local', 'k', '1'); set(a, 'session', 's', '2');
    set(a, 'local', 'forged', '1', 'https://d.example/');
    set(a, 'local', 'wrong', 5); set(blank, 'local', 'k', '1');
    a.webContents._url = 'https://a.example/next';
    const kept = [get(a, 'local'), get(a, 'session'), get(b, 'local'), get(b, 'session'), get(c, 'local'), get(d, 'local'), get(a, 'local', 'https://d.example/'), get(blank, 'local')];
    const told = [a, b, c, d].map((w) => w.told);
    await session.fromPartition('x').clearStorageData({ storages: ['cookies'] });
    const after = [get(a, 'local')];
    await session.fromPartition('x').clearStorageData({ origin: 'https://a.example/', storages: ['localstorage'] });
    after.push(get(a, 'local'), get(a, 'session'));
    return { kept, told, after };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.kept, ['k=1', 's=2', 'k=1', '', '', '', 'no storage', 'no storage']);
  assert.deepEqual(out.told, [[], [{ t: 'storage', kind: 'local', key: 'k', old: null, value: '1', url: 'https://a.example/one' }], [], []]);
  assert.deepEqual(out.after, ['k=1', '', 's=2']);
});

test('in a FrogLight window, what a page wrote is there after a navigation, in another window and in the next run', { skip: !built && 'FrogLight is not built' }, () =>
  withFolder(async (folder) => {
    const port = await new Promise((resolve) => {
      const server = http.createServer().listen(0, '127.0.0.1', () => { const { port: p } = server.address(); server.close(() => resolve(p)); });
    });
    const env = { DOM_STORAGE_USER_DATA: folder, DOM_STORAGE_PORT: String(port) };
    const first = await appReport('dom-storage', 'STORAGE', env);
    assert.equal(first.error, undefined, JSON.stringify(first));
    assert.deepEqual(first.read, ['é1', null, '2', 1]);
    assert.deepEqual(first.other, ['é1', null], "sessionStorage is its window's");
    assert.deepEqual(first.event, ['kept', 'é1', 'changed', '/read', true, 'changed']);
    assert.deepEqual(first.files, [process.platform === 'win32' ? '666' : '600'], 'its owner alone reads it (Windows has no such rights: its profile folder is the user\'s)');
    const again = await appReport('dom-storage', 'STORAGE', { ...env, DOM_STORAGE_AGAIN: '1' });
    assert.deepEqual(again.read, ['changed', null, null, 1]);
  }));

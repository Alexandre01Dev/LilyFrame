'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const fs = require('node:fs');
const vm = require('node:vm');
const { previewURL, start } = require('../tools/scalpel-window/site-preview/resources/app');

const page = 'https://example.org/news/first.html';

test('only an explicit HTTPS site and a simple public path reach the preview', () => {
  assert.equal(previewURL('https://EXAMPLE.org'), 'https://example.org/');
  for (const value of [page, 'https://a-b.example.org/~a/b_2/', 'https://a.co/entry', 'https://a.co/X.HTM']) {
    assert.equal(previewURL(value), value);
  }
  const max = 'https://a.co/'.padEnd(2048, 'a');
  assert.equal(previewURL(max), max);
  for (const value of [
    null, undefined, {}, [page], '', max + 'a', ' ' + page, page + '\n', page + '\0', page + '\t', page + ' ',
    'file:///index.html', 'javascript:1', 'http://example.org', 'HTTPS://example.org', 'https://example.org:443/',
    'https://user:pass@example.org', 'https://@example.org', 'https://example.org\\@other.org',
    'https://localhost', 'https://127.0.0.1', 'https://[::1]', 'https://1.2.3.4', 'https://0x7f.1',
    'https://single', 'https://a.x', 'https://a.b2', 'https://a..org', 'https://~x.org', 'https://a-.org',
    'https://-a.org', 'https://a.org.', 'https://a.local', 'https://a.localhost', 'https://a.INTERNAL',
    'https://a.home.arpa', 'https://é.org', 'https://xn--example.org', 'https://' + 'a'.repeat(64) + '.org',
    'https://' + ('a'.repeat(63) + '.').repeat(4) + 'org',
    page + '?x', page + '?', page + '#', page + '#more', page + '/a', page + '/..', page + '/%2e', page + '.html',
    ...['//other.org', '/..', '/a/../b', '/%2e%2e', '/.env', '/file.dmg', '/x.pdf', '/x.zip/', '/a;b'].map((s) => 'https://example.org' + s),
  ]) assert.equal(previewURL(value), null, String(value));
});

function fixture(addresses = ['93.184.216.34'], persistent = false) {
  const state = { windows: [], lookups: [], loads: [] };
  const app = Object.assign(new EventEmitter(), {
    whenReady: async () => {},
    exit: (code) => { state.exit = code; },
    quit: () => { state.quit = true; },
  });
  const ses = Object.assign(new EventEmitter(), {
    isPersistent: () => persistent,
    resolveHost: async (name) => {
      state.lookups.push(name);
      return { endpoints: addresses.map((address) => ({ address })) };
    },
    setPermissionCheckHandler: (fn) => { state.check = fn; },
    setPermissionRequestHandler: (fn) => { state.request = fn; },
    webRequest: {
      onBeforeRequest: (fn) => { state.before = fn; },
      onHeadersReceived: (fn) => { state.headers = fn; },
    },
  });
  const session = {
    fromPartition(name, options) {
      assert.ok(name && !/^(persist|path):/.test(name));
      assert.equal(options.cache, false);
      return ses;
    },
  };
  class BrowserWindow {
    constructor(options) {
      state.windows.push(options);
      this.webContents = state.contents = new EventEmitter();
      this.webContents.setWindowOpenHandler = (fn) => { state.open = fn; };
    }
    async loadURL(url) {
      assert.ok(state.before && state.headers && state.open);
      state.loads.push(url);
    }
  }
  const Menu = { setApplicationMenu: (value) => assert.equal(value, null) };
  return { state, ses, electron: { app, Menu, BrowserWindow, session } };
}

test('the packaged CommonJS entry starts in the browser process after ready, with no command-line URL', async () => {
  const { state, electron } = fixture();
  const main = require.resolve('../tools/scalpel-window/site-preview/resources/app');
  const ready = Promise.withResolvers();
  electron.app.whenReady = () => ready.promise;
  const errors = [];
  vm.runInNewContext(fs.readFileSync(main, 'utf8'), {
    URL, module: { exports: {} },
    process: { type: 'browser', env: { SCALPEL_PREVIEW_URL: page }, stderr: { write: (s) => errors.push(s) } },
    require(name) {
      if (name === 'node:net') return require('node:net');
      assert.equal(name, 'electron');
      return electron;
    },
  });
  assert.deepEqual(state.lookups, []);
  ready.resolve();
  await new Promise(setImmediate);
  assert.deepEqual(errors, []);
  assert.deepEqual(state.loads, [page]);
});

test('invalid input, a persistent session and non-public DNS answers never start a window', async () => {
  for (const [url, addresses, persistent] of [
    [undefined], [page + '?private'], [page, [], true], [page, []], [page, ['invalid']],
    [page, ['127.0.0.1']], [page, ['169.254.169.254']], [page, ['::1']], [page, ['::ffff:127.0.0.1']],
    [page, ['fc00::1']], [page, ['2001:db8::1']], [page, ['93.184.216.34', '192.168.0.1']],
  ]) {
    const { state, electron } = fixture(addresses, persistent);
    await start(electron, { SCALPEL_PREVIEW_URL: url });
    assert.equal(state.exit, 2);
    if (url !== page || persistent) assert.deepEqual(state.lookups, []);
    assert.deepEqual(state.windows, []);
  }
});

test('one isolated window, no permissions, navigation, external opening or download', async () => {
  const { state, ses, electron } = fixture(['93.184.216.34', '2606:2800:220:1:248:1893:25c8:1946']);
  const env = { SCALPEL_PREVIEW_URL: page, UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden' };
  await start(electron, env);
  assert.deepEqual(env, {});
  assert.deepEqual(state.lookups, ['example.org']);
  assert.deepEqual(state.loads, [page]);
  assert.equal(state.windows.length, 1);
  const prefs = state.windows[0].webPreferences;
  assert.equal(prefs.session, ses);
  for (const key of ['sandbox', 'contextIsolation', 'webSecurity']) assert.equal(prefs[key], true);
  for (const key of ['nodeIntegration', 'webviewTag', 'devTools']) assert.equal(prefs[key], false);
  assert.equal(prefs.preload, undefined);
  assert.equal(state.check(), false);
  let allowed;
  state.request(null, 'camera', (grant) => { allowed = grant; });
  assert.equal(allowed, false);
  assert.equal(state.open().action, 'deny');
  for (const event of ['will-download', 'will-frame-navigate', 'will-navigate', 'will-redirect', 'will-attach-webview']) {
    let prevented = false;
    (event === 'will-download' ? ses : state.contents).emit(event, { preventDefault() { prevented = true; } }, 'https://other.org/');
    assert.ok(prevented, event);
  }
  electron.app.emit('window-all-closed');
  assert.equal(state.quit, true);
});

test('only the confirmed page and same-origin assets can load, attachments and non-HTML pages are refused', async () => {
  const { state, electron } = fixture();
  await start(electron, { SCALPEL_PREVIEW_URL: page });
  function canceled(handler, details) {
    const replies = [];
    handler(details, (reply) => replies.push(reply.cancel));
    assert.equal(replies.length, 1);
    return replies[0];
  }
  const blocked = (url, resourceType, method = 'GET') => canceled(state.before, { url, resourceType, method });
  assert.equal(blocked(page, 'mainFrame'), false);
  assert.equal(blocked(page, 'mainFrame', 'POST'), true);
  assert.equal(blocked('https://example.org/else', 'mainFrame'), true);
  for (const type of ['stylesheet', 'script', 'font', 'image']) {
    assert.equal(blocked('https://example.org/asset', type), false);
    for (const url of ['http://example.org/', 'https://example.org.evil.org/', 'https://example.org@evil.org/', 'file:///x']) {
      assert.equal(blocked(url, type), true);
    }
  }
  for (const type of ['subFrame', 'xhr', 'other', 'media']) assert.equal(blocked(page, type), true);
  const headers = (responseHeaders, resourceType = 'mainFrame') => canceled(state.headers, { responseHeaders, resourceType });
  assert.equal(headers({ 'Content-Type': ['text/html; charset=utf-8'] }), false);
  assert.equal(headers({ 'content-type': ['application/octet-stream'] }), true);
  assert.equal(headers({}), true);
  assert.equal(headers({ 'Content-Disposition': ['attachment; filename="asset"'] }, 'image'), true);
  assert.equal(headers({ 'Content-Type': ['text/css'] }, 'stylesheet'), false);
});

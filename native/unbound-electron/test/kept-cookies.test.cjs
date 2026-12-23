'use strict';
// The cookies a session keeps across a restart (lib/electron/cookies.cjs, `unbound-cookies.json`) go to the addresses they
// went to before it: a host's own to that host, one with a Domain to every host below it. Those with a Domain went to none
// after a restart: a user signed in by one was signed out each time the app was opened.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { CookieStore } = require('../lib/electron/cookies.cjs');

test('a cookie with a Domain is sent after a restart as before it', () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-cookies-'));
  const file = path.join(folder, 'unbound-cookies.json');
  try {
    let store = new CookieStore(file);
    const url = 'https://www.example.com/';
    store.setFromHeader(url, 'session=1; Domain=example.com; Path=/; Max-Age=3600');
    store.setFromHeader(url, 'host=1; Path=/; Max-Age=3600');
    store.setFromHeader(url, 'gone=1; Domain=example.com; Path=/');
    const sent = () => ['https://www.example.com/', 'https://api.example.com/a', 'https://example.com/', 'https://example.org/'].map((u) => store.header(u));
    assert.deepEqual(sent(), ['session=1; host=1; gone=1', 'session=1; gone=1', 'session=1; gone=1', '']);
    // Twice, each store writing what it read.
    for (let i = 0; i < 2; i++) {
      store._saveNow(file);
      store = new CookieStore(file);
      assert.deepEqual(sent(), ['session=1; host=1', 'session=1', 'session=1', '']);
      assert.deepEqual(store._all().map((c) => c.domain), ['example.com', 'www.example.com']);
    }
    // A file of before: the cookie read back with its dot, then set again by its site beside it.
    const kept = JSON.parse(fs.readFileSync(file, 'utf8'));
    fs.writeFileSync(file, JSON.stringify([{ ...kept[0], domain: '..example.com', value: 'old' }, kept[1], { ...kept[0], value: 'new' }]));
    store = new CookieStore(file);
    assert.deepEqual(sent(), ['host=1; session=new', 'session=new', 'session=new', '']);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

'use strict';
// What a site may do to the cookies of another, or of itself over an insecure address (lib/electron/cookies.cjs), as
// Chromium's store has it: RFC 6265bis's name prefixes, a Secure cookie an http answer does not replace, a store one site
// cannot empty of the others'; and the file of a persistent session, its user's alone to read.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { CookieStore } = require('../lib/electron/cookies.cjs');

test('a cookie named __Secure- or __Host- is what its name says, or is refused', async () => {
  const store = new CookieStore();
  const kept = (url, line) => store.setFromHeader(url, line);
  assert.equal(kept('https://evil.example.com/', '__Host-sid=planted; Domain=example.com; Secure; Path=/'), false, 'a Domain');
  assert.equal(kept('https://example.com/', '__Host-sid=1; Secure; Path=/a'), false, 'another Path');
  assert.equal(kept('https://example.com/', '__Host-sid=1; Secure'), false, 'no Path');
  assert.equal(kept('https://example.com/', '__Host-sid=1; Path=/'), false, 'not Secure');
  assert.equal(kept('http://example.com/', '__Secure-sid=1; Path=/'), false, 'http');
  assert.equal(kept('https://example.com/', '__secure-sid=1; Path=/'), false, 'in other letters');
  assert.equal(kept('https://example.com/', '=__Host-sid=1; Path=/'), false, 'without a name');
  assert.equal(store.header('https://example.com/'), '');
  assert.equal(kept('https://example.com/', '__Host-sid=1; Secure; Path=/'), true);
  assert.equal(kept('https://www.example.com/', '__Secure-id=2; Secure; Domain=example.com'), true);
  assert.equal(store.header('https://example.com/'), '__Host-sid=1; __Secure-id=2');
  await assert.rejects(store.set({ url: 'https://a.example.com/', name: '__Host-sid', value: 'x', domain: 'example.com', path: '/', secure: true }));
  await store.set({ url: 'https://a.example.com/', name: '__Host-sid', value: 'x', path: '/', secure: true });
});

test('an insecure address does not replace a Secure cookie, nor hide it', () => {
  const store = new CookieStore();
  store.setFromHeader('https://shop.example.com/', 'sid=real; Secure; HttpOnly; Path=/');
  assert.equal(store.setFromHeader('http://shop.example.com/', 'sid=planted; Path=/'), false);
  assert.equal(store.setFromHeader('http://example.com/', 'sid=planted; Domain=example.com; Path=/'), false, 'from above');
  assert.equal(store.setFromHeader('http://shop.example.com/', 'sid=planted; Path=/account'), false, 'a longer path, sent first');
  assert.equal(store.header('https://shop.example.com/account'), 'sid=real');
  assert.equal(store.setFromHeader('http://shop.example.com/', 'other=1; Path=/'), true);
  assert.equal(store.setFromHeader('https://shop.example.com/', 'sid=new; Path=/'), true, 'the site itself, over https');
});

test('a site that sets cookies without end loses its own, not those of the others', () => {
  const store = new CookieStore();
  const sites = [...Array(60).keys()].map((i) => `https://site${i}.com/`);
  for (const url of sites) store.setFromHeader(url, 'login=1; Secure; Max-Age=100000');
  const lost = [];
  store.on('changed', (_e, cookie, cause) => cause === 'evicted' && lost.push(cookie.domain));
  store.setFromHeader('https://evil.com/', 'first=1; Secure');
  for (let i = 0; i < 400; i++) store.setFromHeader(`https://www${i % 7}.evil.com/`, `c${i}=x`, { http: false });
  const own = store._all().filter((c) => c.domain.endsWith('evil.com')).length;
  assert.ok(own <= 180 && own >= 150, `${own} of one site`);
  assert.equal(store.header('https://evil.com/'), 'first=1', 'those that are not Secure go first');
  // With as many sites as it likes: those that have the most lose theirs.
  for (let s = 0; s < 25; s++) for (let i = 0; i < 180; i++) store.setFromHeader(`https://evil${s}.com/`, `c${i}=x`);
  assert.ok(store._all().length <= 3000);
  assert.deepEqual(sites.filter((url) => store.header(url) !== 'login=1'), []);
  assert.ok(lost.every((domain) => /evil\d*\.com$/.test(domain)));
});

test('a cookie has the length a browser keeps', () => {
  const store = new CookieStore();
  assert.equal(store.setFromHeader('https://a.com/', `a=${'x'.repeat(4095)}`), true);
  assert.equal(store.setFromHeader('https://a.com/', `b=${'x'.repeat(4096)}`), false);
});

test('the file of the cookies is its user\'s alone', { skip: process.platform === 'win32' }, () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-cookies-'));
  const file = path.join(folder, 'profile', 'unbound-cookies.json');
  try {
    const store = new CookieStore(file);
    store.setFromHeader('https://a.com/', 'token=1; Max-Age=3600');
    store.flushStore();
    assert.equal(fs.statSync(file).mode & 0o777, 0o600);
    assert.equal(fs.statSync(path.dirname(file)).mode & 0o777, 0o700);
    // One written by an older version, that everyone could read.
    fs.chmodSync(file, 0o644);
    store.setFromHeader('https://a.com/', 'token=2; Max-Age=3600');
    store.flushStore();
    assert.equal(fs.statSync(file).mode & 0o777, 0o600);
    assert.deepEqual(fs.readdirSync(path.dirname(file)), ['unbound-cookies.json']);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

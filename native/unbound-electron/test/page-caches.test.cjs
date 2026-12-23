'use strict';
// What a page leaves in the caches all pages share (the code of its scripts, their text, its fonts decoded): by what
// each file's own answer says of storing it, and nothing for a session that keeps nothing (lib/electron/protocol.cjs's
// `_keeps`, lilyframe-compiler's keep.rs).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { built, appReport, probe, noPageHosts } = require('./helpers.cjs');

const FONT = path.join(__dirname, '../../lilyframe-compiler/tests/data/inter-opsz-latin.woff2');

test("a private page, and an answer's that says no-store, leave nothing in the shared caches", { skip: !built && 'FrogLight is not built' }, async () => {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-page-caches-'));
  try {
    const r = await appReport('page-caches', 'page-caches', { PAGE_CACHES_PROFILE: profile, PAGE_CACHES_FONT: FONT, LILYFRAME_CACHE: path.join(profile, 'caches') }, 200000);
    assert.equal(r.error, undefined, r.error);
    const ran = (n) => [n, true, true];
    // (A big script's text is mapped from a file on Unix alone: code_cache.rs's `mapped_source`.)
    const text = process.platform === 'win32' ? 0 : 1;
    const nothing = { js: 0, texts: 0, fonts: 0, touched: 0 };
    assert.deepEqual([r.kept.ran, r.kept.js, r.kept.texts], [ran(1), 1, text], 'an ordinary page: its script kept');
    assert.ok(r.kept.fonts >= 1, 'and its font');
    assert.deepEqual([r.again.ran, r.again.js, r.again.texts, r.again.fonts], [ran(1), 0, 0, 0], 'and read back');
    assert.ok(r.again.touched >= 2 + text, `${r.again.touched} files used again`);
    // Another site has its own, and so has an iframe of the first one in it: neither is found there already.
    for (const what of ['other', 'around']) {
      const [first, again] = r[what];
      assert.deepEqual([first.ran, first.js, first.texts, first.fonts >= 1, first.touched], [ran(1), 1, text, true, 0], `${what}: its own`);
      assert.deepEqual([again.js, again.texts, again.fonts, again.touched >= 2 + text], [0, 0, 0, true], `${what}: and read back`);
    }
    assert.deepEqual(r.noStore, { ran: ran(1), ...nothing }, 'a script and a font sent no-store');
    // (Its page's inline script is no answer of its own; its script and its font are.)
    assert.deepEqual([r.ofNoStorePage.ran, r.ofNoStorePage.js, r.ofNoStorePage.texts], [ran(2), 1, text], 'a page sent no-store');
    assert.ok(r.ofNoStorePage.fonts >= 1);
    // (A font in a data: URL as the file that holds it, its sheet or its page.)
    for (const name of ['data', 'dataown']) {
      const [first, again] = r[name];
      assert.ok(first.fonts >= 1, `${name}: kept`);
      // (One process shows both pages where a view has no page host of its own: it still has the font, and reads no file.)
      assert.deepEqual([again.fonts, noPageHosts ? true : again.touched >= 1], [0, true], `${name}: and read back`);
    }
    for (const name of ['datasecret', 'dataownsecret']) for (const load of r[name]) assert.deepEqual(load, { ran: ran(1), ...nothing }, name);
    assert.deepEqual(r.memory, { ran: ran(1), ...nothing }, 'a session in memory');
    assert.deepEqual(r.private, { ran: ran(1), ...nothing }, 'a session told to keep no answer');
    assert.deepEqual(r.privateAgain, { ran: ran(1), ...nothing }, 'what is in the caches is not read there either');
  } finally {
    fs.rmSync(profile, { recursive: true, force: true });
  }
});

test('a session says whether its pages may use the caches', () => {
  const out = probe(`
    const { session } = require('electron');
    const of = (partition, tell = () => {}) => { const s = session.fromPartition(partition); tell(s); return s._keeps; };
    return [
      session.defaultSession._keeps, of('persist:a'), of('memory'),
      of('persist:b', (s) => s.setHttpCache(null)), of('persist:c', (s) => { s.setHttpCache(null); s.setHttpCache({}); }),
      of('persist:d', (s) => s.setRestFiles(false)), of('memory2', (s) => s.setRestFiles(true)),
    ];`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, [true, true, false, false, true, false, false]);
});

test('the entries of the caches are named by the site, an iframe of another by both', () => {
  const { cacheSite } = require('../lib/electron/protocol.cjs');
  const a = cacheSite('https://www.a.co.uk/page');
  assert.match(a, /^[0-9a-f]{32}$/);
  assert.equal(cacheSite('https://a.co.uk/other?x#y'), a, 'one registrable domain');
  assert.equal(cacheSite('https://a.co.uk/', 'https://cdn.a.co.uk/frame'), a, 'its own iframe');
  const all = [a, cacheSite('http://a.co.uk/'), cacheSite('https://b.co.uk/'), cacheSite('https://a.co.uk/', 'https://b.co.uk/'), cacheSite('https://b.co.uk/', 'https://a.co.uk/')];
  assert.equal(new Set(all).size, all.length);
});

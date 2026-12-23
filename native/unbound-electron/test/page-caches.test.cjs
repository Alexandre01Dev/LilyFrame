'use strict';
// What a page leaves in the caches all pages share (the code of its scripts, their text, its fonts decoded): by what
// each file's own answer says of storing it, and nothing for a session that keeps nothing (lib/electron/protocol.cjs's
// `_keeps`, lilyframe-compiler's keep.rs).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { built, appReport, probe } = require('./helpers.cjs');

const FONT = path.join(__dirname, '../../lilyframe-compiler/tests/data/inter-opsz-latin.woff2');

test("a private page, and an answer's that says no-store, leave nothing in the shared caches", { skip: !built && 'FrogLight is not built' }, async () => {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-page-caches-'));
  try {
    const r = await appReport('page-caches', 'page-caches', { PAGE_CACHES_PROFILE: profile, PAGE_CACHES_FONT: FONT, LILYFRAME_CACHE: path.join(profile, 'caches') }, 200000);
    assert.equal(r.error, undefined, r.error);
    const ran = (n) => [n, true, true];
    const nothing = { js: 0, texts: 0, fonts: 0, touched: 0 };
    assert.deepEqual([r.kept.ran, r.kept.js, r.kept.texts], [ran(1), 1, 1], 'an ordinary page: its script kept');
    assert.ok(r.kept.fonts >= 1, 'and its font');
    assert.deepEqual([r.again.ran, r.again.js, r.again.texts, r.again.fonts], [ran(1), 0, 0, 0], 'and read back');
    assert.ok(r.again.touched >= 3, `${r.again.touched} files used again`);
    assert.deepEqual(r.noStore, { ran: ran(1), ...nothing }, 'a script and a font sent no-store');
    // (Its page's inline script is no answer of its own; its script and its font are.)
    assert.deepEqual([r.ofNoStorePage.ran, r.ofNoStorePage.js, r.ofNoStorePage.texts], [ran(2), 1, 1], 'a page sent no-store');
    assert.ok(r.ofNoStorePage.fonts >= 1);
    // (A font in a data: URL as the file that holds it, its sheet or its page.)
    for (const name of ['data', 'dataown']) {
      const [first, again] = r[name];
      assert.ok(first.fonts >= 1, `${name}: kept`);
      assert.deepEqual([again.fonts, again.touched >= 1], [0, true], `${name}: and read back`);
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

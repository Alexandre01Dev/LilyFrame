'use strict';
// A page of an application's own scheme reads of another origin what that origin lets it, as Electron holds it to CORS, its origin `app://host`
// for a standard scheme and `null` for any other; a file reads all, as does a window without web security (test/fixtures/own-scheme-cors).
// expected.json: what each was given under Electron 44.10.2.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
const EXPECTED = require('./fixtures/own-scheme-cors/expected.json');

test('an application\'s own pages read of another origin what they read under Electron', { skip: built ? false : 'FrogLight, the engine or the JS bridge not built', timeout: 120000 }, async () => {
  const report = await appReport('own-scheme-cors', 'OWN', {}, 110000);
  assert.equal(report.error, undefined);
  // (Which request says where it comes from, the order of its pictures apart: no Origin where Electron's says `file://`.)
  const sorted = (seen) => seen.map((s) => s.replace(' file://', ' -')).sort();
  for (const [kind, { read, seen }] of Object.entries(EXPECTED)) {
    assert.deepEqual(report[kind].read, read, kind);
    if (!kind.includes('webSecurity')) assert.deepEqual(sorted(report[kind].seen), sorted(seen), kind);
  }
});

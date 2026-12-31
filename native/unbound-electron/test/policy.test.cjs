'use strict';
// What a page's Content-Security-Policy refuses of its requests, beside what Chromium 152 reports of the same page
// (fixtures/policy/site.cjs): as the main process's trace tells it, then by what no server was asked for. The matcher's own
// table is csp.test.cjs's.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
const { FOR, policiesOf, refusal } = require('../lib/electron/csp.cjs');
const CHROMIUM = require('./fixtures/policy/chromium.json');

/** Asked by the bridge's own network (net/mod.rs: another site's answer, without credentials), which the main process never
 *  sees: a policy's connect-src is to be judged there too. */
const THE_BRIDGES = ['connect-src 24', 'connect-src 26'];

test('each request is judged by the directive of what it is for, at every address it is sent on to', { skip: !built && 'FrogLight, the engine or the JS bridge is not built' }, async () => {
  const found = await appReport('policy', 'POLICY', { UNBOUND_ELECTRON_TRACE_POLICY: '1' }, 160000);
  for (const [name, told] of Object.entries(CHROMIUM)) {
    assert.deepEqual(found[name].missing, [], `${name}: every file is asked for`);
    assert.deepEqual(found[name].told, told.filter((what) => !THE_BRIDGES.includes(what)), name);
  }
});

test('a request its page\'s policy refuses is not made, and every other one is', { skip: !built && 'FrogLight, the engine or the JS bridge is not built' }, async () => {
  const found = await appReport('policy', 'POLICY', { UNBOUND_ELECTRON_TRACE_POLICY: '0' }, 160000);
  for (const [name, told] of Object.entries(CHROMIUM)) {
    const refused = told.filter((what) => !THE_BRIDGES.includes(what)).map((what) => what.split(' ')[1]);
    // (An iframe's address of another site is not told: 29, and 30 sent on there.)
    const files = [...new Set(refused.flatMap((n) => (n === 'elsewhere' ? ['29', '30'] : [n])))];
    assert.deepEqual(found[name].missing.sort(), files.sort(), name);
    assert.equal(found[name].told.length > 0, files.length > 0, `${name}: its console says so`);
  }
});

test('what an address alone does not settle is left to the page', () => {
  const judged = (header, what = 'script') => refusal(policiesOf(header), FOR[what], 'http://b.test/a.js', 'http://a.test/', false, true)?.name;
  assert.equal(judged("script-src 'self'"), 'script-src');
  for (const more of ["'nonce-x'", "'sha256-x'", "'strict-dynamic'"]) assert.equal(judged(`script-src 'self' ${more}`), undefined, more);
  assert.equal(judged("script-src 'nonce-x', script-src 'self'"), 'script-src', 'another policy settles it');
  assert.equal(judged("img-src 'nonce-x'", 'image'), 'img-src', 'a picture has no nonce');
});

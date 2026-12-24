'use strict';
// What a page's Content-Security-Policy would refuse of its requests, as the main process's trace tells it, beside what
// Chromium 152 reports of the same page (fixtures/policy/site.cjs). The matcher's own table is csp.test.cjs's.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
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

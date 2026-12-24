'use strict';
// What a Content-Security-Policy lets a document ask for, as Chromium 152 has it (chrome-headless-shell 152.0.7977.30, every
// name led to servers of this machine, a throwaway profile). fixtures/csp/chromium.json: each list of sources against each
// address, 0 where the page was told of a violation (`securitypolicyviolation`), by the page's process (`connect-src`: fetch and WebSocket from http://page.test) and by
// the browser's own (`frame-src`: an iframe's `src`; `form-action`: a form sent), whose matcher is stricter; `selves`: the
// first word is the origin that asks; `read`: how a header is read. An address `a/to?b` is sent on from a to b. The page's
// text will be judged by the same table.
const test = require('node:test');
const assert = require('node:assert/strict');
const { policiesOf, refusal } = require('../lib/electron/csp.cjs');
const CHROMIUM = require('./fixtures/csp/chromium.json');

/** Whether `header` lets the page at `self` go to `url`, and on to where that sends it. */
function goes(header, name, url, self = 'http://page.test') {
  const policies = policiesOf(header), page = `${self}/dir/page`;
  const [first, then] = url === 'blob:' ? [`blob:${self}/x`] : url.split('/to?');
  return !refusal(policies, name, then ? `${first}/to` : first, page) && !(then && refusal(policies, name, then, page, true));
}

/** The rows of `table` that do not answer as Chromium did: `asked(key)` the header, the directive and the origin. */
function wrong(table, asked) {
  const found = [];
  for (const [key, bits] of Object.entries(table)) {
    const [header, name, self] = asked(key);
    CHROMIUM.urls.forEach((url, i) => {
      if (bits[i] !== '-' && goes(header, name, url, self) !== (bits[i] === '1')) found.push(`${name} ${key} | ${url}: Chromium ${bits[i]}`);
    });
  }
  return found;
}

for (const name of ['connect-src', 'frame-src', 'form-action']) {
  test(`${name}: each source lets through what it does in Chromium 152`, () => {
    assert.deepEqual(wrong(CHROMIUM[name], (list) => [`${name} ${list}`, name]), []);
  });
}

test('a source is read by the origin of the page that asks', () => {
  assert.deepEqual(wrong(CHROMIUM.selves, (key) => [`connect-src ${key.slice(key.indexOf(' ') + 1)}`, 'connect-src', key.split(' ')[0]]), []);
});

test('a header is read as Chromium 152 reads it', () => {
  const lines = (key) => CHROMIUM.headers[key];
  // (`null` first: a policy that only reports. It refuses nothing, and tells of what another would refuse.)
  assert.deepEqual(wrong(CHROMIUM.read, (key) => [lines(key).filter((line) => line !== null).join(', '), 'connect-src']), []);
});

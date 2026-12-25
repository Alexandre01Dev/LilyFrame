'use strict';
// An iframe's page compiled again goes on asking as itself: before, another site's iframe and a sandboxed srcdoc then asked
// as the window's page, and read its site with its user's cookies.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');

const skip = !built && 'FrogLight is not built';

for (const by of ['around', 'itself']) {
  test(`an iframe whose page is compiled again (by ${by}) asks as itself, not as the window’s page`, { skip }, async () => {
    const { said, asked } = await appReport('frame-again', 'AGAIN', { AGAIN: by });
    assert.deepEqual([...said].sort(), ['other again: refused', 'other at first: refused', 'sandboxed again: refused', 'sandboxed at first: refused']);
    const each = (when) => [`${when}: origin localhost, cookie undefined`, `${when}: origin null, cookie undefined`];
    assert.deepEqual([...asked].sort(), [...each('again'), ...each('at first')]);
  });
}

// The iframe's world was freed inside the call: V8 ended the window's process.
test('a page that takes an iframe out and is compiled again in one call of a script goes on', { skip }, async () => {
  assert.deepEqual(await appReport('frame-gone', 'GONE', {}), ['the iframe runs', 'in the call', 'after it']);
});

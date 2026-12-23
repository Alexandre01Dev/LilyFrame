'use strict';
// An iframe's page compiled again goes on asking as itself: before, another site's iframe and a sandboxed srcdoc then asked
// as the window's page, and read its site with its user's cookies.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');

test('an iframe whose page is compiled again asks as itself, not as the window’s page', { skip: !built && 'FrogLight is not built' }, async () => {
  const { said, asked } = await appReport('frame-again', 'AGAIN', {});
  assert.deepEqual([...said].sort(), ['other again: refused', 'other at first: refused', 'sandboxed again: refused', 'sandboxed at first: refused']);
  const each = (when) => [`${when}: origin localhost, cookie undefined`, `${when}: origin null, cookie undefined`];
  assert.deepEqual([...asked].sort(), [...each('again'), ...each('at first')]);
});

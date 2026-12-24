'use strict';
// What is pressed is `:active` for a page's scripts as for its style sheets. Nothing was: `matches(':active')` said no in
// the press's own events.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps.
const chromium = require('./fixtures/pressed/chromium.json');

const skip = !built && 'FrogLight is not built';

test('what a press holds is :active for scripts, as in Chromium', { skip }, async () => {
  assert.deepEqual(await appReport('pressed', 'PRESSED', {}), chromium);
});

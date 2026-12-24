'use strict';
// What an element is told of an answer in error: `load` or `error`, once, and before the window's `load`. (A style sheet that
// nobody answered, or another site's 404, was told `load`; a picture that came with a 404 was not shown.)
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
// Chromium 152's own answers to the same page.
const chromium = require('./fixtures/answers-in-error/chromium.json');

test('an element is told load or error by the answer it gets, as in Chromium', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 60000 }, async () => {
  assert.deepEqual(await appReport('answers-in-error', 'ANSWERS'), chromium);
});

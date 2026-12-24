'use strict';
// The focus among a page and the pages of its iframes: Tab goes into an iframe's page and out of it, one in another, one
// with nothing to stop at, one without scripts; a press and a script's focus() too; the windows hear `focus` and `blur`.
// Tab stopped at the iframe and went no further, and no window heard of anything.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps (macOS).
const chromium = require('./fixtures/focus-frames/chromium.json');

const skip = (!built && 'FrogLight is not built') || (process.platform !== 'darwin' && 'the answers are those of macOS');

test('the focus goes into the pages of iframes and out of them as in Chromium', { skip }, async () => {
  assert.deepEqual(await appReport('focus-frames', 'FOCUS', {}, 110000), chromium);
});

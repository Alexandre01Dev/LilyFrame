'use strict';
// What takes the focus is brought in view: by a script, Tab, a label, a dialog or a popover, and what is typed. Nothing
// scrolled: Tab went on under the window's edge, and what was typed next with it (25 of 115 answers alike before, all now,
// both engines).
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps (macOS, a screen of 2: a scroll rests on its whole pixels).
const chromium = require('./fixtures/focus-scroll/chromium.json');

const skip = (!built && 'FrogLight is not built') || (process.platform !== 'darwin' && 'the answers are those of macOS');

test('what takes the focus is brought in view, as in Chromium', { skip, timeout: 120000 }, async () => {
  assert.deepEqual(await appReport('focus-scroll', 'SCROLLED', {}, 110000), chromium);
});

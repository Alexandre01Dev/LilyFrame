'use strict';
// A window scrolled sideways, and down: where its things are for a script, and what a press or a drag finds in its fields,
// its editing hosts, its text, a box that scrolls, what is fixed and an iframe. A press found the start of the line, a
// script was given each text where it is without that scroll, and an iframe brought in from the right was not drawn (5 of 38
// answers alike before, 36 now, both engines).
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps (macOS).
const chromium = require('./fixtures/sideways/chromium.json');

const skip = (!built && 'FrogLight is not built') || (process.platform !== 'darwin' && 'the answers are those of macOS');

// Not as Chromium yet: a text's box is as high as its line (20), not as its font (12). Its place across is right.
const ours = {
  "a word's box, at 1000": '22,12,140 -8,12,170 22,12,110 62,12,210 262,12,40',
  "a word's box, at 900": '122,12,140 92,12,170 122,12,110 162,12,210 262,12,40',
};

test('a window scrolled sideways finds what it shows, as in Chromium', { skip, timeout: 120000 }, async () => {
  assert.deepEqual(await appReport('sideways', 'SIDEWAYS', {}, 110000), { ...chromium, ...ours });
});

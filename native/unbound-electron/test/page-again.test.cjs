'use strict';
// What a page keeps when it is compiled again whole: all that the user is in the middle of, and its screen's pixel ratio.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps.
const chromium = require('./fixtures/page-again/chromium.json');

const skip = !built && 'FrogLight is not built';

// (`sendInputEvent` moves the pointer to where it lets a button go, wherever it was: one mousemove more, compiled again or not.)
const heard = 'mousemove -60 mousemove -60 mouseup -60';
const ours = Object.fromEntries(['compiled again', 'changed in place'].map((how) => `dragged in an iframe, the page ${how}`).map((step) => [step, { ...chromium[step], heard }]));

test('a page compiled again keeps what the user typed, scrolled, selected, holds and drags', { skip }, async () => {
  assert.deepEqual(await appReport('page-again', 'AGAIN', {}), { ...chromium, ...ours });
});

// At 1 until its next frame, its scripts heard of another screen, twice, and loaded the pictures of one.
test('a page compiled again and an iframe have the screen’s pixel ratio at once', { skip }, async () => {
  const { own, inner } = await appReport('again-ratio', 'RATIO', {});
  assert.deepEqual(own, { first: own.first, said: [], resizes: 0, changes: 0 });
  assert.deepEqual(inner, own);
});

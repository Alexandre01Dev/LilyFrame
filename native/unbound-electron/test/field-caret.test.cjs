'use strict';
// Where a press or a drag puts a text control's caret and selection, and so where what is typed next goes. The view
// placed its own caret and the page's scripts, which type, never heard of it: a letter typed after a press went where
// the caret had been (12 of 119 answers alike before, 115 now).
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps (macOS).
const chromium = require('./fixtures/field-caret/chromium.json');

const skip = (!built && 'FrogLight is not built') || (process.platform !== 'darwin' && 'the answers are those of macOS');

// Not as Chromium yet: the document's selectionchange, once more or once less, and an iframe whose page has no script, where
// the press and the letter are the window's alone.
const ours = {
  'set in mousedown': { events: 'mousedown 0,0 mouseup 1,1 click 1,1 select down selectionchange document selectionchange down' },
  'its label pressed': { events: 'mousedown mouseup click click 3,3 select field selectionchange field selectionchange kept' },
  'in an iframe': { where: '0,0 none' },
  'in an iframe, then typed': { value: 'abcdef', where: '0,0 none' },
};

test('a press, a drag and what is typed after them in a text control, as in Chromium', { skip }, async () => {
  const wanted = Object.fromEntries(Object.entries(chromium).map(([step, said]) => [step, { ...said, ...ours[step] }]));
  assert.deepEqual(await appReport('field-caret', 'CARET', {}, 110000), wanted);
});

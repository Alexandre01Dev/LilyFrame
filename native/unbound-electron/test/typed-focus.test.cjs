'use strict';
// What has the focus, and which control gets what is typed, however the focus moved: by Tab, a script, a press, a label,
// or taken from a field removed, disabled or hidden. After Tab in a text field the letters went on into the field left,
// under the focus drawn on the next one: a password in clear in the name's (37 of 188 answers alike before, 174 now, both
// engines).
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps (macOS).
const chromium = require('./fixtures/typed-focus/chromium.json');

const skip = (!built && 'FrogLight is not built') || (process.platform !== 'darwin' && 'the answers are those of macOS');

// Not as Chromium yet, as it is here: which field has the letters is the same in all but the four steps marked.
const ours = {
  // A number's and a check box's selection, which has none there (`selectionStart` is null).
  number: { active: 'number 0,2' },
  'back to number': { active: 'number 0,2' },
  tick: { active: 'tick 0,0' },
  'tick, typed': { active: 'tick 0,0' },
  'back to tick': { active: 'tick 0,0' },
  'back to tick, typed': { active: 'tick 0,0' },
  // An iframe hears of the focus itself, where Chromium has the windows alone hear of it.
  'back from it': { events: 'change made, blur made (inner), focusout made (inner), focus inner (made), focusin inner (made)' },
  'focus()': { events: 'blur inner (name), focusout inner (name), focus name (inner), focusin name (inner)' },
  // Tab goes neither into an iframe's page nor out of it: between its fields alone (the letters: these four).
  'in an iframe': { inside: 'one | one | two | focus one', events: 'focus inner (none), focusin inner (none)' },
  'in an iframe, typed': { inside: 'one | oneE | two | ' },
  'Tab in an iframe': { inside: 'two | oneE | two | change one, blur one, focus two', active: 'inner', events: '' },
  'Tab in an iframe, typed': { inside: 'two | oneE | F | ', active: 'inner', typed: '' },
  'back in an iframe, typed': { inside: 'one | G | F | change two, blur two, focus one', events: '' },
  'focus() around the iframe, typed': { inside: 'one | G | F | ', events: 'blur inner (name), focusout inner (name), focus name (inner), focusin name (inner)' },
};

test('what is typed goes to what has the focus, as in Chromium', { skip }, async () => {
  const wanted = Object.fromEntries(Object.entries(chromium).map(([step, said]) => [step, { ...said, ...ours[step] }]));
  assert.deepEqual(await appReport('typed-focus', 'TYPED', {}, 110000), wanted);
});

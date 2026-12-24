'use strict';
// What has the focus, and which control gets what is typed, however the focus moved: by Tab, a script, a press, a label,
// or taken from a field removed, disabled or hidden. After Tab in a text field the letters went on into the field left,
// under the focus drawn on the next one: a password in clear in the name's (37 of 188 answers alike before, 180 then, all
// since the focus goes into an iframe's page and out of it, both engines).
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same steps (macOS).
const chromium = require('./fixtures/typed-focus/chromium.json');

const skip = (!built && 'FrogLight is not built') || (process.platform !== 'darwin' && 'the answers are those of macOS');

test('what is typed goes to what has the focus, as in Chromium', { skip }, async () => {
  assert.deepEqual(await appReport('typed-focus', 'TYPED', {}, 110000), chromium);
});

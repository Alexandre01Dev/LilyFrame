'use strict';
// webContents.sendInputEvent to a WebContentsView's contents, in a real FrogLight window (test/fixtures/view-input): its
// page hears it at its own point, though another view covers it, and that one hears nothing. A page drawn in its window
// (Windows, Linux) heard nothing at all.
// Skipped when FrogLight, the engine or the JS bridge is not built.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');

test('an input sent to a view’s contents is heard by its page', { skip: !built && 'FrogLight is not built' }, async () => {
  const { under, over } = await appReport('view-input', 'VIEWINPUT');
  const of = (type) => under.heard.filter((e) => e[0] === type);
  assert.deepEqual(of('mousedown').map((e) => e.slice(1)), [['press', '60,50', true], ['field', '60,100', true]]);
  assert.deepEqual(of('click').map((e) => e.slice(1, 3)), [['press', '60,50'], ['field', '60,100']]);
  assert.deepEqual([...of('keydown'), ...of('keyup')].map((e) => e.slice(1, 3)), [['field', 'a'], ['field', 'a']]);
  assert.equal(under.value, 'a');
  assert.equal(of('wheel').length, 1);
  assert.ok(under.scrolled > 50, `scrolled by ${under.scrolled}`);
  assert.deepEqual([over.heard, over.value, over.scrolled], [[], '', 0], 'the view over it hears nothing');
});

'use strict';
// webContents.setZoomFactor of a WebContentsView's contents, in a real FrogLight window (test/fixtures/view-zoom): its page
// is laid out for its view's size over the zoom, as a browser's tab. One drawn in its window (Windows, Linux) was not.
// Skipped when FrogLight, the engine or the JS bridge is not built.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');

test('a view’s page is zoomed', { skip: !built && 'FrogLight is not built' }, async () => {
  const { before, zoomed, again, back, opened } = await appReport('view-zoom', 'VIEWZOOM');
  const ratio = before.ratio;
  assert.deepEqual([before.size, before.weight, before.factor], [[420, 300], '400', 1]);
  for (const page of [zoomed, again]) {
    assert.deepEqual([page.ratio, page.size, page.weight, page.color], [ratio * 1.5, [280, 200], '700', 'rgb(255, 0, 0)']);
    assert.ok(Math.abs(page.factor - 1.5) < 1e-9);
    assert.equal(page.left, 40, 'its layout is in its own pixels');
    // (A border of a pixel is of whole pixels of the screen.)
    assert.ok(Math.abs(parseFloat(page.border) * page.ratio - Math.floor(page.ratio)) < 1e-3, page.border);
  }
  assert.deepEqual(zoomed.heard, [['press', 80, 80]], 'a press is heard where the page has it');
  assert.deepEqual(back, before);
  assert.deepEqual([opened.ratio, opened.size], [ratio * 2, [210, 150]]);
});

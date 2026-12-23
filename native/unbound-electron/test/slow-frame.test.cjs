'use strict';
// A page from the web shown and run while its iframes' documents are on their way, as Chromium shows it
// (test/fixtures/slow-frame: each document comes 1200 ms after it is asked for). Checked:
// - the page is drawn, its scripts run, before any of the documents was answered. Before, the page's first layout waited
//   for each of them, one after the other: an advertisement's kept Le Monde's front page from the screen for 230 ms;
// - the page has finished loading (`did-finish-load`) only once its iframes have, as in Chromium;
// - a message posted to a frame before its document came is given to it when it is of the origin the message is for,
//   and never to another origin its address sent it on to (HTML's postMessage);
// - an iframe taken out of the page before its document came leaves no frame behind in the main process.
// It runs in a window and in a WebContentsView. It is skipped when FrogLight, the engine or the JS bridge is not built.
// Only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

function assertSlowFrame(report) {
  const { seen, happened, frames } = report;
  assert.equal(seen.error, undefined, seen.error);
  assert.equal(seen.timedOut, undefined, JSON.stringify(report));
  assert.equal(happened[0], 'drawn', JSON.stringify(happened));
  assert.equal(happened.filter((h) => h.endsWith('answered')).length, 3, JSON.stringify(happened));
  assert.equal(happened.filter((h) => h === 'frame loaded').length, 2, JSON.stringify(happened));
  assert.equal(happened.filter((h) => h === 'finished').length, 1, JSON.stringify(happened));
  assert.ok(happened.indexOf('finished') > happened.lastIndexOf('frame loaded'), JSON.stringify(happened));
  assert.deepEqual(seen.heard.sort(), [
    ['moved', 'THIRD', 'for any origin'],
    ['slow', 'OTHER', 'for the other origin'],
  ]);
  assert.deepEqual(frames.sort(), ['OTHER/slow.html', 'PAGE/index.html', 'THIRD/end.html']);
}

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test("a window's page from the web is shown and runs while its iframes' documents are on their way", { skip, timeout: 90000 }, async () => {
  assertSlowFrame(await appReport('slow-frame', 'SLOW_FRAME', {}));
});

test("a WebContentsView's page from the web is shown and runs while its iframes' documents are on their way", { skip, timeout: 90000 }, async () => {
  assertSlowFrame(await appReport('slow-frame', 'SLOW_FRAME', { REMOTE_PAGE_VIEW: '1' }));
});

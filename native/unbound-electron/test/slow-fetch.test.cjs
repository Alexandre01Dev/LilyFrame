'use strict';
// A page from the web, and an iframe of another origin in it, run while their requests are under way, as Chromium's
// renderer runs while its network service answers (test/fixtures/slow-fetch: each answer comes 800 ms after its
// request). Each realm asks for a fetch, an asynchronous XMLHttpRequest and an img of the other origin at once, a timer
// of 20 ms running meanwhile. Checked: everything comes, at the same time rather than one after the other, and the
// timer never waits for an answer. Before, each request of the web that the main process answers (a page from the web
// and its frames: its own origin's, and all of an iframe's) waited for its answer, the window with it: the timer
// waited 800 ms and more, the three answers came 2.4 s after they were asked, and the server never had two of them at
// once. Claude's sign-in challenge (an iframe from the web, its pictures fetched one at a time) took a click 5 to 10 s
// later. It runs in a window and in a WebContentsView. It is skipped when FrogLight, the engine or the JS bridge is not
// built. Only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

const DELAY = 800;

/** The fixture app's `SLOW` report; `env` added to its environment. */
function slowReport(env) {
  return appReport('slow-fetch', 'SLOW', env);
}

function assertRealm(name, seen) {
  assert.ok(seen, `${name}: no report`);
  const { fetch, xhr, image, took, gap } = seen;
  assert.deepEqual({ fetch, xhr, image }, { fetch: 'slow fetch', xhr: 'slow xhr', image: 'load 3x2' }, `${name}: what came`);
  // (One answer's time and some, not three's; the timer kept its pace, give or take a loaded machine's frame.)
  assert.ok(took < DELAY * 1.8, `${name}: everything came ${took} ms after it was asked (one answer takes ${DELAY})`);
  assert.ok(gap < DELAY * 0.6, `${name}: its 20 ms timer waited ${gap} ms`);
}

function assertSlow(report) {
  assert.equal(report.error, undefined, report.error);
  assert.equal(report.timedOut, undefined, JSON.stringify(report));
  assertRealm('page', report.page);
  assertRealm('frame', report.frame);
  assert.ok(report.mostAtOnce >= 3, `the server had at most ${report.mostAtOnce} requests under way at once`);
}

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test("a window's page from the web and its iframe run while their requests are under way", { skip, timeout: 90000 }, async () => {
  assertSlow(await slowReport({}));
});

test("a WebContentsView's page from the web and its iframe run while their requests are under way", { skip, timeout: 90000 }, async () => {
  assertSlow(await slowReport({ REMOTE_PAGE_VIEW: '1' }));
});

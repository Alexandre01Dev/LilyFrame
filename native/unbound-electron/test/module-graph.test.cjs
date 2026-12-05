'use strict';
// A page from the web's modules are fetched at the same time, as Chromium fetches a module graph and a page's
// modulepreload links (test/fixtures/module-graph: fifteen modules, four levels deep, each 400 ms after its request).
// Checked: every module ran, all of it took about one answer's time a level rather than one a module, and the server had
// several module requests under way at once. Before, V8's loader fetched each module when it reached it, one after the
// other, and `<link rel=modulepreload>` was not acted on: 15 x 400 ms, never two at once. Claude's sign-in page spent
// 7 s of a white window on its 174 modules, and its challenge's frame (on the same thread) stood still while 137 more
// came. It is skipped when FrogLight, the engine or the JS bridge is not built. Only a local server is used.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

const DELAY = 400;
const MODULES = 15;

function graphReport() {
  return appReport('module-graph', 'GRAPH');
}

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test("a page from the web's module graph and its modulepreload links are fetched at the same time", { skip, timeout: 90000 }, async () => {
  const report = await graphReport();
  assert.equal(report.error, undefined, report.error);
  assert.equal(report.timedOut, undefined, JSON.stringify(report));
  assert.equal(report.got, 'main(a(a1(leaf),a2),b(b1,b2),c(c1,c2)) late(late1,late2,late3)', 'every module ran');
  assert.equal(report.asked, MODULES, 'each module asked once');
  // (Five answers' time, one a level and late.js, and some; fifteen's one after the other: 6 s.)
  assert.ok(report.took < DELAY * 8, `the page's modules came ${report.took} ms after its first script (one takes ${DELAY})`);
  // (A level's six at once: a1, a2, b1, b2, c1 and c2, asked as soon as a, b and c were compiled.)
  assert.ok(report.mostAtOnce >= 6, `the server had at most ${report.mostAtOnce} module requests under way at once`);
});

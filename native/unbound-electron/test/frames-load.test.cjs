'use strict';
// When a page and its iframes have loaded (HTML's "completely finish loading"): an iframe's `load` once its page has, the
// window's after those of all it waits for, its pictures among them. The window's came before the first of its iframes, and
// an iframe's 1 ms after it was put in, whatever became of its page. What Chromium 152 did of the same pages is written
// here (chrome-headless-shell 152.0.7977.30, a new profile, the pages of fixtures/frames-load, three runs alike).
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
const { WORDS } = require('./fixtures/frames-load/site.cjs');

const CHROMIUM = {
  written: ['DOMContentLoaded', 'own 300', 'another site 450', 'not shown 600', 'missing 750', 'its picture 900', 'its iframe 1050', 'their iframe 1200', 'srcdoc, its picture 1350', 'window complete'],
  added: ['blank', 'after blank', 'DOMContentLoaded', 'own 300', 'in DOMContentLoaded 600', 'window complete', 'in load 200'],
  changed: ['DOMContentLoaded', 'taken out now', 'sent elsewhere now', 'sent elsewhere', 'window complete'],
  slow: ['at once, about:blank true', 'DOMContentLoaded', 'a frame, about:blank true', 'its load, /f?after=1200 true', 'sent on, /f?after=1200 true', 'meanwhile, /f?after=1200 true', 'its next load, /f?after=800 true', 'window complete'],
  rest: ['sheet 500', 'DOMContentLoaded', 'picture 700', 'missing 800', 'script 1000', 'not in the page 1100', 'window complete', 'fetch 1500'],
};
/** In the page of `inside`, what must come before what (a message from another process comes when it comes). */
const INSIDE = [['own', 'window complete'], ['another', 'window complete'], ['goes on', 'window complete'], ['own', 'another']];
/** In the page of `ends`, what ends badly: each said, in any order, then the window's `load`, and no iframe that got no document. */
const ENDS = ['picture, no such scheme', 'picture, nobody there', 'picture, no picture', 'picture, half', 'picture, taken out', 'picture, turns round', 'picture, another in its place', 'picture, cut', 'picture, cut late', 'iframe, nobody there', 'iframe, blank in its place', 'iframe, turns round', 'iframe, cut'];

/** In the page of `nowhere`: only the address that has a document gives an iframe a `load`; the others leave it the page it had. */
const NOWHERE = ['text, written', 'text, put in', 'text, sent on', 'unknown shows /f', 'mail shows /f', 'file shows /f', 'text shows another origin'];

test("a window's load comes after its iframes' and its pictures', an iframe's once its page has loaded", { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  const { report, loaded } = await appReport('frames-load', 'LOADED');
  for (const [page, order] of Object.entries(CHROMIUM)) {
    // (The sheet a page is written with holds its scripts there, and so DOMContentLoaded; not here. Here it holds the page's
    // pictures, asked for once it has come, 500 ms after the `async` script: this one is there before them.)
    const but = page === 'rest' ? (what) => what !== 'DOMContentLoaded' && what !== 'script 1000' : () => true;
    assert.deepEqual(report[page].filter(but), order.filter(but), page);
  }
  assert.ok(report.rest.includes('script 1000') && report.rest.indexOf('script 1000') < report.rest.indexOf('window complete'), `rest: ${report.rest}`);
  // What an iframe says as it is read comes after its `load`, whatever it is.
  for (const kind of WORDS.flatMap((k) => [`${k}, read`, `${k}, script`])) {
    assert.deepEqual(report.first.filter((what) => what === kind || what === `${kind}, its word`), [kind, `${kind}, its word`]);
  }
  for (const [first, then] of INSIDE) assert.ok(report.inside.includes(first) && report.inside.indexOf(first) < report.inside.indexOf(then), `${first}, then ${then}: ${report.inside}`);
  assert.deepEqual(report.nowhere.filter((what) => what !== 'DOMContentLoaded' && what !== 'window complete').sort(), [...NOWHERE].sort());
  assert.ok(loaded.nowhere < 2900, `no iframe is waited for where there is nothing to come: ${loaded.nowhere} ms`);
  assert.equal(report.ends.at(-1), 'window complete', `what ends badly holds the window no longer than it lasts: ${report.ends}`);
  assert.deepEqual(report.ends.slice(0, -1).filter((what) => what !== 'DOMContentLoaded').sort(), [...ENDS].sort());
  // `loadURL` resolves then too, not before the slowest of them has come.
  for (const [page, least] of [['written', 1350], ['added', 600], ['changed', 700], ['slow', 2000], ['rest', 1100]]) assert.ok(loaded[page] >= least, `${page}: ${loaded[page]} ms`);
});

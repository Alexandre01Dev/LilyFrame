'use strict';
// How many times a server is asked for the document of an iframe of the page's own origin, whose document the page's
// scripts reach, and what they read of it: as Chromium 152 (fixtures/frame-once/site.cjs). Before, twice: for the frame,
// then for the page's own copy of it as any other file of the page.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

const ONCE = ['iframe from /page'];
/** What Chromium 152 asked for. */
const ASKED = {
  written: ONCE,
  named: ONCE,
  'no referrer': ['iframe'],
  sandboxed: ONCE,
  refused: ONCE,
  'written otherwise': ONCE,
  'sent on': ONCE,
  'where it was sent': ONCE,
  'sent on to another site': ONCE,
  another: ['iframe from /'],
  away: ['iframe from /'],
  both: [...ONCE, ...ONCE],
  'has one': ONCE,
  inside: ['iframe from /around'],
  added: ONCE,
  second: ONCE,
  later: ONCE,
  'written again': ONCE,
};
/** What the page read of each at its load event. */
const READ = {
  written: 'the page written again',
  named: 'the page named',
  'no referrer': 'the page no referrer',
  'sandboxed, its origin kept': 'the page sandboxed',
  refused: null,
  'written otherwise': 'the page written otherwise',
  'sent on': 'the page where it was sent',
  'sent on to another site': null,
  "another site's": null,
  'one of two': 'the page both',
  'the other of two': 'the page both',
  'has one': 'around parent.document;',
  added: 'the page added',
  'added, then sent elsewhere': 'the page second',
  'added later': 'the page later',
};

test("an iframe's document is asked for once, for its frame and for the page's scripts", { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 60000 }, async () => {
  const { asked, read } = await appReport('frame-once', 'ONCE');
  // (One taken out, or sent elsewhere, in the script that put it in: asked for in two of three of Chromium's runs.)
  const { first = [], taken = [], ...others } = asked;
  assert.ok(first.length <= 1 && taken.length <= 1, JSON.stringify({ first, taken }));
  assert.deepEqual(others, ASKED);
  assert.deepEqual(read, READ);
});

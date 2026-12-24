'use strict';
// Which iframes load, by where they are in a page larger than its window, as Chromium 152 has it: every one that has no
// loading="lazy", with all that is in its page. Before, one just under the window's edge never loaded, nor did an iframe
// inside one out of the window: an advertisement's, a sign-in's or a player's page was not there until it was scrolled to.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

/** What the page of an iframe near the window asks for: its lazy iframe is as near as itself. */
const NEAR = ['its iframe: picture', 'its iframe: ran', 'its lazy iframe: picture', 'its lazy iframe: ran', 'picture', 'ran'];
/** That of one far from it, not shown, or of another site's out of view: all but what its lazy iframe has. */
const FAR = ['its iframe: picture', 'its iframe: ran', 'picture', 'ran'];
/** What Chromium 152 asked for, by the iframe's place (fixtures/frames-below/site.cjs's `PLACES`). */
const ASKED = {
  'in view': NEAR,
  'just below': NEAR,
  below: NEAR,
  'far below': FAR,
  beside: NEAR,
  above: NEAR,
  'not shown': FAR,
  "of another site's, just below": FAR,
  "of another site's, far below": FAR,
  'srcdoc, just below': NEAR,
  'srcdoc, far below': FAR,
  'added later, just below': NEAR,
  'added later, far below': FAR,
  'lazy, in view': NEAR,
  'lazy, just below': NEAR,
  'lazy, far below': [],
  'lazy, not shown': [],
};

test('an iframe loads wherever it is, a lazy one once it is near the window', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  assert.deepEqual(await appReport('frames-below', 'BELOW'), ASKED);
});

'use strict';
// `autofocus`: what a page gives the focus as it first shows, and where a letter typed then goes. It did nothing: a search
// box of a page just opened took no letter (3 of 29 pages alike before, both engines).
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same pages.
const chromium = require('./fixtures/autofocus/chromium.json');

// Not as Chromium yet: an iframe's page gives itself no focus.
const ours = {
  'in an iframe of about:srcdoc': 'body',
};

test('a page gives the focus to what it marks for it, as in Chromium', { skip: !built && 'FrogLight is not built', timeout: 120000 }, async () => {
  assert.deepEqual(await appReport('autofocus', 'AUTOFOCUS', {}, 110000), { ...chromium, ...ours, typed: 'x' });
});

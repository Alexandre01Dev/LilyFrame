'use strict';
// A page that holds itself in an iframe is shown once in itself, and the iframe in there stays empty: Blink's rule. One went on
// for ever, each page in the last (403 requests in 12 s, and no `load` of the window). What Chromium 152 did of the same
// pages is written here (chrome-headless-shell 152.0.7977.30, a new profile, the pages of fixtures/frame-within, three runs alike).
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

const CHROMIUM = {
  self: [{ '/self': 2 }, ['0 iframe /self', '0 window', '1 window']],
  hash: [{ '/hash': 2 }, ['0 iframe /hash#1', '0 window', '1 window']],
  two: [{ '/two': 2, '/one': 2 }, ['0 iframe /one', '0 window', '1 iframe /two', '1 window', '2 iframe /one', '2 window', '3 window']],
  in: [{ '/in': 1, '/x': 2 }, ['0 iframe /x', '0 window', '1 iframe /x', '1 window', '2 window']],
  // (Asked twice for `/turn` in Chromium: it knows the way it is sent before it goes, here once it is there.)
  turn: [{ '/turn': 3, '/turned': 2 }, ['0 iframe /turn', '0 window', '1 window']],
  goes: [{ '/goes': 2 }, ['0 iframe /goes', '0 iframe about:blank', '0 window', '1 iframe about:blank', '1 window']],
};

test('a page is shown once in itself', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 120000 }, async () => {
  const report = await appReport('frame-within', 'WITHIN');
  for (const [name, [asked, said]] of Object.entries(CHROMIUM)) assert.deepEqual(report[name], { asked, said }, name);
});

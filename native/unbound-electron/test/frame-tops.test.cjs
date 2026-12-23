'use strict';
// Pages two and three iframes in, and the top page, as Chromium 152 has them (fixtures/frame-tops/site.cjs): `top` is the
// top page, not the one around; what is posted to it and what it answers get there whatever pages are between, by the
// target origins. Before, such a page's `top` was its `parent`: what it posted was heard by the page between.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

/** What a page finds of the windows around it. */
const FOUND = {
  'top is parent': false,
  'top from its parent': true,
  'parent.parent is top': true,
  'the page out from there': true,
  'top.length': '2',
  'top[0] is parent': true,
  'a frame of top by name': 'true',
  'a page around there': 'true',
};
/** What the top page answers it: the third is for another origin. */
const both = ['back to all top OWN', 'back to it top OWN'];
/** What Chromium 152 said, by the pages from the top one's iframe in. */
const SAID = {
  'own, own': {
    'the page in': { ...FOUND, heard: both },
    'the top page heard': ['to all from an iframe of it true OWN', 'to its site from an iframe of it true OWN', 'to mine from an iframe of it true OWN'],
    'the one beside heard': 'to the one beside false true OWN',
  },
  'other, other': {
    'the page in': { ...FOUND, heard: both },
    'the top page heard': ['to all from an iframe of it true OTHER', 'to its site from an iframe of it true OTHER'],
    'the one beside heard': 'to the one beside false true OTHER',
  },
  'other, own': {
    'the page in': { ...FOUND, heard: both },
    'the top page heard': ['to all from an iframe of it true OWN', 'to its site from an iframe of it true OWN', 'to mine from an iframe of it true OWN'],
    'the one beside heard': 'to the one beside false true OWN',
  },
  'own, other': {
    'the page in': { ...FOUND, heard: both },
    'the top page heard': ['to all from an iframe of it true OTHER', 'to its site from an iframe of it true OTHER'],
    'the one beside heard': 'to the one beside false true OTHER',
  },
  'no origin, other': {
    'the page in': { ...FOUND, heard: both },
    'the top page heard': ['to all from an iframe of it true null', 'to its site from an iframe of it true null'],
    'the one beside heard': 'to the one beside false true null',
  },
  'other, own, other': {
    'the page in': { ...FOUND, 'parent.parent is top': false, 'top[0] is parent': false, heard: both },
    'the top page heard': ['to all from one in that true OTHER', 'to its site from one in that true OTHER'],
    'the one beside heard': 'to the one beside false true OTHER',
  },
};

test('an iframe\'s iframe and the top page reach each other', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  assert.deepEqual(await appReport('frame-tops', 'TOPS'), SAID);
});

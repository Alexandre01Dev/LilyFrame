'use strict';
// A page is drawn before its scripts start, though its window said how it shows it only while the page laid its first
// frame out (fixtures/first-frame, a real FrogLight window). That frame was laid out for nobody and not drawn, and the
// scripts started at the next turn, before anything was: the first picture of a page of GitHub seen before came 0.4 s
// late, one visit in three. Counted, not timed. Skipped when FrogLight, the engine or the JS bridge is not built.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built, noPageHosts } = require('./helpers.cjs');

test('a page shown while its first frame is laid out is drawn before its scripts start', { skip: noPageHosts || (!built && 'FrogLight is not built') }, async () => {
  const stages = await appReport('first-frame', 'FIRSTFRAME', { FROGLIGHT_TRACE_START: '1', UNBOUND_ELECTRON_QUIET: '' });
  assert.deepEqual(stages.slice(0, 3), ['first poll finished', 'told', 'frame 1 laid out'], 'said while the first frame is laid out');
  const drawn = stages.slice(0, stages.indexOf('scripts started')).filter((s) => s.endsWith('drawn'));
  assert.equal(drawn.length, 1, `frames drawn before the scripts: ${stages.join(', ')}`);
});

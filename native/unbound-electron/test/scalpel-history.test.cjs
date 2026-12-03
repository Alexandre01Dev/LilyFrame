'use strict';
// A tree's history in scalpel (tools/scalpel-history.cjs): its points in order, a fixed capacity in memory, the oldest
// dropped first, and the history given to `added` left as it was.
const test = require('node:test');
const assert = require('node:assert/strict');
const history = require('../tools/scalpel-history.cjs');

const point = (at) => ({ at, totals: { memory: at } });
const fill = (n, capacity) => {
  let h = history.empty();
  for (let i = 0; i < n; i++) h = history.added(h, point(i), capacity);
  return h;
};

test('an empty history has no point', () => {
  assert.equal(history.size(history.empty()), 0);
  assert.deepEqual(history.points(history.empty()), []);
});

test('points come back oldest first, as they were added', () => {
  const h = fill(5);
  assert.equal(history.size(h), 5);
  assert.deepEqual(history.points(h).map((p) => p.at), [0, 1, 2, 3, 4]);
});

test('a history keeps its capacity, the oldest dropped first', () => {
  assert.equal(history.CAPACITY, 60);
  const h = fill(history.CAPACITY + 25);
  assert.equal(history.size(h), history.CAPACITY);
  const at = history.points(h).map((p) => p.at);
  assert.equal(at[0], 25, 'the oldest kept');
  assert.equal(at[at.length - 1], history.CAPACITY + 24, 'the newest');
  assert.deepEqual(at, at.slice().sort((a, b) => a - b));
});

test('a capacity of its own is kept exactly, from the first point past it', () => {
  assert.deepEqual(history.points(fill(3, 3)).map((p) => p.at), [0, 1, 2]);
  assert.deepEqual(history.points(fill(4, 3)).map((p) => p.at), [1, 2, 3]);
  assert.deepEqual(history.points(fill(1000, 3)).map((p) => p.at), [997, 998, 999]);
});

test('adding leaves the history given as it was', () => {
  const before = fill(3);
  const after = history.added(before, point(3));
  assert.equal(history.size(before), 3);
  assert.equal(history.size(after), 4);
  const full = fill(history.CAPACITY);
  const next = history.added(full, point(1e6));
  assert.equal(history.points(full)[0].at, 0, 'the full one keeps its oldest');
  assert.equal(history.points(next)[0].at, 1);
});

test('memory stays bounded however long it runs: hours of samples every second', () => {
  // (Ten hours at one sample a second: the history holds CAPACITY points, never more.)
  let h = history.empty();
  let most = 0;
  for (let i = 0; i < 36000; i++) {
    h = history.added(h, point(i));
    most = Math.max(most, history.size(h));
  }
  assert.equal(most, history.CAPACITY);
  assert.equal(history.points(h)[0].at, 36000 - history.CAPACITY);
});

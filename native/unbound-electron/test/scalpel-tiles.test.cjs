'use strict';
// How scalpel's window is shared between its panes (tools/scalpel-tiles.cjs): split, closed, resized by a divider or
// from the keyboard, each pane's place, the pane beside one, a pane dragged onto another, a tree made sound.
const test = require('node:test');
const assert = require('node:assert/strict');
const tiles = require('../tools/scalpel-tiles.cjs');

const near = (a, b) => Math.abs(a - b) < 1e-9;
const placeOf = (tree, id) => {
  const r = tiles.rects(tree).get(id);
  return r && [r.x, r.y, r.w, r.h].map((v) => Math.round(v * 1000) / 1000);
};

// (1 | 2 over 3: 1 on the left half, 2 and 3 one above the other on the right.)
const three = () => tiles.split(tiles.split(tiles.leaf(1), 1, 2, 'row'), 2, 3, 'column');

test('split: the pane keeps the first half, the new one the second, or the first with before; another split is left as it was', () => {
  const one = tiles.leaf(1);
  assert.deepEqual(tiles.split(null, 0, 1, 'row'), one, 'nothing yet: the new pane is all');
  assert.deepEqual(tiles.split(one, 1, 2, 'row'), { dir: 'row', ratio: 0.5, a: { pane: 1 }, b: { pane: 2 } });
  assert.deepEqual(tiles.split(one, 1, 2, 'column', { before: true }), { dir: 'column', ratio: 0.5, a: { pane: 2 }, b: { pane: 1 } });
  assert.equal(tiles.split(one, 7, 2, 'row'), one, 'no such pane: unchanged');
  const t = three();
  assert.deepEqual(tiles.ids(t), [1, 2, 3]);
  assert.deepEqual(t, { dir: 'row', ratio: 0.5, a: { pane: 1 }, b: { dir: 'column', ratio: 0.5, a: { pane: 2 }, b: { pane: 3 } } });
  assert.equal(tiles.split(t, 3, 4, 'row').a, t.a, "the split's other side is the same object");
  assert.equal(tiles.shape(t), 'row(1,column(2,3))');
});

test('closed: what was beside the pane takes its place; the last one gone, nothing', () => {
  const t = three();
  assert.deepEqual(tiles.remove(t, 1), { dir: 'column', ratio: 0.5, a: { pane: 2 }, b: { pane: 3 } });
  assert.deepEqual(tiles.remove(t, 3), { dir: 'row', ratio: 0.5, a: { pane: 1 }, b: { pane: 2 } });
  assert.equal(tiles.remove(t, 9), t);
  assert.equal(tiles.remove(tiles.leaf(1), 1), null);
  assert.deepEqual(tiles.ids(tiles.remove(tiles.remove(t, 2), 3)), [1]);
});

test("each pane's place, and a divider moved: by its path, kept between the least and the most", () => {
  const t = three();
  assert.deepEqual(placeOf(t, 1), [0, 0, 0.5, 1]);
  assert.deepEqual(placeOf(t, 2), [0.5, 0, 0.5, 0.5]);
  assert.deepEqual(placeOf(t, 3), [0.5, 0.5, 0.5, 0.5]);
  const wider = tiles.resize(t, '', 0.7);
  assert.deepEqual(placeOf(wider, 1), [0, 0, 0.7, 1]);
  assert.deepEqual(placeOf(wider, 3), [0.7, 0.5, 0.3, 0.5]);
  assert.equal(tiles.resize(t, 'b', 0.25).b.ratio, 0.25);
  assert.equal(tiles.resize(t, 'b', 0.25).a, t.a);
  assert.equal(tiles.resize(t, '', 2).ratio, tiles.MAX);
  assert.equal(tiles.resize(t, '', -1).ratio, tiles.MIN);
  assert.equal(tiles.resize(t, '', NaN).ratio, 0.5);
  assert.equal(tiles.at(t, 'b').dir, 'column');
  assert.equal(tiles.at(t, 'a'), null, 'a pane is no split');
  assert.equal(tiles.pathOf(t, 3), 'bb');
  assert.equal(tiles.pathOf(t, 9), null);
});

test('the pane beside one: toward each side, the nearest that runs along it; none at the edge', () => {
  const t = three();
  assert.equal(tiles.neighbor(t, 1, 'right'), 2, 'the top one, at a tie: the first found');
  assert.equal(tiles.neighbor(t, 3, 'left'), 1);
  assert.equal(tiles.neighbor(t, 2, 'down'), 3);
  assert.equal(tiles.neighbor(t, 3, 'up'), 2);
  assert.equal(tiles.neighbor(t, 1, 'left'), null);
  assert.equal(tiles.neighbor(t, 2, 'up'), null);
  assert.equal(tiles.neighbor(t, 9, 'left'), null);
  // (1 taller on the right: 3 is more along it than 2 once the right is split lower.)
  const lower = tiles.resize(t, 'b', 0.2);
  assert.equal(tiles.neighbor(lower, 1, 'right'), 3);
});

test('a divider moved from the keyboard: the one on that side of the pane, else the one on its other side', () => {
  const t = three();
  assert.ok(near(tiles.nudge(t, 1, 'right').ratio, 0.55), "1's right edge goes right");
  assert.ok(near(tiles.nudge(t, 1, 'left').ratio, 0.45), '1 has no divider on its left: its right one goes left');
  assert.ok(near(tiles.nudge(t, 2, 'left').ratio, 0.45), "2's left edge goes left");
  assert.ok(near(tiles.nudge(t, 2, 'down').b.ratio, 0.55), "2's bottom edge goes down");
  assert.ok(near(tiles.nudge(t, 3, 'down', 0.1).b.ratio, 0.6), "3's top edge goes down (3 shrinks)");
  assert.equal(tiles.nudge(t, 1, 'up'), t, 'no divider across 1: unchanged');
  assert.equal(tiles.nudge(tiles.leaf(1), 1, 'right').pane, 1);
});

test('the way a pane is split: side by side when wider than tall, one above the other when taller', () => {
  assert.equal(tiles.splitFor(1180, 760), 'row');
  assert.equal(tiles.splitFor(590, 760), 'column');
  assert.equal(tiles.splitFor(500, 500), 'row');
});

test('two panes swapped: each in the other\'s place, the splits and their ratios as they were', () => {
  const t = tiles.resize(three(), '', 0.7);
  const swapped = tiles.swap(t, 1, 3);
  assert.equal(tiles.shape(swapped), 'row(3,column(2,1))');
  assert.equal(swapped.ratio, 0.7);
  assert.deepEqual(placeOf(swapped, 3), placeOf(t, 1));
  assert.deepEqual(placeOf(swapped, 1), placeOf(t, 3));
  assert.equal(tiles.swap(t, 1, 9).b, t.b, 'an unknown pane: the side without 1 untouched');
});

test('a pane dragged onto another: on its side, the target split there half each; at its centre, the two swapped', () => {
  const t = three();
  assert.equal(tiles.shape(tiles.move(t, 1, 3, 'center')), 'row(3,column(2,1))');
  assert.equal(tiles.shape(tiles.move(t, 1, 3, 'left')), 'column(2,row(1,3))', '1 gone, 2 over 3 fills the window; 1 then on the left of 3');
  assert.equal(tiles.shape(tiles.move(t, 1, 3, 'right')), 'column(2,row(3,1))');
  assert.equal(tiles.shape(tiles.move(t, 3, 1, 'top')), 'row(column(3,1),2)');
  assert.equal(tiles.shape(tiles.move(t, 3, 1, 'bottom')), 'row(column(1,3),2)');
  assert.equal(tiles.shape(tiles.move(t, 2, 3, 'bottom')), 'row(1,column(3,2))', 'beside its own sibling: the two in the other order');
  assert.deepEqual(placeOf(tiles.move(t, 1, 3, 'left'), 1), [0, 0.5, 0.5, 0.5]);
  for (const [id, target, side] of [[1, 1, 'left'], [1, 9, 'left'], [9, 1, 'left'], [1, 3, 'diagonal']]) {
    assert.equal(tiles.move(t, id, target, side), t, `${id} onto ${target}, ${side}: unchanged`);
  }
});

test('a tree made sound: unknown and repeated panes out, a split left with one child replaced by it, ratios in range', () => {
  const known = new Set([1, 2, 3]);
  assert.equal(tiles.normalize(null), null);
  assert.equal(tiles.normalize('x'), null);
  assert.deepEqual(tiles.normalize({ dir: 'diagonal', ratio: 9, a: { pane: 1 }, b: { pane: 2 } }, known), { dir: 'row', ratio: tiles.MAX, a: { pane: 1 }, b: { pane: 2 } });
  assert.deepEqual(tiles.normalize({ dir: 'column', ratio: 0.3, a: { pane: 1 }, b: { pane: 4 } }, known), { pane: 1 });
  assert.deepEqual(tiles.normalize({ dir: 'row', ratio: 0.5, a: { pane: 1 }, b: { dir: 'column', a: { pane: 1 }, b: { pane: 3 } } }, known), { dir: 'row', ratio: 0.5, a: { pane: 1 }, b: { pane: 3 } });
});

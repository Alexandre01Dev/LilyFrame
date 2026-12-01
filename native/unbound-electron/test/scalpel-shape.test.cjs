'use strict';
// What scalpel v2's main process sends its Froglet page (tools/scalpel-shape.cjs): views, words and the panes' places as
// lines of tab-separated fields, a field never holding a tab or a line break, and the page's inputs read back.
const test = require('node:test');
const assert = require('node:assert/strict');
const shape = require('../tools/scalpel-shape.cjs');
const tiles = require('../tools/scalpel-tiles.cjs');

const fields = (text) => text.split('\n').map((line) => line.split('\t'));
const status = { busy: false, at: '', gone: false, auto: false, every: 2, mark: '' };

test('field: a tab, a line break or a carriage return becomes a space, so a line is one record', () => {
  assert.equal(shape.field('a\tb\nc\rd'), 'a b c d');
  assert.equal(shape.field(null), '');
  assert.equal(shape.field(12), '12');
});

test('shape: the view line first, then the title and the crumbs; a screen v2 does not lay out is a todo record', () => {
  const v = { lang: 'en', screen: 'heaps', crumbs: ['running trees', 'Code\t1\n2'], status, message: '', keys: [['q', 'quit']] };
  const lines = fields(shape.shape(4, v, { seq: 9 }));
  assert.deepEqual(lines[0], ['view', '4', '9', 'heaps']);
  assert.deepEqual(lines[1], ['title', 'Scalpel — Code 1 2']);
  assert.deepEqual(lines.find((l) => l[0] === 'back'), ['back', '0', 'Back to running trees (q)']);
  assert.deepEqual(lines.filter((l) => l[0] === 'crumb'), [['crumb', '0', 'running trees', '0'], ['crumb', '1', 'Code 1 2', '1']]);
  assert.deepEqual(lines.find((l) => l[0] === 'settled'), ['settled', '1']);
  assert.equal(lines.at(-1)[0], 'todo');
  for (const l of lines) assert.ok(l.every((x) => !/[\r\n]/.test(x)));
});

test('shape: sampling is not settled, and its pill says so', () => {
  const v = { lang: 'en', screen: 'tree', crumbs: ['running trees'], status: { ...status, busy: true }, keys: [] };
  const lines = fields(shape.shape(1, v));
  assert.deepEqual(lines.find((l) => l[0] === 'pill'), ['pill', 'pill live busy', 'sampling', '1']);
  assert.deepEqual(lines.find((l) => l[0] === 'settled'), ['settled', '0']);
});

test('langText: the language, every language offered, and the words the page says itself, in that language', () => {
  const lines = fields(shape.langText('fr'));
  assert.deepEqual(lines[0], ['lang', 'fr']);
  assert.ok(lines.some((l) => l[0] === 'langs' && l[1] === 'en'));
  const auto = lines.find((l) => l[0] === 'w' && l[1] === 'Auto');
  assert.ok(auto && auto.length === 3);
});

test('tilesText: one pane fills the box; two side by side meet half a gap off the middle, each with its size classes', () => {
  assert.deepEqual(fields(shape.tilesText({ tree: tiles.leaf(1), focused: 1, panes: [1] }, 1180, 820)), [
    ['tiles', '1', '1', '0', '0'],
    ['pane', '1', 'left:0px;top:0px;width:100%;height:100%', ''],
  ]);
  const two = tiles.split(tiles.leaf(1), 1, 2, 'row');
  const lines = fields(shape.tilesText({ tree: two, focused: 2, panes: [1, 2] }, 1000, 600));
  assert.deepEqual(lines[0], ['tiles', '2', '0', '0', '0']);
  assert.equal(lines[1][2], 'left:calc(8px + 0% - 0px);top:calc(8px + 0% - 0px);width:calc(50% - 12px);height:calc(100% - 16px)');
  assert.equal(lines[2][2], 'left:calc(12px + 50% - 8px);top:calc(8px + 0% - 0px);width:calc(50% - 12px);height:calc(100% - 16px)');
  assert.equal(lines[1][3], 'narrow compact', 'about 480 px wide of 1000');
  assert.equal(fields(shape.tilesText({ tree: tiles.leaf(1), focused: 1, panes: [1] }, 380, 300))[1][3], 'narrow compact tiny short');
});

test('inputOf: what the page sends is read back as the model\'s input, and anything malformed is nothing', () => {
  assert.equal(shape.inputOf('key ArrowDown'), 'ArrowDown');
  assert.deepEqual(shape.inputOf('pick 3'), { type: 'pick', index: 3 });
  assert.deepEqual(shape.inputOf('back 0'), { type: 'back', depth: 0 });
  assert.deepEqual(shape.inputOf('open 4120'), { type: 'open', pid: 4120 });
  assert.deepEqual(shape.inputOf('lang fr'), { type: 'lang', lang: 'fr' });
  assert.deepEqual(shape.inputOf('measure whole'), { type: 'measure', key: 'whole' });
  for (const bad of ['', 'key', 'pick', 'pick -1', 'pick 1e3', 'open 0', 'open x', 'process 2 3', 'eval 1']) assert.equal(shape.inputOf(bad), null, bad);
});

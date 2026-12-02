// node mkdrags.cjs <views.json> <drags.json>: scalpel v3's window given two panes, then one cycle of what moving panes
// many times does (pane 1 swapped onto pane 2 and back by its grip, the divider dragged and shared evenly again, each
// answered by the main process's tree, the panes' views refreshed), for the test that repeats the cycle.
const fs = require('fs');
// (<views.json>: the views of the running trees and of the last report as scalpel's main process sends them, {trees,
// last}; or a drags.json, whose views are taken again.)
const path = require('path');
const T = path.join(__dirname, '../../../../unbound-electron/tools/');
const i18n = require(T + 'scalpel-i18n.cjs');
const tiles = require(T + 'scalpel-tiles.cjs');
const given = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const views = given.views || given;
const lang = (l) => JSON.stringify({ lang: l, langs: i18n.LANGS, names: i18n.NAMES, dict: i18n.dictionary(l) });
const SIDES = ['center', 'left', 'right', 'top', 'bottom'];
const placesOf = (tree) => { const out = {}; const list = tiles.ids(tree); for (const id of list) for (const target of list) if (id !== target) for (const side of SIDES) out[id + ' ' + target + ' ' + side] = tiles.move(tree, id, target, side); return out; };
const tilesOf = (tree, focused) => JSON.stringify({ tree, shape: tiles.shape(tree), focused, panes: tiles.ids(tree), places: placesOf(tree) });
const pressed = (target, x, y) => ({ event: 'pointerdown', target, init: { clientX: x, clientY: y, button: 0 } });
const moved = (x, y) => ({ event: 'pointermove', target: 'body', init: { clientX: x, clientY: y } });
const released = (x, y) => ({ event: 'pointerup', target: 'body', init: { clientX: x, clientY: y, button: 0 } });
const two = { dir: 'row', ratio: 0.5, a: { pane: 1 }, b: { pane: 2 } };
const swapped = tiles.move(two, 1, 2, 'center');
const back = tiles.move(swapped, 1, 2, 'center');
const resized = tiles.resize(back, '', (400 - 8) / 1264);
const even = tiles.resize(resized, '', 0.5);
const setup = [
  { message: ['theme', JSON.stringify({ theme: 'auto', system: 'light' })] },
  { message: ['lang', lang('en')] },
  { message: ['tiles', tilesOf(two, 1)] },
  { view: [1, 'trees'] },
  { view: [2, 'last'] },
  { advance: 400 },
];
const cycle = [
  // (Pane 1 by its grip onto pane 2's middle: swapped; the main process's tree.)
  pressed('[data-zgrip="1"]', 20, 20), moved(26, 24), moved(500, 300), moved(960, 400), released(960, 400),
  { advance: 100 }, { message: ['tiles', tilesOf(swapped, 1)] }, { advance: 400 },
  // (And back: pane 1, now on the right, onto pane 2's middle on the left.)
  pressed('[data-zgrip="1"]', 660, 20), moved(666, 24), moved(500, 300), moved(320, 400), released(320, 400),
  { advance: 100 }, { message: ['tiles', tilesOf(back, 1)] }, { advance: 400 },
  // (The divider to x 400 and let go, then shared evenly by a double-click.)
  pressed('.gutter', 640, 300), moved(500, 300), moved(400, 300), released(400, 300),
  { message: ['tiles', tilesOf(resized, 1)] },
  { event: 'dblclick', target: '.gutter' },
  { message: ['tiles', tilesOf(even, 1)] },
  // (The views refreshed, as the main process does every few seconds.)
  { view: [1, 'trees'] },
  { view: [2, 'last'] },
  { advance: 400 },
];
fs.writeFileSync(process.argv[3], JSON.stringify({ views: { trees: views.trees, last: views.last }, setup, cycle }));

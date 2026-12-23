'use strict';
// A page of the web is kept in a file at its address's place (lib/electron/protocol.cjs's spool), and named to its window with
// its query and fragment after it: one at `/a%23b` closed its window on every system. And Windows takes for a
// file's name none of `< > : " | ? *`, nor a last dot or space: a page at `/wiki/File:a.png` closed its window, one at
// `/a|b` was told another address (test/fixtures/address-names). Each is itself on every system.
// Skipped when FrogLight, the engine or the JS bridge is not built.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');

const PATHS = ['/wiki/Plain', '/wiki/File:a.png', '/wiki/Sp%C3%A9cial:Recherche', '/a%7Cb', '/a*b', '/a%22b', '/a%3Cb%3E', '/q%3Fx', '/fin.', '/espace%20', '/con', '/a:b/c:d/', '/a%23b', '/a%3Fb%23c', '/a%25b', '/a%2523b', '/a%5Cb', '/%23/x'];

test('a page is at its own address, whatever a file system makes of its names', { skip: !built && 'FrogLight is not built' }, async () => {
  const said = await appReport('address-names', 'ADDRESSNAMES', { ADDRESS_NAMES: JSON.stringify(PATHS) });
  const missed = PATHS.filter((at) => typeof said[at] === 'string');
  assert.deepEqual(missed, [], JSON.stringify(said));
  for (const at of PATHS) assert.deepEqual(said[at], { title: encodeURI(at), path: at, colour: 'rgb(1, 2, 3)', ran: true, held: 'held' }, at);
});

'use strict';
// What a page's own words hold back, as Electron 44 (fixtures/protections): a file held to its hash (`integrity`), a redirect a fetch does not want, a
// script by what its server says it is, a worker of another site.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
const expected = require('./fixtures/protections/expected.json');

test('a page’s own protections, as under Electron', { skip: built ? false : 'FrogLight, the engine or the JS bridge not built', timeout: 120000 }, async () => {
  const said = await appReport('protections', 'PROTECTIONS', {}, 100000);
  assert.equal(said.failed, undefined);
  assert.deepEqual(Object.keys(said), Object.keys(expected));
  for (const [name, answer] of Object.entries(expected)) assert.deepEqual(said[name], answer, name);
});

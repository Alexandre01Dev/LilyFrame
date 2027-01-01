'use strict';
// A page reads what its server writes as it is written, not once all of it is there (test/fixtures/as-it-comes): a chat that answers word by word is
// read so. Its requests with cookies, and every one where its session listens, go through the main process, whose answers came whole before.
// The fixture runs under Electron too, and passes these.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');

test('a page reads what its server writes as it is written', { skip: built ? false : 'FrogLight, the engine or the JS bridge not built', timeout: 120000 }, async () => {
  const report = await appReport('as-it-comes', 'COMES', {}, 110000);
  assert.equal(report.error, undefined);
  for (const [kind, seen] of Object.entries(report)) {
    for (const how of ['plain', 'cookies', 'zipped', 'xhr']) {
      const words = seen[how];
      const said = `${kind}, ${how}: ${JSON.stringify(words)}`;
      const texts = how === 'xhr' ? ['one ', 'one two ', 'one two three'] : ['one ', 'two ', 'three'];
      assert.deepEqual(words.map(([text]) => text), texts, said);
      // (The first long before the last was written; each a while after the one before.)
      assert.ok(words[0][1] < 330 && words[2][1] - words[0][1] > 330, said);
    }
    assert.deepEqual(seen.cut, ['half ', 'TypeError'], kind);
    assert.equal(seen.whole, 'one two three', kind);
    assert.equal(seen.left, true, `${kind}: a page that reads no more of it ends the request`);
  }
});

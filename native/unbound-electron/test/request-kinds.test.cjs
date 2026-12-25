'use strict';
// Each file a page asks for says what it is for (`Sec-Fetch-Dest`, its mode, what it accepts) by what asks for it, as Chromium 152's requests do,
// whatever its address ends with. (It was guessed from the ending: a sheet at `/css?family=…` said nothing, a script at `/collect.png` was a
// picture's.) The cases, their server and Chromium's answers are test/fixtures/request-kinds; only a local server is used.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { appReport, built } = require('./helpers.cjs');

const FIXTURE = path.join(__dirname, 'fixtures', 'request-kinds');
const lines = (file) => fs.readFileSync(path.join(FIXTURE, file), 'utf8').trimEnd().split(/\r?\n/).filter((l) => l && !l.startsWith('#'));
const key = (row) => row.split(' | ')[0];

test("Chromium's requests say the same whatever their addresses end with, an embed's alone apart", () => {
  const { CASES } = require(path.join(FIXTURE, 'site.cjs'));
  const said = new Map(lines('chromium.txt').map((row) => row.split(' | ')));
  for (const name of Object.keys(CASES)) {
    const [none, own, other] = ['nothing', 'its own', "another's"].map((e) => said.get(`${name}, its address ending with ${e}`));
    assert.ok(none, name);
    // (Blink guesses what an embed without a type holds from the end of its address: a picture's is asked for as a file, not as a page.)
    const guessed = other.replace('/svg-embed [embed no-cors, accepts anything]', '/svg-embed [embed navigate, accepts pages]');
    assert.deepEqual([own, guessed], [none, none], name);
  }
  assert.equal(said.size, 3 * Object.keys(CASES).length);
});

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test('a request says what its file is for as Chromium says it', { skip, timeout: 320000 }, async () => {
  // (`here.txt`: the cases that are not as in Chromium, each with why.)
  const here = new Map(lines('here.txt').map((row) => [key(row), row]));
  const expected = lines('chromium.txt').map((row) => here.get(key(row)) ?? row);
  const rows = new Map((await appReport('request-kinds', 'KINDS', {}, 300000)).map((row) => [key(row), row]));
  const differing = expected.filter((row) => rows.get(key(row)) !== row);
  assert.equal(differing.length, 0, `${differing.length} of ${expected.length} differ:\n${differing.map((row) => `expected: ${row}\n    here: ${rows.get(key(row))}`).join('\n')}`);
});

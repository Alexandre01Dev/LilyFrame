'use strict';
// An img of another origin is asked for once, as an img asks, and its page learns of it what Chromium 152's does: `load` or `error`, a size,
// a canvas it taints. (Each was downloaded twice, once to be drawn and once for its script's `load`.) The cases, their servers and Chromium's
// answers are test/fixtures/image-requests; only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { appReport, built } = require('./helpers.cjs');

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test('an img of another origin is one request, and its page learns what Chromium says of it', { skip, timeout: 240000 }, async () => {
  const lines = (file) => fs.readFileSync(path.join(__dirname, 'fixtures', 'image-requests', file), 'utf8').trimEnd().split(/\r?\n/).filter((l) => !l.startsWith('#'));
  // (`here.txt`: the cases that are not as in Chromium, each with why.)
  const here = new Map(lines('here.txt').map((row) => [row.split(' | ')[0], row]));
  const expected = lines('chromium.txt').map((row) => here.get(row.split(' | ')[0]) ?? row);
  const rows = await appReport('image-requests', 'REQUESTS', {}, 220000);
  const differing = expected.filter((row) => rows[row.split(' | ')[0]] !== row);
  const said = differing.map((row) => `expected: ${row}\n    here: ${rows[row.split(' | ')[0]]}`);
  assert.equal(differing.length, 0, `${differing.length} of ${expected.length} differ:\n${said.join('\n')}`);
});

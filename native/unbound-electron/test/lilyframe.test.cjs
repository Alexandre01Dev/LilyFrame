'use strict';
// Where LilyFrame is looked for: the folder named, the checkout the package is in, or the one beside its repository.
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { lilyframe } = require('../lib/lilyframe.cjs');

function folders(t) {
  const top = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-lilyframe-')));
  t.after(() => fs.rmSync(top, { recursive: true, force: true }));
  const checkout = (name) => {
    fs.mkdirSync(path.join(top, name, 'native', 'froglight'), { recursive: true });
    fs.writeFileSync(path.join(top, name, 'native', 'froglight', 'Cargo.toml'), '');
    return path.join(top, name);
  };
  return { top, checkout };
}

test('the folder LILYFRAME names comes first', (t) => {
  const { top, checkout } = folders(t);
  const inside = checkout('inside');
  assert.equal(lilyframe(path.join(inside, 'native', 'unbound-electron'), path.join(top, 'named')), path.join(top, 'named'));
});

test('in a LilyFrame checkout, that checkout', (t) => {
  const { checkout } = folders(t);
  checkout('LilyFrame');
  const worktree = checkout('worktree');
  assert.equal(lilyframe(path.join(worktree, 'native', 'unbound-electron'), ''), worktree);
});

test('in a repository of its own, the LilyFrame beside it', (t) => {
  const { top, checkout } = folders(t);
  const beside = checkout('LilyFrame');
  assert.equal(lilyframe(path.join(top, 'unbound-chromium', 'unbound-electron'), ''), beside);
});

test('with none, the folder above, where nothing is found', (t) => {
  const { top } = folders(t);
  assert.equal(lilyframe(path.join(top, 'unbound-chromium', 'unbound-electron'), ''), top);
});

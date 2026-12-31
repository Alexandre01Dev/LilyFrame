'use strict';
// An app that makes a profile for a visit (`session.fromPath` on a folder of its own) and removes it as it quits
// ('will-quit') leaves nothing of it on the disk: what its pages wrote in the last second was written at the process's exit,
// its folder made again for it. A profile whose folder was never there is made as before.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const lib = path.join(__dirname, '..', 'lib', 'electron');
/** A process that writes a cookie and an item, does `then` with its profile's folder, and ends at once. */
function visit(folder, then) {
  const body = `const fs = require('node:fs'), folder = ${JSON.stringify(folder)};
    const cookies = new (require(${JSON.stringify(path.join(lib, 'cookies.cjs'))}).CookieStore)(folder + '/unbound-cookies.json');
    const storage = new (require(${JSON.stringify(path.join(lib, 'dom-storage.cjs'))}).DomStorage)(() => folder + '/unbound-local-storage');
    cookies.setFromHeader('https://a.example/', 'visited=1; Max-Age=3600');
    storage.change('https://a.example', 'visited', '1');
    ${then}`;
  execFileSync(process.execPath, ['-e', body], { timeout: 20000 });
}

test('a profile an app removes as it quits is not made again at its exit', () => {
  const top = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-visit-'));
  try {
    const made = path.join(top, 'made');
    fs.mkdirSync(made);
    visit(made, "fs.rmSync(folder, { recursive: true });");
    assert.equal(fs.existsSync(made), false);
    // Kept, or not there yet: both written at the exit.
    for (const name of ['kept', 'new']) {
      const folder = path.join(top, name);
      if (name === 'kept') fs.mkdirSync(folder);
      visit(folder, '');
      assert.deepEqual(fs.readdirSync(folder).sort(), ['unbound-cookies.json', 'unbound-local-storage'], name);
    }
  } finally {
    fs.rmSync(top, { recursive: true, force: true });
  }
});

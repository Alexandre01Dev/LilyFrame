'use strict';
// The session of a view is the one its `webPreferences` name (lib/electron/protocol.cjs's `sessionNamed`): its cookies,
// its storage and its HTTP cache are not another's, and those of a partition in memory are not on the disk.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { built, appReport, probe } = require('./helpers.cjs');

/** The files under `folder` that hold `text`. */
const holding = (folder, text) =>
  fs.readdirSync(folder, { withFileTypes: true, recursive: true })
    .filter((e) => e.isFile())
    .map((e) => path.join(e.parentPath, e.name))
    .filter((file) => fs.readFileSync(file).includes(text));

test("views of two sessions share nothing, and one in memory leaves nothing on the disk", { skip: !built && 'FrogLight is not built' }, async () => {
  // (Short names: the app's socket is in the folder, and a socket's path has 104 bytes.)
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'part-'));
  try {
    const profile = path.join(folder, 'profile');
    const temporary = path.join(folder, 't');
    fs.mkdirSync(temporary, { mode: 0o700 });
    const r = await appReport('partitions', 'partitions', { PARTITIONS_PROFILE: profile, LILYFRAME_CACHE: path.join(folder, 'caches'), TMPDIR: temporary });
    assert.equal(r.error, undefined, r.error);
    assert.deepEqual(r.sessions, { plain: [''], memory: ['x'], given: ['persist:y'] });
    for (const name of ['plain', 'memory', 'given']) {
      const mark = `only-${name}`;
      const cookies = `served=${mark}; written=${mark}`;
      assert.deepEqual(r.seen[name], { page: [cookies, mark, true], server: cookies }, name);
      assert.equal(r.scripts[name], 1, `${name}: a script another session keeps is asked for`);
    }
    // (The others' are there: what is looked for would be found.)
    assert.ok(holding(profile, 'only-plain').length >= 2, 'the default session keeps its cookies and its storage');
    assert.ok(holding(path.join(profile, 'Partitions'), 'only-given').length >= 2);
    assert.deepEqual(holding(folder, 'only-memory'), []);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test("a session is named by `session`, then by `partition`", () => {
  const out = probe(`
    const { BrowserWindow, WebContentsView, net, session } = require('electron');
    const memory = session.fromPartition('x');
    const names = (options) => [new BrowserWindow({ show: false, webPreferences: options }).webContents.session, new WebContentsView({ webPreferences: options }).webContents.session,
      net.request({ url: 'http://127.0.0.1/', ...options })._session()].map((s) => s.partition);
    return [names({}), names({ partition: 'x' }), names({ partition: '' }), names({ partition: 3 }), names({ session: memory }), names({ session: {}, partition: 'persist:y' })];`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, [['', '', ''], ['x', 'x', 'x'], ['', '', ''], ['', '', ''], ['x', 'x', 'x'], ['persist:y', 'persist:y', 'persist:y']]);
});

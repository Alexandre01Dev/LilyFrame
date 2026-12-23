'use strict';
// The files a page's process reads from the main process's spool (lib/electron/protocol.cjs): its user's alone, gone with
// the page, and those a crashed process left removed by a later one.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { probe } = require('./helpers.cjs');

const INTERNAL = JSON.stringify(path.join(__dirname, '..', 'lib', 'electron', 'protocol.cjs'));
const START = `
  const fs = require('node:fs'), path = require('node:path'), os = require('node:os');
  const internal = require(${INTERNAL});
  const { protocol } = require('electron');
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const serve = (handler) => new Promise((resolve) => {
    const server = require('node:http').createServer(handler);
    server.listen(0, '127.0.0.1', () => { server.unref(); resolve('http://127.0.0.1:' + server.address().port); });
  });
  const mode = (p) => (fs.statSync(p).mode & 0o777).toString(8);`;

test("a page's files are its user's alone, in the page's folder, and go with it", { skip: process.platform === 'win32' && 'no modes' }, () => {
  const out = probe(`${START}
    let hold = null;
    protocol.handle('app-f', async (r) => { if (r.url.endsWith('late.css')) await new Promise((ok) => (hold = ok)); return new Response('body', { headers: { 'content-type': 'text/css' } }); });
    const [one, two] = [internal.documentFolder(), internal.documentFolder()];
    const ask = (name, document) => internal.resolveToFile('app-f://site/css/' + name, { resourceType: 'stylesheet', document });
    const [a, b, shared] = [await ask('a.css', one), await ask('a.css', two), await ask('a.css')];
    const spool = path.dirname(path.dirname(one));
    const modes = [spool, path.dirname(a), path.dirname(shared)].map(mode).concat([a, shared].map(mode));
    const late = ask('late.css', one);
    while (!hold) await wait(5);
    internal.dropDocument(one);
    await wait(200);
    hold();
    const answered = await late;
    await wait(50);
    return { modes, apart: a !== b && a.startsWith(internal.filesOf(one) + path.sep), answered, left: [one, a, b, shared].map((p) => fs.existsSync(p)) };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.modes, ['700', '700', '700', '600', '600']);
  assert.ok(out.apart, 'each page its own');
  assert.equal(out.answered, null, 'an answer that comes once its page is gone is not written');
  assert.deepEqual(out.left, [false, false, true, true]);
});

test("a private page's files, and an answer's that says no-store, lose their names once the page holds them", () => {
  const out = probe(`${START}
    const { session } = require('electron');
    const types = { 'a.css': 'text/css', 'a.png': 'image/png', 'a.js': 'application/javascript; charset=utf-8', 'a.woff2': 'font/woff2', 'a.mp4': 'video/mp4', 'secret.png': 'image/png', '': 'text/html' };
    const base = await serve((req, res) => {
      const name = req.url.slice(1);
      res.writeHead(200, { 'content-type': types[name], 'cache-control': name.startsWith('secret') ? 'no-store' : 'max-age=600' });
      res.end(name || '<p>home</p>');
    });
    const asked = async (ses) => {
      const document = internal.documentFolder();
      const named = {};
      for (const name of Object.keys(types).filter((n) => n)) {
        const at = await internal.resolveToFile(base + '/' + name, { session: ses, resourceType: 'image', document });
        named[name] = internal.isNameless(at);
        internal.dropName(at);
        if (fs.existsSync(at) === named[name]) named[name] = 'its name ' + (named[name] ? 'stays' : 'is gone');
      }
      return named;
    };
    const kept = session.fromPartition('persist:kept');
    kept.setHttpCache({ folder: fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-cache-')) });
    const answers = { kept: await asked(kept), memory: await asked(session.fromPartition('private')) };
    // Two answers of one address: the second a file of its own (the page may read the first), gone when both are held.
    const document = internal.documentFolder();
    const ask = () => internal.resolveToFile(base + '/secret.png', { session: kept, resourceType: 'image', document });
    const at = await ask();
    const first = fs.openSync(at, 'r');
    const ids = [fs.fstatSync(first).ino, (await ask(), fs.statSync(at).ino)];
    const names = [fs.existsSync(at), (internal.dropName(at), fs.existsSync(at)), (internal.dropName(at), fs.existsSync(at))];
    // Another file is not the page's to have removed.
    const other = path.join(document, 'other');
    fs.writeFileSync(other, 'x');
    internal.dropName(other);
    // A window's document: written again for another process that opens it, until its page is gone.
    const page = await internal.loadPage(base + '/', { session: session.fromPartition('private') });
    const document2 = [];
    const is = () => document2.push(fs.existsSync(page.file) && fs.readFileSync(page.file, 'utf8'));
    is(); internal.dropName(page.file); is(); internal.nameAgain(page.file); is(); internal.dropName(page.file); is();
    internal.dropDocument(page.folder);
    internal.nameAgain(page.file); is();
    return { ...answers, names, page: document2, apart: ids[0] !== ids[1], first: fs.readFileSync(first, 'utf8'), other: fs.existsSync(other) };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.kept, { 'a.css': false, 'a.png': false, 'a.js': false, 'a.woff2': false, 'a.mp4': false, 'secret.png': true });
  assert.deepEqual(out.memory, { 'a.css': true, 'a.png': true, 'a.js': true, 'a.woff2': false, 'a.mp4': false, 'secret.png': true });
  assert.deepEqual(out.page, ['<p>home</p>', false, '<p>home</p>', false, false]);
  assert.deepEqual([out.names, out.apart, out.first, out.other], [[true, true, false], true, 'secret.png', true]);
});

test('the spool of a process that crashed is removed, no other folder', { skip: process.platform === 'win32' && 'links need rights' }, () => {
  const out = probe(`${START}
    const { spawnSync } = require('node:child_process');
    const gone = spawnSync(process.execPath, ['-e', '']).pid;
    const at = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-leftovers-'));
    const names = { crashed: 'unbound-electron-schemes-' + gone + '-aB3dE6', running: 'unbound-electron-schemes-' + process.pid + '-aB3dE6', unknown: 'unbound-electron-schemes-aB3dE6', other: 'unbound-electron-schemes-' + gone + '-aB3dE6.txt' };
    for (const name of [...Object.values(names), 'elsewhere']) { fs.mkdirSync(path.join(at, name, 'https'), { recursive: true }); fs.writeFileSync(path.join(at, name, 'https', 'a'), 'x'); }
    // (A link of the name, to a folder that is not one; and one inside the crashed one's.)
    fs.symlinkSync(path.join(at, 'elsewhere'), path.join(at, 'unbound-electron-schemes-' + gone + '-link00'));
    fs.symlinkSync(path.join(at, 'elsewhere'), path.join(at, names.crashed, 'link'));
    await internal.dropLeftovers(at);
    const left = Object.fromEntries(Object.entries(names).map(([k, name]) => [k, fs.existsSync(path.join(at, name, 'https', 'a'))]));
    left.linked = fs.existsSync(path.join(at, 'elsewhere', 'https', 'a')) && fs.lstatSync(path.join(at, 'unbound-electron-schemes-' + gone + '-link00')).isSymbolicLink();
    fs.rmSync(at, { recursive: true });
    return left;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { crashed: false, running: true, unknown: true, other: true, linked: true });
});

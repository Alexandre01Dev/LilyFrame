'use strict';
// A session's HTTP cache as it is without a word of the application (lib/electron/http-cache.cjs): thirty kinds of answers and what comes between two of a
// page's requests, beside what Electron 44 asked its server and gave the page (fixtures/kept-answers). And where nothing is kept.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { built, appReport, probe } = require('./helpers.cjs');
const expected = require('./fixtures/kept-answers/expected.json');

/** Asked of the server where Electron gives what it kept: an error, or a redirect for a time, that says how long it is good for; the head or a part of a
 *  file it has whole; an answer to a request with an Authorization. Never the other way round. */
const ASKED_AGAIN = { read: ['a 404', 'a 500', '= with authorization'], came: ['f/a 302 to keep', 'f/a 404', 'f/a 500', 'm/a head between', 'm/a part between', 'm/with authorization'] };

test('what servers let a session keep is kept, and asked again, as under Electron', { skip: built ? false : 'FrogLight, the engine or the JS bridge not built', timeout: 90000 }, async () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-kept-'));
  try {
    const said = await appReport('kept-answers', 'KEPT', { DATA: folder }, 80000);
    assert.equal(said.failed, undefined);
    for (const [part, all] of Object.entries(expected)) {
      if (!ASKED_AGAIN[part]) { assert.deepEqual(said[part], all, part); continue; }
      for (const [name, answer] of Object.entries(all)) {
        if (ASKED_AGAIN[part].includes(name)) assert.ok(said[part][name].length >= answer.length, `${part}, ${name}`);
        else assert.deepEqual(said[part][name], answer, `${part}, ${name}`);
      }
    }
    const kept = fs.readdirSync(path.join(folder, 'http-cache', 'answers'));
    assert.ok(kept.length > 0 && (fs.statSync(path.join(folder, 'http-cache', 'answers')).mode & 0o077) === (process.platform === 'win32' ? 0o066 : 0), 'this user’s alone');
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test('nothing is kept of a session in memory, nor with --disable-http-cache; setHttpCache has the last word', () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-kept-'));
  try {
    const found = probe(`
      const { app, session } = require('electron'), http = require('node:http');
      app.setPath('userData', ${JSON.stringify(folder)});
      let came = 0;
      const server = http.createServer((q, a) => { came++; a.writeHead(200, { 'cache-control': 'max-age=600' }); a.end('x'); });
      await new Promise((d) => server.listen(0, '127.0.0.1', d));
      const at = 'http://127.0.0.1:' + server.address().port + '/';
      const { respond } = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'electron', 'protocol.cjs'))});
      const twice = async (ses, name) => { came = 0; for (let i = 0; i < 2; i++) { await respond(at + name, { method: 'GET', headers: {}, context: { session: ses, resourceType: 'xhr', initiator: at, fromPage: true } }); await ses._http.settled(); } return came; };
      const out = {};
      out.usual = await twice(session.defaultSession, 'a');
      out.persistent = await twice(session.fromPartition('persist:p'), 'a');
      out.memory = await twice(session.fromPartition('m'), 'a');
      const off = session.fromPartition('persist:off'); off.setHttpCache(null); out.off = await twice(off, 'a');
      app.commandLine.appendSwitch('disable-http-cache');
      out.switched = await twice(session.fromPartition('persist:q'), 'a');
      const said = session.fromPartition('persist:r'); said.setHttpCache({}); out.said = await twice(said, 'a');
      await session.defaultSession.clearStorageData(); out.left = (await session.defaultSession.getCacheSize()) > 0;
      await session.defaultSession.clearCache(); out.cleared = await session.defaultSession.getCacheSize();
      server.close();
      return out;`);
    assert.deepEqual([found.usual, found.persistent, found.memory, found.off, found.switched, found.said, found.left, found.cleared], [1, 1, 2, 2, 2, 1, true, 0], JSON.stringify(found));
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

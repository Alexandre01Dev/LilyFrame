'use strict';
// What a script of a page of the web may read of an app's own scheme: another origin's to it. By the scheme's privileges
// (Electron's documentation: each false unless the app says it) and CORS; the app's own pages read theirs as before. (What
// Electron answers where its documentation says nothing was not recorded: CORS is Chromium's of any `corsEnabled` scheme.)
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { probe } = require('./helpers.cjs');

const PROTOCOL = path.join(__dirname, '..', 'lib', 'electron', 'protocol.cjs');

test('a page of the web reads of an app\'s scheme what the app lets it', () => {
  const out = probe(`
    const http = require('node:http');
    const { protocol } = require('electron');
    const { respond } = require(${JSON.stringify(PROTOCOL)});
    const all = { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true };
    protocol.registerSchemesAsPrivileged([{ scheme: 'open-x', privileges: all }, { scheme: 'shut-x', privileges: { ...all, corsEnabled: false } }, { scheme: 'plain-x', privileges: { standard: true } }]);
    const asked = [];
    for (const s of ['open-x', 'shut-x', 'plain-x', 'none-x']) protocol.handle(s, (q) => { asked.push(q.url); const { pathname } = new URL(q.url); return new Response('own words', { headers: { 'content-type': 'text/plain', ...(pathname === '/all' ? { 'access-control-allow-origin': '*' } : {}) } }); });
    const server = http.createServer((q, r) => r.writeHead(302, { location: 'open-x://h/all', 'access-control-allow-origin': '*' }).end());
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    const ask = async (url, more = {}, from = 'http://page.test/') => {
      const a = await respond(url, { mode: more.mode, method: more.method, context: { resourceType: 'xhr', initiator: from, fromPage: true, ...more.context } });
      return !a ? 'nobody' : a.failed ? 'refused: ' + (a.console || a.failed.code).replace(/^.*?(scheme|CORS policy)/, '$1') : a.opaque ? 'opaque ' + a.bytes.length : (a.cors ? 'cors ' : 'basic ') + a.status + ' ' + a.bytes;
    };
    const redirect = 'http://127.0.0.1:' + server.address().port + '/';
    const out = {
      allowed: await ask('open-x://h/all'), notSaid: await ask('open-x://h/one'), opaque: await ask('open-x://h/one', { mode: 'no-cors' }), written: await ask('open-x://h/all', { method: 'PUT' }), sameOrigin: await ask('open-x://h/all', { mode: 'same-origin' }),
      shut: await ask('shut-x://h/all'), plain: await ask('plain-x://h/all'), plainOpaque: await ask('plain-x://h/all', { mode: 'no-cors' }), none: await ask('none-x://h/all'), sentOn: await ask(redirect),
      sandboxed: await ask('open-x://h/one', { context: { opaque: true } }), sandboxedPlain: await ask('plain-x://h/one', { context: { opaque: true } }), sandboxedInOwn: await ask('open-x://h/one', { context: { opaque: true } }, 'open-x://h/index.html'),
      data: await ask('open-x://h/one', {}, 'data:text/html,x'), blob: await ask('open-x://h/one', {}, 'blob:http://page.test/1'), nobody: await ask('open-x://h/one', {}, ''), blank: await ask('open-x://h/one', {}, 'about:srcdoc'),
      sandboxedAllowed: await ask('open-x://h/all', { context: { opaque: true } }),
      module: await ask('open-x://h/one', { context: { fromPage: false, resourceType: 'script', module: 'same-origin' } }), worker: await ask('open-x://h/all', { context: { fromPage: false, resourceType: 'script', askedAs: 'worker' } }),
      script: await ask('open-x://h/two', { context: { fromPage: false, resourceType: 'script' } }), ownModule: await ask('open-x://h/two', { context: { fromPage: false, resourceType: 'script', module: 'same-origin' } }, 'open-x://h/index.html'),
      own: await ask('open-x://h/one', {}, 'open-x://h/index.html'), file: await ask('plain-x://h/one', {}, 'file:///site/index.html'), browser: await ask('plain-x://h/one', { context: { browser: true, fromPage: false } }),
    };
    server.close();
    return { ...out, asked };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.allowed, 'cors 200 own words');
  assert.match(out.notSaid, /^refused: CORS policy: No 'Access-Control-Allow-Origin' header/);
  assert.equal(out.opaque, 'opaque 0');
  // Every page that is not the app's own, whatever it says it is: one of no origin has the origin `null`, as an app's address has.
  for (const what of ['sandboxed', 'sandboxedPlain', 'sandboxedInOwn', 'data', 'blob', 'nobody', 'blank', 'module', 'worker']) assert.match(out[what], /^refused/, what);
  assert.equal(out.sandboxedAllowed, 'cors 200 own words');
  // (A script's file is run, not read: any page may name it.)
  assert.deepEqual([out.script, out.ownModule], Array(2).fill('basic 200 own words'));
  for (const what of ['written', 'sameOrigin', 'shut', 'plain', 'plainOpaque', 'none', 'sentOn']) assert.match(out[what], /^refused/, what);
  assert.deepEqual([out.own, out.file, out.browser], Array(3).fill('basic 200 own words'));
  // (What the privileges refuse is never asked of the app's handler.)
  assert.ok(!out.asked.some((url) => /^(?:shut|none)-x/.test(url)), String(out.asked));
  assert.equal(out.asked.filter((url) => url.startsWith('plain-x')).length, 2);
});

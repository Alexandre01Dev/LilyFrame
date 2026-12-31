'use strict';
// A page's Content-Security-Policy holds for what the main process asks for it: a request it refuses is not made, at any
// address a redirect leads to, and the console says so as Chromium's does. (test/policy.test.cjs has whole pages.)
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { probe } = require('./helpers.cjs');

const PROTOCOL = path.join(__dirname, '..', 'lib', 'electron', 'protocol.cjs');

const { REFUSING } = require('./fixtures/policy-text/site.cjs');
const CHROMIUM = require('./fixtures/policy-text/chromium.json');

/** What a server of this machine was asked for, and what each request came to: `asks` [the context's `resourceType` and more,
 *  the path (of another site's after `other:`), the page's policy]. */
function made(asks) {
  return probe(`
    const http = require('node:http');
    const { respond } = require(${JSON.stringify(PROTOCOL)});
    const { policiesOf } = require(${JSON.stringify(path.join(path.dirname(PROTOCOL), 'csp.cjs'))});
    const asked = [];
    const server = http.createServer((q, r) => { asked.push(q.url); q.url.startsWith('/to/') ? r.writeHead(302, { location: other + q.url.slice(3) }).end() : r.end('x'); });
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    const at = 'http://127.0.0.1:' + server.address().port, other = 'http://localhost:' + server.address().port;
    const answers = [];
    for (const [context, file, header] of ${JSON.stringify(asks)}) {
      const url = file.startsWith('other:') ? other + file.slice(6) : at + file;
      const answer = await respond(url, { context: { initiator: at + '/page', policies: policiesOf(header), ...context }, destination: context.resourceType === 'subFrame' ? 'iframe' : null });
      answers.push(answer.failed ? { failed: answer.failed, says: (answer.console || '').replaceAll(at, 'http://page.test').replaceAll(other, 'http://other.test') } : { status: answer.status });
    }
    return { asked, answers };`);
}
const image = { resourceType: 'image' }, script = { resourceType: 'script' };

test('a request a policy refuses is not made, and one it lets through is', () => {
  const { asked, answers, error } = made([
    [image, '/refused', "default-src 'none'"],
    [image, '/let', "img-src 'self'"],
    [script, '/script', "script-src 'none'"],
    [script, '/nonce', "script-src 'nonce-a'"],
    [image, '/nobody', ''],
    [{ ...image, browser: true }, '/browser', "default-src 'none'"],
    [{ resourceType: 'mainFrame' }, '/page', "default-src 'none'"],
  ]);
  assert.equal(error, undefined);
  assert.deepEqual(asked, ['/let', '/nonce', '/nobody', '/browser', '/page']);
  assert.deepEqual([answers[0].failed, answers[2].failed].map((f) => [f.errno, f.code]), Array(2).fill([-30, 'ERR_BLOCKED_BY_CSP']));
});

test('a policy holds where a redirect leads', () => {
  const { asked, answers } = made([[image, '/to/there', "img-src 'self'"]]);
  assert.deepEqual(asked, ['/to/there']);
  assert.equal(answers[0].failed.code, 'ERR_BLOCKED_BY_CSP');
});

test("'self' is the address the policy came with, in a sandbox too", () => {
  // (chromium.json, `selves`: a page of the site in a sandbox, a srcdoc and a data: page each had their picture of 'self', none
  // that of another site.)
  assert.deepEqual(CHROMIUM.selves, ['data', 'framed', 'page', 'sandboxed', 'sandboxed-srcdoc', 'srcdoc']);
  const { asked } = made([[{ ...image, opaque: true }, '/own', "img-src 'self'"], [{ ...image, opaque: true }, 'other:/other', "img-src 'self'"]]);
  assert.deepEqual(asked, ['/own']);
});

test('the console says what Chromium 159 says', () => {
  const KINDS = {
    image: [image, 'other:/img/1'], script: [script, 'other:/js/1'], sheet: [{ resourceType: 'stylesheet' }, 'other:/css/1'], font: [{ resourceType: 'font' }, 'other:/font/1'],
    film: [{ resourceType: 'media', askedAs: 'video' }, 'other:/film/1'], fetch: [{ resourceType: 'xhr', fromPage: true }, 'other:/json/1'], frame: [{ resourceType: 'subFrame' }, 'other:/page/1'],
    worker: [{ ...script, askedAs: 'worker' }, '/js/worker.js'], 'sent on': [image, '/to/img/1'],
  };
  for (const [policy, header] of Object.entries(REFUSING)) {
    const names = Object.keys(KINDS), { answers } = made(names.map((name) => [...KINDS[name], header]));
    names.forEach((name, i) => {
      // (Of a fetch it says a second line, `Fetch API cannot load`: not said here.)
      const [first] = CHROMIUM.says[`${name}, ${policy}`];
      assert.equal(answers[i].says, first && first.trim(), `${name}, ${policy}`);
    });
  }
});

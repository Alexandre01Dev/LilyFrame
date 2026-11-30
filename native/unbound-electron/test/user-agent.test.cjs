'use strict';
// The user agents, as Electron chains them: a page's (webContents.userAgent, Electron's property) is its session's until
// it is set, a session's is app.userAgentFallback until it is set, and that is the default until an app sets it.
// Bitwarden reads `win.webContents.userAgent` to load its page, and stopped on `undefined.replace` while unbound had
// only getUserAgent().
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');

function probe(body) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 20000 }));
}

test('webContents.userAgent, the session’s, app.userAgentFallback: one default, each following the one above it', () => {
  const out = probe(`
    const { app, BrowserWindow, session } = require('electron');
    const wc = new BrowserWindow({ show: false }).webContents;
    const other = session.fromPartition('persist:other');
    const seen = {};
    seen.page = wc.userAgent;
    seen.same = wc.userAgent === wc.getUserAgent() && wc.userAgent === session.defaultSession.getUserAgent() && wc.userAgent === app.userAgentFallback;
    seen.cleaned = wc.userAgent.replace(/Electron\\/\\S+ /, '');
    app.userAgentFallback = 'Fallback/1';
    seen.afterFallback = [wc.userAgent, other.getUserAgent()];
    session.defaultSession.setUserAgent('Session/2');
    seen.afterSession = [wc.userAgent, other.getUserAgent()];
    wc.userAgent = 'Page/3';
    seen.afterPage = [wc.userAgent, wc.getUserAgent(), session.defaultSession.getUserAgent()];
    app.userAgentFallback = '';
    seen.fallbackCleared = app.userAgentFallback === seen.page;
    return seen;`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(typeof out.page, 'string');
  assert.match(out.page, /^Mozilla\/5\.0 \(.+\) AppleWebKit\/537\.36 \(KHTML, like Gecko\) .*Electron\/\d+\.\d+\.\d+ Safari\/537\.36$/);
  assert.equal(out.same, true, 'one default for the page, its session and the app');
  assert.doesNotMatch(out.cleaned, /Electron\//);
  assert.deepEqual(out.afterFallback, ['Fallback/1', 'Fallback/1'], 'the sessions and pages without their own follow the fallback');
  assert.deepEqual(out.afterSession, ['Session/2', 'Fallback/1'], 'a page follows its session');
  assert.deepEqual(out.afterPage, ['Page/3', 'Page/3', 'Session/2'], 'a page’s own');
  assert.equal(out.fallbackCleared, true, 'an empty fallback is the default again');
});

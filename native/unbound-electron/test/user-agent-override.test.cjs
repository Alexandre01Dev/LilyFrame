'use strict';
// The user agent the user gives (UNBOUND_ELECTRON_USER_AGENT, or Chromium's `--user-agent=` switch) stands in for the
// default one, as Chromium's switch does: app.userAgentFallback, a session's and a webContents' user agent start from it,
// and an app's own changes still apply on top of it. Nothing is supplied by default: without the setting the default
// user agent is LilyFrame's own.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');

/** `body` run in a main process of its own, with `env` and `args` (no window is loaded, so no FrogLight starts). */
function probe(body, env = {}, args = []) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
process.emitWarning = () => {};
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  const childEnv = { ...process.env, ...env };
  if (!('UNBOUND_ELECTRON_USER_AGENT' in env)) delete childEnv.UNBOUND_ELECTRON_USER_AGENT;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script, '--', ...args], { encoding: 'utf8', timeout: 20000, env: childEnv }));
}

const READ = `
  const { app, session, BrowserWindow } = require('electron');
  const wc = new BrowserWindow({ show: false }).webContents; // (a WebContentsView has no page of its own on this branch yet)
  const out = { fallback: app.userAgentFallback, session: session.defaultSession.getUserAgent(), page: wc.getUserAgent() };
  app.userAgentFallback = app.userAgentFallback + ' SomeApp/1.2';
  out.appended = app.userAgentFallback;
  out.pageAfter = wc.getUserAgent();
  return out;`;

test('the user agent the user gives stands in for the default one; an app still builds on it', () => {
  const plain = probe(READ);
  assert.equal(plain.error, undefined, plain.error);
  assert.match(plain.fallback, /LilyFrame\//, 'without the setting, the default user agent is LilyFrame’s own');

  const own = 'Example/9.9 (the user’s own)';
  const env = probe(READ, { UNBOUND_ELECTRON_USER_AGENT: own });
  assert.equal(env.error, undefined, env.error);
  assert.equal(env.fallback, own, 'UNBOUND_ELECTRON_USER_AGENT replaces the default user agent');
  assert.equal(env.session, own, 'a session without a user agent of its own uses it');
  assert.equal(env.page, own, 'a webContents without a user agent of its own uses it');
  assert.equal(env.appended, `${own} SomeApp/1.2`, 'an app that appends to the fallback appends to the user’s');
  assert.equal(env.pageAfter, `${own} SomeApp/1.2`);

  const arg = probe(READ, {}, [`--user-agent=${own}`]);
  assert.equal(arg.error, undefined, arg.error);
  assert.equal(arg.fallback, own, 'Chromium’s --user-agent= switch replaces it too');

  const blank = probe(READ, { UNBOUND_ELECTRON_USER_AGENT: '   ' });
  assert.equal(blank.fallback, plain.fallback, 'an empty setting leaves the default');
});

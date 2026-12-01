'use strict';
// An iframe of another origin in a page from the web, as Chromium runs it and Electron reports it. The page is served
// from http://127.0.0.1:PORT and the frame from http://localhost:PORT (test/fixtures/cross-origin-frame), as claude.ai
// is served with Turnstile's challenge frame. Checked:
// - the subframe's Electron events (`frame-created`, `did-frame-navigate` with isMainFrame false,
//   `did-frame-finish-load`), `mainFrame.framesInSubtree`, and webRequest's `subFrame`;
// - each realm's origin, and HTML's cross-origin WindowProxy both ways (contentDocument null, SecurityError);
// - postMessage both ways with event.origin and event.source;
// - each origin's cookies, kept apart;
// - a classic script of the other origin in the page.
// It runs in a window, in a WebContentsView, and in a WebContentsView drawn in its window's process
// (UNBOUND_ELECTRON_VIEWS=inprocess). It is skipped when FrogLight, the engine or the JS bridge is not built. Only
// local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');

const built = (() => {
  try {
    return !!(froglightPath() && enginePath() && bridgePath());
  } catch {
    return false;
  }
})();

/** The fixture app's `FRAMES` report; `env` added to its environment. */
async function framesReport(env) {
  const app = path.join(__dirname, 'fixtures', 'cross-origin-frame');
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), app], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--hidden"]', ...env },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let out = '';
  let err = '';
  child.stdout.on('data', (d) => (out += d));
  child.stderr.on('data', (d) => (err += d));
  const code = await new Promise((resolve) => {
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      resolve('timeout');
    }, 80000);
    child.on('exit', (c) => {
      clearTimeout(timer);
      resolve(c);
    });
  });
  const line = out.split('\n').find((l) => l.startsWith('FRAMES '));
  assert.ok(line, `no report (exit ${code})\n${out}\n${err.slice(-4000)}`);
  return JSON.parse(line.slice('FRAMES '.length));
}

function assertFrames(report) {
  const { seen } = report;
  assert.equal(seen.error, undefined, seen.error);
  assert.equal(seen.timedOut, undefined, JSON.stringify(report));
  assert.equal(seen.origin, 'PAGE');
  assert.equal(seen.api, 'api.js ran', "a classic script of another origin runs in the page");
  assert.equal(seen.dynamicApi, 'load 2', "the same script added by a script, with a query, loads and runs too");
  assert.equal(seen.cookie, 'pageSide=1', "the page has its own origin's cookies only");
  // The frame, in a JS world of its own: its origin, its own cookies, and the page around it reached only as HTML's
  // cross-origin WindowProxy.
  assert.deepEqual(seen.fromFrame, {
    kind: 'hello',
    origin: 'OTHER',
    href: 'OTHER/frame.html',
    cookie: 'frameSide=2; frameScript=3',
    name: 'widget',
    parentDocument: 'SecurityError',
    topLocation: 'SecurityError',
    parentIsTop: true,
  });
  assert.equal(seen.helloOrigin, 'OTHER', "the frame's message says its origin");
  assert.equal(seen.contentDocument, 'null', "another origin's contentDocument is null");
  assert.equal(seen.contentWindowDocument, 'SecurityError');
  assert.equal(seen.contentWindowLocation, 'SecurityError');
  assert.equal(seen.echo, 'echo ping (PAGE) from OTHER', "the frame heard the page from its origin, and answered through event.source");
  // Electron's view of it: a subframe of the page, loaded through the session as a subFrame request.
  const navigations = report.events.filter((e) => e[0] === 'did-frame-navigate');
  assert.deepEqual(navigations, [
    ['did-frame-navigate', 'PAGE/index.html', 200, 'OK', true, true, true],
    ['did-frame-navigate', 'OTHER/frame.html', 200, 'OK', false, true, true],
  ]);
  assert.deepEqual(report.events.filter((e) => e[0] === 'frame-created'), [['frame-created', 'OTHER/frame.html', 'widget']]);
  assert.ok(report.events.some((e) => e[0] === 'did-frame-finish-load' && e[1] === false), JSON.stringify(report.events));
  assert.deepEqual(report.tree, [
    { url: 'PAGE/index.html', origin: 'PAGE', name: '', main: true, parentIsMain: false },
    { url: 'OTHER/frame.html', origin: 'OTHER', name: 'widget', main: false, parentIsMain: true },
  ]);
  const types = Object.fromEntries(report.requests.map(([url, type, main]) => [url, [type, main]]));
  assert.deepEqual(types['OTHER/frame.html'], ['subFrame', false], "the frame's document is a subFrame request, details.frame the subframe");
  assert.deepEqual(types['PAGE/index.html'], ['mainFrame', true]);
  assert.deepEqual(types['OTHER/lib/api.js'], ['script', true]);
  assert.deepEqual(types['OTHER/lib/api.js?render=explicit'], ['script', true]);
  assert.deepEqual(report.cookies, { page: ['pageSide=1'], other: ['frameScript=3', 'frameSide=2'] });
}

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test("a page from the web in a window has an iframe of another origin, run as Chromium runs it", { skip, timeout: 90000 }, async () => {
  assertFrames(await framesReport({}));
});

test("a WebContentsView's page from the web has an iframe of another origin, run as Chromium runs it", { skip, timeout: 90000 }, async () => {
  assertFrames(await framesReport({ REMOTE_PAGE_VIEW: '1' }));
});

test("a WebContentsView's page drawn in its window's process has an iframe of another origin, and another origin's script", { skip, timeout: 90000 }, async () => {
  assertFrames(await framesReport({ REMOTE_PAGE_VIEW: '1', UNBOUND_ELECTRON_VIEWS: 'inprocess' }));
});

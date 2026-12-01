'use strict';
// A page from the web, and an iframe of another origin in it, run while their requests are under way, as Chromium's
// renderer runs while its network service answers (test/fixtures/slow-fetch: each answer comes 800 ms after its
// request). Each realm asks for a fetch, an asynchronous XMLHttpRequest and an img of the other origin at once, a timer
// of 20 ms running meanwhile. Checked: everything comes, at the same time rather than one after the other, and the
// timer never waits for an answer. Before, each request of the web that the main process answers (a page from the web
// and its frames: its own origin's, and all of an iframe's) waited for its answer, the window with it: the timer
// waited 800 ms and more, the three answers came 2.4 s after they were asked, and the server never had two of them at
// once. Claude's sign-in challenge (an iframe from the web, its pictures fetched one at a time) took a click 5 to 10 s
// later. It runs in a window and in a WebContentsView. It is skipped when FrogLight, the engine or the JS bridge is not
// built. Only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const DELAY = 800;

const built = (() => {
  try {
    return !!(froglightPath() && enginePath() && bridgePath());
  } catch {
    return false;
  }
})();

/** The fixture app's `SLOW` report; `env` added to its environment. */
async function slowReport(env) {
  const app = path.join(__dirname, 'fixtures', 'slow-fetch');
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
  const line = out.split('\n').find((l) => l.startsWith('SLOW '));
  assert.ok(line, `no report (exit ${code})\n${out}\n${err.slice(-4000)}`);
  return JSON.parse(line.slice('SLOW '.length));
}

function assertRealm(name, seen) {
  assert.ok(seen, `${name}: no report`);
  const { fetch, xhr, image, took, gap } = seen;
  assert.deepEqual({ fetch, xhr, image }, { fetch: 'slow fetch', xhr: 'slow xhr', image: 'load 3x2' }, `${name}: what came`);
  // (One answer's time and some, not three's; the timer kept its pace, give or take a loaded machine's frame.)
  assert.ok(took < DELAY * 1.8, `${name}: everything came ${took} ms after it was asked (one answer takes ${DELAY})`);
  assert.ok(gap < DELAY * 0.6, `${name}: its 20 ms timer waited ${gap} ms`);
}

function assertSlow(report) {
  assert.equal(report.error, undefined, report.error);
  assert.equal(report.timedOut, undefined, JSON.stringify(report));
  assertRealm('page', report.page);
  assertRealm('frame', report.frame);
  assert.ok(report.mostAtOnce >= 3, `the server had at most ${report.mostAtOnce} requests under way at once`);
}

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test("a window's page from the web and its iframe run while their requests are under way", { skip, timeout: 90000 }, async () => {
  assertSlow(await slowReport({}));
});

test("a WebContentsView's page from the web and its iframe run while their requests are under way", { skip, timeout: 90000 }, async () => {
  assertSlow(await slowReport({ REMOTE_PAGE_VIEW: '1' }));
});

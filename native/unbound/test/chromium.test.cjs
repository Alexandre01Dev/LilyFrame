'use strict';
// unbound-chromium: Chrome's command line as it reads it, and what it refuses.

const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { parseChromeArgs, toUrl } = require('../lib/chrome-args.cjs');

const SHIM = path.join(__dirname, '..', 'bin', 'unbound-chromium.js');

test('--app, the window\'s size and position, headless, full screen', () => {
  const a = parseChromeArgs(['--app=http://127.0.0.1:1420/', '--window-size=800,600', '--window-position=10,-20', '--headless=new', '--kiosk', '--no-first-run', '--user-data-dir=/tmp/p']);
  assert.equal(a.url, 'http://127.0.0.1:1420/');
  assert.deepEqual([a.width, a.height, a.x, a.y], [800, 600, 10, -20]);
  assert.equal(a.headless, true);
  assert.equal(a.fullscreen, true);
  assert.equal(a.userDataDir, '/tmp/p');
  assert.deepEqual(a.ignored, ['--no-first-run', '--user-data-dir=/tmp/p']);
  assert.deepEqual(a.unsupported, []);
});

test('a URL or a path given alone is opened; the first only', () => {
  const a = parseChromeArgs(['https://example.com', 'page.html'], path.join(path.sep, 'apps', 'x'));
  assert.equal(a.url, 'https://example.com');
  assert.equal(a.urls.length, 2);
  assert.match(a.urls[1], /^file:\/\/\/.*page\.html$/);
  if (process.platform === 'win32') assert.match(toUrl(String.raw`C:\a\b.html`), /^file:\/\/\/C:\/a\/b\.html$/);
  assert.equal(toUrl('about:blank'), 'about:blank');
});

test('the DevTools protocol is refused with code 3, said why; --version answers', () => {
  const a = parseChromeArgs(['--remote-debugging-port=9222', '--strange-flag']);
  assert.deepEqual(a.unsupported, ['--remote-debugging-port=9222']);
  assert.deepEqual(a.unknown, ['--strange-flag']);
  const r = spawnSync(process.execPath, [SHIM, '--remote-debugging-port=0', 'about:blank'], { encoding: 'utf8' });
  assert.equal(r.status, 3);
  assert.match(r.stderr, /not yet: --remote-debugging-port=0/);
  const v = spawnSync(process.execPath, [SHIM, '--version'], { encoding: 'utf8' });
  assert.equal(v.status, 0);
  assert.match(v.stdout, /^unbound-chromium \d+\.\d+\.\d+/);
});

'use strict';
// The main process killed while a page keeps its thread for good: the page's process leaves within seconds, as Chromium's
// renderers do when their channel closes. Its loop alone saw the end of the link: such a page went on for hours, a whole
// core of the machine for nobody (six of them, 2026-12-22).
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { built } = require('./helpers.cjs');

const ROOT = path.join(__dirname, '..');
const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

test('a page that never gives its thread back leaves with its main process', { skip: !built && 'FrogLight is not built' }, async () => {
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(__dirname, 'fixtures', 'main-gone')], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--hidden"]' },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let page = 0;
  try {
    let out = '';
    let err = '';
    page = await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`the page never said it was busy\n${out}\n${err.slice(-3000)}`)), 40000);
      // (The page's console goes to the app's stderr.)
      const heard = () => {
        const said = /^page (\d+)$/m.exec(out);
        if (said && (out + err).includes('busy from now on')) resolve((clearTimeout(timer), Number(said[1])));
      };
      child.stdout.on('data', (d) => ((out += d), heard()));
      child.stderr.on('data', (d) => ((err += d), heard()));
      child.on('exit', (code) => reject((clearTimeout(timer), new Error(`exit ${code}\n${err.slice(-3000)}`))));
    });
    assert.ok(page > 0 && alive(page));
    await new Promise((resolve) => setTimeout(resolve, 600));
    child.removeAllListeners('exit');
    child.kill('SIGKILL');
    const until = Date.now() + 10000;
    while (alive(page) && Date.now() < until) await new Promise((resolve) => setTimeout(resolve, 100));
    assert.ok(!alive(page), 'the page goes on without its main process');
  } finally {
    child.kill('SIGKILL');
    if (page && alive(page)) process.kill(page, 'SIGKILL');
  }
});

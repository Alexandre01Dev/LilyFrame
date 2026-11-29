'use strict';
// lib/js-flags.cjs: Electron's --js-flags split into the V8 flags a Node takes, unbound-electron's own flags before the
// app's, a utility process started with them, the main process started again with the ones it lacks.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { RUNTIME_DEFAULT, splitFlags, nodeArgs, runtimeFlags, utilityExecArgv, mainRestartArgs } = require('../lib/js-flags.cjs');

const once = (emitter, name) => new Promise((resolve) => emitter.once(name, resolve));

test("a --js-flags value: V8's flags, whatever the spaces between them", () => {
  assert.deepEqual(splitFlags('  --expose-gc\t--max-old-space-size=100 \n'), ['--expose-gc', '--max-old-space-size=100']);
  assert.deepEqual(splitFlags(''), []);
  assert.deepEqual(splitFlags(undefined), []);
});

test('arguments for a Node: each --js-flags (= or a separate value) replaced by its flags, the rest in place', () => {
  assert.deepEqual(nodeArgs(['--inspect-port=0', '--js-flags=--expose-gc  --stack-size=900', '--trace-warnings', '--js-flags', '--a --b']), [
    '--inspect-port=0',
    '--expose-gc',
    '--stack-size=900',
    '--trace-warnings',
    '--a',
    '--b',
  ]);
  assert.deepEqual(nodeArgs(undefined), []);
  // (A --js-flags with nothing after it is left as it is: Node says it is wrong, as it would.)
  assert.deepEqual(nodeArgs(['--js-flags']), ['--js-flags']);
});

test("unbound-electron's own flags: the default, UNBOUND_ELECTRON_JS_FLAGS instead, none when it is empty", () => {
  assert.deepEqual(runtimeFlags({}), splitFlags(RUNTIME_DEFAULT));
  assert.deepEqual(runtimeFlags({ UNBOUND_ELECTRON_JS_FLAGS: '--optimize-for-size  --max-semi-space-size=2' }), ['--optimize-for-size', '--max-semi-space-size=2']);
  assert.deepEqual(runtimeFlags({ UNBOUND_ELECTRON_JS_FLAGS: '' }), []);
  // (First, so that the app's own win: V8 takes the last of a flag given twice.)
  assert.deepEqual(utilityExecArgv(['--js-flags=--max-semi-space-size=4'], { UNBOUND_ELECTRON_JS_FLAGS: '--max-semi-space-size=1' }), [
    '--max-semi-space-size=1',
    '--max-semi-space-size=4',
  ]);
});

test("the main process started again: with the flags its Node lacks, its own kept, none when it has them all", () => {
  const env = { UNBOUND_ELECTRON_JS_FLAGS: '--max-semi-space-size=1' };
  const base = { execPath: '/n/node', script: '/u/bin/unbound-electron.js', env };
  assert.deepEqual(mainRestartArgs({ ...base, execArgv: ['--inspect'], args: ['/app', '--js-flags=--expose-gc --max-semi-space-size=1', 'x'] }), [
    '/n/node',
    '--max-semi-space-size=1',
    '--expose-gc',
    '--inspect',
    '/u/bin/unbound-electron.js',
    '/app',
    '--js-flags=--expose-gc --max-semi-space-size=1',
    'x',
  ]);
  assert.equal(mainRestartArgs({ ...base, execArgv: ['--max-semi-space-size=1', '--expose-gc'], args: ['/app', '--js-flags=--expose-gc'] }), null);
  assert.equal(mainRestartArgs({ ...base, env: { UNBOUND_ELECTRON_JS_FLAGS: '' }, execArgv: [], args: ['/app'] }), null);
});

test('a utility process: started with --js-flags as VS Code passes them, and with a small young generation', async () => {
  const { utilityProcess } = require('../lib/electron/utility.cjs');
  const module = path.join(__dirname, 'fixtures', 'flags-utility.mjs');
  const ask = async (execArgv, flags) => {
    const saved = process.env.UNBOUND_ELECTRON_JS_FLAGS;
    if (flags === undefined) delete process.env.UNBOUND_ELECTRON_JS_FLAGS;
    else process.env.UNBOUND_ELECTRON_JS_FLAGS = flags;
    try {
      const child = utilityProcess.fork(module, [], { execArgv, stdio: 'inherit' });
      const exited = once(child, 'exit');
      child.postMessage('go');
      const reply = await once(child, 'message');
      assert.equal(await exited, 0);
      return reply;
    } finally {
      if (saved === undefined) delete process.env.UNBOUND_ELECTRON_JS_FLAGS;
      else process.env.UNBOUND_ELECTRON_JS_FLAGS = saved;
    }
  };
  // (Node refuses `--js-flags` itself: "bad option".)
  const given = await ask(['--js-flags=--expose-gc'], undefined);
  assert.equal(given.gc, 'function');
  assert.deepEqual(given.execArgv, [...splitFlags(RUNTIME_DEFAULT), '--expose-gc']);
  const small = await ask([], '--max-semi-space-size=1');
  const large = await ask([], '--max-semi-space-size=16');
  assert.ok(small.youngMB <= 3, `young generation of ${small.youngMB} MB with semi-spaces of 1 MB`);
  assert.ok(large.youngMB > small.youngMB * 2, `${large.youngMB} MB with 16 MB, against ${small.youngMB} MB with 1 MB`);
});

test('the main process: started again in place with its flags, and the app sees none of the restart', () => {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-js-flags-')));
  try {
    const main = path.join(dir, 'main.cjs');
    fs.writeFileSync(main, "process.stdout.write(JSON.stringify({ execArgv: process.execArgv, argv: process.argv.slice(1), gc: typeof gc, marked: 'UNBOUND_ELECTRON_JS_FLAGS_SET' in process.env }));\nprocess.exit(0);\n");
    const run = (args, env) => {
      const r = spawnSync(process.execPath, [path.join(__dirname, '..', 'bin', 'unbound-electron.js'), main, ...args], {
        encoding: 'utf8',
        env: { ...process.env, UNBOUND_ELECTRON_BRIDGE_CHECK: '0', ...env },
      });
      assert.equal(r.status, 0, r.stderr);
      return JSON.parse(r.stdout);
    };
    const seen = run(['--js-flags=--expose-gc', 'more'], { UNBOUND_ELECTRON_JS_FLAGS: '--max-semi-space-size=1' });
    if (typeof process.execve === 'function') {
      assert.deepEqual(seen.execArgv, ['--max-semi-space-size=1', '--expose-gc']);
      assert.equal(seen.gc, 'function');
    }
    assert.deepEqual(seen.argv, [main, '--js-flags=--expose-gc', 'more'], "the app's arguments as given");
    assert.equal(seen.marked, false, 'the mark of the second start is not left to the app and its children');
    const none = run([], { UNBOUND_ELECTRON_JS_FLAGS: '' });
    assert.deepEqual(none.execArgv, []);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

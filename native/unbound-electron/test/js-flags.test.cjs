'use strict';
// lib/js-flags.cjs: Electron's --js-flags split into the V8 flags a Node takes, unbound-electron's own flags before the
// app's, a utility process started with them, the main process started again with the ones it lacks, the app's forks
// of this Node given the ones they lack.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { RUNTIME_DEFAULT, splitFlags, nodeArgs, runtimeFlags, utilityExecArgv, mainRestartArgs, forkOptions } = require('../lib/js-flags.cjs');

const once = (emitter, name) => new Promise((resolve) => emitter.once(name, resolve));

test('compact Node heaps only on a tested runtime, respecting explicit flags', () => {
  const env = { UNBOUND_ELECTRON_COMPACT_HEAP: '1' };
  const compact = runtimeFlags(env, '14.6.202.34-node.24');
  for (const flag of ['--memory-saver-mode', '--flush-baseline-code', '--bytecode-old-age=3', '--no-memory-pool']) {
    assert.ok(compact.includes(flag));
  }
  if (process.versions.v8.startsWith('14.6.')) {
    const child = spawnSync(process.execPath, [...compact, '-e', 'process.exit(0)'], { encoding: 'utf8' });
    assert.equal(child.status, 0, child.stderr);
  }
  assert.deepEqual(runtimeFlags(env, '13.1.0'), [RUNTIME_DEFAULT]);
  assert.deepEqual(runtimeFlags({}, '14.6.0'), [RUNTIME_DEFAULT]);
  assert.deepEqual(runtimeFlags({ ...env, UNBOUND_ELECTRON_JS_FLAGS: '' }, '14.6.0'), []);
});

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
        // (No app bundle: this app is named after its scratch folder, and a bundle for it would outlive the folder.
        // The restart for the flags alone is what is checked here; test/app-bundle.test.cjs checks the bundle's.)
        env: { ...process.env, UNBOUND_ELECTRON_BRIDGE_CHECK: '0', UNBOUND_ELECTRON_APP_BUNDLE: '0', ...env },
      });
      assert.equal(r.status, 0, r.stderr);
      return JSON.parse(r.stdout);
    };
    const seen = run(['--js-flags=--expose-gc', 'more'], { UNBOUND_ELECTRON_JS_FLAGS: '--max-semi-space-size=1' });
    if (process.platform !== 'win32' && typeof process.execve === 'function') {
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

test("a fork of this Node by the app: given unbound-electron's flags it lacks, before its own, and nothing else", () => {
  const env = { UNBOUND_ELECTRON_JS_FLAGS: '--max-semi-space-size=1 --expose-gc' };
  const at = { execPath: '/n/node', execArgv: [], env };
  // A language server's fork: an execArgv of its own, the rest of its options kept.
  assert.deepEqual(forkOptions({ execArgv: ['--max-old-space-size=3072'], cwd: '/w', silent: true }, at), {
    execArgv: ['--max-semi-space-size=1', '--expose-gc', '--max-old-space-size=3072'],
    cwd: '/w',
    silent: true,
  });
  // No execArgv: the parent's, as Node forks it, with the flags it lacks.
  assert.deepEqual(forkOptions(undefined, { ...at, execArgv: ['--expose-gc', '--inspect=0'] }), { execArgv: ['--max-semi-space-size=1', '--expose-gc', '--inspect=0'] });
  // A flag the child is given already is its own: in its execArgv (V8's `_` spelling, inside a --js-flags), or in its
  // NODE_OPTIONS (the fork's env, else this process's).
  assert.deepEqual(forkOptions({ execArgv: ['--max_semi_space_size=16'] }, at), { execArgv: ['--expose-gc', '--max_semi_space_size=16'] });
  assert.equal(forkOptions({ execArgv: ['--js-flags=--expose-gc --max-semi-space-size=4'] }, at), null);
  assert.equal(forkOptions({ env: { NODE_OPTIONS: '--max-semi-space-size=8 --expose-gc' } }, at), null);
  assert.equal(forkOptions({}, { ...at, env: { ...env, NODE_OPTIONS: '--expose-gc --max-semi-space-size=2' } }), null);
  // Another executable, or no flags of unbound-electron's: as asked.
  assert.equal(forkOptions({ execPath: '/usr/local/bin/node' }, at), null);
  assert.deepEqual(forkOptions({ execPath: '/n/node' }, at), { execPath: '/n/node', execArgv: ['--max-semi-space-size=1', '--expose-gc'] });
  assert.equal(forkOptions({}, { ...at, env: { UNBOUND_ELECTRON_JS_FLAGS: '' } }), null);
});

test("child_process.fork once installed: every call shape forks with the flags, an ES module's import included", () => {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-fork-flags-')));
  try {
    const child = path.join(dir, 'child.cjs');
    fs.writeFileSync(child, 'process.send({ execArgv: process.execArgv, argv: process.argv.slice(2) }, () => process.exit(0));\n');
    const parent = path.join(dir, 'parent.cjs');
    fs.writeFileSync(
      parent,
      `const flags = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'js-flags.cjs'))});
const refusal = (fork) => { try { fork(${JSON.stringify(child)}, 'not a list'); } catch (e) { return e.code; } return null; };
const before = refusal(require('node:child_process').fork);
flags.installForkFlags();
flags.installForkFlags();
const cp = require('node:child_process');
const ask = (child) => new Promise((resolve, reject) => { child.once('message', resolve); child.once('error', reject); });
(async () => {
  const esm = await import('node:child_process');
  const child = ${JSON.stringify(child)};
  const seen = {
    same: esm.fork === cp.fork && esm.default.fork === cp.fork,
    bare: await ask(cp.fork(child)),
    args: await ask(cp.fork(child, ['a', 'b'])),
    options: await ask(cp.fork(child, { execArgv: ['--stack-size=900'] })),
    both: await ask(esm.fork(child, ['c'], { execArgv: ['--max-semi-space-size=4'] })),
    nullArgs: await ask(cp.fork(child, null, { execArgv: [] })),
  };
  seen.refused = [before, refusal(cp.fork)];
  process.stdout.write(JSON.stringify(seen));
})();
`,
    );
    const r = spawnSync(process.execPath, [parent], { encoding: 'utf8', env: { ...process.env, UNBOUND_ELECTRON_JS_FLAGS: '--max-semi-space-size=1', NODE_OPTIONS: '' } });
    assert.equal(r.status, 0, r.stderr);
    const seen = JSON.parse(r.stdout);
    assert.equal(seen.same, true, 'an ES module imports the wrapped fork');
    assert.deepEqual(seen.bare, { execArgv: ['--max-semi-space-size=1'], argv: [] });
    assert.deepEqual(seen.args, { execArgv: ['--max-semi-space-size=1'], argv: ['a', 'b'] });
    assert.deepEqual(seen.options, { execArgv: ['--max-semi-space-size=1', '--stack-size=900'], argv: [] });
    assert.deepEqual(seen.both, { execArgv: ['--max-semi-space-size=4'], argv: ['c'] }, "the child's own flag wins: none added");
    assert.deepEqual(seen.nullArgs, { execArgv: ['--max-semi-space-size=1'], argv: [] });
    assert.ok(seen.refused[0], 'Node refuses a wrong call');
    assert.equal(seen.refused[1], seen.refused[0], 'a wrong call refused by Node as it would be');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

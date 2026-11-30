'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { utilityProcess } = require('../lib/electron/utility.cjs');
const { MessageChannelMain } = require('../lib/electron/ports.cjs');

const MODULE = path.join(__dirname, 'fixtures', 'echo-utility.mjs');
const once = (emitter, name) => new Promise((resolve) => emitter.once(name, resolve));

test('a utility process: its module, its parent port, a MessagePort given to it, its exit', async () => {
  const child = utilityProcess.fork(MODULE, ['--flag', 'value'], { serviceName: 'echo', stdio: 'inherit' });
  await once(child, 'spawn');
  assert.equal(typeof child.pid, 'number');

  child.postMessage({ n: 1, bytes: new Uint8Array([1, 2]), when: new Date(5) });
  const reply = await once(child, 'message');
  assert.deepEqual(reply.echo.n, 1);
  assert.ok(reply.echo.bytes instanceof Uint8Array);
  assert.equal(reply.echo.when.getTime(), 5);
  assert.equal(reply.type, 'utility');
  assert.deepEqual(reply.args, ['--flag', 'value']);
  assert.equal(reply.channel, 'function', 'the utility process’s `electron` module');
  assert.equal(reply.utility, 'echo');

  const { port1, port2 } = new MessageChannelMain();
  child.postMessage('a port', [port1]);
  port2.start();
  port2.postMessage(21);
  const doubled = await once(port2, 'message');
  assert.deepEqual(doubled.data, { doubled: 42 });

  const closed = once(port2, 'close');
  child.postMessage('exit');
  assert.equal(await once(child, 'exit'), 3);
  await closed;
  assert.equal(child.pid, undefined);
  assert.equal(child.kill(), false);
});

test("the parent port holds the main process's messages until the module listens, and again after a `once`", async () => {
  const child = utilityProcess.fork(path.join(__dirname, 'fixtures', 'late-listener.mjs'), [], { stdio: 'inherit' });
  const replies = [];
  child.on('message', (m) => replies.push(m));
  // (Posted before the child has even spawned: VS Code posts a utility process's payload right after the fork.)
  child.postMessage('payload');
  child.postMessage('second');
  const exited = once(child, 'exit');
  while (replies.length < 2) await once(child, 'message');
  assert.deepEqual(replies, [{ first: 'payload' }, { later: 'second' }]);
  child.postMessage('exit');
  assert.equal(await exited, 0);
  assert.deepEqual(replies[2], { later: 'exit' });
});

test('UNBOUND_ELECTRON_UTILITY_THREADS: every utility process, or those of the service names given', () => {
  const { asThread } = require('../lib/electron/utility.cjs');
  assert.equal(asThread('extensionHost', {}), false);
  assert.equal(asThread('extensionHost', { UNBOUND_ELECTRON_UTILITY_THREADS: '0' }), false);
  assert.equal(asThread('extensionHost', { UNBOUND_ELECTRON_UTILITY_THREADS: '1' }), true);
  assert.equal(asThread(undefined, { UNBOUND_ELECTRON_UTILITY_THREADS: '*' }), true);
  const some = { UNBOUND_ELECTRON_UTILITY_THREADS: 'fileWatcher, shared-process' };
  assert.equal(asThread('shared-process', some), true);
  assert.equal(asThread('shared-process-1', some), true, 'a numbered name, as VS Code gives');
  assert.equal(asThread('fileWatcher-12', some), true);
  assert.equal(asThread('extensionHost-2', some), false);
  assert.equal(asThread('shared-process-x', some), false);
});

test("a thread's share of the execArgv: the heap's sizes as its limits, a thread's Node options, the rest left out", () => {
  const { threadOptions } = require('../lib/electron/utility.cjs');
  const { resourceLimits, flags, dropped } = threadOptions(['--max-semi-space-size=1', '--max_old_space_size=512', '--dns-result-order=ipv4first', '--inspect-port=0', '--expose-gc']);
  assert.deepEqual(resourceLimits, { maxYoungGenerationSizeMb: 3, maxOldGenerationSizeMb: 512 });
  assert.deepEqual(flags, ['--dns-result-order=ipv4first']);
  assert.deepEqual(dropped, ['--inspect-port=0', '--expose-gc']);
});

test('a utility process as a thread: the same module, parent port, MessagePort and exit, in this process', async () => {
  const saved = process.env.UNBOUND_ELECTRON_UTILITY_THREADS;
  process.env.UNBOUND_ELECTRON_UTILITY_THREADS = 'echo';
  try {
    const child = utilityProcess.fork(MODULE, ['--flag', 'value'], { serviceName: 'echo', stdio: 'inherit', execArgv: ['--js-flags=--max-semi-space-size=1'] });
    await once(child, 'spawn');
    assert.equal(child.pid, undefined, "a thread has no pid of its own, and never reports the main process's");
    child.postMessage({ n: 1, bytes: new Uint8Array([1, 2]), when: new Date(5) });
    const reply = await once(child, 'message');
    assert.equal(reply.echo.n, 1);
    assert.ok(reply.echo.bytes instanceof Uint8Array);
    assert.equal(reply.echo.when.getTime(), 5);
    assert.equal(reply.type, 'utility');
    assert.deepEqual(reply.args, ['--flag', 'value']);
    assert.equal(reply.channel, 'function');
    assert.equal(reply.utility, 'echo');
    assert.equal(process.type, undefined, "the thread's process.type is its own");

    const { port1, port2 } = new MessageChannelMain();
    child.postMessage('a port', [port1]);
    port2.start();
    port2.postMessage(21);
    assert.deepEqual((await once(port2, 'message')).data, { doubled: 42 });

    const closed = once(port2, 'close');
    child.postMessage('exit');
    assert.equal(await once(child, 'exit'), 3);
    await closed;
    assert.equal(child.pid, undefined);
    assert.equal(child.kill(), false);
  } finally {
    if (saved === undefined) delete process.env.UNBOUND_ELECTRON_UTILITY_THREADS;
    else process.env.UNBOUND_ELECTRON_UTILITY_THREADS = saved;
  }
});

test('a utility thread killed: its exit, and the parent port of another one held until its module listens', async () => {
  const saved = process.env.UNBOUND_ELECTRON_UTILITY_THREADS;
  process.env.UNBOUND_ELECTRON_UTILITY_THREADS = '1';
  try {
    const late = utilityProcess.fork(path.join(__dirname, 'fixtures', 'late-listener.mjs'), [], { stdio: 'inherit' });
    const replies = [];
    late.on('message', (m) => replies.push(m));
    late.postMessage('payload');
    late.postMessage('second');
    while (replies.length < 2) await once(late, 'message');
    assert.deepEqual(replies, [{ first: 'payload' }, { later: 'second' }]);
    const exited = once(late, 'exit');
    assert.equal(late.kill(), true);
    assert.equal(typeof (await exited), 'number');
  } finally {
    if (saved === undefined) delete process.env.UNBOUND_ELECTRON_UTILITY_THREADS;
    else process.env.UNBOUND_ELECTRON_UTILITY_THREADS = saved;
  }
});

// ---- Thread mode: what a thread can and cannot be (docs/electron-compat.md, "Utility processes as threads") ----

const PROBE = path.join(__dirname, 'fixtures', 'thread-probe.mjs');

/** Runs `body` with UNBOUND_ELECTRON_UTILITY_THREADS set to `value`, restored after. */
async function withThreads(value, body) {
  const saved = process.env.UNBOUND_ELECTRON_UTILITY_THREADS;
  const quiet = process.env.UNBOUND_ELECTRON_QUIET;
  process.env.UNBOUND_ELECTRON_UTILITY_THREADS = value;
  process.env.UNBOUND_ELECTRON_QUIET = '1';
  try {
    return await body();
  } finally {
    if (saved === undefined) delete process.env.UNBOUND_ELECTRON_UTILITY_THREADS;
    else process.env.UNBOUND_ELECTRON_UTILITY_THREADS = saved;
    if (quiet === undefined) delete process.env.UNBOUND_ELECTRON_QUIET;
    else process.env.UNBOUND_ELECTRON_QUIET = quiet;
  }
}

/** The next message from `child` that `pick` accepts. */
function reply(child, pick = () => true) {
  return new Promise((resolve) => {
    const on = (m) => {
      if (!pick(m)) return;
      child.off('message', on);
      resolve(m);
    };
    child.on('message', on);
  });
}

test('what must run as a process although threads are asked for: another working folder, a debugger at start', () => {
  const { processOnly } = require('../lib/electron/utility.cjs');
  assert.equal(processOnly({}, []), null);
  assert.equal(processOnly({ cwd: process.cwd() }, []), null, "the main process's own folder is a thread's");
  assert.equal(processOnly({ cwd: '.' }, []), null);
  assert.match(processOnly({ cwd: path.dirname(process.cwd()) }, []), /working folder/);
  assert.match(processOnly({}, ['--inspect=9229']), /debugger \(--inspect=9229\)/);
  assert.match(processOnly({}, ['--inspect-brk']), /debugger/);
  assert.match(processOnly({}, ['--nolazy', '--inspect-wait=0']), /debugger/);
  assert.equal(processOnly({}, ['--inspect-port=0', '--experimental-network-inspection']), null, 'a port named for later only');
});

test("a thread's pid is undefined, so an app's `process.kill(pid)` after its exit can never reach the main process", async () => {
  await withThreads('probe', async () => {
    const child = utilityProcess.fork(PROBE, [], { serviceName: 'probe-1', stdio: 'inherit' });
    await once(child, 'spawn');
    assert.equal(child.pid, undefined);
    // (VS Code's extension host starter, one second after an extension host's exit: `process.kill(pid, 0)` and, if that
    // did not throw, `process.kill(pid)`. With undefined it throws, as for a process already gone.)
    assert.throws(() => process.kill(child.pid, 0), { code: 'ERR_INVALID_ARG_TYPE' });
    const where = reply(child);
    child.postMessage({ ask: 'where' });
    const w = await where;
    assert.equal(w.thread, true);
    assert.equal(w.pid, process.pid, "inside, `process.pid` is still the process's: the thread shares it");
    const exited = once(child, 'exit');
    child.postMessage({ ask: 'exit', code: 0 });
    assert.equal(await exited, 0);
  });
});

test('a thread asked for a working folder of its own runs as a process, in that folder', async () => {
  await withThreads('1', async () => {
    const other = path.join(__dirname, 'fixtures');
    const child = utilityProcess.fork(PROBE, [], { serviceName: 'probe', cwd: other, stdio: 'inherit' });
    await once(child, 'spawn');
    assert.equal(typeof child.pid, 'number');
    assert.notEqual(child.pid, process.pid);
    const where = reply(child);
    child.postMessage({ ask: 'where' });
    const w = await where;
    assert.equal(w.thread, false);
    assert.equal(w.cwd, other);
    const exited = once(child, 'exit');
    child.postMessage({ ask: 'exit', code: 5 });
    assert.equal(await exited, 5);
  });
});

test("a thread's env is its own, its stdout and stderr are pipes, its process.exit code is its exit's", async () => {
  await withThreads('1', async () => {
    const before = process.env.UNBOUND_PROBE;
    const child = utilityProcess.fork(PROBE, [], { serviceName: 'probe', stdio: 'pipe', env: { ...process.env, UNBOUND_PROBE: 'thread env' } });
    let out = '';
    let err = '';
    child.stdout.on('data', (d) => (out += d));
    child.stderr.on('data', (d) => (err += d));
    await once(child, 'spawn');
    const where = reply(child);
    child.postMessage({ ask: 'where' });
    const w = await where;
    assert.equal(w.thread, true);
    assert.equal(w.probe, 'thread env');
    assert.equal(w.cwd, process.cwd());
    assert.equal(process.env.UNBOUND_PROBE, before, "the main process's env is untouched");
    const logged = reply(child);
    child.postMessage({ ask: 'log', name: 'probe' });
    await logged;
    const exited = once(child, 'exit');
    child.postMessage({ ask: 'exit', code: 7 });
    assert.equal(await exited, 7);
    await new Promise((r) => setImmediate(r));
    assert.match(out, /stdout of probe/);
    assert.match(err, /stderr of probe/);
  });
});

test('two threads joined by a MessageChannelMain: one port each, messages both ways, relayed by the main thread', async () => {
  await withThreads('1', async () => {
    const a = utilityProcess.fork(PROBE, [], { serviceName: 'a', stdio: 'inherit' });
    const b = utilityProcess.fork(PROBE, [], { serviceName: 'b', stdio: 'inherit' });
    const { port1, port2 } = new MessageChannelMain();
    const answered = reply(a, (m) => m.peer);
    b.postMessage({ ask: 'peer', name: 'b' }, [port2]);
    a.postMessage({ ask: 'peer', name: 'a', first: true }, [port1]);
    assert.deepEqual(await answered, { peer: 'b got a' });
    const gone = [once(a, 'exit'), once(b, 'exit')];
    a.postMessage({ ask: 'exit', code: 0 });
    b.postMessage({ ask: 'exit', code: 0 });
    assert.deepEqual(await Promise.all(gone), [0, 0]);
  });
});

test("a thread that runs its heap out ends alone: its exit, and the main process goes on", async () => {
  await withThreads('1', async () => {
    // (--max-old-space-size becomes the thread's resourceLimits: Node ends a thread at its limit, ERR_WORKER_OUT_OF_MEMORY.)
    const child = utilityProcess.fork(PROBE, [], { serviceName: 'oom', stdio: 'pipe', execArgv: ['--max-old-space-size=24'] });
    child.stderr.resume();
    child.stdout.resume();
    await once(child, 'spawn');
    const exited = once(child, 'exit');
    child.postMessage({ ask: 'oom' });
    assert.equal(await exited, 1);
    // The main process and another thread still work.
    const next = utilityProcess.fork(MODULE, [], { serviceName: 'echo', stdio: 'inherit' });
    next.postMessage('after');
    assert.equal((await once(next, 'message')).echo, 'after');
    next.kill();
    await once(next, 'exit');
  });
});

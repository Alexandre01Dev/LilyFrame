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
    assert.equal(child.pid, process.pid, 'a thread reports the process it is in');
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

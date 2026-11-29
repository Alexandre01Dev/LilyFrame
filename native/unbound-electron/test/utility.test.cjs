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

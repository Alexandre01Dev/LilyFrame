'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const ports = require('../lib/electron/ports.cjs');
const { MessageChannelMain, MessagePortMain } = ports;

const next = (port) => new Promise((resolve) => port.once('message', resolve));

/** Another process's end, as a window's link or a utility process is: what this process sends it is recorded. */
function fakeEndpoint() {
  const sent = [];
  const closed = [];
  const endpoint = {
    portTargets: new Map(),
    sendPort: (id, message, transfer) => sent.push({ id, message, ports: (transfer || []).map((p) => ports.transferTo(endpoint, p)) }),
    closePort: (id) => closed.push(id),
    sent,
    closed,
  };
  return endpoint;
}

test('a channel in this process: messages after start, copied', async () => {
  const { port1, port2 } = new MessageChannelMain();
  const value = { a: [1] };
  port1.postMessage(value);
  // Queued until the port starts.
  const got = next(port2);
  port2.start();
  const e = await got;
  assert.deepEqual(e.data, { a: [1] });
  assert.notEqual(e.data, value);
  assert.deepEqual(e.ports, []);
});

test('closing a port closes its peer', async () => {
  const { port1, port2 } = new MessageChannelMain();
  const closed = new Promise((r) => port2.once('close', r));
  port1.close();
  await closed;
  assert.doesNotThrow(() => port2.postMessage('nothing happens'), 'a closed port drops what is posted to it');
});

test('only MessagePortMains are transferred', () => {
  const { port1 } = new MessageChannelMain();
  assert.throws(() => port1.postMessage(1, [{}]), /only MessagePortMains/);
  assert.throws(() => port1.postMessage(1, [port1]), /cannot transfer itself/);
});

test('a port given to another process: its peer talks to that process', async () => {
  const there = fakeEndpoint();
  const { port1, port2 } = new MessageChannelMain();
  port1.postMessage('before');
  const id = ports.transferTo(there, port1);
  assert.match(id, /^m\d+\.\d+$/);
  // What port2 posts goes to the other process, under the id.
  port2.postMessage({ n: 1 });
  assert.deepEqual(there.sent.map((s) => [s.id, s.message]), [[id, { n: 1 }]]);
  // What the other process posts for the id reaches port2, after what port1 had posted before it left.
  const got = [];
  const two = new Promise((resolve) => port2.on('message', (e) => got.push(e.data) === 2 && resolve()));
  port2.start();
  ports.deliverToPort(there, id, 'from there', []);
  await two;
  assert.deepEqual(got, ['before', 'from there']);
  assert.throws(() => ports.transferTo(there, port1), /already transferred/);
});

test('a port posted from this process to another carries its own id', () => {
  const there = fakeEndpoint();
  const { port1, port2 } = new MessageChannelMain();
  ports.transferTo(there, port1);
  const inner = new MessageChannelMain();
  port2.postMessage('with a port', [inner.port2]);
  assert.equal(there.sent.length, 1);
  assert.equal(there.sent[0].ports.length, 1);
  assert.ok(there.portTargets.get(there.sent[0].ports[0]) === inner.port1);
});

test('a port from one process sent on to another is relayed, both ways', () => {
  const window = fakeEndpoint();
  const utility = fakeEndpoint();
  // The window sent its port r1 with a message.
  const received = ports.incomingPort(window, 'r1');
  assert.ok(received instanceof MessagePortMain);
  // This process gives it to the utility process.
  const uid = ports.transferTo(utility, received);
  // The window posts from r1: it goes to the utility's port.
  ports.deliverToPort(window, 'r1', 'to utility', []);
  assert.deepEqual(utility.sent.map((s) => [s.id, s.message]), [[uid, 'to utility']]);
  // The utility posts back: it goes to the window's r1.
  ports.deliverToPort(utility, uid, 'to window', []);
  assert.deepEqual(window.sent.map((s) => [s.id, s.message]), [['r1', 'to window']]);
  // The utility's port closes: the window's closes too.
  ports.portClosed(utility, uid);
  assert.deepEqual(window.closed, ['r1']);
});

test('a process that goes closes every port it had here', async () => {
  const there = fakeEndpoint();
  const { port1, port2 } = new MessageChannelMain();
  ports.transferTo(there, port1);
  const closed = new Promise((r) => port2.once('close', r));
  ports.endpointGone(there);
  await closed;
  assert.equal(there.portTargets.size, 0);
});

'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const { PassThrough } = require('node:stream');
const { reserve, ahead } = require('../lib/prepare.cjs');

const identity = { site: '/site', endpoint: '/socket', token: 'test-token', id: 1 };
const request = { ...identity, page: 'pages/editor.html', width: 1200, height: 800, extra: true, args: [], jsFlags: '' };
const ready = 'froglight: preparing window\n';

function fakeChild() {
  const child = new EventEmitter();
  child.pid = 1234;
  child.exitCode = child.signalCode = null;
  child.killed = false;
  child.kill = () => (child.killed = true);
  child.stdin = new PassThrough();
  child.stdout = new PassThrough().setEncoding('utf8');
  child.stderr = new PassThrough().setEncoding('utf8');
  child.stdio = [child.stdin, child.stdout, child.stderr];
  for (const handle of [child, ...child.stdio]) {
    handle.referenced = true;
    handle.ref = () => { handle.referenced = true; };
    handle.unref = () => { handle.referenced = false; };
  }
  return child;
}

function reservation(timeout) {
  const child = fakeChild();
  let input = '';
  child.stdin.on('data', (data) => { input += data; });
  const calls = [];
  const take = reserve((options) => {
    calls.push(options);
    return child;
  }, { ...identity }, timeout);
  assert.deepEqual(calls, [{ ...identity, page: 'index.html', prepare: true }]);
  return { child, take, input: () => input };
}

test('prepare: a complete stdout marker releases one window exactly once', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const { child, take, input } = reservation();
  assert.ok([child, ...child.stdio].every((handle) => !handle.referenced), 'preparation must not keep the app alive');
  child.stdout.write('unrelated output\nfroglight: pre');
  child.stdout.write('paring window\nmore output\n');
  assert.equal(input(), '');
  assert.equal(take({ ...request }), child);
  assert.ok([child, ...child.stdio].every((handle) => handle.referenced), 'adoption restores all handles');
  assert.equal(child.stdin.writableEnded, true);
  assert.equal(input(), '1');
  assert.equal(take({ ...request }), null);
  t.mock.timers.tick(5000);
  assert.equal(child.killed, false, 'the reservation no longer owns the child');
  assert.equal(input(), '1');
});

test('prepare: not ready on stderr or an incomplete stdout line, and no late takeover', () => {
  const { child, take, input } = reservation();
  child.stderr.write(ready);
  child.stdout.write('froglight: preparing win');
  assert.equal(take({ ...request }), null);
  assert.equal(child.killed, true);
  child.stdout.write('dow\n');
  assert.equal(take({ ...request }), null);
  assert.equal(input(), '');
});

for (const [field, value] of Object.entries({
  site: '/another-site', endpoint: '/another-socket', token: 'different-token', id: 2,
  jsFlags: '--trace-gc', args: ['--hidden'], extra: false,
})) {
  test(`prepare: a different ${field} discards the child without releasing it`, () => {
    const { child, take, input } = reservation();
    child.stdout.write(ready);
    assert.equal(take({ ...request, [field]: value }), null);
    assert.equal(child.killed, true);
    assert.equal(take({ ...request }), null);
    assert.equal(input(), '');
  });
}

test('prepare: changing FROG_ENGINE invalidates the prepared environment', () => {
  const before = process.env.FROG_ENGINE;
  try {
    process.env.FROG_ENGINE = '/engine/first';
    const { child, take, input } = reservation();
    child.stdout.write(ready);
    process.env.FROG_ENGINE = '/engine/second';
    assert.equal(take({ ...request }), null);
    assert.equal(child.killed, true);
    assert.equal(input(), '');
  } finally {
    if (before === undefined) delete process.env.FROG_ENGINE;
    else process.env.FROG_ENGINE = before;
  }
});

test('prepare: the reservation expires even when the child is ready', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const { child, take, input } = reservation(50);
  child.stdout.write(ready);
  t.mock.timers.tick(49);
  assert.equal(child.killed, false);
  t.mock.timers.tick(1);
  assert.equal(child.killed, true);
  assert.equal(take({ ...request }), null);
  assert.equal(input(), '');
});

test('prepare: the default deadline also covers a binary that never prints the marker', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const { child, take, input } = reservation();
  t.mock.timers.tick(2999);
  assert.equal(child.killed, false);
  t.mock.timers.tick(1);
  assert.equal(child.killed, true);
  assert.equal(take({ ...request }), null);
  assert.equal(input(), '');
});

test('prepare: a broken control pipe cancels the reservation', () => {
  const { child, take, input } = reservation();
  child.stdout.write(ready);
  child.stdin.emit('error', new Error('test broken pipe'));
  assert.equal(child.killed, true);
  assert.equal(take({ ...request }), null);
  assert.equal(input(), '');
});

test('prepare: a closed control pipe cannot be adopted before exit is delivered', () => {
  const { child, take, input } = reservation();
  child.stdout.write(ready);
  child.stdin.destroy();
  assert.equal(take(request), null);
  assert.equal(input(), '');
});

test('prepare: a changed cache home requires a fresh renderer', () => {
  const { child, take } = reservation();
  child.stdout.write(ready);
  const old = process.env.XDG_CACHE_HOME;
  try {
    process.env.XDG_CACHE_HOME = (old || '') + '/new';
    assert.equal(take(request), null);
    assert.equal(child.killed, true);
  } finally {
    if (old === undefined) delete process.env.XDG_CACHE_HOME;
    else process.env.XDG_CACHE_HOME = old;
  }
});

test('prepare: one regular spawn if the adopted child exits before HELLO, never after INIT', () => {
  const { BrowserWindow } = require('../lib/electron/windows.cjs');
  for (const beforeInit of [true, false]) {
    const first = new EventEmitter();
    const second = new EventEmitter();
    let retries = 0;
    let closed = 0;
    const win = Object.create(BrowserWindow.prototype);
    win._gone = () => closed++;
    win._prepared = beforeInit;
    win._watchRenderer(first, () => { retries++; return second; });
    first.emit('exit', 0);
    assert.equal(retries, Number(beforeInit));
    if (beforeInit) {
      assert.equal(win._child, second);
      assert.equal(closed, 0);
      second.emit('exit', 0);
    }
    assert.equal(closed, 1);
    assert.equal(retries, Number(beforeInit));
  }
});

for (const event of ['exit', 'error']) {
  test(`prepare: a child reporting ${event} can no longer be taken`, () => {
    const { child, take, input } = reservation();
    child.stdout.write(ready);
    if (event === 'exit') {
      child.exitCode = 1;
      child.emit('exit', 1, null);
    } else {
      child.emit('error', new Error('test spawn error'));
    }
    assert.equal(take({ ...request }), null);
    assert.equal(input(), '');
  });
}

function started() {
  const child = fakeChild();
  let input = '';
  child.stdin.on('data', (data) => { input += data; });
  const calls = [];
  const host = ahead((options) => {
    calls.push(options);
    return child;
  }, { ...identity, id: 7, args: ['--view-out', '/view.sock'], extra: false, web: true });
  assert.deepEqual(calls, [{ ...identity, id: 7, args: ['--view-out', '/view.sock'], extra: false, web: true, page: 'index.html', prepare: true }]);
  return { child, host, input: () => input };
}

test('prepare: a page host started with its navigation goes on to its page once, whether it is ready or not', () => {
  const listeners = process.listenerCount('exit');
  const { child, host, input } = started();
  assert.ok([child, ...child.stdio].every((handle) => !handle.referenced), 'it does not keep the app alive');
  assert.equal(input(), '', 'it waits');
  assert.equal(host.take(), child);
  assert.equal(input(), '1');
  assert.ok([child, ...child.stdio].every((handle) => handle.referenced));
  assert.equal(host.take(), null);
  host.end();
  assert.equal(child.killed, false, "the page's now");
  child.stdin.emit('error', new Error('EPIPE'));
  assert.equal(process.listenerCount('exit'), listeners);
});

test('prepare: a navigation that shows no page ends its host; a host that ended is not taken', () => {
  const listeners = process.listenerCount('exit');
  const { child, host, input } = started();
  host.end();
  host.end();
  assert.equal(child.killed, true);
  assert.equal(host.take(), null);
  assert.equal(input(), '');
  const gone = started();
  gone.child.exitCode = 1;
  gone.child.emit('exit', 1, null);
  assert.equal(gone.host.take(), null);
  const broken = started();
  broken.child.stdin.emit('error', new Error('EPIPE'));
  assert.equal(broken.child.killed, true);
  assert.equal(broken.host.take(), null);
  assert.equal(process.listenerCount('exit'), listeners);
});

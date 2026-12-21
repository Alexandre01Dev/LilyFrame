'use strict';
// A utility process's start (utility.cjs forks it, or starts it as a thread): `process.parentPort`, the `electron` module
// of a utility process (MessageChannelMain, net, systemPreferences…), then the app's module (argv[2]), CommonJS or an ES
// module. Its link to the main process is the IPC channel of a fork, or a thread's port.

const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { EventEmitter } = require('node:events');
const threads = require('node:worker_threads');
const ports = require('./electron/ports.cjs');

const thread = !threads.isMainThread && threads.workerData && threads.workerData.unboundUtility ? threads.parentPort : null;
if (!thread) require('./malloc.cjs').restoreNodeEnv();

const modulePath = process.argv[2];
// (The app's module sees the argv a fork of it would: [execPath, its path, ...its arguments].)
process.argv.splice(1, 2, modulePath);
// (UNBOUND_ELECTRON_HEAP_STATS: this utility's heap, space by space, named by what VS Code says it runs or by its module.)
require('./heap-stats.cjs').start(process.env.VSCODE_ESM_ENTRYPOINT || path.basename(modulePath || 'utility'));
// (Its forks of this Node, as the extension host's language servers, with unbound-electron's V8 flags: js-flags.cjs.)
require('./js-flags.cjs').installForkFlags();

const endpoint = {
  portTargets: new Map(),
  sendPort: (id, message, transfer) => send({ t: 'port', p: id, m: message, ports: (transfer || []).map((p) => ports.transferTo(endpoint, p)) }),
  closePort: (id) => send({ t: 'port-close', p: id }),
};

function send(msg) {
  if (thread) {
    thread.postMessage(msg);
    return true;
  }
  if (!process.connected) return false;
  try {
    process.send(msg);
    return true;
  } catch (e) {
    process.stderr.write(`unbound-electron: a message to the main process could not be sent: ${e.message}\n`);
    return false;
  }
}

/**
 * `process.parentPort`, as Electron's: what the main process posts waits until the module listens for 'message'.
 * Electron starts the parent port when its first 'message' listener is added and pauses it when the last one goes, so
 * a payload posted right after the fork (VS Code's shared process configuration, the extension host's MessagePort)
 * reaches a module that takes a while to load (a bundled VS Code's one big module), and a message after a `once` waits
 * for the next listener.
 */
class ParentPort extends EventEmitter {
  constructor() {
    super();
    this._queue = [];
    this._started = false;
    this.on('newListener', (event) => {
      if (event === 'message' && this.listenerCount('message') === 0) {
        this._started = true;
        // (After the listener is added: 'newListener' comes before.)
        if (this._queue.length) setImmediate(() => this._flush());
      }
    });
    this.on('removeListener', (event) => {
      if (event === 'message' && this.listenerCount('message') === 0) this._started = false;
    });
  }
  _flush() {
    while (this._started && this._queue.length) this.emit('message', this._queue.shift());
  }
  /** A message from the main process: given now if the port is started and nothing waits before it, else held. */
  _deliver(event) {
    if (this._started && !this._queue.length) this.emit('message', event);
    else this._queue.push(event);
  }
  postMessage(message) {
    send({ t: 'msg', m: message });
  }
  start() {}
  close() {}
}

const parentPort = new ParentPort();

(thread || process).on('message', (msg) => {
  switch (msg && msg.t) {
    case 'msg':
      parentPort._deliver({ data: msg.m, ports: (msg.ports || []).map((id) => ports.incomingPort(endpoint, id)) });
      break;
    case 'port':
      ports.deliverToPort(endpoint, msg.p, msg.m, msg.ports);
      break;
    case 'port-close':
      ports.portClosed(endpoint, msg.p);
      break;
  }
});
// (The IPC channel keeps the process alive, as the parent port keeps Electron's utility process; a thread's port keeps the
// thread, and the main process ends it.)
if (!thread) {
  process.on('disconnect', () => {
    ports.endpointGone(endpoint);
    process.exit(0);
  });
}

Object.defineProperty(process, 'parentPort', { value: parentPort, enumerable: false, configurable: true });
process.type = 'utility';

require('./register.cjs').register({ kind: 'utility' });

// (import() takes a CommonJS module as well as an ES module.)
import(pathToFileURL(path.resolve(modulePath)).href).catch((e) => {
  process.stderr.write(`${e && e.stack ? e.stack : e}\n`);
  process.exit(1);
});

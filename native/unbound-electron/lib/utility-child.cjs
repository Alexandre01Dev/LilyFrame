'use strict';
// A utility process's start (utility.cjs forks it): `process.parentPort`, the `electron` module of a utility process
// (MessageChannelMain, net, systemPreferences…), then the app's module (argv[2]), CommonJS or an ES module.

const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { EventEmitter } = require('node:events');
const ports = require('./electron/ports.cjs');

const modulePath = process.argv[2];
// (The app's module sees the argv a fork of it would: [execPath, its path, ...its arguments].)
process.argv.splice(1, 2, modulePath);

const endpoint = {
  portTargets: new Map(),
  sendPort: (id, message, transfer) => send({ t: 'port', p: id, m: message, ports: (transfer || []).map((p) => ports.transferTo(endpoint, p)) }),
  closePort: (id) => send({ t: 'port-close', p: id }),
};

function send(msg) {
  if (!process.connected) return false;
  try {
    process.send(msg);
    return true;
  } catch (e) {
    process.stderr.write(`unbound-electron: a message to the main process could not be sent: ${e.message}\n`);
    return false;
  }
}

const parentPort = new EventEmitter();
parentPort.postMessage = (message) => send({ t: 'msg', m: message });
parentPort.start = () => {};
parentPort.close = () => {};

process.on('message', (msg) => {
  switch (msg && msg.t) {
    case 'msg':
      parentPort.emit('message', { data: msg.m, ports: (msg.ports || []).map((id) => ports.incomingPort(endpoint, id)) });
      break;
    case 'port':
      ports.deliverToPort(endpoint, msg.p, msg.m, msg.ports);
      break;
    case 'port-close':
      ports.portClosed(endpoint, msg.p);
      break;
  }
});
// (The IPC channel keeps the process alive, as the parent port keeps Electron's utility process.)
process.on('disconnect', () => {
  ports.endpointGone(endpoint);
  process.exit(0);
});

Object.defineProperty(process, 'parentPort', { value: parentPort, enumerable: false, configurable: true });
process.type = 'utility';

require('./register.cjs').register({ kind: 'utility' });

// (import() takes a CommonJS module as well as an ES module.)
import(pathToFileURL(path.resolve(modulePath)).href).catch((e) => {
  process.stderr.write(`${e && e.stack ? e.stack : e}\n`);
  process.exit(1);
});

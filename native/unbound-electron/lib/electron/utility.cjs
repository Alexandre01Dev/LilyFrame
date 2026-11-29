'use strict';
// utilityProcess: a Node child (child_process.fork) running the app's module with unbound-electron's `electron` module and
// `process.parentPort`, as Electron's utility process. Messages and MessagePorts cross its IPC channel (the structured
// clone: `serialization: 'advanced'`); a port given to it whose peer is a window's page is relayed by this process.

const path = require('node:path');
const { fork } = require('node:child_process');
const { EventEmitter } = require('node:events');
const ports = require('./ports.cjs');

const CHILD = path.join(__dirname, '..', 'utility-child.cjs');

class UtilityProcess extends EventEmitter {
  constructor(modulePath, args = [], options = {}) {
    super();
    const stdio = options.stdio === 'pipe' || (Array.isArray(options.stdio) && options.stdio.includes('pipe')) ? 'pipe' : options.stdio === 'ignore' ? 'ignore' : 'inherit';
    this._endpoint = {
      portTargets: new Map(),
      sendPort: (id, message, transfer) => this._send({ t: 'port', p: id, m: message, ports: (transfer || []).map((p) => ports.transferTo(this._endpoint, p)) }),
      closePort: (id) => this._send({ t: 'port-close', p: id }),
    };
    this._exited = false;
    const execArgv = [...(options.execArgv || [])];
    this._child = fork(CHILD, [path.resolve(String(modulePath)), ...args.map(String)], {
      env: { ...(options.env || process.env), UNBOUND_ELECTRON_UTILITY: options.serviceName || 'Node Utility Process' },
      cwd: options.cwd,
      execArgv,
      serialization: 'advanced',
      stdio: [stdio === 'pipe' ? 'pipe' : 'ignore', stdio, stdio, 'ipc'],
    });
    this.stdout = this._child.stdout || null;
    this.stderr = this._child.stderr || null;
    this._child.on('spawn', () => this.emit('spawn'));
    this._child.on('error', (e) => this.emit('error', 'FatalError', '', e.message));
    this._child.on('message', (msg) => this._message(msg));
    this._child.on('exit', (code, signal) => {
      this._exited = true;
      ports.endpointGone(this._endpoint);
      this.emit('exit', code == null ? (signal ? 1 : 0) : code);
    });
  }
  get pid() {
    return this._exited ? undefined : this._child.pid;
  }
  _send(msg) {
    if (this._exited || !this._child.connected) return false;
    try {
      this._child.send(msg);
      return true;
    } catch (e) {
      process.stderr.write(`unbound-electron: a message to a utility process could not be sent: ${e.message}\n`);
      return false;
    }
  }
  _message(msg) {
    switch (msg && msg.t) {
      case 'msg':
        this.emit('message', msg.m);
        break;
      case 'port':
        ports.deliverToPort(this._endpoint, msg.p, msg.m, msg.ports);
        break;
      case 'port-close':
        ports.portClosed(this._endpoint, msg.p);
        break;
    }
  }
  postMessage(message, transfer = []) {
    const ids = (transfer || []).map((p) => ports.transferTo(this._endpoint, p));
    this._send({ t: 'msg', m: message, ports: ids });
  }
  kill() {
    if (this._exited) return false;
    return this._child.kill();
  }
}

const utilityProcess = {
  fork: (modulePath, args, options) => new UtilityProcess(modulePath, args, options),
};

module.exports = { utilityProcess, UtilityProcess };

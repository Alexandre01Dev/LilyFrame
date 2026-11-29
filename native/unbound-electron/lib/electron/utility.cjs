'use strict';
// utilityProcess: a Node child (child_process.fork) running the app's module with unbound-electron's `electron` module and
// `process.parentPort`, as Electron's utility process. Messages and MessagePorts cross its IPC channel (the structured
// clone: `serialization: 'advanced'`); a port given to it whose peer is a window's page is relayed by this process.
//
// UNBOUND_ELECTRON_UTILITY_THREADS runs utility processes as threads of the main process instead (worker_threads): `1`
// for every one, or the service names they are forked with, separated by commas (VS Code's `fileWatcher,shared-process`).
// A thread spares the memory a Node process of its own takes. What it gives up: its own process id (it reports the main
// process's), its own working folder (`cwd` is the main process's), process-wide Node and V8 flags (the young and old
// generation's sizes become the thread's resourceLimits; the others are left out), and a native crash in it ends the main
// process too.

const path = require('node:path');
const { fork } = require('node:child_process');
const { Worker } = require('node:worker_threads');
const { EventEmitter } = require('node:events');
const ports = require('./ports.cjs');
const jsFlags = require('../js-flags.cjs');

const CHILD = path.join(__dirname, '..', 'utility-child.cjs');

/**
 * Whether the utility process of this service name runs as a thread (UNBOUND_ELECTRON_UTILITY_THREADS). A name given
 * there also stands for the names numbered after it (VS Code's `shared-process-1`, `extensionHost-2`).
 */
function asThread(serviceName, env = process.env) {
  const value = String(env.UNBOUND_ELECTRON_UTILITY_THREADS || '').trim();
  if (!value || value === '0') return false;
  if (value === '1' || value === '*') return true;
  const names = value.split(',').map((s) => s.trim());
  const name = String(serviceName || '');
  return names.includes(name) || names.includes(name.replace(/-\d+$/, ''));
}

const MB_FLAGS = { '--max-semi-space-size': 'semi', '--max-old-space-size': 'maxOldGenerationSizeMb' };

/**
 * A thread's share of a utility process's execArgv: the heap's sizes as resourceLimits (a young generation is three
 * semi-spaces: two and the space of its large objects), the Node options a thread takes, and what is left out.
 */
function threadOptions(execArgv) {
  const resourceLimits = {};
  const flags = [];
  const dropped = [];
  for (const arg of execArgv) {
    const [name, value] = arg.split('=');
    const limit = MB_FLAGS[name.replace(/_/g, '-')];
    if (limit && Number(value) > 0) {
      if (limit === 'semi') resourceLimits.maxYoungGenerationSizeMb = Number(value) * 3;
      else resourceLimits[limit] = Number(value);
    } else if (process.allowedNodeEnvironmentFlags.has(name) && !/^--(inspect|debug|title|max-|stack-size|expose|jitless)/.test(name)) {
      flags.push(arg);
    } else {
      dropped.push(arg);
    }
  }
  return { resourceLimits, flags, dropped };
}

/** A utility process as a thread of this process: what UtilityProcess uses of a ChildProcess, over a Worker. */
class ThreadChild extends EventEmitter {
  constructor(args, { env, execArgv, stdio, serviceName }) {
    super();
    this.connected = true;
    this.pid = process.pid;
    const { resourceLimits, flags, dropped } = threadOptions(execArgv);
    if (dropped.length && process.env.UNBOUND_ELECTRON_QUIET !== '1') {
      process.stderr.write(`unbound-electron: the utility process ${serviceName} runs as a thread, without ${dropped.join(' ')} (process-wide)\n`);
    }
    const options = { argv: args, env, workerData: { unboundUtility: true }, stdin: false, stdout: stdio !== 'inherit', stderr: stdio !== 'inherit', resourceLimits };
    try {
      this._worker = new Worker(CHILD, { ...options, execArgv: flags });
    } catch (e) {
      if (e.code !== 'ERR_WORKER_INVALID_EXEC_ARGV') throw e;
      this._worker = new Worker(CHILD, { ...options, execArgv: [] });
    }
    this.stdout = stdio === 'pipe' ? this._worker.stdout : null;
    this.stderr = stdio === 'pipe' ? this._worker.stderr : null;
    if (stdio === 'ignore') {
      this._worker.stdout.resume();
      this._worker.stderr.resume();
    }
    this._worker.on('online', () => this.emit('spawn'));
    this._worker.on('message', (msg) => this.emit('message', msg));
    // (An exception nothing caught ends the thread, as it would the process: said on stderr, then its exit, code 1.)
    this._worker.on('error', (e) => process.stderr.write(`${e && e.stack ? e.stack : e}\n`));
    this._worker.on('exit', (code) => {
      this.connected = false;
      this.emit('exit', code, null);
    });
  }
  send(msg) {
    this._worker.postMessage(msg);
  }
  kill() {
    if (!this.connected) return false;
    this._worker.terminate();
    return true;
  }
}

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
    // (unbound-electron's V8 flags first, then the app's; an Electron `--js-flags=…` is split into the flags it holds.)
    const execArgv = jsFlags.utilityExecArgv(options.execArgv);
    const env = { ...(options.env || process.env), UNBOUND_ELECTRON_UTILITY: options.serviceName || 'Node Utility Process' };
    // (On an Electron's own Node, ELECTRON_RUN_AS_NODE=1, a fork of it is a Node only with the same, whatever env the app
    // gives: without it the fork would start that Electron's app.)
    if (process.env.ELECTRON_RUN_AS_NODE) env.ELECTRON_RUN_AS_NODE = process.env.ELECTRON_RUN_AS_NODE;
    const childArgs = [path.resolve(String(modulePath)), ...args.map(String)];
    this._child = asThread(options.serviceName)
      ? new ThreadChild(childArgs, { env, execArgv, stdio, serviceName: options.serviceName || 'Node Utility Process' })
      : fork(CHILD, childArgs, {
          env,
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

module.exports = { utilityProcess, UtilityProcess, asThread, threadOptions };

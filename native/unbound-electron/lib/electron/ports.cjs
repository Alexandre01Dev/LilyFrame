'use strict';
// MessageChannelMain and MessagePortMain, and their ports carried to other processes (a window's page, a utility
// process) by an id.
//
// A port's peer is either another MessagePortMain of this process or a `RemoteEnd`: the port of that id in another
// process (an `endpoint`: a BrowserWindow's link or a UtilityProcess's channel). Transferring a port to an endpoint
// gives its peer that endpoint's id; what the endpoint posts for the id reaches the peer. A port received from one
// endpoint and sent on to another is relayed by this process, id to id.

const { EventEmitter } = require('node:events');

let nextId = 1;
/** An id for a port this process sends (the other side's own ports are named by it: a page's `r1`, `r2`…). */
const newPortId = () => `m${process.pid}.${nextId++}`;

class MessagePortMain extends EventEmitter {
  constructor() {
    super();
    this._peer = null;
    this._started = false;
    this._queue = [];
    this._closed = false;
    this._moved = false;
  }

  postMessage(message, transfer = []) {
    if (this._closed || this._moved) return;
    if (transfer != null && !Array.isArray(transfer)) throw new TypeError('MessagePortMain.postMessage: transfer must be an array');
    for (const p of transfer || []) {
      if (!(p instanceof MessagePortMain)) throw new TypeError('MessagePortMain.postMessage: only MessagePortMains can be transferred');
      if (p === this) throw new Error('MessagePortMain.postMessage: a port cannot transfer itself');
    }
    const peer = this._peer;
    if (!peer) return;
    peer._accept(message, transfer || [], true);
  }

  start() {
    if (this._started) return;
    this._started = true;
    const queued = this._queue.splice(0);
    for (const ev of queued) setImmediate(() => this._emitMessage(ev));
  }

  close() {
    if (this._closed) return;
    this._closed = true;
    const peer = this._peer;
    this._peer = null;
    if (peer) peer._peerClosed();
    this.emit('close');
  }

  /** A message for this port (its peer posted it). */
  _accept(message, ports, copy) {
    if (this._closed) return;
    const ev = { data: copy ? structuredClone(message) : message, ports };
    if (!this._started) {
      this._queue.push(ev);
      return;
    }
    setImmediate(() => this._emitMessage(ev));
  }

  _emitMessage(ev) {
    if (!this._closed) this.emit('message', ev);
  }

  _peerClosed() {
    if (this._closed) return;
    this._closed = true;
    this._peer = null;
    this.emit('close');
  }
}

/** The port of `id` in another process, as a port's peer here. */
class RemoteEnd {
  constructor(endpoint, id) {
    this.endpoint = endpoint;
    this.id = id;
  }
  _accept(message, ports) {
    this.endpoint.sendPort(this.id, message, ports);
  }
  _peerClosed() {
    this.endpoint.portTargets.delete(this.id);
    this.endpoint.closePort(this.id);
  }
}

class MessageChannelMain {
  constructor() {
    this.port1 = new MessagePortMain();
    this.port2 = new MessagePortMain();
    this.port1._peer = this.port2;
    this.port2._peer = this.port1;
  }
}

/**
 * `port` given to `endpoint` (an object with `portTargets` (a Map), `sendPort(id, message, ports)` and `closePort(id)`):
 * its id there. The port here is neutered; its peer now talks to the endpoint's port.
 */
function transferTo(endpoint, port) {
  if (!(port instanceof MessagePortMain)) throw new TypeError('unbound-electron: only MessagePortMains can be transferred');
  if (port._moved) throw new Error('unbound-electron: this MessagePortMain was already transferred');
  port._moved = true;
  const id = newPortId();
  const peer = port._peer;
  port._peer = null;
  const there = new RemoteEnd(endpoint, id);
  if (peer instanceof MessagePortMain) {
    peer._peer = there;
    endpoint.portTargets.set(id, peer);
  } else if (peer instanceof RemoteEnd) {
    // A port that came from another process, sent on: relayed id to id.
    peer.endpoint.portTargets.set(peer.id, there);
    endpoint.portTargets.set(id, peer);
  } else {
    // Its peer is closed: the other side's port closes as soon as it is made.
    setImmediate(() => endpoint.closePort(id));
  }
  // What its peer posted before it was transferred goes with it.
  for (const ev of port._queue.splice(0)) there._accept(ev.data, ev.ports);
  return id;
}

/** A port another process sent with a message (its `id` there): a MessagePortMain here, its peer that port. */
function incomingPort(endpoint, id) {
  const port = new MessagePortMain();
  port._peer = new RemoteEnd(endpoint, id);
  endpoint.portTargets.set(id, port);
  return port;
}

/** A message the endpoint's process posted from its port `id`: given to that port's peer here. */
function deliverToPort(endpoint, id, message, portIds) {
  const target = endpoint.portTargets.get(id);
  const ports = (portIds || []).map((p) => incomingPort(endpoint, p));
  if (target) target._accept(message, ports, false);
}

/** The endpoint's port `id` closed. */
function portClosed(endpoint, id) {
  const target = endpoint.portTargets.get(id);
  endpoint.portTargets.delete(id);
  if (target instanceof RemoteEnd) {
    target.endpoint.portTargets.delete(target.id);
    target.endpoint.closePort(target.id);
  } else if (target) {
    target._peerClosed();
  }
}

/** The endpoint's process went: every port it had closes here. */
function endpointGone(endpoint) {
  for (const id of [...endpoint.portTargets.keys()]) portClosed(endpoint, id);
}

module.exports = { MessagePortMain, MessageChannelMain, RemoteEnd, transferTo, incomingPort, deliverToPort, portClosed, endpointGone, newPortId };

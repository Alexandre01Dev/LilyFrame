'use strict';
// ipcMain, and a WebContents's own `ipc` (Electron 17+): the main process's end of the renderers' messages.
//
// Each WebContents has its own IpcMain too (`webContents.ipc`); a message is given to it first, then to the module's
// ipcMain, as in Electron. `handle` answers `invoke`s: one handler per channel.

const { EventEmitter } = require('node:events');

class IpcMain extends EventEmitter {
  constructor() {
    super();
    this._handlers = new Map();
  }
  handle(channel, fn) {
    if (this._handlers.has(channel)) throw new Error(`Attempted to register a second handler for '${channel}'`);
    if (typeof fn !== 'function') throw new TypeError(`Expected handler to be a function, but found type '${typeof fn}'`);
    this._handlers.set(channel, fn);
  }
  handleOnce(channel, fn) {
    this.handle(channel, (event, ...args) => {
      this.removeHandler(channel);
      return fn(event, ...args);
    });
  }
  removeHandler(channel) {
    this._handlers.delete(channel);
  }
}

const ipcMain = new IpcMain();

module.exports = { IpcMain, ipcMain };

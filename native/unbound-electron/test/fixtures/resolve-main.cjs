'use strict';
// Run by register.test.cjs as a main process is: what `electron` and the process look like from an app.
require('../../lib/register.cjs').register({ kind: 'main' });
const out = {};
const electron = require('electron');
out.cjsNames = Object.keys(electron).length;
out.cjsApp = typeof electron.app.whenReady;
out.subpath = require('electron/main') === electron && require('electron/common') === electron;
out.originalFs = require('original-fs') === require('node:fs') && require('original-fs/promises') === require('node:fs/promises');
out.type = process.type;
out.electronVersion = process.versions.electron;
out.chrome = process.versions.chrome;
out.defaultApp = process.defaultApp;
out.heap = typeof process.getHeapStatistics().usedHeapSize;
import('electron').then((ns) => {
  out.esmDefault = ns.default === electron;
  out.esmNamed = ns.BrowserWindow === electron.BrowserWindow && ns.ipcMain === electron.ipcMain;
  return import('electron/main');
}).then((ns) => {
  out.esmSubpath = ns.default === electron;
  process.stdout.write(JSON.stringify(out));
}).catch((e) => {
  out.error = e.message;
  process.stdout.write(JSON.stringify(out));
});

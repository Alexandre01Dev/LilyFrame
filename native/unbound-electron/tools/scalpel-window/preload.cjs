'use strict';
// The page's side of scalpel's window: it is sent each pane's views and the panes' tiling, and sends inputs (keys,
// clicks), each for a pane; the models are in the main process (tools/scalpel-ui.cjs, one a pane).
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('scalpel', {
  input: (pane, input) => ipcRenderer.send('input', { pane, input }),
  ready: () => ipcRenderer.send('ready'),
  webAvailable: process.platform === 'darwin',
  buildWeb: (settings) => ipcRenderer.send('build-web', settings),
  stopWeb: () => ipcRenderer.send('stop-web'),
  onWebStatus: (fn) => ipcRenderer.on('web-status', (_event, result) => fn(result)),
  onView: (fn) => ipcRenderer.on('view', (_event, { pane, view }) => fn(pane, view)),
  onTiles: (fn) => ipcRenderer.on('tiles', (_event, t) => fn(t)),
  report: (what) => ipcRenderer.send('report', what),
  onTest: (fn) => ipcRenderer.on('test', (_event, what) => fn(what)),
  theme: (name) => ipcRenderer.send('theme', name),
  onTheme: (fn) => ipcRenderer.on('theme', (_event, t) => fn(t)),
  onLang: (fn) => ipcRenderer.on('lang', (_event, l) => fn(l)),
});

'use strict';
// The page's side of scalpel's window: it is sent views and sends inputs (keys, clicks); the model is in the main
// process (tools/scalpel-ui.cjs).
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('scalpel', {
  input: (input) => ipcRenderer.send('input', input),
  ready: () => ipcRenderer.send('ready'),
  onView: (fn) => ipcRenderer.on('view', (_event, view) => fn(view)),
  report: (what) => ipcRenderer.send('report', what),
  onTest: (fn) => ipcRenderer.on('test', (_event, what) => fn(what)),
  theme: (name) => ipcRenderer.send('theme', name),
  onTheme: (fn) => ipcRenderer.on('theme', (_event, t) => fn(t)),
  onLang: (fn) => ipcRenderer.on('lang', (_event, l) => fn(l)),
});

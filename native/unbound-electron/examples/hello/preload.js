// The app's preload: what its page may do, exposed with contextBridge (as an Electron app with contextIsolation).
const { contextBridge, ipcRenderer } = require('electron');

let port = null;
const portListeners = [];
ipcRenderer.on('port', (event) => {
  port = event.ports[0];
  port.onmessage = (e) => portListeners.forEach((fn) => fn(e.data));
});

contextBridge.exposeInMainWorld('hello', {
  electronVersion: process.versions.electron,
  platform: process.platform,
  add: (a, b) => ipcRenderer.invoke('add', a, b),
  fail: () => ipcRenderer.invoke('fail'),
  echo: (value) => ipcRenderer.invoke('echo', value),
  openFile: () => ipcRenderer.invoke('open-file'),
  saveFile: () => ipcRenderer.invoke('save-file'),
  ping: (text) => ipcRenderer.send('ping', text),
  onPong: (fn) => ipcRenderer.on('pong', (_e, text) => fn(text)),
  onGreet: (fn) => ipcRenderer.on('greet', (_e, text) => fn(text)),
  sync: () => ipcRenderer.sendSync('sync', 'question'),
  portSend: (value) => port && port.postMessage(value),
  onPortMessage: (fn) => portListeners.push(fn),
  report: (name, value) => ipcRenderer.send('report', name, value),
});

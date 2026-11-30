// The right view's preload: its name, and its page's way to the main process.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('side', {
  name: 'right',
  ready: (info) => ipcRenderer.send('ready', info),
  pressed: (press) => ipcRenderer.send('pressed', press),
  onAck: (callback) => ipcRenderer.on('ack', (_e, count) => callback(count)),
});

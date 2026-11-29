// The preload: the server's port from the main process, what the page saw back to it.
const { contextBridge, ipcRenderer } = require('electron');

let port = null;
let ready = () => {};
ipcRenderer.on('port', (_event, p) => {
  port = p;
  ready(p);
});

contextBridge.exposeInMainWorld('pageFetch', {
  onPort: (fn) => {
    ready = fn;
    if (port !== null) fn(port);
  },
  report: (seen) => ipcRenderer.send('report', seen),
});

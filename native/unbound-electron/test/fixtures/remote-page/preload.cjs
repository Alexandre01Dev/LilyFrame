// The fixture's preload (test/remote-page.test.cjs): what it exposes is how a page from the web reaches the app.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('unboundTest', {
  preload: 'preload ran',
  ping: () => ipcRenderer.invoke('ping'),
  report: (seen) => ipcRenderer.send('report', seen),
});

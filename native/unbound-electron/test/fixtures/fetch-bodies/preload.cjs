// The fixture's preload (test/fetch-bodies.test.cjs): the page reports through it.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('unboundTest', {
  report: (seen) => ipcRenderer.send('report', seen),
});

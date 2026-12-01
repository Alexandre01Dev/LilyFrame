// The fixture's preload (test/module-graph.test.cjs): the page reports through it.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('unboundTest', {
  report: (seen) => ipcRenderer.send('report', seen),
});

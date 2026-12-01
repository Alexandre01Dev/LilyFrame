// The fixture's preload (test/other-origin-pictures.test.cjs): the page reports through it. The iframe has none, as an
// Electron subframe has none without nodeIntegrationInSubFrames.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('unboundTest', {
  report: (seen) => ipcRenderer.send('report', seen),
});

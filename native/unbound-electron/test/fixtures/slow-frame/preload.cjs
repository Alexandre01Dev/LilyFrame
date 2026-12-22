// The fixture's preload (test/slow-frame.test.cjs): the page reports through it. The iframes have none, as an
// Electron subframe has none without nodeIntegrationInSubFrames.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('unboundTest', {
  report: (seen) => ipcRenderer.send('report', seen),
});

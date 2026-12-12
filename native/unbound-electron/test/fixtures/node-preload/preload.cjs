// The fixture's preload (test/node-preload.test.cjs): not sandboxed, so it has Node's modules.
const fs = require('node:fs');
const fsp = require('fs/promises');
const path = require('node:path');
const os = require('os');
const crypto = require('crypto');
const { contextBridge, ipcRenderer, webFrame } = require('electron');

const DATA = path.join(__dirname, 'data.txt');
let loadSeen = false;
window.addEventListener('load', () => {
  loadSeen = true;
});
let loadedEvent = false;
process.once('loaded', () => {
  loadedEvent = true;
});

contextBridge.exposeInMainWorld('nodeApi', {
  data: fs.readFileSync(DATA, 'utf8'),
  readData: () => fs.readFileSync(DATA, 'utf8'),
  readDataAsync: () => fsp.readFile(DATA, 'utf8'),
  sha: (text) => crypto.createHash('sha256').update(text).digest('hex').slice(0, 8),
  sum: (a, b) => a + b,
  bytes: () => Buffer.from([1, 2, 3]),
  info: () => ({ type: process.type, sandboxed: process.sandboxed, platform: process.platform, eol: os.EOL.length, zoom: typeof webFrame.getZoomLevel() }),
  loaded: () => ({ loadSeen, loadedEvent }),
  nested: { deep: { fn: () => 'deep' }, list: [1, () => 'in a list'] },
  throws: () => {
    throw new TypeError('boom');
  },
  rejects: () => Promise.reject(new Error('async boom')),
  later: (callback) => setTimeout(() => callback('called back', { n: 1 }), 10),
  onPing: (callback) => ipcRenderer.on('ping', (_event, value) => callback(value)),
  invokeEcho: (value) => ipcRenderer.invoke('echo', value),
  syncQuestion: (value) => ipcRenderer.sendSync('sync-question', value),
  report: (seen) => ipcRenderer.send('report', seen),
});

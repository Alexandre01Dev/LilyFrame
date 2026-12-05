// The preload: the `preload` port it keeps, the `page` port handed to the page's world (window.postMessage with the
// port, as VS Code's preload hands its pty host's); what the page saw goes back to the main process.
const { contextBridge, ipcRenderer } = require('electron');

const lags = [];
const postedOf = (d) => (d instanceof Uint8Array ? Number(new TextDecoder().decode(d).split(' ')[1]) : d.posted);
let changed = () => {};
ipcRenderer.on('port', (event, name) => {
  const [port] = event.ports;
  if (name === 'page') {
    window.postMessage({ unprompted: 'port' }, '/', [port]);
    return;
  }
  port.onmessage = (e) => {
    lags.push(Date.now() - postedOf(e.data));
    changed();
  };
  port.postMessage('go');
});

contextBridge.exposeInMainWorld('unprompted', {
  preloadLags: () => lags.slice(),
  onPreloadMessage: (fn) => {
    changed = fn;
  },
  report: (seen) => ipcRenderer.send('report', seen),
});

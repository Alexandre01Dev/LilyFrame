// A view's preload: its page's way to the main process (each message tagged with the page's role by the page).
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('alive', {
  say: (channel, info) => ipcRenderer.send(`alive:${channel}`, info),
});

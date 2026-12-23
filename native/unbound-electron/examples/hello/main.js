// A minimal Electron app, as one is written for Electron: a window with a preload, IPC both ways, a dialog, a menu.
// `unbound-electron examples/hello` runs it on FrogLight.
//
// UNBOUND_HELLO_TEST=1 runs it as unbound-electron's test does (test/hello.test.cjs): the page goes through each feature and
// reports, the main process prints one `UNBOUND-HELLO {json}` line of what it saw, then quits.
const path = require('node:path');
const { app, BrowserWindow, ipcMain, dialog, Menu, MessageChannelMain } = require('electron');

// (What the menu bar tells the page is waited for where FrogLight has one.)
const MENU = process.platform === 'darwin';
const TEST = process.env.UNBOUND_HELLO_TEST === '1';
const seen = { events: [] };
let win = null;

function finish(ok) {
  if (!TEST) return;
  seen.ok = ok;
  process.stdout.write(`UNBOUND-HELLO ${JSON.stringify(seen)}\n`);
  app.quit();
}

ipcMain.handle('add', (_event, a, b) => a + b);
ipcMain.handle('fail', () => {
  throw new Error('this handler fails');
});
ipcMain.handle('echo', (event, value) => {
  seen.echoType = Object.prototype.toString.call(value);
  seen.senderIsWindow = event.sender === win.webContents && event.senderFrame.parent === null;
  return value;
});
ipcMain.handle('open-file', async () => {
  const r = await dialog.showOpenDialog(win, { title: 'Open a file', properties: ['openFile'] });
  return r.canceled ? null : r.filePaths[0];
});
ipcMain.handle('save-file', async () => {
  const r = await dialog.showSaveDialog(win, { title: 'Save as', defaultPath: path.join(app.getPath('documents'), 'hello.txt') });
  return r.canceled ? null : r.filePath;
});
ipcMain.on('ping', (event, text) => event.reply('pong', `pong: ${text}`));
ipcMain.on('sync', (event, question) => {
  event.returnValue = { answer: 42, question };
});
ipcMain.on('report', (_event, name, value) => {
  seen[name] = value;
  if (name === 'done') {
    // The page went through everything it could alone; what needs the main process too comes now.
    win.webContents.executeJavaScript('document.title').then((title) => {
      seen.executeJavaScript = title;
      if (!TEST || !MENU || seen.menu) finish(true);
    });
  }
});

function menu() {
  const template = [
    ...(process.platform === 'darwin' ? [{ role: 'appMenu' }] : []),
    {
      label: 'File',
      submenu: [
        {
          label: 'Greet',
          accelerator: 'CmdOrCtrl+G',
          click: (item, focused) => {
            seen.menu = { label: item.label, window: focused === win };
            win.webContents.send('greet', 'Hello from the menu bar');
            if (TEST && seen.executeJavaScript) finish(true);
          },
        },
        { type: 'separator' },
        { role: process.platform === 'darwin' ? 'close' : 'quit' },
      ],
    },
    { role: 'editMenu' },
    { role: 'windowMenu' },
  ];
  Menu.setApplicationMenu(Menu.buildFromTemplate(template));
}

app.whenReady().then(() => {
  menu();
  win = new BrowserWindow({
    width: 640,
    height: 360,
    show: false,
    title: 'Unbound Hello',
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, sandbox: true },
  });
  for (const name of ['ready-to-show', 'focus', 'blur', 'resize', 'page-title-updated']) win.on(name, () => seen.events.push(name));
  win.once('ready-to-show', () => win.show());
  win.webContents.on('did-finish-load', () => {
    seen.events.push('did-finish-load');
    // A MessagePort for the page: what it posts comes back doubled.
    const { port1, port2 } = new MessageChannelMain();
    port1.on('message', (e) => port1.postMessage(e.data * 2));
    port1.start();
    win.webContents.postMessage('port', null, [port2]);
  });
  win.on('closed', () => {
    win = null;
  });
  win.loadFile('index.html');
  if (TEST) setTimeout(() => finish(false), 30000).unref();
});

app.on('window-all-closed', () => app.quit());

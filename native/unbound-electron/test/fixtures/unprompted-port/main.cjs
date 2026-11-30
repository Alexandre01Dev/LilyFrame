// A minimal Electron app (test/unprompted-port.test.cjs): a utility process posts to the window's page on a
// MessagePort on a timer of its own, as VS Code's pty host posts a shell's output, with nothing the page did since to
// wake it (no input, no message of its own). Two ports: one kept by the preload, one it hands the page's own world
// with window.postMessage (as VS Code's preload hands the pty host's). Then the utility is asked to exit. The main
// process prints one `UNPROMPTED {json}` line: each message's lag from the utility's post to the page's listener, and
// the utility's pid (its type: a thread has none) and exit code.
const path = require('node:path');
const { app, BrowserWindow, ipcMain, utilityProcess, MessageChannelMain } = require('electron');

const COUNT = Number(process.env.UNPROMPTED_COUNT || 4);
let child = null;
let reported = false;
function report(seen) {
  if (reported) return;
  reported = true;
  const pid = child ? typeof child.pid : 'none';
  let printed = false;
  const print = (exit) => {
    if (printed) return;
    printed = true;
    process.stdout.write(`UNPROMPTED ${JSON.stringify({ ...seen, utility: { pid, exit } })}\n`);
    app.quit();
  };
  if (!child) return print(null);
  child.once('exit', print);
  child.postMessage('exit');
  setTimeout(() => print('did not exit'), 3000).unref();
}

ipcMain.on('report', (_event, seen) => report(seen));

app.whenReady().then(() => {
  child = utilityProcess.fork(path.join(__dirname, 'ticker.mjs'), [String(COUNT)], { serviceName: 'ticker' });
  const win = new BrowserWindow({
    width: 320,
    height: 200,
    show: true,
    webPreferences: { preload: path.join(__dirname, 'preload.cjs'), contextIsolation: true, sandbox: true },
  });
  win.webContents.on('did-finish-load', () => {
    for (const name of ['preload', 'page']) {
      const { port1, port2 } = new MessageChannelMain();
      child.postMessage(name, [port1]);
      win.webContents.postMessage('port', name, [port2]);
    }
  });
  win.loadFile('index.html');
  setTimeout(() => report({ timedOut: true }), Number(process.env.UNPROMPTED_TIMEOUT_MS || 20000)).unref();
});

app.on('window-all-closed', () => app.quit());

// A minimal Electron app (test/navigation-history.test.cjs) whose WebContentsView loads a page from the web behind a
// redirect, as Claude's desktop app loads https://claude.ai (302 to /login when signed out). Its did-navigate listener
// reads the view's navigationHistory as Claude's does on the first page it loads (getEntryAtIndex(0), then
// removeEntryAtIndex(0) when that entry is about:blank), and two other listeners throw, one of did-navigate and one of
// dom-ready. In Electron the page loads all the same and each throw is an uncaught exception. The main process prints
// one `HISTORY {json}` line and quits.
const path = require('node:path');
const http = require('node:http');
const { app, BrowserWindow, WebContentsView, ipcMain } = require('electron');

const uncaught = [];
process.on('uncaughtException', (e) => uncaught.push(String(e && e.message)));

const PAGE = '<!doctype html><html><head><meta charset="utf-8"><title>Signed out</title></head><body><p>log in</p></body></html>';
const server = http.createServer((req, res) => {
  if (req.url === '/') {
    res.writeHead(302, { location: '/login' });
    res.end();
  } else if (req.url === '/login') {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    res.end(PAGE);
  } else {
    res.writeHead(404);
    res.end();
  }
});

let reported = false;
const report = (out) => {
  if (reported) return;
  reported = true;
  process.stdout.write('HISTORY ' + JSON.stringify(out) + '\n');
  setTimeout(() => app.quit(), 100);
};

app.whenReady().then(() => {
  server.listen(0, '127.0.0.1', () => {
    server.unref();
    const base = `http://127.0.0.1:${server.address().port}`;
    const win = new BrowserWindow({ width: 320, height: 200 });
    const view = new WebContentsView({ webPreferences: { preload: path.join(__dirname, 'preload.cjs') } });
    win.contentView.addChildView(view);
    view.setBounds({ x: 0, y: 0, width: 320, height: 200 });
    const wc = view.webContents;
    const history = wc.navigationHistory;
    const events = [];
    const out = { base, events, uncaught };
    for (const name of ['did-start-navigation', 'did-redirect-navigation', 'did-navigate', 'dom-ready', 'did-finish-load']) wc.on(name, () => events.push(name));
    wc.on('did-navigate', (e, url, status) => {
      if (status >= 400) return;
      out.first = history.getEntryAtIndex(0);
      // (The active entry, which Chromium never removes.)
      out.removed = history.removeEntryAtIndex(0);
    });
    wc.on('did-navigate', () => {
      throw new Error('a listener of did-navigate threw');
    });
    wc.on('dom-ready', () => {
      throw new Error('a listener of dom-ready threw');
    });
    let page = null;
    let loaded = null;
    const done = () => {
      if (!page || !loaded) return;
      out.page = page;
      out.loadURL = loaded;
      out.after = {
        length: history.length(),
        active: history.getActiveIndex(),
        all: history.getAllEntries().map((e) => e.url),
        outOfRange: [history.getEntryAtIndex(1), history.getEntryAtIndex(-1)],
        same: wc.navigationHistory === history,
      };
      // (The uncaught exceptions are said on the next tick after their emit.)
      setImmediate(() => report(out));
    };
    ipcMain.on('seen', (e, seen) => {
      page = seen;
      done();
    });
    wc.loadURL(base + '/').then(
      () => ((loaded = 'resolved'), done()),
      (e) => ((loaded = 'rejected: ' + e.message), (page = page || { none: true }), done()),
    );
    setTimeout(() => report({ ...out, timedOut: true }), Number(process.env.NAVIGATION_HISTORY_TIMEOUT_MS || 30000)).unref();
  });
});

app.on('window-all-closed', () => app.quit());

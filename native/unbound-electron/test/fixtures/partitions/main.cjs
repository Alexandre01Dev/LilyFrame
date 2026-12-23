// A minimal Electron app (test/partitions.test.cjs) with a view of the default session, one of a partition in memory and
// one given a session, which open the same site: an HTTP server of its own on 127.0.0.1, which sets each a cookie. It
// prints one `partitions {json}` line, what each page and the server saw, and quits.
const http = require('node:http');
const { app, BrowserWindow, WebContentsView, session } = require('electron');

app.setPath('userData', process.env.PARTITIONS_PROFILE);

const asked = [];
const server = http.createServer((req, res) => {
  const { pathname, searchParams } = new URL(req.url, 'http://x');
  asked.push([pathname, req.headers.cookie || '']);
  if (pathname === '/kept.js') {
    res.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'max-age=600' });
    res.end('var kept = true;');
    return;
  }
  const mark = searchParams.get('mark');
  res.writeHead(200, { 'content-type': 'text/html', ...(mark ? { 'set-cookie': `served=${mark}; Max-Age=600` } : {}) });
  res.end(`<!doctype html><title>${mark || 'see'}</title><p>${mark || 'see'}</p><script src="kept.js"></script>${
    mark ? `<script>document.cookie = 'written=${mark}; max-age=600'; localStorage.item = '${mark}';</script>` : ''}`);
});

app.whenReady().then(async () => {
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const base = `http://127.0.0.1:${server.address().port}`;
  const win = new BrowserWindow({ width: 400, height: 300 });
  const views = {
    plain: new WebContentsView(),
    memory: new WebContentsView({ webPreferences: { partition: 'x' } }),
    given: new WebContentsView({ webPreferences: { session: session.fromPartition('persist:y'), partition: 'x' } }),
  };
  const report = { sessions: {}, seen: {}, scripts: {} };
  for (const [name, { webContents }] of Object.entries(views)) {
    report.sessions[name] = ['', 'x', 'persist:y'].filter((p) => webContents.session === session.fromPartition(p));
    webContents.session.setHttpCache({});
  }
  const load = async (view, url) => {
    win.contentView.addChildView(view);
    view.setBounds({ x: 0, y: 0, width: 400, height: 300 });
    await view.webContents.loadURL(base + url);
    const page = await view.webContents.executeJavaScript('[document.cookie, localStorage.item || null, kept]');
    win.contentView.removeChildView(view);
    return page;
  };
  for (const [name, view] of Object.entries(views)) {
    const before = asked.length;
    await load(view, `/set?mark=only-${name}`);
    report.scripts[name] = asked.slice(before).filter(([path]) => path === '/kept.js').length;
  }
  for (const [name, view] of Object.entries(views)) {
    const before = asked.length;
    const page = await load(view, '/see');
    report.seen[name] = { page, server: asked.slice(before).find(([path]) => path === '/see')[1] };
  }
  for (const view of Object.values(views)) view.webContents.close();
  console.log(`partitions ${JSON.stringify(report)}`);
  app.quit();
}).catch((e) => {
  console.log(`partitions ${JSON.stringify({ error: String((e && e.stack) || e) })}`);
  app.exit(1);
});

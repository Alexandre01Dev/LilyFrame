// A minimal Electron app (test/slow-frame.test.cjs) whose page from the web has iframes whose documents are slow to
// come: `slow`, of another origin; `moved`, whose address sends it on to a third origin; `gone`, taken out of the page
// before its document came. Two local servers make the three origins: http://127.0.0.1:PORT the page,
// http://localhost:PORT the frames, http://localhost:PORT2 where `moved` ends. The page posts to the frames before their
// documents are there, each message for an origin; a frame posts back what it was given. The main process prints one
// `SLOW_FRAME {json}` line, what happened in the order it happened, and quits.
const path = require('node:path');
const http = require('node:http');
const { app, BrowserWindow, WebContentsView, ipcMain } = require('electron');

const DELAY = 1200;
const happened = [];
let page = '';
let other = '';
let third = '';
let contents = null;
let reported = false;

const PAGE = () => `<!doctype html><meta charset="utf-8"><title>page</title><p>the page</p>
<iframe id="slow" src="${other}/slow.html" style="width:100px;height:40px"></iframe>
<iframe id="moved" src="${other}/moved.html" style="width:100px;height:40px"></iframe>
<iframe id="gone" src="${other}/gone.html" style="width:100px;height:40px"></iframe>
<script>
const frame = (id) => document.getElementById(id).contentWindow;
frame('slow').postMessage('for the other origin', '${other}');
frame('slow').postMessage('for a third origin', '${third}');
frame('moved').postMessage('for the other origin', '${other}');
frame('moved').postMessage('for any origin', '*');
const heard = [];
addEventListener('message', (e) => heard.push([e.source === frame('slow') ? 'slow' : 'moved', e.origin, e.data]));
requestAnimationFrame(() => requestAnimationFrame(() => fetch('/drawn')));
setTimeout(() => document.getElementById('gone').remove(), 300);
setTimeout(() => window.unboundTest.report({ heard }), ${DELAY * 2 + 800});
</script>`;

const FRAME = `<!doctype html><meta charset="utf-8"><title>frame</title><p>the frame</p>
<script>addEventListener('message', (e) => e.source.postMessage(e.data, e.origin));</script>`;

function report(seen) {
  if (reported) return;
  reported = true;
  const strip = (v) => JSON.parse(JSON.stringify(v).split(page).join('PAGE').split(other).join('OTHER').split(third).join('THIRD'));
  const frames = contents ? contents.mainFrame.framesInSubtree.map((f) => f.url) : [];
  process.stdout.write(`SLOW_FRAME ${JSON.stringify(strip({ seen, happened, frames }))}\n`);
  app.quit();
}

function answer(req, res) {
  const send = (status, headers, body) => {
    res.writeHead(status, headers);
    res.end(body);
  };
  const html = { 'content-type': 'text/html; charset=utf-8' };
  const later = (name, then) => setTimeout(() => {
    happened.push(name);
    then();
  }, DELAY);
  switch (req.url) {
    case '/index.html':
      return send(200, html, PAGE());
    case '/drawn':
      happened.push('drawn');
      return send(200, html, '');
    case '/slow.html':
      return later('slow answered', () => send(200, html, FRAME));
    case '/moved.html':
      return later('moved answered', () => send(302, { location: `${third}/end.html` }, ''));
    case '/gone.html':
      return later('gone answered', () => send(200, html, FRAME));
    case '/end.html':
      return send(200, html, FRAME);
    default:
      return send(404, { 'content-type': 'text/plain' }, 'missing');
  }
}

app.whenReady().then(async () => {
  const listen = () => new Promise((done) => {
    const server = http.createServer(answer);
    server.listen(0, '::', () => {
      server.unref();
      done(server.address().port);
    });
  });
  const [port, port2] = [await listen(), await listen()];
  page = `http://127.0.0.1:${port}`;
  other = `http://localhost:${port}`;
  third = `http://localhost:${port2}`;
  ipcMain.on('report', (e, seen) => report(seen));
  const webPreferences = { preload: path.join(__dirname, 'preload.cjs') };
  const inView = process.env.REMOTE_PAGE_VIEW === '1';
  const win = new BrowserWindow({ width: 420, height: 200, ...(inView ? {} : { webPreferences }) });
  contents = win.webContents;
  if (inView) {
    win.loadURL('data:text/html,<title>shell</title>');
    const view = new WebContentsView({ webPreferences });
    win.contentView.addChildView(view);
    view.setBounds({ x: 0, y: 0, width: 420, height: 200 });
    contents = view.webContents;
  }
  contents.on('did-frame-finish-load', (e, isMainFrame) => happened.push(isMainFrame ? 'page loaded' : 'frame loaded'));
  contents.on('did-finish-load', () => happened.push('finished'));
  contents.loadURL(page + '/index.html').catch((e) => report({ error: e.message }));
  setTimeout(() => report({ timedOut: true }), 40000).unref();
});

app.on('window-all-closed', () => app.quit());

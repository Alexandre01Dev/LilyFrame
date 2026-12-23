// A minimal Electron app (test/cross-origin-frame.test.cjs) whose page from the web has an iframe of another origin, as
// claude.ai has Turnstile's challenge frame. One HTTP server on this machine serves two origins:
// http://127.0.0.1:PORT, the page, and http://localhost:PORT, the frame and a classic script the page loads from there.
// Two host names are needed because cookies belong to a host whatever its port (RFC 6265 §8.5, as in Chromium). They
// are two sites: the frame has only its cookies that say SameSite=None.
// The page checks what HTML's cross-origin rules let it reach of the frame. The frame checks what it reaches of the
// page, and they post to each other both ways. The page then reports through the app's preload. The main process
// prints one `FRAMES {json}` line and quits. That line holds what the page saw, the subframe's events with their
// arguments, the frame tree, the request types its webRequest saw, and each origin's cookies.
// REMOTE_PAGE_VIEW=1 puts the page in a WebContentsView of the window, whose own page is a file of the app (shell.html).
const path = require('node:path');
const { app, BrowserWindow, WebContentsView, ipcMain, session } = require('electron');
const { onLoopbacks } = require('../loopbacks.cjs');

// (FRAME_SENT_ON=1: the iframe asks for an address of the page's own origin, which its server sends on to the other's.)
const frameAddress = () => (process.env.FRAME_SENT_ON === '1' ? '/sent-on' : `${other}/frame.html`);
const PAGE = (other) => `<!doctype html><meta charset="utf-8"><title>page</title>
<script src="${other}/lib/api.js"></script>
<p>the page</p>
<iframe id="f" name="widget" src="${frameAddress()}" style="width:200px;height:80px"></iframe>
<script>
const f = document.getElementById('f');
const seen = { origin: location.origin, api: globalThis.otherApi || 'api.js did not run', cookie: document.cookie };
const threw = (g) => { try { g(); return 'none'; } catch (e) { return e.name; } };
let done = false;
const finish = () => { if (done || !seen.echo || !seen.dynamicApi) return; done = true; window.unboundTest.report(seen); };
// (The same script of the other origin added by a script, with a query, as a page adds Turnstile's api.js.)
const s = document.createElement('script');
s.src = '${other}/lib/api.js?render=explicit';
s.async = true;
s.onload = () => { seen.dynamicApi = 'load ' + globalThis.otherApiRuns; finish(); };
s.onerror = () => { seen.dynamicApi = 'error'; finish(); };
document.head.appendChild(s);
addEventListener('message', (e) => {
  if (e.source !== f.contentWindow) return;
  if (e.data && e.data.kind === 'hello') {
    seen.fromFrame = e.data;
    seen.helloOrigin = e.origin;
    seen.contentDocument = String(f.contentDocument);
    seen.contentWindowDocument = threw(() => f.contentWindow.document);
    seen.contentWindowLocation = threw(() => f.contentWindow.location.href);
    e.source.postMessage('ping', e.origin);
  } else if (e.data && e.data.kind === 'echo') {
    seen.echo = e.data.text + ' from ' + e.origin;
    finish();
  }
});
setTimeout(() => { seen.timedOut = true; seen.echo = seen.echo || 'none'; seen.dynamicApi = seen.dynamicApi || 'none'; finish(); }, 20000);
</script>`;

const FRAME = (page) => `<!doctype html><meta charset="utf-8"><title>frame</title><p>the frame</p>
<script>
document.cookie = 'frameScript=3; SameSite=None; Secure; Path=/';
document.cookie = 'frameLax=3; Path=/';
const threw = (g) => { try { g(); return 'none'; } catch (e) { return e.name; } };
addEventListener('message', (e) => {
  if (e.source !== parent) return;
  e.source.postMessage({ kind: 'echo', text: 'echo ' + e.data + ' (' + e.origin + ')' }, e.origin);
});
parent.postMessage({
  kind: 'hello', origin: location.origin, href: location.href, cookie: document.cookie, name: window.name,
  parentDocument: threw(() => parent.document), topLocation: threw(() => top.location.href), parentIsTop: parent === top,
}, ${JSON.stringify(page)});
</script>`;

const events = [];
const requests = [];
let reported = false;
let page = '';
let other = '';
let contents = null;

async function report(seen) {
  if (reported) return;
  reported = true;
  const cookies = async (url) => (await session.defaultSession.cookies.get({ url })).map((c) => `${c.name}=${c.value}`).sort();
  const strip = (v) => JSON.parse(JSON.stringify(v).split(page).join('PAGE').split(other).join('OTHER'));
  const tree = contents
    ? contents.mainFrame.framesInSubtree.map((f) => ({ url: f.url, origin: f.origin, name: f.name, main: f === contents.mainFrame, parentIsMain: f.parent === contents.mainFrame }))
    : [];
  const out = { seen, events, requests, tree, cookies: { page: await cookies(page + '/'), other: await cookies(other + '/') } };
  process.stdout.write(`FRAMES ${JSON.stringify(strip(out))}\n`);
  app.quit();
}

function answer(req, res) {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const fromOther = String(req.headers.host || '').startsWith('localhost');
  const send = (type, body, headers = {}) => {
    res.writeHead(200, { 'content-type': type, ...headers });
    res.end(body);
  };
  if (!fromOther && url.pathname === '/index.html') send('text/html; charset=utf-8', PAGE(other), { 'set-cookie': 'pageSide=1; Path=/' });
  else if (!fromOther && url.pathname === '/sent-on') res.writeHead(302, { location: `${other}/frame.html` }).end();
  else if (fromOther && url.pathname === '/lib/api.js') send('text/javascript', "globalThis.otherApiRuns = (globalThis.otherApiRuns || 0) + 1; globalThis.otherApi = 'api.js ran';");
  else if (fromOther && url.pathname === '/frame.html') send('text/html; charset=utf-8', FRAME(page), { 'set-cookie': ['frameSide=2; SameSite=None; Secure; Path=/', 'frameLax=2; Path=/'] });
  else {
    res.writeHead(404, { 'content-type': 'text/plain' });
    res.end('missing');
  }
}

app.whenReady().then(() => {
  onLoopbacks(answer).then((port) => {
    page = `http://127.0.0.1:${port}`;
    other = `http://localhost:${port}`;
    ipcMain.on('report', (e, seen) => report(seen));
    const webPreferences = { preload: path.join(__dirname, 'preload.cjs') };
    const inView = process.env.REMOTE_PAGE_VIEW === '1';
    const win = new BrowserWindow({ width: 320, height: 200, ...(inView ? {} : { webPreferences }) });
    contents = win.webContents;
    if (inView) {
      // (The window has a page of its own, a file of the app, as Claude desktop's has under its claude.ai view.)
      win.loadFile(path.join(__dirname, 'shell.html'));
      const view = new WebContentsView({ webPreferences });
      win.contentView.addChildView(view);
      view.setBounds({ x: 0, y: 0, width: 320, height: 200 });
      contents = view.webContents;
    }
    contents.on('frame-created', (e, d) => events.push(['frame-created', d.frame.url, d.frame.name]));
    contents.on('did-frame-navigate', (e, url, code, text, isMainFrame, pid, rid) =>
      events.push(['did-frame-navigate', url, code, text, isMainFrame, pid === contents.getProcessId(), isMainFrame ? rid === contents.mainFrame.routingId : rid !== contents.mainFrame.routingId]),
    );
    contents.on('did-frame-finish-load', (e, isMainFrame) => events.push(['did-frame-finish-load', isMainFrame]));
    session.defaultSession.webRequest.onBeforeRequest((d, cb) => {
      requests.push([d.url, d.resourceType, d.frame ? d.frame === contents.mainFrame : null]);
      cb({});
    });
    contents.loadURL(page + '/index.html').catch((e) => report({ error: e.message }));
    setTimeout(() => report({ timedOut: 'main' }), Number(process.env.REMOTE_PAGE_TIMEOUT_MS || 40000)).unref();
  });
});

app.on('window-all-closed', () => app.quit());

// A minimal Electron app (test/remote-page.test.cjs) whose window loads a page from the web, as Claude's desktop app
// loads https://claude.ai: an HTTP server of its own on 127.0.0.1 serves it behind a redirect that sets cookies (one
// HttpOnly), with a style sheet, an image, a classic script, a module importing another, a fetch of an API and a link.
// The page reports what it saw through the app's preload (IPC), then goes to the next page by itself (no gesture),
// which reports too; the main process prints one `REMOTE {json}` line (what both pages saw, the session's cookies, the
// Cookie header the fetch carried, the window's navigation events) and quits.
const path = require('node:path');
const http = require('node:http');
const zlib = require('node:zlib');
const { app, BrowserWindow, WebContentsView, ipcMain, session } = require('electron');

/** A PNG of `width` x `height` opaque pixels. */
function png(width, height) {
  const crcTable = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (buf) => {
    let c = 0xffffffff;
    for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type), data]);
    const sum = Buffer.alloc(4);
    sum.writeUInt32BE(crc(body));
    return Buffer.concat([len, body, sum]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8; // bit depth
  header[9] = 2; // RGB
  const rows = [];
  for (let y = 0; y < height; y++) rows.push(Buffer.from([0, ...Array(width * 3).fill(200)]));
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', header), chunk('IDAT', zlib.deflateSync(Buffer.concat(rows))), chunk('IEND', Buffer.alloc(0))]);
}

const PAGE = `<!doctype html><meta charset="utf-8"><title>remote</title>
<link rel="stylesheet" href="style.css">
<p id="p">remote page</p>
<img id="img" src="/img/dot.png">
<a id="link" href="next.html">next</a>
<script src="js/classic.js"></script>
<script type="module" src="js/main.mjs"></script>`;

const MAIN_MODULE = `import { answer } from './dep.mjs';
const seen = { href: location.href, origin: location.origin, script: globalThis.classic, module: 'module ran: ' + answer };
try {
  // (What the layout knows of the style sheet's rule: its padding. The image as the layout drew it: its size.)
  seen.style = getComputedStyle(document.getElementById('p')).paddingLeft;
  const box = document.getElementById('img').getBoundingClientRect();
  seen.image = box.width + 'x' + box.height;
  seen.link = document.getElementById('link').href;
  seen.cookieBefore = document.cookie;
  document.cookie = 'page=2; Path=/';
  const r = await fetch('/api/data');
  seen.fetch = 'fetched ' + (await r.text());
  seen.preload = window.unboundTest && window.unboundTest.preload;
  seen.ipc = await window.unboundTest.ping();
} catch (e) {
  seen.error = String((e && e.stack) || e);
}
window.unboundTest.report(seen);
// Then the next page, by the page's own navigation (no gesture): the main process loads it (will-navigate).
location.href = document.getElementById('link').href;`;

const NEXT = `<!doctype html><meta charset="utf-8"><title>next</title><p>next page</p>
<script>window.unboundTest.report({ next: location.href, cookie: document.cookie, preload: window.unboundTest.preload });</script>`;

const events = [];
let cookieOnFetch = null;
let reported = false;
let base = '';
let first = null;
let willNavigate = null;
/** The first page's report, then the next page's (or a timeout, or a failure): the `REMOTE` line, and the app quits. */
async function report(seen) {
  if (reported) return;
  if (!first && !seen.timedOut && !seen.error) {
    first = seen;
    return;
  }
  reported = true;
  const next = first ? seen : null;
  const cookies = (await session.defaultSession.cookies.get({ url: base + '/' })).map((c) => `${c.name}=${c.value}`).sort();
  const { ipc, ...rest } = first || seen;
  process.stdout.write(`REMOTE ${JSON.stringify({ base, seen: rest, ipc, next, willNavigate, sessionCookies: cookies, cookieOnFetch, events: [...new Set(events)] })}\n`);
  app.quit();
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const send = (type, body) => {
    res.writeHead(200, { 'content-type': type });
    res.end(body);
  };
  if (url.pathname === '/') {
    res.writeHead(302, { location: '/app/index.html?q=1', 'set-cookie': ['server=1; Path=/', 'secret=hidden; Path=/; HttpOnly'] });
    res.end();
  } else if (url.pathname === '/app/index.html') send('text/html; charset=utf-8', PAGE);
  else if (url.pathname === '/app/next.html') send('text/html; charset=utf-8', NEXT);
  else if (url.pathname === '/app/style.css') send('text/css', '#p { padding-left: 7px }');
  else if (url.pathname === '/img/dot.png') send('image/png', png(3, 2));
  else if (url.pathname === '/app/js/classic.js') send('text/javascript', "globalThis.classic = 'classic script ran';");
  else if (url.pathname === '/app/js/main.mjs') send('text/javascript', MAIN_MODULE);
  else if (url.pathname === '/app/js/dep.mjs') send('text/javascript', 'export const answer = 42;');
  else if (url.pathname === '/api/data') {
    cookieOnFetch = req.headers.cookie || '';
    send('application/json', '{"answer":42}');
  } else {
    res.writeHead(404, { 'content-type': 'text/plain' });
    res.end('missing');
  }
});

app.whenReady().then(() => {
  server.listen(0, '127.0.0.1', () => {
    server.unref();
    base = `http://127.0.0.1:${server.address().port}`;
    ipcMain.handle('ping', () => 'pong from main');
    ipcMain.on('report', (e, seen) => report(seen));
    const webPreferences = { preload: path.join(__dirname, 'preload.cjs') };
    // (REMOTE_PAGE_VIEW=1: the page is a WebContentsView's in the window, as Claude's desktop app has claude.ai.)
    const inView = process.env.REMOTE_PAGE_VIEW === '1';
    const win = new BrowserWindow({ width: 320, height: 200, ...(inView ? {} : { webPreferences }) });
    let contents = win.webContents;
    if (inView) {
      const view = new WebContentsView({ webPreferences });
      win.contentView.addChildView(view);
      contents = view.webContents;
    }
    for (const name of ['did-start-loading', 'did-start-navigation', 'did-redirect-navigation', 'did-navigate', 'did-finish-load']) contents.on(name, () => events.push(name));
    contents.on('will-navigate', (e, url) => (willNavigate = url));
    contents.loadURL(base + '/').catch((e) => report({ error: e.message }));
    setTimeout(() => report({ timedOut: true }), Number(process.env.REMOTE_PAGE_TIMEOUT_MS || 30000)).unref();
  });
});

app.on('window-all-closed', () => app.quit());

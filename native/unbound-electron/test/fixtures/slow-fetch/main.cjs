// A page from the web and an iframe of another origin in it, each asking a slow server (every answer 800 ms after its
// request) for a fetch, an asynchronous XMLHttpRequest and an img of the other origin at once, while a timer of 20 ms
// runs (test/slow-fetch.test.cjs). Page: http://127.0.0.1:P; frame: http://127.0.0.1:Q (another port, so another
// origin). Each realm says what it got, how long all of it took, and the longest its timer waited; the servers say the
// most requests they had under way at once. One `SLOW {json}` line is printed and the app quits. Only local servers
// are used.
const path = require('node:path');
const http = require('node:http');
const zlib = require('node:zlib');
const { app, BrowserWindow, WebContentsView, ipcMain } = require('electron');

const DELAY = 800;

/** A `w` x `h` opaque PNG. */
function png(w, h) {
  const table = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (buf) => {
    let c = 0xffffffff;
    for (const b of buf) c = table[(c ^ b) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const sum = Buffer.alloc(4);
    sum.writeUInt32BE(crc(body));
    return Buffer.concat([len, body, sum]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(w, 0);
  header.writeUInt32BE(h, 4);
  header.set([8, 2, 0, 0, 0], 8); // 8 bits, RGB
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(w * 3, 200)]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', header), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
const IMAGE = png(3, 2);

// What a realm runs: its three requests at once (its own origin's fetch and XMLHttpRequest, an img of `other`), a
// timer of 20 ms meanwhile; `run` resolves to what it got, how long it took and the timer's longest wait.
const PROBE = (other) => `
const started = Date.now();
let last = started, gap = 0;
const beat = () => { const now = Date.now(); if (now - last > gap) gap = now - last; last = now; };
const tick = setInterval(beat, 20);
const got = {};
const fetched = fetch('/slow/fetch').then((r) => r.text()).then((t) => { got.fetch = t; }, (e) => { got.fetch = 'failed ' + e; });
const sent = new Promise((resolve) => {
  const x = new XMLHttpRequest();
  x.open('GET', '/slow/xhr');
  x.onload = () => { got.xhr = x.responseText; resolve(); };
  x.onerror = () => { got.xhr = 'failed'; resolve(); };
  x.send();
});
const loaded = new Promise((resolve) => {
  const i = new Image();
  i.onload = () => { got.image = 'load ' + i.naturalWidth + 'x' + i.naturalHeight; resolve(); };
  i.onerror = () => { got.image = 'error'; resolve(); };
  i.src = '${other}/slow/img.png';
});
const run = Promise.all([fetched, sent, loaded]).then(() => { beat(); clearInterval(tick); return { ...got, took: Date.now() - started, gap }; });
`;

const PAGE = (other) => `<!doctype html><meta charset="utf-8"><title>page</title>
<p>the page</p>
<iframe src="${other}/frame.html" style="width:200px;height:100px"></iframe>
<script>${PROBE(other)}
const seen = {};
let left = 2;
const finish = () => { if (--left === 0) window.unboundTest.report(seen); };
addEventListener('message', (e) => { if (e.data && e.data.kind === 'slow') { seen.frame = e.data.out; finish(); } });
run.then((out) => { seen.page = out; finish(); });
setTimeout(() => { seen.timedOut = true; left = 1; finish(); }, 60000);
</script>`;

const FRAME = (page) => `<!doctype html><meta charset="utf-8"><title>frame</title><p>the frame</p>
<script>${PROBE(page)}
run.then((out) => parent.postMessage({ kind: 'slow', out }, ${JSON.stringify(page)}));
</script>`;

let reported = false;
let page = '';
let other = '';
let underWay = 0;
let mostAtOnce = 0;
function report(seen) {
  if (reported) return;
  reported = true;
  process.stdout.write(`SLOW ${JSON.stringify({ ...seen, mostAtOnce })}\n`);
  app.quit();
}

// Both servers: their page, and the slow answers.
const serve = (own) => (req, res) => {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const send = (type, body) => {
    res.writeHead(200, { 'content-type': type });
    res.end(body);
  };
  if (url.pathname === '/index.html' && own === 'page') return send('text/html; charset=utf-8', PAGE(other));
  if (url.pathname === '/frame.html' && own === 'other') return send('text/html; charset=utf-8', FRAME(page));
  if (url.pathname.startsWith('/slow/')) {
    mostAtOnce = Math.max(mostAtOnce, ++underWay);
    setTimeout(() => {
      underWay--;
      if (url.pathname === '/slow/img.png') send('image/png', IMAGE);
      else send('text/plain', 'slow ' + url.pathname.slice('/slow/'.length));
    }, DELAY);
    return;
  }
  res.writeHead(404);
  res.end('missing');
};
const pages = http.createServer(serve('page'));
const others = http.createServer(serve('other'));

app.whenReady().then(() => {
  pages.listen(0, '127.0.0.1', () =>
    others.listen(0, '127.0.0.1', () => {
      pages.unref();
      others.unref();
      page = `http://127.0.0.1:${pages.address().port}`;
      other = `http://127.0.0.1:${others.address().port}`;
      ipcMain.on('report', (e, seen) => report(seen));
      const webPreferences = { preload: path.join(__dirname, 'preload.cjs') };
      // (REMOTE_PAGE_VIEW=1: the page is a WebContentsView's in the window, as Claude's desktop app has claude.ai.)
      const inView = process.env.REMOTE_PAGE_VIEW === '1';
      const win = new BrowserWindow({ width: 400, height: 300, ...(inView ? {} : { webPreferences }) });
      let contents = win.webContents;
      if (inView) {
        win.loadFile(path.join(__dirname, 'shell.html'));
        const view = new WebContentsView({ webPreferences });
        win.contentView.addChildView(view);
        view.setBounds({ x: 0, y: 0, width: 400, height: 300 });
        contents = view.webContents;
      }
      contents.loadURL(page + '/index.html').catch((e) => report({ error: e.message }));
      setTimeout(() => report({ timedOut: 'main' }), 90000).unref();
    }),
  );
});
app.on('window-all-closed', () => app.quit());

// A page from the web (http://127.0.0.1:P) and an iframe of another origin in it (http://localhost:P), each showing
// six pictures of a third origin (http://127.0.0.1:Q), as a sign-in challenge shows its tiles
// (test/other-origin-pictures.test.cjs), in a row of 100 x 100 boxes:
// - red: a div whose background a script sets once it has preloaded the picture (a challenge's tile);
// - green: an <img>;
// - blue: a canvas the picture is drawn into (drawn from the bytes the page's script was given);
// - magenta: a div whose background the HTML names;
// - orange: an <img> of an SVG;
// - teal: a div whose background is a blob: URL of the picture, fetched (CORS lets it through) and made a Blob.
// The frame's row is at the top of the window (its boxes' centres at y = 60), the page's below it (y = 190); the boxes'
// centres at x = 60, 170, 280, 390, 500, 610. Each realm asks for its pictures by addresses of its own (`?by=page`,
// `?by=frame`), and the picture server answers a picture one shows only to a request whose Referer is that realm's
// origin, as a server that keeps its pictures to its own pages may: each request must say the document it is for, as
// Chromium's do (strict-origin-when-cross-origin), an iframe's its own and not the page's around it. (Not the page's
// own fetch() of the blob's picture: the page's fetch() of another origin goes over the JS bridge's network, which
// sends no Referer; docs/electron-compat.md.) Each realm reports what loaded; one `PICTURES {json}` line is printed
// with what the picture server was asked (its address, the Referer and what was answered). The window stays for the
// test's capture. In a window, or
// (REMOTE_PAGE_VIEW=1) in a WebContentsView covering it, as Claude's desktop app shows claude.ai. Only local servers
// are used.
const path = require('node:path');
const http = require('node:http');
const zlib = require('node:zlib');
const { app, BrowserWindow, WebContentsView, ipcMain } = require('electron');

/** A `size` x `size` opaque PNG of the colour `[r, g, b]`. */
function png(size, [r, g, b]) {
  const table = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (buf) => {
    let c = 0xffffffff;
    for (const v of buf) c = table[(c ^ v) & 0xff] ^ (c >>> 8);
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
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header.set([8, 2, 0, 0, 0], 8); // 8 bits, RGB
  const pixel = Buffer.from([r, g, b]);
  const row = Buffer.concat([Buffer.from([0]), ...Array.from({ length: size }, () => pixel)]);
  const raw = Buffer.concat(Array.from({ length: size }, () => row));
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', header), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

const PICTURES = {
  '/tile.png': ['image/png', png(100, [0xdc, 0x26, 0x26])],
  '/img.png': ['image/png', png(100, [0x16, 0xa3, 0x4a])],
  '/canvas.png': ['image/png', png(100, [0x25, 0x63, 0xeb])],
  '/html.png': ['image/png', png(100, [0xc0, 0x26, 0xd3])],
  '/img.svg': ['image/svg+xml', Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="#ea580c"/></svg>')],
  // (Fetched by the realms' scripts: CORS lets every origin read it.)
  '/blob.png': ['image/png', png(100, [0x0d, 0x94, 0x88]), { 'access-control-allow-origin': '*' }],
};

// A realm's row and what it runs; `report(seen)` says what loaded; `by` names the realm in its pictures' addresses.
const ROW = (pictures, report, by) => `<style>body{margin:0;background:#fff} .b{display:inline-block;width:100px;height:100px;margin:10px 0 0 10px;vertical-align:top}</style>
<div class="b" id="tile"></div><img class="b" id="img" src="${pictures}/img.png?by=${by}"><canvas class="b" id="canvas" width="100" height="100"></canvas><div class="b" id="html" style="background-image:url('${pictures}/html.png?by=${by}')"></div><img class="b" id="svg" src="${pictures}/img.svg?by=${by}"><div class="b" id="blob"></div>
<script>
const seen = {};
let left = 5;
const done = () => { if (--left === 0) setTimeout(() => (${report})(seen), 300); };
const pre = new Image();
pre.onload = () => { seen.tile = pre.naturalWidth; document.getElementById('tile').style.background = 'url("${pictures}/tile.png?by=${by}") 50% 50% / 100px 100px no-repeat'; done(); };
pre.onerror = () => { seen.tile = 'error'; done(); };
pre.src = '${pictures}/tile.png?by=${by}';
const c = new Image();
c.onload = () => { try { document.getElementById('canvas').getContext('2d').drawImage(c, 0, 0, 100, 100); seen.canvas = 'drawn'; } catch (e) { seen.canvas = String(e); } done(); };
c.onerror = () => { seen.canvas = 'error'; done(); };
c.src = '${pictures}/canvas.png?by=${by}';
fetch('${pictures}/blob.png?by=${by}').then((r) => r.blob()).then((b) => {
  document.getElementById('blob').style.background = 'url(' + URL.createObjectURL(b) + ') 50% 50% / 100px 100px no-repeat';
  seen.blob = b.type;
  done();
}, (e) => { seen.blob = String(e); done(); });
for (const id of ['img', 'svg']) {
  const i = document.getElementById(id);
  const settle = (what) => { if (seen[id] === undefined) { seen[id] = what; done(); } };
  if (i.complete && i.naturalWidth) settle(i.naturalWidth);
  i.onload = () => settle(i.naturalWidth);
  i.onerror = () => settle('error');
}
setTimeout(() => (${report})({ ...seen, timedOut: true }), 8000);
</script>`;

let page = '';
let frame = '';
let pictures = '';
const asked = [];
const seen = {};
let reported = false;
function maybeReport() {
  if (reported || !seen.page || !seen.frame) return;
  reported = true;
  process.stdout.write(`PICTURES ${JSON.stringify({ ...seen, asked })}\n`);
}

const pages = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const send = (body) => {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    res.end(body);
  };
  if (url.pathname === '/index.html') {
    return send(`<!doctype html><meta charset="utf-8"><title>page</title><iframe src="${frame}/frame.html" style="display:block;border:0;width:720px;height:130px"></iframe>
${ROW(pictures, '(s) => window.unboundTest.report(s)', 'page')}
<script>addEventListener('message', (e) => { if (e.data && e.data.frame) window.unboundTest.report({ frame: e.data.frame }); });</script>`);
  }
  if (url.pathname === '/frame.html') return send(`<!doctype html><meta charset="utf-8"><title>frame</title>${ROW(pictures, `(s) => parent.postMessage({ frame: s }, ${JSON.stringify(page)})`, 'frame')}`);
  res.writeHead(404);
  res.end();
});
const pictureServer = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  const name = url.pathname; // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const by = url.searchParams.get('by');
  const referrer = req.headers.referer || '';
  const picture = PICTURES[name];
  // (Each realm's own origin, the one its requests must say; any for the page's fetch(), see above.)
  const own = by === 'frame' ? frame + '/' : by === 'page' ? page + '/' : null;
  const checked = !(by === 'page' && name === '/blob.png');
  const refused = !picture || (checked && referrer !== own);
  asked.push({ name, by, referrer, answered: refused ? 403 : 200 });
  if (refused) {
    res.writeHead(picture ? 403 : 404);
    return res.end();
  }
  res.writeHead(200, { 'content-type': picture[0], ...picture[2] });
  res.end(picture[1]);
});

app.whenReady().then(() => {
  pages.listen(0, '127.0.0.1', () =>
    pictureServer.listen(0, '127.0.0.1', () => {
      pages.unref();
      pictureServer.unref();
      page = `http://127.0.0.1:${pages.address().port}`;
      frame = `http://localhost:${pages.address().port}`;
      pictures = `http://127.0.0.1:${pictureServer.address().port}`;
      ipcMain.on('report', (e, s) => {
        if (s && s.frame) seen.frame = s.frame;
        else seen.page = s;
        maybeReport();
      });
      const webPreferences = { preload: path.join(__dirname, 'preload.cjs') };
      // (REMOTE_PAGE_VIEW=1: the page is a WebContentsView's covering the window, as Claude's desktop app has claude.ai.)
      const inView = process.env.REMOTE_PAGE_VIEW === '1';
      const win = new BrowserWindow({ width: 720, height: 300, ...(inView ? {} : { webPreferences }) });
      let contents = win.webContents;
      if (inView) {
        win.loadFile(path.join(__dirname, 'shell.html'));
        const view = new WebContentsView({ webPreferences });
        win.contentView.addChildView(view);
        view.setBounds({ x: 0, y: 0, width: 720, height: 300 });
        contents = view.webContents;
      }
      contents.loadURL(page + '/index.html').catch((e) => process.stdout.write(`PICTURES ${JSON.stringify({ error: e.message })}\n`));
      setTimeout(() => {
        if (!reported) process.stdout.write(`PICTURES ${JSON.stringify({ ...seen, timedOut: 'main', asked })}\n`);
        reported = true;
      }, 30000).unref();
    }),
  );
});
app.on('window-all-closed', () => app.quit());

// Images of a third origin drawn into canvases by an iframe of another origin, in a page from the web, as a sign-in
// challenge's frame draws its pictures (test/frame-images.test.cjs). Page: http://127.0.0.1:P; frame:
// http://localhost:P; images: http://127.0.0.1:Q (another port, so another origin than both), with a CORS header under
// /cors/ and none under /plain/. The image, a 120 x 80 yellow PNG, is made here. The same cases run in the frame and in
// the page; one `IMAGES {json}` line is printed, the origins written PAGE, OTHER and IMG, and the app quits. Only local
// servers are used.
const path = require('node:path');
const http = require('node:http');
const zlib = require('node:zlib');
const { app, BrowserWindow, WebContentsView, ipcMain } = require('electron');

/** A `w` x `h` PNG of one colour, `rgba` four bytes. */
function png(w, h, rgba) {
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
  header.set([8, 6, 0, 0, 0], 8); // 8 bits, RGBA
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(w * 4).fill(Buffer.from(rgba))]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', zlib.deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}
const IMAGE = png(120, 80, [255, 255, 0, 255]);

// The cases, run in a realm; `IMG` is the images' origin. Each resolves to a short line: how the image loaded, then
// the canvas's middle pixel, or why it could not be read.
const CASES = (IMG) => `
const middle = (draw) => {
  const c = document.createElement('canvas'); c.width = 120; c.height = 80;
  const x = c.getContext('2d'); draw(x);
  try { return Array.from(x.getImageData(60, 40, 1, 1).data).join(','); } catch (e) { return 'read: ' + e.name; }
};
const timeout = (p, ms) => Promise.race([p, new Promise((r) => setTimeout(() => r('timeout'), ms))]);
const loadImg = (src, cors) => new Promise((resolve) => {
  const i = new Image();
  if (cors) i.crossOrigin = 'anonymous';
  i.onload = () => resolve({ i, how: 'load ' + i.naturalWidth + 'x' + i.naturalHeight });
  i.onerror = () => resolve({ i, how: 'error' });
  i.src = src;
});
const cases = {
  imgCors: async () => { const { i, how } = await loadImg('${IMG}/cors/img.png', true); return how + ' ' + middle((x) => x.drawImage(i, 0, 0)); },
  imgPlain: async () => { const { i, how } = await loadImg('${IMG}/plain/img.png', false); return how + ' ' + middle((x) => x.drawImage(i, 0, 0)); },
  imgCorsRefused: async () => (await loadImg('${IMG}/plain/img.png?refused', true)).how,
  imgDecode: async () => { const i = new Image(); i.crossOrigin = 'anonymous'; i.src = '${IMG}/cors/img.png?decode'; try { await i.decode(); } catch (e) { return 'decode: ' + e.name; } return 'decoded ' + i.naturalWidth + 'x' + i.naturalHeight + ' ' + middle((x) => x.drawImage(i, 0, 0)); },
  domImg: async () => { const i = document.createElement('img'); i.src = '${IMG}/plain/img.png?dom'; document.body.appendChild(i); await new Promise((r) => { i.onload = r; i.onerror = r; }); return 'natural ' + i.naturalWidth + 'x' + i.naturalHeight + ' complete ' + i.complete; },
  fetchNoCors: async () => { const r = await fetch('${IMG}/plain/img.png?fetch', { mode: 'no-cors' }); return r.type + ' ' + r.status + ' ' + (await r.arrayBuffer()).byteLength; },
  fetchBlobUrl: async () => { const r = await fetch('${IMG}/cors/img.png?blob'); const b = await r.blob(); const { i, how } = await loadImg(URL.createObjectURL(b), false); return 'status ' + r.status + ' ' + how + ' ' + middle((x) => x.drawImage(i, 0, 0)); },
};
const runCases = async () => { const out = {}; for (const [k, f] of Object.entries(cases)) { try { out[k] = await timeout(f(), 8000); } catch (e) { out[k] = 'threw ' + (e && e.name); } } return out; };
`;

const PAGE = (other, img) => `<!doctype html><meta charset="utf-8"><title>page</title>
<p>the page</p>
<iframe id="f" src="${other}/frame.html" style="width:300px;height:200px"></iframe>
<script>${CASES(img)}
const seen = {};
let frameDone = false, pageDone = false;
const finish = () => { if (frameDone && pageDone) window.unboundTest.report(seen); };
addEventListener('message', (e) => { if (e.data && e.data.kind === 'images') { seen.frame = e.data.out; seen.frameOrigin = e.origin; frameDone = true; finish(); } });
runCases().then((out) => { seen.page = out; pageDone = true; finish(); });
setTimeout(() => { seen.timedOut = true; frameDone = pageDone = true; finish(); }, 60000);
</script>`;

const FRAME = (page, img) => `<!doctype html><meta charset="utf-8"><title>frame</title><p>the frame</p>
<script>${CASES(img)}
runCases().then((out) => parent.postMessage({ kind: 'images', out }, ${JSON.stringify(page)}));
</script>`;

let reported = false;
let page = '';
let other = '';
let img = '';
function report(seen) {
  if (reported) return;
  reported = true;
  const strip = (v) => JSON.parse(JSON.stringify(v).split(page).join('PAGE').split(other).join('OTHER').split(img).join('IMG'));
  process.stdout.write(`IMAGES ${JSON.stringify(strip(seen))}\n`);
  app.quit();
}

const pages = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const fromOther = String(req.headers.host || '').startsWith('localhost');
  if (!fromOther && url.pathname === '/index.html') {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    res.end(PAGE(other, img));
  } else if (fromOther && url.pathname === '/frame.html') {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    res.end(FRAME(page, img));
  } else {
    res.writeHead(404);
    res.end('missing');
  }
});
const images = http.createServer((req, res) => {
  const m = /^\/(cors|plain)\/img\.png$/.exec(new URL(req.url, 'http://x').pathname); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  if (!m) {
    res.writeHead(404);
    res.end('missing');
    return;
  }
  const headers = { 'content-type': 'image/png' };
  if (m[1] === 'cors') headers['access-control-allow-origin'] = '*';
  res.writeHead(200, headers);
  res.end(IMAGE);
});

app.whenReady().then(() => {
  pages.listen(0, '::', () =>
    images.listen(0, '127.0.0.1', () => {
      pages.unref();
      images.unref();
      page = `http://127.0.0.1:${pages.address().port}`;
      other = `http://localhost:${pages.address().port}`;
      img = `http://127.0.0.1:${images.address().port}`;
      ipcMain.on('report', (e, seen) => report(seen));
      const webPreferences = { preload: path.join(__dirname, 'preload.cjs') };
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

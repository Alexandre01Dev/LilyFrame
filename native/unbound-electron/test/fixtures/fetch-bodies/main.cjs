// A page from the web taking bodies of every kind from its servers (test/fetch-bodies.test.cjs): each byte's value, none,
// several megabytes, one the cache gives again, an error's, one of another origin that allows it, does not, or is not
// asked; compressed, of no said length, cut midway, left midway; by fetch and XMLHttpRequest. One `BODIES {json}` line is printed and the app quits. Only local servers are used.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const http = require('node:http');
const zlib = require('node:zlib');
const { app, BrowserWindow, ipcMain, session } = require('electron');

const LARGE = 5 * 1024 * 1024 + 3;
const counted = (n) => Buffer.from(Uint8Array.from({ length: n }, (_, i) => i));

const PAGE = (other) => `<!doctype html><meta charset="utf-8"><title>page</title><p>the page</p><script>
const exact = (buffer, length) => {
  const b = new Uint8Array(buffer);
  if (b.length !== length) return 'length ' + b.length;
  for (let i = 0; i < length; i++) if (b[i] !== (i & 255)) return 'byte ' + i;
  return 'exact';
};
const got = async (url, length, init) => { const r = await fetch(url, init); return r.type + ' ' + r.status + ' ' + exact(await r.arrayBuffer(), length); };
const sent = (url, length) => new Promise((done) => {
  const x = new XMLHttpRequest();
  x.open('GET', url);
  x.responseType = 'arraybuffer';
  x.onload = () => done(x.status + ' ' + exact(x.response, length));
  x.onerror = () => done('failed');
  x.send();
});
const read = async (url, length) => {
  const reader = (await fetch(url)).body.getReader(), all = [];
  for (let r; !(r = await reader.read()).done; ) all.push(r.value);
  return exact(await new Blob(all).arrayBuffer(), length);
};
(async () => {
  const seen = {};
  seen.every = await got('/every', 256);
  seen.empty = await got('/empty', 0);
  seen.large = await got('/large', ${LARGE});
  seen.read = await read('/large', ${LARGE});
  seen.kept = [await got('/kept', 256), await got('/kept', 256)];
  seen.error = await got('/error', 256);
  seen.xhr = await sent('/large', ${LARGE});
  seen.xhrEmpty = await sent('/empty', 0);
  seen.allowed = await got('${other}/allowed', 256);
  seen.refused = await got('${other}/every', 256).catch((e) => e.name);
  seen.opaque = await got('${other}/every', 0, { mode: 'no-cors' });
  const c = new AbortController(), gone = got('/large', ${LARGE}, { signal: c.signal }).catch((e) => e.name);
  c.abort();
  seen.aborted = await gone;
  seen.after = (await Promise.all([256, 0, 256].map((n) => got(n ? '/every' : '/empty', n)))).join();
  seen.zipped = await got('/zipped', ${LARGE});
  seen.unsaid = await got('/unsaid', ${LARGE});
  seen.moved = [await got('/moved', 256), await got('/moved', 256)];
  seen.cut = await got('/cut', 256).catch((e) => e.name);
  const all = await Promise.all(Array.from({ length: 14 }, () => got('/large', ${LARGE})));
  seen.together = [...new Set(all)].join();
  const s = new AbortController(), left = got('/endless', 0, { signal: s.signal }).catch((e) => e.name);
  await new Promise((r) => setTimeout(r, 300));
  s.abort();
  seen.left = await left;
  seen.leftSoon = await fetch('/left').then((r) => r.text());
  return seen;
})().then((seen) => window.unboundTest.report(seen), (e) => window.unboundTest.report({ error: String(e) }));
</script>`;

let reported = false;
let other = '';
let kept = 0;
let moved = 0;
let leaving;
const left = new Promise((r) => (leaving = r));
function report(seen) {
  if (reported) return;
  reported = true;
  process.stdout.write(`BODIES ${JSON.stringify({ ...seen, askedKept: kept, askedMoved: moved })}\n`);
  app.quit();
}

const serve = (req, res) => {
  const name = new URL(req.url, 'http://x').pathname.slice(1); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const send = (body, headers = {}, status = 200) => {
    res.writeHead(status, { 'content-type': 'application/octet-stream', 'cache-control': 'no-store', ...headers });
    res.end(body);
  };
  if (name === 'index.html') return send(PAGE(other), { 'content-type': 'text/html; charset=utf-8' });
  if (name === 'every') return send(counted(256));
  if (name === 'allowed') return send(counted(256), { 'access-control-allow-origin': '*' });
  if (name === 'empty') return send('');
  if (name === 'large') return send(counted(LARGE));
  if (name === 'error') return send(counted(256), {}, 503);
  if (name === 'kept') {
    kept++;
    return send(counted(256), { 'cache-control': 'max-age=600' });
  }
  if (name === 'zipped') return send(zlib.gzipSync(counted(LARGE)), { 'content-encoding': 'gzip' });
  if (name === 'unsaid') {
    const all = counted(LARGE);
    res.writeHead(200, { 'cache-control': 'no-store' });
    for (let i = 0; i < LARGE; i += 1000003) res.write(all.subarray(i, i + 1000003));
    return res.end();
  }
  if (name === 'moved') {
    moved++;
    return send('', { location: '/every', 'cache-control': 'max-age=600' }, 301);
  }
  if (name === 'cut') {
    res.writeHead(200, { 'cache-control': 'no-store', 'content-length': '200000' });
    return res.write(counted(100000), () => setTimeout(() => res.destroy(), 50));
  }
  // (Never over: it ends when the page wants no more of it, and `left` says whether it did within two seconds.)
  if (name === 'endless') {
    res.writeHead(200, { 'cache-control': 'no-store' });
    const more = setInterval(() => res.write(counted(100000)), 10);
    return res.on('close', () => (clearInterval(more), leaving('ended')));
  }
  if (name === 'left') return Promise.race([left, new Promise((r) => setTimeout(r, 2000, 'still sent'))]).then((said) => send(said));
  return send('missing', {}, 404);
};
const pages = http.createServer(serve);
const others = http.createServer(serve);

const cache = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-electron-bodies-'));
app.on('quit', () => fs.rmSync(cache, { recursive: true, force: true }));

app.whenReady().then(() => {
  session.defaultSession.setHttpCache({ folder: cache });
  pages.listen(0, '127.0.0.1', () =>
    others.listen(0, '127.0.0.1', () => {
      pages.unref();
      others.unref();
      other = `http://127.0.0.1:${others.address().port}`;
      ipcMain.on('report', (e, seen) => report(seen));
      const win = new BrowserWindow({ width: 400, height: 300, webPreferences: { preload: path.join(__dirname, 'preload.cjs') } });
      win.webContents.loadURL(`http://127.0.0.1:${pages.address().port}/index.html`).catch((e) => report({ error: e.message }));
      setTimeout(() => report({ timedOut: 'main' }), 60000).unref();
    }),
  );
});
app.on('window-all-closed', () => app.quit());

// A minimal Electron app (test/scheme-bodies.test.cjs) whose window's page is of the app's own scheme, answered by
// protocol.handle with bytes rather than files, as Fluxer's is: the page a string, its script (a name with a space) a
// stream, a script it adds and a module it imports, an API that echoes a POST's body, the scheme's origin and history. The page reports what it saw by fetching /report?seen=… of the same scheme;
// the main process prints one `SCHEME {json}` line (what the page saw, what the handler was asked) and quits.
const { app, BrowserWindow, protocol } = require('electron');

protocol.registerSchemesAsPrivileged([{ scheme: 'app-z', privileges: { standard: true, secure: true, supportFetchAPI: true } }]);

const asked = [];
let reported = false;
function report(seen) {
  if (reported) return;
  reported = true;
  process.stdout.write(`SCHEME ${JSON.stringify({ ...seen, asked })}\n`);
  app.quit();
}

const PAGE = '<!doctype html><meta charset="utf-8"><title>scheme</title><p id="p">scheme page</p><script src="js/main%20file.js"></script>';
const SCRIPT = `(async () => {
  const seen = { href: location.href, text: document.getElementById('p').textContent };
  try {
    const r = await fetch('/api/echo', { method: 'POST', headers: { 'content-type': 'text/plain' }, body: 'ping' });
    seen.echo = { status: r.status, body: await r.json() };
    // (Every byte as it is, of a fetch, an XMLHttpRequest and a form's file: bytes that are no UTF-8 were U+FFFD.)
    const bytes = new Uint8Array([10, 24, 0, 255, 128, 1]);
    seen.bytes = [await (await fetch('/api/bytes', { method: 'POST', body: bytes })).text()];
    seen.bytes.push(await new Promise((resolve) => {
      const x = new XMLHttpRequest();
      x.open('POST', '/api/bytes');
      x.onloadend = () => resolve(x.responseText);
      x.send(bytes.buffer);
    }));
    const form = new FormData();
    form.append('a "b"', 'x\\ny');
    form.append('f', new File([bytes], 'p.bin'));
    seen.bytes.push(await (await fetch('/api/bytes', { method: 'POST', body: form })).text());
  } catch (e) {
    seen.error = String((e && e.message) || e);
  }
  // A script a script adds, and a module it imports: asked of the handler by their addresses too.
  seen.late = await new Promise((resolve) => {
    const s = document.createElement('script');
    s.src = '/js/late.js';
    s.onload = () => resolve(globalThis.lateRan === true);
    s.onerror = () => resolve('error');
    document.head.append(s);
  });
  // Style sheets it adds: load once the handler answered, error when it has none (a CSS chunk loader waits for them).
  const sheet = (href) => new Promise((resolve) => {
    const l = document.createElement('link');
    l.rel = 'stylesheet';
    l.href = href;
    l.onload = () => resolve('load');
    l.onerror = () => resolve('error');
    document.head.append(l);
  });
  seen.sheets = [await sheet('/css/late.css'), await sheet('/css/missing.css')];
  try {
    seen.module = (await import('/js/mod.js')).value;
  } catch (e) {
    seen.module = 'error: ' + e.message;
  }
  // A standard, secure scheme (registered so above): an origin of its own, a path changed within it through the history
  // API (another host refused), a secure context.
  seen.origin = location.origin;
  seen.secure = [isSecureContext, typeof crypto.subtle];
  try {
    history.replaceState(null, '', '/moved?x=1');
    seen.moved = location.href;
  } catch (e) {
    seen.moved = e.name + ': ' + e.message;
  }
  try {
    history.replaceState(null, '', 'app-z://elsewhere/');
    seen.elsewhere = location.href;
  } catch (e) {
    seen.elsewhere = e.name;
  }
  fetch('/report?seen=' + encodeURIComponent(JSON.stringify(seen)));
})();`;

app.whenReady().then(() => {
  protocol.handle('app-z', async (request) => {
    const url = new URL(request.url);
    if (url.pathname !== '/report') asked.push(`${request.method} ${url.pathname}${url.search}`);
    if (url.pathname === '/') return new Response(PAGE, { headers: { 'content-type': 'text/html' } });
    if (url.pathname === '/js/main%20file.js') {
      const bytes = new TextEncoder().encode(SCRIPT);
      const body = new ReadableStream({
        start(controller) {
          controller.enqueue(bytes.slice(0, 16));
          controller.enqueue(bytes.slice(16));
          controller.close();
        },
      });
      return new Response(body, { headers: { 'content-type': 'text/javascript' } });
    }
    if (url.pathname === '/js/late.js') return new Response('globalThis.lateRan = true;', { headers: { 'content-type': 'text/javascript' } });
    if (url.pathname === '/css/late.css') return new Response('p { color: green }', { headers: { 'content-type': 'text/css' } });
    if (url.pathname === '/js/mod.js') return new Response('export const value = 42;', { headers: { 'content-type': 'text/javascript' } });
    if (url.pathname === '/api/echo') return Response.json({ method: request.method, body: await request.text() }, { status: 201 });
    if (url.pathname === '/api/bytes') return new Response(Buffer.from(await request.arrayBuffer()).toString('hex'));
    if (url.pathname === '/report') {
      report(JSON.parse(url.searchParams.get('seen')));
      return new Response('ok');
    }
    return new Response('missing', { status: 404 });
  });
  const win = new BrowserWindow({ width: 320, height: 200 });
  win.loadURL('app-z://site/?v=2');
  setTimeout(() => report({ timedOut: true }), Number(process.env.SCHEME_BODIES_TIMEOUT_MS || 20000)).unref();
});

app.on('window-all-closed', () => app.quit());

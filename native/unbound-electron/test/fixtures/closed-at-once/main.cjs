// A window closed while its page takes its time over its last events: when it left the screen (the window server's word,
// on-screen.js), when it was `closed`, and what its page was told. The window is shown for that, transparent and without
// the focus.
const { app, BrowserWindow } = require('electron');
const { spawn } = require('node:child_process');
const http = require('node:http');
const path = require('node:path');

const PAGE = `<!doctype html><title>page</title><script>
  const busy = (ms) => { const end = Date.now() + ms; while (Date.now() < end); };
  const say = (what) => navigator.sendBeacon('/said?' + what + ' ' + document.visibilityState);
  addEventListener('beforeunload', () => { say('beforeunload'); busy(300); });
  addEventListener('pagehide', () => { say('pagehide'); busy(300); });
  document.addEventListener('visibilitychange', () => say('visibilitychange'));
</script>`;

app.on('window-all-closed', () => {});
app.whenReady().then(async () => {
  const said = [];
  const server = http.createServer((req, res) => {
    if (req.url.startsWith('/said?')) said.push(decodeURIComponent(req.url.slice(6)));
    res.writeHead(200, { 'content-type': 'text/html' }).end(req.url === '/' ? PAGE : '');
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const win = new BrowserWindow({ width: 300, height: 200, show: false, opacity: 0 });
  const events = [];
  for (const e of ['close', 'hide', 'closed']) win.on(e, () => events.push(e));
  await win.loadURL(`http://127.0.0.1:${server.address().port}/`);
  win.showInactive();
  const watch = spawn('osascript', ['-l', 'JavaScript', path.join(__dirname, 'on-screen.js'), String(win.webContents.getOSProcessId())], { stdio: ['ignore', 'ignore', 'pipe'] });
  const seen = [];
  const until = async (is) => {
    for (const end = Date.now() + 8000; !is() && Date.now() < end; ) await new Promise((done) => setTimeout(done, 20));
  };
  watch.stderr.on('data', (d) => seen.push(...String(d).trim().split('\n').map((l) => JSON.parse(l))));
  await until(() => seen.at(-1)?.shown);
  const shown = seen.at(-1)?.shown === true;
  const asked = Date.now();
  let closed = 0;
  win.once('closed', () => (closed = Date.now()));
  win.close();
  await until(() => closed && seen.at(-1)?.shown === false);
  watch.kill();
  await until(() => said.length >= 3);
  const gone = seen.at(-1)?.shown === false ? seen.at(-1).at - asked : null;
  process.stdout.write(`CLOSED ${JSON.stringify({ shown, gone, closed: closed - asked, events, said })}\n`, () => app.exit(0));
});

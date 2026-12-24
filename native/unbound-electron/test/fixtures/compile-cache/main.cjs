// A minimal Electron app (test/compile-cache.test.cjs) whose view loads a page from the web several times with the
// session's compiled pages kept (session.setCompileCache): as it is, reloaded, forced, then with a rule added, a text
// changed and the kept file cut short. An HTTP server of its own on 127.0.0.1 serves it. It prints one
// `compile-cache {json}` line (what each load said it took up, what the page's styles were) and quits.
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { app, BrowserWindow, WebContentsView, session } = require('electron');

app.setPath('userData', process.env.COMPILE_CACHE_PROFILE);
const folder = path.join(process.env.COMPILE_CACHE_PROFILE, 'compiled');

let sheet = '.a { color: rgb(0, 0, 200) } li:first-child { margin: 1px } ul > li.b { padding: 2px }';
let text = 'one';
let ran = 0;
const page = () => `<!doctype html><meta charset="utf-8"><title>kept</title><link rel="stylesheet" href="style.css">
<body><p class="a" id="p">${text}</p><ul>${'<li class="b">item</li>'.repeat(20)}</ul><script>fetch('/ran')</script></body>`;
const server = http.createServer((req, res) => {
  const { pathname } = new URL(req.url, 'http://x');
  const send = (type, body, more) => {
    res.writeHead(200, { 'content-type': type, ...more });
    res.end(body);
  };
  if (pathname === '/ran') {
    ran++;
    send('text/plain', '');
  } else if (pathname === '/style.css' || pathname === '/secret/style.css') send('text/css', sheet);
  else if (pathname === '/secret/') send('text/html', page(), { 'cache-control': 'private, no-store' });
  else send('text/html', page());
});

const files = () => fs.promises.readdir(path.join(folder, 'pages')).catch(() => []);
const later = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
/** (A FrogLight writes what it keeps in a thread of its own, once the page is compiled.) */
async function until(is) {
  for (let i = 0; i < 100 && !(await is()); i++) await later(50);
}

app.whenReady().then(async () => {
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const base = `http://127.0.0.1:${server.address().port}`;
  const win = new BrowserWindow({ width: 400, height: 300 });
  const view = new WebContentsView();
  win.contentView.addChildView(view);
  view.setBounds({ x: 0, y: 0, width: 400, height: 300 });
  // (Off macOS a view's page is drawn in its window's FrogLight, which keeps nothing of it compiled: a window's own page.)
  const own = process.platform === 'darwin' ? null : new BrowserWindow({ width: 400, height: 300, show: false });
  const wc = own ? own.webContents : view.webContents;
  let said = null;
  wc.on('compiled', (report) => (said = report));
  const loads = [];
  const styles = [];
  const load = async (start) => {
    said = null;
    const loaded = new Promise((resolve) => wc.once('did-finish-load', resolve));
    start();
    await loaded;
    styles.push(await wc.executeJavaScript("getComputedStyle(document.getElementById('p')).color"));
    await later(300);
    return said;
  };
  const kept = async () => {
    const [name] = (await files()).filter((n) => n.endsWith('.lfk'));
    return name && path.join(folder, 'pages', name);
  };
  const written = async () => {
    const file = await kept();
    return file ? (await fs.promises.stat(file)).size : 0;
  };

  loads.push(await load(() => wc.loadURL(`${base}/`)));
  const filesOff = (await files()).length;
  session.defaultSession.setCompileCache({ folder });
  loads.push(await load(() => wc.loadURL(`${base}/`)));
  await until(written);
  loads.push(await load(() => wc.reload()));
  loads.push(await load(() => wc.reloadIgnoringCache()));
  await until(written);
  loads.push(await load(() => wc.reload()));
  sheet += ' li:nth-child(3), p.a { color: rgb(200, 0, 0) }';
  loads.push(await load(() => wc.reload()));
  await later(300);
  text = 'two';
  loads.push(await load(() => wc.reload()));
  const file = await kept();
  const modes = {
    folder: ((await fs.promises.stat(path.dirname(file))).mode & 0o777).toString(8),
    files: [((await fs.promises.stat(file)).mode & 0o777).toString(8)],
  };
  await fs.promises.truncate(file, (await written()) - 1);
  loads.push(await load(() => wc.reload()));
  const scripts = ran;
  await later(300);
  const before = await files();
  const restFiles = [wc._win._restFiles];
  session.defaultSession.setHttpCache({ folder: path.join(process.env.COMPILE_CACHE_PROFILE, 'answers') });
  await load(() => wc.loadURL(`${base}/`));
  restFiles.push(wc._win._restFiles);
  const noStore = await load(() => wc.loadURL(`${base}/secret/`));
  restFiles.push(wc._win._restFiles);
  const secret = own ? new BrowserWindow({ show: false, webPreferences: { partition: 'in memory' } }) : new WebContentsView({ webPreferences: { partition: 'in memory' } });
  if (!own) win.contentView.addChildView(secret);
  await secret.webContents.loadURL(`${base}/`);
  restFiles.push(secret.webContents._win._restFiles);
  session.defaultSession.setRestFiles(false);
  await load(() => wc.loadURL(`${base}/`));
  restFiles.push(wc._win._restFiles);
  if ((await files()).length !== before.length) throw new Error('a page not to be stored was kept');
  await session.defaultSession.clearCompileCache();
  const left = await files();
  process.stdout.write(`compile-cache ${JSON.stringify({ loads, filesOff, styles: styles.slice(1, 8), scripts, noStore, restFiles, modes, left })}\n`);
  app.quit();
}).catch((e) => {
  process.stderr.write(`${e.stack}\n`);
  app.exit(1);
});

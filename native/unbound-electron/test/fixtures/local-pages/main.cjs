'use strict';
// A page of the app's own that sends its window to another: a file to a file, a page of the app's scheme to another, and
// what none of them may reach. (test/local-pages.test.cjs)
const { app, BrowserWindow, WebContentsView, protocol, session } = require('electron');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
protocol.registerSchemesAsPrivileged([{ scheme: 'shown', privileges: { standard: true, secure: true } }]);
// (Outside the app's folder: a file's site is then its page's own folder.)
const folder = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), 'local-pages-'));
const site = path.join(folder, 'site');
const file = (name) => pathToFileURL(path.join(site, name)).href;
const EVENTS = ['will-navigate', 'did-start-navigation', 'did-navigate', 'did-fail-load', 'did-finish-load', 'render-process-gone'];

async function main() {
  fs.cpSync(path.join(__dirname, 'site'), site, { recursive: true });
  fs.writeFileSync(path.join(folder, 'outside.html'), '<!doctype html><title>outside</title>');
  // (A user of Windows may make no link to a file: one to the folder around then, out of the site as well.)
  try {
    fs.symlinkSync(path.join(folder, 'outside.html'), path.join(site, 'link.html'));
  } catch (e) {
    if (process.platform !== 'win32' || e.code !== 'EPERM') throw e;
    fs.symlinkSync(folder, path.join(site, 'link.html'), 'junction');
  }
  const answer = (name, title) => new Response(`<!doctype html><title>${title}</title><p>${name}`, { headers: { 'content-type': 'text/html' } });
  const own = session.fromPartition('local-pages');
  own.protocol.handle('shown', (request) => {
    const name = new URL(request.url).pathname;
    return name === '/none.html' ? new Response('', { status: 404 }) : answer(name, `shown ${name}`);
  });
  const server = http.createServer((_, res) => res.end('<!doctype html><title>web</title>')).listen(0, '127.0.0.1');
  await new Promise((resolve) => server.once('listening', resolve));
  const web = `http://127.0.0.1:${server.address().port}/`;

  const win = new BrowserWindow({ width: 300, height: 200, show: false, webPreferences: { preload: path.join(__dirname, 'preload.cjs'), session: own } });
  const wc = win.webContents;
  let heard = [];
  let keep = false;
  const short = (url) => url.replace(`${file('')}/`, '').replace(web, 'web/').replace(pathToFileURL(folder).href, '..');
  for (const name of EVENTS) {
    wc.on(name, (event, ...args) => {
      const url = [event && event.url, ...args].find((v) => typeof v === 'string' && v.includes(':'));
      heard.push(`${name}${url ? ` ${short(url)}` : ''}${name === 'did-fail-load' ? ` ${args[0]}` : ''}`);
      if (name === 'will-navigate' && keep) event.preventDefault();
    });
  }
  let closed = false;
  win.on('closed', () => (closed = true));
  const out = {};
  const tell = () => {
    server.close();
    process.stdout.write(`LOCAL ${JSON.stringify(out)}\n`, () => app.exit(0));
  };
  // What the page asks, then where the window is, what it shows, and whether that was read to its end.
  const step = async (name, code, ms = 1500) => {
    heard = [];
    if (code) wc.executeJavaScript(`${code}; 0`).catch(() => {});
    const until = Date.now() + ms;
    // (Gone and shown, or nothing for as long.)
    while (Date.now() < until && !heard.some((e) => e.startsWith('did-finish-load'))) await sleep(30);
    await sleep(120);
    const page = closed ? 'closed' : await Promise.race([
      wc.executeJavaScript("[document.title, document.readyState, typeof given === 'undefined' ? '' : given.by].join(', ')").catch((e) => `error ${e.message}`),
      sleep(4000).then(() => 'no answer'),
    ]);
    out[name] = { url: closed ? '' : short(wc.getURL()), page, events: heard.slice() };
  };

  await win.loadFile(path.join(site, 'one.html'));
  await step('location.href', "location.href = 'two.html'", 8000);
  await step('a link, to a folder', "document.getElementById('link').click()", 8000);
  await step('a link, back out of it', "document.getElementById('link').click()", 8000);
  await step('location.reload()', 'location.reload()', 8000);
  await step('location.replace', "location.replace('two.html')", 8000);
  if (closed) return tell();
  out.storage = await wc.executeJavaScript("localStorage.getItem('seen')");
  keep = true;
  await step('prevented', "location.href = 'one.html'");
  keep = false;
  await step('a file that is not there', "location.href = 'gone.html'");
  await step('out of the folder', "location.href = '../outside.html'");
  await step('out of it by a link', "location.href = 'link.html'");
  await step('a folder', "location.href = 'sub/'");
  await step('no scheme of the app', "location.href = 'nobody://a/b.html'");
  await win.loadFile(path.join(site, 'early.html'));
  await step('kept as it is read, it is read to its end', '');
  await step("to the app's scheme", "location.href = 'shown://a/one.html'", 8000);
  await step('from it to another page of it', "location.href = '/two.html'", 8000);
  await step('from it to a file', `location.href = ${JSON.stringify(file('one.html'))}`);
  await step('from it to nothing', "location.href = '/none.html'", 3000);
  // A view's page in the window, at its bounds: to another, the window's own staying.
  const view = new WebContentsView({ webPreferences: { session: own } });
  win.contentView.addChildView(view);
  view.setBounds({ x: 0, y: 0, width: 100, height: 100 });
  await view.webContents.loadFile(path.join(site, 'one.html'));
  view.webContents.executeJavaScript("location.href = 'two.html'; 0").catch(() => {});
  await Promise.race([new Promise((resolve) => view.webContents.once('did-finish-load', resolve)), sleep(8000)]);
  out["a view's"] = [short(view.webContents.getURL()), await view.webContents.executeJavaScript('document.title'), short(wc.getURL())];
  win.contentView.removeChildView(view);
  view.webContents.close();
  await win.loadURL(web);
  await step('from the web to a file', `location.href = ${JSON.stringify(file('one.html'))}`);
  await step("from the web to the app's scheme", "location.href = 'shown://a/one.html'");
  await step('from the web, reloaded', 'location.reload()', 8000);
  tell();
}
app.on('window-all-closed', () => {});
app.on('quit', () => fs.rmSync(folder, { recursive: true, force: true }));
app.whenReady().then(main).catch((e) => {
  process.stderr.write(`${e.stack}\n`);
  app.exit(1);
});

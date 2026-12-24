// A minimal Electron app (test/page-caches.test.cjs) that loads pages of the web, each with a script and a font of its
// own, in a session that keeps what it loads, in one that keeps nothing and in one in memory. An HTTP server of its own
// on 127.0.0.1 serves them. It prints one `page-caches {json}` line, what each page added to the caches all pages share
// (LILYFRAME_CACHE) and what it ran, and quits.
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { app, BrowserWindow, WebContentsView, session } = require('electron');

const { PAGE_CACHES_PROFILE: profile, PAGE_CACHES_FONT, LILYFRAME_CACHE: caches } = process.env;
app.setPath('userData', profile);
const font = fs.readFileSync(PAGE_CACHES_FONT);

// (Past the 256 KB from which a script's text is mapped from a file. `what` makes each another source.)
const source = (what) => `var ran = (window.ran || 0) + 1;\n${Array.from({ length: 12000 }, (_, i) => `ran += ${i} * 0; // ${what}\n`).join('')}`;
const page = (name, inline) => `<!doctype html><meta charset="utf-8"><title>${name}</title>
<style>@font-face { font-family: F; src: url(${name}.woff2) } p { font: 20px F, monospace }</style><p id="p">a text in its font</p>
<script src="${name}.js"></script>${inline ? `<script>${source(`${name} inline`)}</script>` : ''}`;
// (Each its own font, for the cache: the version its header says, which changes nothing it draws.)
const fontOf = (name) => {
  const own = Buffer.from(font);
  own.writeUInt16BE([...name].reduce((n, c) => (n * 31 + c.charCodeAt(0)) & 0xffff, 7), 26);
  return own;
};
const dataFont = (name) => `@font-face { font-family: F; src: url("data:font/woff2;base64,${fontOf(name).toString('base64')}") format("woff2") }`;
// (Its font in its sheet, or in its own rules: `dataown`, and `dataownsecret`, sent no-store.)
const dataPage = (name) => `<!doctype html><meta charset="utf-8"><title>${name}</title>
${name.startsWith('dataown') ? `<style>${dataFont(name)}</style>` : `<link rel="stylesheet" href="${name}.css">`}
<style>p { font: 20px F, monospace }</style><p id="p">a text in its font</p><script>var ran = 1;</script>`;
const server = http.createServer((req, res) => {
  const { pathname } = new URL(req.url, 'http://x');
  const name = path.basename(pathname).replace(/\..*/, '');
  // (`secret`: the script, the font or the sheet sent no-store, their page as any other; `closed`: the page alone.)
  const file = /\.(js|woff2|css)$/.test(pathname);
  const store = (name.endsWith('secret') && (file || name === 'dataownsecret')) || (name === 'closed' && !file) ? 'private, no-store' : 'max-age=600';
  const send = (type, body) => {
    res.writeHead(200, { 'content-type': type, 'cache-control': store });
    res.end(body);
  };
  if (pathname.endsWith('.js')) send('text/javascript', source(name));
  else if (pathname.endsWith('.woff2')) send('font/woff2', fontOf(name));
  else if (pathname.endsWith('.css')) send('text/css', dataFont(name));
  else if (name.startsWith('data')) send('text/html', dataPage(name));
  // (`around`: another site's page, in an iframe.)
  else if (name === 'around') send('text/html', `<!doctype html><title>around</title><p id="p">around</p><script>var ran = 1;</script><iframe src="${base}/plain"></iframe>`);
  else send('text/html', page(name, name === 'closed'));
});

let base = '';
// (What every page of this build uses, whatever it is: the DOM's own code, the caches' key.)
let common = new Set();
// (A script's file is marked as used by its date of change, a font's by its date of access: woff.rs's `touch`.)
const used = (of, file) => (of === 'fonts' ? file.atimeMs : file.mtimeMs);
// (The system's own fonts at a weight and a size, made for every page alike: they are no site's, and tell of none. A
// page's font has its site's key first, of 32 digits.)
const systems = (of, name) => of === 'fonts' && /^[0-9a-f]{16}-/.test(name);
const listing = () => {
  const all = {};
  const walk = (folder, of) => {
    for (const e of fs.existsSync(folder) ? fs.readdirSync(folder, { withFileTypes: true }) : []) {
      const at = path.join(folder, e.name);
      if (e.isDirectory()) walk(at, of);
      else if (!e.name.endsWith('.tmp') && !common.has(path.relative(caches, at)) && !systems(of, e.name)) all[path.relative(caches, at)] = used(of, fs.statSync(at));
    }
  };
  for (const of of ['js', 'fonts']) walk(path.join(caches, of), of);
  return all;
};
const later = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

app.whenReady().then(async () => {
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  base = `http://127.0.0.1:${server.address().port}`;
  const win = new BrowserWindow({ width: 400, height: 300 });
  const load = async (name, partition, host = base) => {
    // (An entry read is marked as used once an hour at most.)
    const old = Date.now() / 1000 - 7200;
    for (const file of Object.keys(listing())) fs.utimesSync(path.join(caches, file), old, old);
    const before = listing();
    const view = new WebContentsView({ webPreferences: { partition } });
    win.contentView.addChildView(view);
    view.setBounds({ x: 0, y: 0, width: 400, height: 300 });
    await view.webContents.loadURL(`${host}/${name}`);
    // (A script's code is kept at its page's first rest.)
    await later(4000);
    const ran = await view.webContents.executeJavaScript(`[ran, document.fonts.check('20px F'), document.getElementById('p').getBoundingClientRect().height > 0]`);
    win.contentView.removeChildView(view);
    view.webContents.close();
    await later(500);
    const after = listing();
    const added = { js: 0, texts: 0, fonts: 0, touched: 0 };
    for (const [file, at] of Object.entries(after)) {
      if (before[file] === undefined) added[file.startsWith('fonts') ? 'fonts' : /latin1-/.test(file) ? 'texts' : 'js']++;
      else if (before[file] !== at) added.touched++;
    }
    return { ran, ...added };
  };
  const report = {};
  await load('first');
  common = new Set(Object.keys(listing()));
  report.kept = await load('plain');
  report.again = await load('plain');
  // (Another site: the same page by another host.)
  const other = base.replace('127.0.0.1', 'localhost');
  report.other = [await load('plain', undefined, other), await load('plain', undefined, other)];
  report.around = [await load('around', undefined, other), await load('around', undefined, other)];
  report.noStore = await load('secret');
  report.ofNoStorePage = await load('closed');
  for (const name of ['data', 'datasecret', 'dataown', 'dataownsecret']) report[name] = [await load(name), await load(name)];
  report.memory = await load('one', 'memory');
  session.defaultSession.setHttpCache(null);
  report.private = await load('two');
  report.privateAgain = await load('plain');
  console.log(`page-caches ${JSON.stringify(report)}`);
  app.quit();
}).catch((e) => {
  console.log(`page-caches ${JSON.stringify({ error: String((e && e.stack) || e) })}`);
  app.exit(1);
});

// A minimal Electron app (test/late-font.test.cjs) whose view visits a page from the web twice with its compiled pages
// and their first pictures kept (session.setCompileCache, `pictures`). The page's font takes 900 ms to come the first
// time, and comes at once the second. An HTTP server of its own on 127.0.0.1 serves it. It prints one
// `late-font {json}` line, the files kept after each visit, and quits.
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { app, BrowserWindow, WebContentsView, session } = require('electron');

app.setPath('userData', process.env.LATE_FONT_PROFILE);
const folder = path.join(process.env.LATE_FONT_PROFILE, 'compiled');
const font = fs.readFileSync(process.env.LATE_FONT_FILE);

const PAGE = `<!doctype html><meta charset="utf-8"><title>font</title>
<style>@font-face { font-family: Late; src: url(late.woff2) } p { font-family: Late, sans-serif }</style><p id="p">a text in its font</p>`;
let fontAsked = 0;
const server = http.createServer((req, res) => {
  const send = (type, body) => {
    res.writeHead(200, { 'content-type': type });
    res.end(body);
  };
  if (req.url === '/late.woff2') setTimeout(() => send('font/woff2', font), fontAsked++ === 0 ? 900 : 0);
  else send('text/html', req.url === '/plain' ? '<!doctype html><title>plain</title><p>a page</p>' : PAGE);
});

const later = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const files = async () => (await fs.promises.readdir(path.join(folder, 'pages')).catch(() => [])).filter((n) => n.endsWith('.lfk')).length;

app.whenReady().then(async () => {
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const win = new BrowserWindow({ width: 400, height: 300 });
  const view = new WebContentsView();
  win.contentView.addChildView(view);
  view.setBounds({ x: 0, y: 0, width: 400, height: 300 });
  session.defaultSession.setCompileCache({ folder, pictures: true });
  // (A program's first page is not opened in a page host made ahead, which alone keeps pictures.)
  const base = `http://127.0.0.1:${server.address().port}`;
  await view.webContents.loadURL(`${base}/plain`);
  await later(2000);
  const before = await files();
  const kept = [];
  for (let visit = 0; visit < 2; visit++) {
    await view.webContents.loadURL(`${base}/`);
    // (What is kept is written once the page has nothing left to do.)
    await later(3000);
    kept.push((await files()) - before);
  }
  process.stdout.write(`late-font ${JSON.stringify({ kept, fontAsked })}\n`);
  app.quit();
}).catch((e) => {
  process.stderr.write(`${e.stack}\n`);
  app.exit(1);
});

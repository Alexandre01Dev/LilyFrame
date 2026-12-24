// What Electron says of an iframe sent elsewhere, and of an iframe that sends its window's page: each event, by its address,
// whose it is and who asked; and what one that is prevented does.
const { app, BrowserWindow } = require('electron');
const { onLoopbacks } = require('../loopbacks.cjs');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

app.whenReady().then(async () => {
  const asked = [];
  const PAGES = {
    '/top': `<!doctype html><title>top</title><body style="margin: 0"><iframe id=f name=f src="/first" style="width: 300px; height: 200px"></iframe>`,
    // (Kept where it is while it is read: it is read to its end, its `load` comes.)
    '/first': `<!doctype html><title>first</title><script>location.href = '/prevented-early';</script><script>onload = () => setTimeout(() => { location.href = '/prevented'; setTimeout(() => { location.href = '/next'; }, 300); }, 50)</script>`,
    '/next': `<!doctype html><title>next</title><script>onload = () => setTimeout(() => { top.location.href = '/top-prevented'; setTimeout(() => { top.location.href = '/last'; }, 300); }, 50)</script>`,
    '/last': `<!doctype html><title>last</title>`,
  };
  const port = await onLoopbacks((req, res) => {
    if (req.url !== '/favicon.ico') asked.push(req.url);
    res.writeHead(PAGES[req.url] ? 200 : 404, { 'content-type': 'text/html' }).end(PAGES[req.url] || '');
  });
  const own = `http://127.0.0.1:${port}`;
  const win = new BrowserWindow({ width: 400, height: 300, show: false });
  const wc = win.webContents;
  const at = (url) => String(url).replace(own, '');
  const who = (frame) => (!frame ? 'nobody' : frame === wc.mainFrame ? 'the page' : `the iframe at ${at(frame.url)}`);
  const events = [];
  for (const name of ['will-frame-navigate', 'will-navigate']) {
    wc.on(name, (e) => {
      events.push(`${name} ${at(e.url)}, ${e.isMainFrame ? 'main' : 'sub'}, ${who(e.frame)}, by ${who(e.initiator)}`);
      if (/prevented/.test(e.url) && (name === 'will-frame-navigate' || e.isMainFrame)) e.preventDefault();
    });
  }
  wc.on('did-frame-navigate', (_e, url, code, _text, isMain) => events.push(`did-frame-navigate ${at(url)}, ${code}, ${isMain ? 'main' : 'sub'}`));
  await win.loadURL(`${own}/top`);
  for (let i = 0; i < 100 && at(wc.getURL()) !== '/last'; i++) await sleep(50);
  await sleep(300);
  process.stdout.write(`EVENTS ${JSON.stringify({ events, asked, frames: wc.mainFrame.framesInSubtree.length })}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});

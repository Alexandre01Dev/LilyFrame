'use strict';
// A page takes out an iframe whose scripts run, asks for its layout, then changes in a way its page is compiled again for, all
// in one call of a script: what it says until 500 ms after.
const { app, BrowserWindow } = require('electron');
const { onLoopbacks } = require('../loopbacks.cjs');

app.whenReady().then(async () => {
  const said = [];
  let last;
  const done = new Promise((resolve) => (last = resolve));
  let port = 0;
  port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, `http://${req.headers.host}`);
    const html = (body) => res.writeHead(200, { 'content-type': 'text/html' }).end(body);
    if (url.pathname === '/iframe') return html(`<!doctype html><p>f</p><script>parent.postMessage('up', '*')</script>`);
    if (url.pathname === '/say') {
      said.push(decodeURIComponent(url.search.slice(1)));
      if (said.length === 3) last();
      return res.writeHead(204).end();
    }
    return html(`<!doctype html><title>gone</title><body><p>x</p><iframe src="http://localhost:${port}/iframe"></iframe><script>
      const say = (what) => fetch('/say?' + what);
      addEventListener('message', async () => {
        await say('the iframe runs');
        setTimeout(async () => {
          document.querySelector('iframe').remove();
          document.body.offsetWidth;
          document.body.style.background = 'linear-gradient(white, silver)';
          document.body.offsetWidth;
          await say('in the call');
          setTimeout(() => say('after it'), 500);
        }, 200);
      });</script>`);
  });
  const win = new BrowserWindow({ width: 700, height: 500, show: false });
  win.loadURL(`http://127.0.0.1:${port}/`).catch(() => {});
  await Promise.race([done, new Promise((resolve) => setTimeout(resolve, 15000))]);
  process.stdout.write(`GONE ${JSON.stringify(said)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});

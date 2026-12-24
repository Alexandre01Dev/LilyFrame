'use strict';
// Who an iframe's page asks as once it is compiled again: another site's iframe and a sandboxed srcdoc each ask for a file
// of the window's site with their credentials, before and after. What has them compiled again, AGAIN's: `around` (the page
// around changes their `scrolling`) or `itself` (each changes its own page, in a way that is not done in place).
const { app, BrowserWindow } = require('electron');
const { onLoopbacks } = require('../loopbacks.cjs');

const asks = (own, who) => `<body><p>${who}</p><script>
  let n = 0;
  const ask = async (when) => {
    let got;
    try { got = 'read ' + await (await fetch('${own}/secret?' + when, { credentials: 'include' })).text(); } catch (e) { got = 'refused'; }
    parent.postMessage('${who} ' + when + ': ' + got, '*');
  };
  addEventListener('message', async (e) => {
    if (${process.env.AGAIN === 'itself'}) {
      document.body.style.background = 'linear-gradient(white, silver)';
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
    ask(e.data);
  });
  ask('at first');
</script>`;

app.whenReady().then(async () => {
  const asked = [];
  let port = 0;
  let told;
  const report = new Promise((resolve) => (told = resolve));
  const answer = (req, res) => {
    const url = new URL(req.url, `http://${req.headers.host}`);
    const own = `http://127.0.0.1:${port}`;
    const html = (body, more = {}) => res.writeHead(200, { 'content-type': 'text/html', ...more }).end(body);
    if (url.pathname === '/') {
      const srcdoc = asks(own, 'sandboxed').replaceAll('&', '&amp;').replaceAll('"', '&quot;');
      return html(`<!doctype html><title>around</title><iframe id=other src="http://localhost:${port}/other"></iframe>
        <iframe id=sandboxed sandbox="allow-scripts" srcdoc="${srcdoc}"></iframe><script>
        const said = [], frames = [...document.querySelectorAll('iframe')];
        addEventListener('message', (e) => {
          said.push(e.data);
          if (said.length === 2) {
            if (${process.env.AGAIN !== 'itself'}) for (const f of frames) f.setAttribute('scrolling', 'no');
            setTimeout(() => { for (const f of frames) f.contentWindow.postMessage('again', '*'); }, 800);
          }
          if (said.length === 4) fetch('/told', { method: 'POST', body: JSON.stringify(said) });
        });</script>`, { 'set-cookie': 'secret=1' });
    }
    if (url.pathname === '/other') return html(asks(own, 'other'));
    if (url.pathname === '/secret') {
      const h = req.headers;
      asked.push(`${decodeURIComponent(url.search.slice(1))}: origin ${h.origin === 'null' ? 'null' : h.origin && new URL(h.origin).hostname}, cookie ${h.cookie}`);
      return res.writeHead(200, { 'content-type': 'text/plain' }).end('the secret');
    }
    if (url.pathname === '/told') {
      let body = '';
      req.on('data', (d) => (body += d)).on('end', () => (res.writeHead(204).end(), told(JSON.parse(body))));
      return;
    }
    res.writeHead(404).end();
  };
  port = await onLoopbacks(answer);
  const win = new BrowserWindow({ width: 700, height: 500, show: false });
  win.loadURL(`http://127.0.0.1:${port}/`).catch(() => {});
  const said = await Promise.race([report, new Promise((resolve) => setTimeout(resolve, 30000, null))]);
  process.stdout.write(`AGAIN ${JSON.stringify({ said, asked })}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});

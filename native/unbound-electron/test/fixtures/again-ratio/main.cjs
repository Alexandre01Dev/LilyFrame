'use strict';
// The pixel ratio a page and its iframe read around changes that have them compiled again whole, made from a timer, a
// message, a fetch's answer and a frame: `devicePixelRatio`, `matchMedia`, their events, the picture a `srcset` gives.
const { app, BrowserWindow } = require('electron');
const { onLoopbacks } = require('../loopbacks.cjs');

const page = (who) => `<!doctype html><body><p>${who}</p><script>
  const first = devicePixelRatio, said = [];
  let n = 0, resizes = 0, changes = 0;
  addEventListener('resize', () => resizes++);
  matchMedia('(resolution: ' + first + 'dppx)').onchange = () => changes++;
  const read = (when) => {
    if (devicePixelRatio !== first || !matchMedia('(resolution: ' + first + 'dppx)').matches) said.push(when + ': ratio ' + devicePixelRatio);
  };
  const again = () => {
    document.body.style.background = 'linear-gradient(white, rgb(200, 200, ' + (100 + ++n) + '))';
    document.body.offsetHeight;
  };
  const tick = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const channel = new MessageChannel();
  const message = () => new Promise((resolve) => {
    channel.port1.onmessage = resolve;
    channel.port2.postMessage(0);
  });
  const picture = async (after) => {
    const image = new Image();
    image.srcset = '/one.png?' + n + ' 1x, /two.png?' + n + ' 2x';
    await tick(0);
    if (!image.currentSrc.includes(first > 1 ? 'two' : 'one')) said.push(after + ': picture ' + image.currentSrc.replace(/.*\\//, ''));
  };
  const all = async () => {
    const waits = { timer: () => tick(0), message, answer: () => fetch('/x').then((r) => r.text()), frame: () => new Promise(requestAnimationFrame) };
    for (const [after, wait] of Object.entries(waits)) {
      for (let k = 0; k < 12; k++) {
        await wait();
        again();
        read(after + ', at once');
        await message();
        read(after + ', a message later');
        await tick(0);
        read(after + ', a timer later');
        await picture(after);
        await tick(5);
        read(after + ', 5 ms later');
      }
      await tick(60);
    }
    return { first, said: [...new Set(said)], resizes, changes };
  };
</script>`;

app.whenReady().then(async () => {
  let told;
  const report = new Promise((resolve) => (told = resolve));
  const port = await onLoopbacks((req, res) => {
    const path = req.url.split('?')[0];
    if (path === '/told') {
      let body = '';
      return req.on('data', (d) => (body += d)).on('end', () => {
        res.writeHead(204).end();
        told(body);
      });
    }
    if (path.endsWith('.png')) return res.writeHead(404).end();
    const html = {
      '/': `${page('page')}<iframe id=inner src="/inner"></iframe><script>
        addEventListener('load', async () => {
          await tick(300);
          const own = await all();
          onmessage = (e) => fetch('/told', { method: 'POST', body: JSON.stringify({ own, inner: e.data }) });
          inner.contentWindow.postMessage('go', '*');
        });</script>`,
      '/inner': `${page('iframe')}<script>onmessage = async (e) => e.source.postMessage(await all(), '*');</script>`,
    }[path];
    return res.writeHead(200, { 'content-type': 'text/html' }).end(html ?? 'x');
  });
  const win = new BrowserWindow({ width: 700, height: 500, show: false });
  win.loadURL(`http://127.0.0.1:${port}/`);
  process.stdout.write(`RATIO ${await report}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});

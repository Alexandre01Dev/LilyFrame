// The iframes of a page whose scripts reach their documents (its own origin's): how many times this machine's server is
// asked for each one's document, and what for (Sec-Fetch-Dest), and what the page then reads of it. frame-once.test.cjs has
// what Chromium 152 says of the same page (chrome-headless-shell 152.0.7977.30).
const { onLoopbacks } = require('../loopbacks.cjs');

async function site() {
  const asked = {};
  let read = {};
  let last = Date.now();
  let own;
  let other;
  const page = () => `<!doctype html><body>
    <iframe id="written" src="/in?written"></iframe>
    <iframe id="named" name="a name" src="/in?named"></iframe>
    <iframe id="no referrer" referrerpolicy="no-referrer" src="/in?no referrer"></iframe>
    <iframe id="sandboxed, its origin kept" sandbox="allow-same-origin allow-scripts" src="/in?sandboxed"></iframe>
    <iframe id="refused" src="/refused?refused"></iframe>
    <iframe id="written otherwise" src=" /a/../in?written otherwise#here "></iframe>
    <iframe id="sent on" src="/on?sent on"></iframe>
    <iframe id="sent on to another site" src="/away?sent on to another site"></iframe>
    <iframe id="another site's" src="${other}/in?another"></iframe>
    <iframe id="one of two" src="/in?both"></iframe><iframe id="the other of two" src="/in?both"></iframe>
    <iframe id="has one" src="/around?has one"></iframe>
    <script>
      const read = {};
      const text = (f) => { try { const d = f.contentDocument; return d === null ? null : d.body.textContent.trim(); } catch (e) { return e.name; } };
      const watch = (f) => f.addEventListener('load', () => { read[f.id] = text(f); fetch('/read', { method: 'POST', body: JSON.stringify(read) }); });
      document.querySelectorAll('iframe').forEach(watch);
      const add = (id, src) => { const f = document.createElement('iframe'); f.id = id; f.src = src; watch(f); document.body.append(f); return f; };
      add('added', '/in?added');
      add('added, then sent elsewhere', '/in?first').src = '/in?second';
      add('added, then taken out', '/in?taken').remove();
      onload = () => setTimeout(() => {
        add('added later', '/in?later');
        document.getElementById('written').src = '/in?written again';
      }, 100);
    </script>`;
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, own);
    const which = decodeURIComponent(url.search.slice(1));
    last = Date.now();
    if (url.pathname === '/read') {
      let body = '';
      req.on('data', (d) => (body += d)).on('end', () => {
        res.writeHead(204).end();
        const said = JSON.parse(body);
        if (Object.keys(said).length >= Object.keys(read).length) read = said;
      });
      return;
    }
    const html = (body, headers = {}) => res.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store', ...headers }).end(`<!doctype html>${body}`);
    if (url.pathname === '/page') return void html(page());
    if (!which) return void res.writeHead(404).end();
    (asked[which] ||= []).push(`${req.headers['sec-fetch-dest']}${req.headers.referer ? ' from ' + new URL(req.headers.referer).pathname : ''}`);
    if (url.pathname === '/on') return void res.writeHead(302, { location: '/in?where it was sent' }).end();
    if (url.pathname === '/away') return void res.writeHead(302, { location: `${other}/in?away` }).end();
    if (url.pathname === '/refused') return void html('refused', { 'x-frame-options': 'DENY' });
    if (url.pathname === '/around') return void html(`around <iframe src="/in?inside"></iframe><script>parent.document;</script>`);
    html(`the page ${which}`);
  });
  own = `http://127.0.0.1:${port}`;
  other = `http://localhost:${port}`;
  const run = async (go) => {
    await go(`${own}/page`);
    last = Date.now();
    while (Date.now() - last < 1500) await new Promise((ok) => setTimeout(ok, 50));
    return { asked, read };
  };
  return { run };
}

module.exports = { site };

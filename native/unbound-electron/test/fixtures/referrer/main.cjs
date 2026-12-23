// A minimal Electron app (test/referrer.test.cjs): pages from the web and the iframes in them, each document saying what
// it was told of where it came from (`document.referrer`) and of the pages around it (`location.ancestorOrigins`), the
// server what each request said (`Referer`). One server on this machine is two sites, http://127.0.0.1:PORT (the pages)
// and http://localhost:PORT. The main process prints one `REFERRER {json}` line, its addresses written PAGE and OTHER.
const { app, BrowserWindow } = require('electron');
const { onLoopbacks } = require('../loopbacks.cjs');

let page, other;
const asked = {};
const attribute = (text) => text.replace(/&/g, '&amp;').replace(/"/g, '&quot;');
const say = (name) =>
  `<script>onmessage = (e) => parent.postMessage(e.data, '*'); parent.postMessage({ at: ${name ? `'${name}'` : 'location.href'}, referrer: document.referrer, ancestors: [...location.ancestorOrigins], list: String(location.ancestorOrigins) }, '*')</script>`;
const data = (html) => `data:text/html,${encodeURIComponent(html)}`;
// (Everything small, on the screen: an iframe far below it is not loaded yet.)
const small = '<style>body { margin: 0; font-size: 1px } iframe { width: 60px; height: 40px; border: 0 } iframe.in { width: 20px; height: 10px }</style>';
const heard = `${small}<script>window.heard = []; onmessage = (e) => heard.push(e.data)</script>`;

const PAGES = {
  '/top': () => `${heard}
<iframe src="/same?a=1&amp;b#top"></iframe><iframe src="${other}/cross?b"></iframe><iframe src="//${other.slice(7)}/schemeless"></iframe>
<iframe referrerpolicy="no-referrer" src="${other}/none"></iframe><iframe referrerpolicy="unsafe-url" src="${other}/unsafe"></iframe>
<iframe sandbox="allow-scripts" src="${other}/boxed"></iframe><iframe src="/sent"></iframe><iframe src="/gone"></iframe>
<iframe srcdoc="${attribute(small + say('srcdoc') + '<iframe class="in" src="/in-srcdoc"></iframe>')}"></iframe>
<iframe sandbox="allow-scripts" srcdoc="${attribute(small + say('boxed srcdoc') + `<iframe class="in" src="${other}/in-boxed-srcdoc"></iframe>`)}"></iframe>
<iframe src="${data(small + say('data') + `<iframe class="in" src="${other}/in-data"></iframe>`)}"></iframe>
<iframe id="blank"></iframe>
<script>{ const w = blank.contentWindow; heard.push({ at: 'blank', referrer: w.document.referrer, ancestors: [...w.location.ancestorOrigins], list: String(w.location.ancestorOrigins) }); }</script>`,
  '/meta': () => `<meta name="referrer" content="no-referrer">${heard}<iframe src="${other}/by-meta"></iframe>`,
  '/head': () => `<link rel="stylesheet" href="/early.css">${heard}<iframe src="/by-head"></iframe>`,
  '/cross': () => `${small}${say()}<iframe class="in" src="${page}/deep?f"></iframe>`,
  '/boxed': () => `${small}${say()}<iframe class="in" src="${other}/in-boxed"></iframe>`,
};

function answer(req, res) {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  if (url.pathname === '/favicon.ico') return res.writeHead(404).end();
  (asked[url.pathname + url.search] ||= []).push(req.headers.referer ?? null);
  if (url.pathname === '/sent') return res.writeHead(302, { location: `${other}/sent-2` }).end();
  if (url.pathname === '/sent-2') return res.writeHead(302, { location: `${page}/sent-3` }).end();
  const headers = { 'content-type': 'text/html; charset=utf-8', ...(url.pathname === '/head' ? { 'referrer-policy': 'nonsense, origin' } : {}) };
  res.writeHead(url.pathname === '/gone' ? 404 : 200, headers).end(`<!doctype html>${(PAGES[url.pathname] || say)()}`);
}

const plain = (v) => JSON.parse(JSON.stringify(v).split(page).join('PAGE').split(other).join('OTHER'));

app.whenReady().then(async () => {
  const port = await onLoopbacks(answer);
  page = `http://127.0.0.1:${port}`;
  other = `http://localhost:${port}`;
  const win = new BrowserWindow({ width: 500, height: 400, show: false });
  const wc = win.webContents;
  const out = {};
  for (const [name, count] of [['top', 17], ['meta', 1], ['head', 1]]) {
    await win.loadURL(`${page}/${name}`);
    let heardNow = [];
    for (let k = 0; k < 150 && heardNow.length < count; k++) {
      await new Promise((done) => setTimeout(done, 100));
      heardNow = await wc.executeJavaScript('heard');
    }
    out[name] = Object.fromEntries(heardNow.map((d) => [d.at, [d.referrer, ...d.ancestors]]));
    out.lists = [...new Set([...(out.lists || []), ...heardNow.map((d) => d.list)])];
  }
  // (A link of the page's own: the window's document has a referrer too.)
  await wc.executeJavaScript(`{ const a = document.createElement('a'); a.href = '${other}/next'; document.body.append(a); a.click(); }`);
  for (let k = 0; k < 100 && !wc.getURL().endsWith('/next'); k++) await new Promise((done) => setTimeout(done, 100));
  for (let k = 0; k < 100 && out.next === undefined; k++) {
    await new Promise((done) => setTimeout(done, 100));
    out.next = await wc.executeJavaScript(`location.pathname === '/next' ? [document.referrer, location.ancestorOrigins.length] : undefined`).catch(() => undefined);
  }
  process.stdout.write(`REFERRER ${JSON.stringify(plain({ ...out, asked }))}\n`);
  app.quit();
});
app.on('window-all-closed', () => app.quit());

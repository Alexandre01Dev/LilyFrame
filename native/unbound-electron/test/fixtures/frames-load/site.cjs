// When a page and its iframes have loaded: the order of their `load` events, as the page tells this machine's server at its
// end. frames-load.test.cjs has what Chromium 152 did of the same (chrome-headless-shell 152.0.7977.30, a new profile).
const net = require('node:net');
const { onLoopbacks } = require('../loopbacks.cjs');

/** What a page notes, in order: `log`, of the window's page; those of its site say it there, those of another by a message. */
const NOTES = `<script>
  const log = [];
  const note = (what) => log.push(what);
  addEventListener('message', (e) => note(e.data));
  document.addEventListener('DOMContentLoaded', () => note('DOMContentLoaded'));
  addEventListener('load', () => note('window ' + document.readyState));
  let said = false;
  const tell = (after) => setTimeout(() => said || (said = true, fetch('/told', { method: 'POST', body: JSON.stringify(log) })), after);
</script>`;
/** An iframe that says its element's `load`. */
const iframe = (name, src, more = '') => `<iframe onload="note('${name}')" src="${src}" ${more}></iframe>`;

const PAGES = {
  // Each kind of iframe a page is written with, the slowest last: the window waits for all of them but the lazy one.
  written: (own, other) => `${NOTES}<body>
    ${iframe('own 300', own + '/f?after=300')}
    ${iframe('another site 450', other + '/f?after=450')}
    ${iframe('not shown 600', own + '/f?after=600', 'style="display: none"')}
    ${iframe('missing 750', own + '/missing?after=750')}
    ${iframe('its picture 900', own + '/f?picture=900')}
    ${iframe('its iframe 1050', own + '/f?inner=1050')}
    ${iframe('their iframe 1200', other + '/f?inner=1200')}
    <iframe onload="note('srcdoc, its picture 1350')" srcdoc="<img src='${own}/picture?after=1350'>"></iframe>
    <div style="height: 30000px"></div>${iframe('lazy', own + '/f?after=0', 'loading=lazy')}
    <script>tell(2500)</script>`,
  // Iframes a script puts in: before the page is read, as it is read, in `load`.
  added: (own, other) => `${NOTES}<body><script>
    const add = (name, src) => { const f = document.createElement('iframe'); f.onload = () => note(name); if (src) f.src = src; document.body.append(f); return f; };
    add('blank'); note('after blank');
    add('own 300', '${own}/f?after=300');
    document.addEventListener('DOMContentLoaded', () => add('in DOMContentLoaded 600', '${other}/f?after=600'));
    addEventListener('load', () => add('in load 200', '${own}/f?after=200'));
    tell(2000);
  </script>`,
  // One taken out while it is awaited, one sent elsewhere.
  changed: (own) => `${NOTES}<body>
    ${iframe('taken out', own + '/f?after=2000', 'id=out')}
    ${iframe('sent elsewhere', own + '/f?after=2000', 'id=sent')}
    <script>setTimeout(() => { note('taken out now'); document.getElementById('out').remove(); }, 200);
      setTimeout(() => { note('sent elsewhere now'); document.getElementById('sent').src = '${own}/f?after=300'; }, 400); tell(2600);</script>`,
  // The inside of one, its own window first; one that goes elsewhere by its own script.
  inside: (own, other) => `${NOTES}<body>
    ${iframe('own', own + '/f?says=own')}
    ${iframe('another', other + '/f?after=500&says=another')}
    ${iframe('goes on', own + '/goes')}
    <script>tell(2000)</script>`,
};

// What an iframe says as it is read, by its kind: `WORDS`, each written in the page (`read`) or put in by a script.
const word = (name, more = '') => `<!doctype html><script>parent.postMessage('${name}, its word', '*');</script><p>it</p>${more}`;
const LONG = '<p>more of it</p>\n'.repeat(4000);
const WORDS = {
  srcdoc: (own, other, name) => ({ srcdoc: word(name) }),
  'srcdoc, long': (own, other, name) => ({ srcdoc: word(name, LONG) }),
  data: (own, other, name) => ({ src: `data:text/html,${encodeURIComponent(word(name))}` }),
  own: (own, other, name) => ({ src: `${own}/word?name=${encodeURIComponent(name)}` }),
  'own, long': (own, other, name) => ({ src: `${own}/word?long&name=${encodeURIComponent(name)}` }),
  'another site': (own, other, name) => ({ src: `${other}/word?name=${encodeURIComponent(name)}` }),
  'another site, long': (own, other, name) => ({ src: `${other}/word?long&name=${encodeURIComponent(name)}` }),
};
const quoted = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;');
PAGES.first = (own, other) => `${NOTES}<body>
    ${Object.entries(WORDS).map(([kind, of]) => Object.entries(of(own, other, `${kind}, read`)).map(([k, v]) => `<iframe onload="note('${kind}, read')" ${k}="${quoted(v)}"></iframe>`)).join('\n')}
    <script>for (const [name, how] of ${JSON.stringify(Object.entries(WORDS).map(([kind, of]) => [`${kind}, script`, of(own, other, `${kind}, script`)])).replace(/<\//g, '<\\/')}) {
      const f = Object.assign(document.createElement('iframe'), how); f.onload = () => note(name); document.body.append(f); }
      addEventListener('load', () => tell(1000));</script>`;

// What a page reaches of an iframe of its own origin until its document has come, and what it does meanwhile: put in, then
// sent elsewhere. (Its window, the same all along: `true`.)
PAGES.slow = (own) => `${NOTES}<body>
    ${iframe('slow 1200', own + '/f?after=1200', 'id=slow')}
    <script>const f = document.getElementById('slow'), w = f.contentWindow;
      const at = (when) => note(when + ', ' + f.contentDocument.URL.replace('${own}', '') + ' ' + (w === f.contentWindow));
      at('at once');
      setTimeout(() => requestAnimationFrame(() => at('a frame')), 300);
      f.onload = () => {
        at('its load');
        f.onload = () => at('its next load');
        f.src = '${own}/f?after=800';
        at('sent on');
        setTimeout(() => at('meanwhile'), 300);
      };
      tell(3500);</script>`;

// (The rest a page is made of, for what an iframe's own `load` is.)
PAGES.rest = (own) => `${NOTES}<link rel=stylesheet href="${own}/sheet?after=500" onload="note('sheet 500')"><body>
    <img src="${own}/picture?after=700" onload="note('picture 700')">
    <img src="${own}/missing?after=800" onerror="note('missing 800')">
    <div style="width: 9px; height: 9px; background: url(${own}/picture?after=900)"></div>
    <script async src="${own}/script?after=1000"></script>
    <script>const seen = new Image(); seen.onload = () => note('not in the page 1100'); seen.src = '${own}/picture?after=1100';
      fetch('${own}/picture?after=1500').then(() => note('fetch 1500')); tell(2500);</script>`;

// What ends badly, or never comes: a page waits for it only until it does.
PAGES.ends = (own, other, nobody) => `${NOTES}<body>
    ${[['no picture', '/f?after=200'], ['cut', '/cut?after=300'], ['half', '/half?after=400'], ['turns round', '/round?n=0'], ['cut late', '/cut?after=1500']].map(([name, at]) => `<img src="${own}${at}" onerror="note('picture, ${name}')">`).join('')}
    <img src="${nobody}/picture" onerror="note('picture, nobody there')">
    <img src="nowhere://at/all" onerror="note('picture, no such scheme')">
    <img src="${own}/cut?after=9000" id=another onload="note('picture, another in its place')"><img src="${own}/picture?after=800" id=out onload="note('picture, taken out')">
    ${iframe('iframe, cut', own + '/cut?after=600')}${iframe('iframe, half', own + '/half?after=700')}${iframe('iframe, turns round', own + '/round?n=0')}
    ${iframe('iframe, nobody there', nobody + '/f')}${iframe('iframe, no such scheme', 'nowhere://at/all')}${iframe('iframe, nothing to show', own + '/nothing?after=900')}
    ${iframe('iframe, blank in its place', own + '/cut?after=9000', 'id=blank')}
    <script>setTimeout(() => { document.getElementById('out').remove(); document.getElementById('another').src = '${own}/picture?after=100'; document.getElementById('blank').src = 'about:blank'; }, 500);
      addEventListener('load', () => tell(1500)); tell(13000);</script>`;

// Addresses that no document is asked at, and one that has one: written in the page, put in by a script, and one
// that an iframe showing a page is sent to. What each shows in the end.
const NOWHERE = { unknown: 'nowhere://at/all', mail: 'mailto:a@b.test', file: 'file:///etc/hosts', text: 'data:text/plain,a' };
PAGES.nowhere = (own) => `${NOTES}<body>
    ${Object.entries(NOWHERE).map(([name, at]) => iframe(`${name}, written`, at)).join('')}
    <script>const at = ${JSON.stringify(NOWHERE)}, sent = {};
      const put = (src, heard) => { const f = document.createElement('iframe'); f.onload = heard; f.src = src; document.body.append(f); return f; };
      for (const name in at) put(at[name], () => note(name + ', put in'));
      for (const name in at) sent[name] = put('${own}/f?after=100', () => { sent[name].onload = () => note(name + ', sent on'); setTimeout(() => { sent[name].src = at[name]; }, 50); });
      setTimeout(() => { for (const name in at) { const d = sent[name].contentDocument; note(name + ' shows ' + (d ? new URL(d.URL).pathname : 'another origin')); } }, 2900); tell(3000);</script>`;

/** An iframe's page. */
const framed = (asked, own) => `<!doctype html><title>framed</title><body>
  ${asked.has('picture') ? `<img src="${own}/picture?after=${asked.get('picture')}">` : ''}
  ${asked.has('inner') ? `<iframe src="${own}/f?after=${asked.get('inner')}"></iframe>` : ''}
  ${asked.has('says') ? `<script>addEventListener('load', () => parent.postMessage('${asked.get('says')}, its window', '*'));</script>` : ''}`;
const PICTURE = Buffer.from('R0lGODlhAQABAIAAAP8AAAAAACwAAAAAAQABAAACAkQBADs=', 'base64');

/** The site, served by this machine; `run(open)`: each of its pages opened by `open(url)`, what it told. */
async function site() {
  let told;
  const port = await onLoopbacks((req, res) => {
    const origin = `http://${req.headers.host}`;
    const url = new URL(req.url, origin);
    const asked = url.searchParams;
    const answer = (status, type, body) => setTimeout(() => res.writeHead(status, { 'content-type': type, 'cache-control': 'no-store' }).end(body), Number(asked.get('after') || 0));
    if (url.pathname === '/told') {
      let body = '';
      req.on('data', (d) => (body += d)).on('end', () => told(JSON.parse(body)));
      return answer(204, 'text/plain', '');
    }
    if (url.pathname === '/f') return answer(200, 'text/html', framed(asked, origin));
    if (url.pathname === '/word') return answer(200, 'text/html', word(asked.get('name'), asked.has('long') ? LONG : ''));
    if (url.pathname === '/goes') return answer(200, 'text/html', `<!doctype html><script>location.href = '/f?after=300&says=there';</script>`);
    if (url.pathname === '/cut') return setTimeout(() => req.socket.destroy(), Number(asked.get('after')));
    if (url.pathname === '/half') {
      res.writeHead(200, { 'content-type': 'image/gif', 'content-length': 5000 }).write(PICTURE.subarray(0, 20));
      return setTimeout(() => req.socket.destroy(), Number(asked.get('after')));
    }
    if (url.pathname === '/round') return res.writeHead(302, { location: `/round?n=${Number(asked.get('n')) + 1}` }).end();
    if (url.pathname === '/nothing') return answer(204, 'text/plain', '');
    if (url.pathname === '/sheet') return answer(200, 'text/css', 'body { color: red }');
    if (url.pathname === '/script') return answer(200, 'text/javascript', "note('script 1000')");
    if (url.pathname === '/picture') return answer(200, 'image/gif', PICTURE);
    const page = PAGES[url.pathname.slice(1)];
    return page ? answer(200, 'text/html', `<!doctype html><title>${url.pathname}</title>${page(own, other, nobody)}`) : answer(404, 'text/html', '<!doctype html>not there');
  });
  const own = `http://127.0.0.1:${port}`, other = `http://localhost:${port}`;
  // (An address of this machine nobody listens at: a port that was free a moment ago.)
  const free = await new Promise((done) => { const s = net.createServer().listen(0, '127.0.0.1', () => { const { port: p } = s.address(); s.close(() => done(p)); }); });
  const nobody = `http://127.0.0.1:${free}`;
  return {
    async run(open) {
      const report = {};
      for (const name of Object.keys(PAGES)) {
        const all = new Promise((done) => (told = done));
        open(`${own}/${name}`);
        report[name] = await Promise.race([all, new Promise((done) => setTimeout(done, 15000, null))]);
      }
      return report;
    },
  };
}
module.exports = { site, WORDS: Object.keys(WORDS) };

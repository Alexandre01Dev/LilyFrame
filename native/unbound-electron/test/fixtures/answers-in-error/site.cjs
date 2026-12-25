// The event an element has for each answer to what it asks for: a style sheet, a script, a module, a preload, an iframe, a
// picture, written in the page (`read`) or put in by a script; the answer whole, in error with a body or without, of
// another type, empty, cut in the middle, or nobody there. chromium.json has what Chromium 152 did of the same
// (chrome-headless-shell 152.0.7977.30, a new profile, two runs alike).
const net = require('node:net');
const { onLoopbacks } = require('../loopbacks.cjs');

const PICTURE = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const TYPES = {
  css: ['text/css', '#x { color: red }'],
  js: ['text/javascript', 'globalThis.ran = true;'],
  html: ['text/html', '<p>page</p>'],
  png: ['image/png', PICTURE],
};
const ANSWERS = ['ok', '404', '404 empty', '404 html', '500', '204', 'html', 'empty', 'cut', 'nobody', 'other 404'];
/** Each kind of element: what it asks for, its tag, its attributes, and the one its address goes in. */
const KINDS = {
  sheet: ['css', 'link', { rel: 'stylesheet' }, 'href'],
  script: ['js', 'script', {}, 'src'],
  module: ['js', 'script', { type: 'module' }, 'src'],
  'preload as style': ['css', 'link', { rel: 'preload', as: 'style' }, 'href'],
  'preload as script': ['js', 'link', { rel: 'preload', as: 'script' }, 'href'],
  modulepreload: ['js', 'link', { rel: 'modulepreload' }, 'href'],
  iframe: ['html', 'iframe', {}, 'src'],
  picture: ['png', 'img', {}, 'src'],
};

const page = (address) => {
  const all = Object.entries(KINDS).flatMap(([kind, [ext, tag, attributes, at]]) => ANSWERS.map((answer) => [`${kind}, ${answer}`, tag, attributes, at, ext, answer]));
  const written = all.map(([name, tag, attributes, at, ext, answer]) => {
    const own = Object.entries({ ...attributes, [at]: address(ext, answer) }).map(([k, v]) => `${k}="${v}"`).join(' ');
    return `<${tag} ${own} onload="on(event, '${name}, read')" onerror="on(event, '${name}, read')">${tag === 'script' || tag === 'iframe' ? `</${tag}>` : ''}`;
  });
  return `<!doctype html><title>answers</title><script>
    const got = {};
    const on = (e, name) => { got[name] = (got[name] ? got[name] + '+' : '') + e.type; };
    addEventListener('load', () => {
      got['before the window'] = Object.keys(got).length;
      setTimeout(() => fetch('/told', { method: 'POST', body: JSON.stringify(got) }), 2500);
    });
  </script><body>
  ${written.join('\n')}
  <script>
    for (const [name, tag, attributes, at, address] of ${JSON.stringify(all.map(([name, tag, attributes, at, ext, answer]) => [name, tag, attributes, at, address(ext, answer)]))}) {
      const e = document.createElement(tag);
      for (const [k, v] of Object.entries(attributes)) e.setAttribute(k, v);
      e.onload = e.onerror = (event) => on(event, name + ', script');
      e.setAttribute(at, address);
      document.body.append(e);
    }
  </script>`;
};

/** The site, served by this machine; `run(open)`: its page opened by `open(url)`, what it told. */
async function site() {
  let told;
  let asked = 0;
  // (An address of this machine nobody listens at: a port that was free a moment ago.)
  const free = await new Promise((done) => { const s = net.createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => done(port)); }); });
  const port = await onLoopbacks((req, res) => {
    const [, ext, answer] = new URL(req.url, 'http://x').pathname.split('/').map(decodeURIComponent);
    if (ext === 'told') {
      let body = '';
      req.on('data', (d) => (body += d)).on('end', () => { res.writeHead(204).end(); told(JSON.parse(body)); });
      return;
    }
    // (Each address is asked for once: nothing is answered from what another element got.)
    const address = (of, how) => `${how === 'nobody' ? `http://127.0.0.1:${free}` : how === 'other 404' ? `http://localhost:${port}` : ''}/${of}/${encodeURIComponent(how)}/${++asked}`;
    if (!ext) { res.writeHead(200, { 'content-type': 'text/html' }).end(page(address)); return; }
    if (!TYPES[ext] || !answer) { res.writeHead(404).end(); return; }
    const [type, body] = TYPES[ext];
    if (answer === 'cut') {
      res.writeHead(200, { 'content-type': type, 'content-length': 5000 }).write(body);
      setTimeout(() => res.destroy(), 50);
      return;
    }
    const status = Number(/\d+/.exec(answer)?.[0] || 200), html = /html/.test(answer);
    res.writeHead(status, status === 204 ? {} : { 'content-type': html ? 'text/html' : type }).end(/empty|204/.test(answer) ? '' : html ? '<p>no</p>' : body);
  });
  return {
    async run(open) {
      const all = new Promise((done) => (told = done));
      open(`http://127.0.0.1:${port}/`);
      return Promise.race([all, new Promise((done) => setTimeout(done, 25000, null))]);
    },
  };
}
module.exports = { site };

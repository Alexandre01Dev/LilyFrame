// What a page says as it is left, and what this machine's server receives of it: at each of the events a page left gets and
// in the script that leaves it, a beacon, a fetch with `keepalive` and one without, to its own site
// (http://127.0.0.1:PORT) and to another (http://localhost:PORT). last-words.test.cjs has what Chromium 152 sent of the same
// (chrome-headless-shell 152.0.7977.30, a new profile).
const { onLoopbacks } = require('../loopbacks.cjs');

/** How the page is left; `go`: by the window, as its address bar does. */
const WAYS = {
  'a link to another site': (own, other) => ({ to: `${other}/next` }),
  'a link to its own site': (own) => ({ to: `${own}/next` }),
  'the address bar': (own, other) => ({ go: `${other}/next` }),
  reloaded: () => ({ to: 'reload' }),
  'a link, the page no-referrer': (own, other) => ({ to: `${other}/next`, policy: 'no-referrer' }),
  'a link, the page origin': (own, other) => ({ to: `${other}/next`, policy: 'origin' }),
  'a link, the page unsafe-url': (own, other) => ({ to: `${other}/next`, policy: 'unsafe-url' }),
  closed: () => ({ close: true }),
};

const COOKIES = ['strict=1; Path=/; SameSite=Strict', 'lax=1; Path=/; SameSite=Lax', 'plain=1; Path=/'];

async function site() {
  let own;
  let other;
  let said = [];
  let last = 0;
  const page = ({ to }) => `<!doctype html><title>left</title><body><script>
    let n = 0;
    const say = (when) => {
      const k = ++n;
      for (const [site, at] of [['own', '${own}'], ['other', '${other}']]) {
        const url = (how) => at + '/said?' + new URLSearchParams({ n: k, when, how, site });
        navigator.sendBeacon(url('beacon'), 'some text');
        const options = { method: 'POST', body: 'some text', credentials: 'include', mode: site === 'own' ? 'cors' : 'no-cors' };
        fetch(url('keepalive'), { ...options, keepalive: true }).catch(() => {});
        fetch(url('plain'), options).catch(() => {});
      }
    };
    if (sessionStorage.left !== location.href) {
      for (const type of ['beforeunload', 'pagehide', 'unload']) addEventListener(type, () => say(type));
      document.addEventListener('visibilitychange', () => say('visibilitychange ' + document.visibilityState));
      onload = () => setTimeout(() => {
        ${to === 'reload' ? "sessionStorage.left = location.href; location.reload(); say('the script');" : ''}
        ${to && to !== 'reload' ? `const a = document.createElement('a'); a.href = '${to}'; document.body.append(a); a.click(); say('the script');` : ''}
      }, 50);
    }
  </script>`;
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, own);
    if (url.pathname === '/said') {
      last = Date.now();
      let length = 0;
      req.on('data', (d) => (length += d.length)).on('end', () => {
        const at = (v) => String(v ?? '-').replaceAll(own, 'OWN').replaceAll(other, 'OTHER');
        const { n, when, how, site: to } = Object.fromEntries(url.searchParams);
        said.push({ n: +n, when, how, to, method: req.method, origin: at(req.headers.origin), referer: at(req.headers.referer), cookies: (req.headers.cookie || '-').split('; ').sort().join(' '), type: at(req.headers['content-type']), length });
        res.writeHead(204).end();
      });
      return;
    }
    const way = WAYS[url.searchParams.get('way')];
    const how = way ? way(own, other) : {};
    res.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store', 'set-cookie': COOKIES, ...(how.policy ? { 'referrer-policy': how.policy } : {}) });
    res.end(url.pathname === '/page' ? page(how) : `<!doctype html><title>${url.pathname}</title><body>`);
  });
  own = `http://127.0.0.1:${port}`;
  other = `http://localhost:${port}`;
  /** `go(url)`: the window goes there and has loaded it; `close()`: it is closed as by its user. By way, by event: what came. */
  const run = async (go, close) => {
    const out = {};
    await go(`${other}/first`);
    for (const [name, way] of Object.entries(WAYS)) {
      const how = way(own, other);
      said = [];
      last = Date.now();
      await go(`${own}/page?${new URLSearchParams({ way: name, more: 'of the address' })}`);
      if (how.go) await go(how.go);
      if (how.close) await close();
      // (Once it has begun to leave: 50 ms after its `load`, over 900 on a machine at a load of 80.)
      for (const end = Date.now() + 5000; !said.length && Date.now() < end; ) await new Promise((ok) => setTimeout(ok, 50));
      while (Date.now() - last < 900) await new Promise((ok) => setTimeout(ok, 50));
      out[name] = said.sort((a, b) => a.n - b.n || (a.to + a.how < b.to + b.how ? 1 : -1));
    }
    return out;
  };
  return { run };
}

module.exports = { site };

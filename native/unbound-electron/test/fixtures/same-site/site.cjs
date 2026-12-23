'use strict';
// Two sites of one server on this machine, http://127.0.0.1:PORT (`a`) and http://localhost:PORT (`b`), and what cookies
// of `b` each of the ways there is to ask it something brings: test/same-site.test.cjs, and the Chromium whose answers it
// expects, which went through the same steps. `seen` says, by the name of each request, the names of the cookies that
// came with it.
const http = require('node:http');

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const NONE = 'SameSite=None; Secure; Path=/';

/** What the pages' scripts have in common. */
const COMMON = `const at = (o, k, kind = 'png') => o + '/k/' + k + '.' + kind;
const load = (tag, set, wait = 4000) => new Promise((ok) => { const e = document.createElement(tag); e.onload = e.onerror = () => ok(e); setTimeout(() => ok(e), wait); set(e); (tag === 'img' ? { append() {} } : document.body).append(e); });
const img = (src) => load('img', (i) => { i.src = src; });
const frame = (src, sandbox) => load('iframe', (f) => { if (sandbox) f.sandbox = sandbox; f.src = src; });
const by = (o, to) => o + '/r/' + encodeURIComponent(to);
const names = () => document.cookie.split('; ').map((c) => c.split('=')[0]).sort().join(' ');
const say = (k, what) => fetch('/say/' + k + '/' + encodeURIComponent(what));
// (An iframe's load may come before what its scripts ask: its page waits for the last of it.)
const until = (k) => fetch('/until/' + encodeURIComponent(k));
`;

async function site() {
  const seen = {};
  // The pages gone to whose script ran, `at` before their name: the window has their answer then, and keeps its cookies.
  const shown = new Set();
  const waiting = new Map();
  /** Resolves once `k` was asked: true, or false after `ms`. */
  const asked = (k, ms) => new Promise((ok) => {
    if (k in seen || shown.has(k)) return void ok(true);
    waiting.set(k, [...(waiting.get(k) || []), () => ok(true)]);
    setTimeout(() => ok(false), ms).unref();
  });
  let a = '';
  let b = '';
  const heard = (k) => {
    for (const done of waiting.get(k) || []) done();
  };
  const tell = (k, what) => {
    seen[k] = what;
    heard(k);
  };
  const pages = {
    // The page of the other site: all it may have of `b`.
    '/page.html': () => `<body><script>${COMMON}(async () => { const a = '${a}', b = '${b}';
      await img(at(b, 'img')); await load('script', (s) => { s.src = at(b, 'script', 'js'); }); await load('link', (l) => { l.rel = 'stylesheet'; l.href = at(b, 'sheet', 'css'); });
      await fetch(at(b, 'fetch no-cors'), { mode: 'no-cors', credentials: 'include' }).catch(() => 0);
      await fetch(at(b, 'fetch cors'), { credentials: 'include' }).catch(() => 0);
      await img(by(a, at(b, 'img sent on by a'))); await img(b + '/cross-set.png');
      await frame(b + '/frame.html'); await until("iframe's own iframe"); await img(at(b, 'page over')); })();</script>`,
    // `b`'s page in an iframe of `a`'s.
    '/frame.html': () => `<body><script>${COMMON}(async () => { const b = '${b}'; await say("iframe's document.cookie", names());
      document.cookie = 'jsLax=1; SameSite=Lax; Path=/'; document.cookie = 'jsBare=1; Path=/'; document.cookie = 'jsNone=1; ${NONE}';
      await img(at(b, "iframe's img")); await frame(at(b, "iframe's own iframe", 'html')); })();</script>`,
    // `b`'s own page: its files, by way of `a` too, and `a`'s page in it, which has `b`'s.
    '/own.html': () => `<body><script>${COMMON}(async () => { const a = '${a}', b = '${b}';
      await say('own document.cookie', names()); await img(at(b, 'own img')); await img(by(a, at(b, 'own img sent on by a')));
      await fetch(at(b, 'own fetch')); await frame(at(b, 'own iframe', 'html')); await frame(at(b, 'own sandboxed iframe', 'html'), 'allow-scripts');
      await frame(b + '/sandboxed.html', 'allow-scripts'); await until("sandboxed iframe's img"); await frame(a + '/between.html'); await until("iframe in a's iframe");
      await img(at(b, 'own page over')); })();</script>`,
    '/sandboxed.html': () => `<body><script>${COMMON}img(at('${b}', "sandboxed iframe's img"));</script>`,
    '/between.html': () => `<body><script>${COMMON}frame(at('${b}', "iframe in a's iframe", 'html'));</script>`,
    // A page that goes elsewhere: ?by=location|form&to=<address>.
    '/go.html': (q) => `<body><form method="post" action="${q.get('to')}"><input name="x" value="1"></form><script>setTimeout(() => { ${q.get('by') === 'form' ? 'document.forms[0].submit()' : `location.href = ${JSON.stringify(q.get('to'))}`}; }, 50);</script>`,
  };
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://x');
    const path = decodeURIComponent(url.pathname);
    const cookies = String(req.headers.cookie || '').split('; ').map((c) => c.split('=')[0]).filter(Boolean).sort().join(' ');
    const headers = { 'cache-control': 'no-store', 'access-control-allow-origin': a, 'access-control-allow-credentials': 'true' };
    const send = (type, body, more = {}) => res.writeHead(200, { 'content-type': type, ...headers, ...more }).end(body);
    let m;
    req.resume();
    if (path === '/set.html') {
      send('text/html', 'set', { 'set-cookie': ['strict=1; SameSite=Strict; Path=/', 'lax=1; SameSite=Lax; Path=/', `none=1; ${NONE}`, 'bare=1; Path=/', 'refused=1; SameSite=None; Path=/'] });
      return tell('set', cookies);
    }
    if (path === '/cross-set.png') return send('image/png', PNG, { 'set-cookie': ['crossStrict=1; SameSite=Strict; Path=/', 'crossLax=1; SameSite=Lax; Path=/', 'crossBare=1; Path=/', `crossNone=1; ${NONE}`] });
    if ((m = /^\/k\/(.*)\.(\w+)$/.exec(path))) {
      const types = { png: ['image/png', PNG], js: ['text/javascript', ''], css: ['text/css', ''], html: ['text/html', `<!doctype html><script>fetch('/at/' + encodeURIComponent(${JSON.stringify(m[1])}))</script>`] };
      // (A page reached from the other site may set its cookies, whatever they say.)
      send(...types[m[2]], m[1] === 'went' ? { 'set-cookie': ['wentStrict=1; SameSite=Strict; Path=/'] } : {});
      return tell(m[1], cookies);
    }
    if ((m = /^\/r(\d*)\/(.*)$/.exec(path))) return res.writeHead(Number(m[1] || 302), { location: encodeURI(decodeURI(m[2])), ...headers }).end();
    if ((m = /^\/say\/(.*)\/(.*)$/.exec(path))) return send('text/plain', ''), tell(m[1], m[2]);
    if ((m = /^\/at\/(.*)$/.exec(path))) return send('text/plain', ''), shown.add(`at ${m[1]}`), heard(`at ${m[1]}`);
    if ((m = /^\/until\/(.*)$/.exec(path))) return void asked(m[1], 10000).then(() => send('text/plain', ''));
    if (pages[path]) return send('text/html', '<!doctype html><meta charset="utf-8">' + pages[path](url.searchParams));
    return res.writeHead(404).end();
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  a = `http://127.0.0.1:${server.address().port}`;
  b = `http://localhost:${server.address().port}`;
  const k = (o, name) => `${o}/k/${encodeURIComponent(name)}.html`;
  const go = (from, by, to) => `${from}/go.html?by=${by}&to=${encodeURIComponent(to)}`;
  const sent = (o, to, status = 302) => `${o}/r${status}/${encodeURIComponent(to)}`;
  // What a browser goes to, one after the other, as its user types an address, and the request each ends with.
  const steps = [
    [`${b}/set.html`, 'set'],
    [k(b, 'typed'), 'typed'],
    [`${a}/page.html`, 'page over'],
    [k(b, 'typed after'), 'typed after'],
    [`${b}/own.html`, 'own page over'],
    [go(a, 'location', k(b, 'went')), 'went'],
    [go(a, 'form', k(b, 'posted')), 'posted'],
    [go(a, 'location', sent(a, k(b, 'went by a'))), 'went by a'],
    [go(b, 'location', k(b, 'own went')), 'own went'],
    [go(b, 'form', k(b, 'own posted')), 'own posted'],
    [go(b, 'location', sent(a, k(b, 'own went by a'))), 'own went by a'],
    [go(b, 'form', sent(a, k(b, 'own posted by a'), 307)), 'own posted by a'],
    [go(a, 'form', sent(b, k(b, 'posted then read'), 303)), 'posted then read'],
    [sent(a, k(b, 'typed by a')), 'typed by a'],
  ];
  /** The steps gone through, `load` a function that takes the window to an address; without `forms`, not those that post one. */
  const run = async (load, forms = true) => {
    for (const [address, until] of steps.filter(([address]) => forms || !address.includes('by=form'))) {
      await load(address);
      // (Not left before its answer came, whose cookies would go with it.)
      if (!(await asked(/\/(set|page|own)\.html$/.test(address) ? until : `at ${until}`, 25000))) seen[until] = 'never asked';
    }
    return seen;
  };
  return { a, b, seen, run, close: () => (server.close(), server.closeAllConnections()) };
}

module.exports = { site };

// A page of the site `a` (http://127.0.0.1:PORT) and the modules of others, `b` (http://localhost:PORT), where the user is
// signed in, and `c` (http://localhost:another port), each asked by every way a page has to a module. A page reads what a
// module exports, so another origin's is its page's only as that origin's answer allows it. Kept: what each way read, and
// what each request said (its cookies' names, its Origin, its Fetch Metadata). foreign-modules.test.cjs has what Chromium
// 152 gave for the same page (chrome-headless-shell 152.0.7977.30, a new profile, gone to by Page.navigate).
const { onLoopbacks } = require('../loopbacks.cjs');

/** The modules, by their paths: the origin each lets read it (`allow`), with the user's cookies (`cookies`), where it is
 * sent on to (`to`) and what it runs first (`first`), of the three origins' addresses. */
const modules = (a, b, c) => ({
  // Of `b`.
  silent: {},
  all: { allow: '*' },
  me: { allow: a },
  another: { allow: b },
  null: { allow: 'null' },
  'me with cookies': { allow: a, cookies: true },
  'all with cookies': { allow: '*', cookies: true },
  // Sent on: by the page's own site to `b`, by `b` to `c` (whose Origin is then `null`), and back to the page's own.
  'own to silent': { to: `${b}/silent.js?own` },
  'own to all': { to: `${b}/all.js?own` },
  'silent to all': { to: `${c}/all.js?silent` },
  'all to me': { allow: '*', to: `${c}/me.js?all` },
  'all to all': { allow: '*', to: `${c}/all.js?all` },
  'all to null': { allow: '*', to: `${c}/null.js?all` },
  'all to own': { allow: '*', to: `${a}/silent.js?back` },
  'all to own that allows all': { allow: '*', to: `${a}/all.js?back` },
  'me to own that allows it, with cookies': { allow: a, cookies: true, to: `${a}/me with cookies.js?back` },
  // What imports another: as it was asked itself.
  'imports with cookies': { allow: a, cookies: true, first: `import './me with cookies.js?imported';` },
  'imports later with cookies': { allow: a, cookies: true, first: `await import('./me with cookies.js?imported later');` },
  'imports without': { allow: a, first: `import './me.js?imported';` },
  // Of the page's own site.
  'own worker': { text: `import(${JSON.stringify(`${b}/silent.js?worker`)}).then((m) => m.mail, () => 'refused').then(async (silent) => postMessage([silent, await import(${JSON.stringify(`${b}/all.js?worker`)}).then((m) => m.mail, () => 'refused')].join()));` },
  'own classic': { text: `import(${JSON.stringify(`${b}/me with cookies.js?classic`)}).then((m) => done('classic', m.mail), () => done('classic', 'refused'));` },
});

/** Runs in the page (`b`: the other site): each way's report is `read`, or `refused`. */
function ways(b) {
  const ends = (start) =>
    new Promise((ok) => {
      setTimeout(() => ok('unheard'), 5000);
      start(ok);
    });
  const imported = (address) => import(address).then((m) => m.mail, () => 'refused');
  const element = (attributes, text) =>
    ends((ok) => {
      const s = document.createElement('script');
      for (const [k, v] of Object.entries({ type: 'module', ...attributes })) s.setAttribute(k, v);
      s.onload = () => ok('read');
      s.onerror = () => ok('refused');
      if (text) s.textContent = text;
      document.body.append(s);
    });
  // (An inline module that imports one, and says so once it has.)
  const inline = (name, address, attributes) =>
    ends((ok) => {
      self.done[name] = ok;
      element(attributes, `import { mail } from ${JSON.stringify(address)}; done(${JSON.stringify(name)}, mail);`).then(() => setTimeout(() => ok('refused'), 1500));
    });
  self.done = (name, what) => self.done[name](what);
  const USER = { crossorigin: 'use-credentials' };
  const steps = {};
  for (const name of ['silent', 'all', 'me', 'another', 'null', 'me with cookies', 'silent to all', 'all to me', 'all to all', 'all to null', 'all to own', 'all to own that allows all']) {
    steps[`import() ${name}`] = () => imported(`${b}/${name}.js?import`);
  }
  for (const name of ['own to silent', 'own to all']) steps[`import() ${name}`] = () => imported(`/${name}.js?import`);
  for (const name of ['silent', 'all', 'me with cookies']) {
    steps[`element ${name}`] = () => element({ src: `${b}/${name}.js?element` });
    steps[`element crossorigin ${name}`] = () => element({ src: `${b}/${name}.js?anonymous`, crossorigin: '' });
  }
  for (const name of ['silent', 'all', 'me', 'all with cookies', 'me with cookies', 'me to own that allows it, with cookies', 'imports with cookies', 'imports later with cookies']) {
    steps[`element with cookies ${name}`] = () => element({ src: `${b}/${name}.js?cookies`, ...USER });
  }
  steps['element imports without'] = () => element({ src: `${b}/imports without.js?element` });
  steps['inline silent'] = () => inline('silent', `${b}/silent.js?inline`, {});
  steps['inline me with cookies'] = () => inline('plain', `${b}/me with cookies.js?inline`, {});
  steps['inline with cookies'] = () => inline('user', `${b}/me with cookies.js?inline-cookies`, USER);
  steps["the page's silent"] = () => ends((ok) => setTimeout(() => ok(self.parsed || 'refused'), 300));
  // (What an element's own request was given is not import()'s to read.)
  steps['import() of a classic element silent'] = () => imported(`${b}/silent.js?classic-element`);
  steps['import() of a module element own to silent'] = () => imported('/own to silent.js?page');
  steps["a classic script's, with cookies"] = () =>
    ends((ok) => {
      self.done.classic = ok;
      element({ type: 'text/javascript', src: '/own classic.js', ...USER });
    });
  steps['import() asked ahead silent'] = async () => {
    const l = document.createElement('link');
    l.rel = 'modulepreload';
    l.href = `${b}/silent.js?ahead`;
    document.head.append(l);
    await new Promise((r) => setTimeout(r, 200));
    return imported(l.href);
  };
  steps["a worker's"] = () =>
    ends((ok) => {
      const w = new Worker('/own worker.js', { type: 'module' });
      w.onmessage = (e) => ok(e.data);
      w.onerror = () => ok('refused');
    });
  Promise.all(Object.keys(steps).map(async (k) => [k, await steps[k]().catch((e) => String(e))])).then((read) =>
    fetch('/report', { method: 'POST', body: JSON.stringify(Object.fromEntries(read)) }),
  );
}

/** The sites up: `run(load)`, the page gone to by `load(url)`, `{ read, asked }`. */
async function site() {
  let known, names, read;
  const asked = {};
  const answer = (req, res) => {
    const url = new URL(req.url, 'http://x');
    const path = decodeURIComponent(url.pathname).slice(1).replace(/\.js$/, '');
    const { cookie = '', origin, 'sec-fetch-site': site, 'sec-fetch-mode': mode, 'sec-fetch-dest': dest } = req.headers;
    if (path === 'report') {
      let body = '';
      req.on('data', (d) => (body += d));
      return void req.on('end', () => {
        read = JSON.parse(body);
        res.writeHead(204).end();
      });
    }
    if (path === 'sign') return void res.writeHead(200, { 'content-type': 'text/html', 'set-cookie': ['user=me; Path=/; HttpOnly', 'none=1; Path=/; SameSite=None; Secure'] }).end();
    if (path === '') {
      const page = `<!doctype html><title>modules</title><body><script src="${names.b}/silent.js?classic-element"></script><script type="module" src="${names.b}/silent.js?page"></script>
        <script type="module" src="/own to silent.js?page"></script>
        <script type="module">import { mail } from '${names.b}/silent.js?page-inline'; self.parsed = mail;</script><script>(${ways})(${JSON.stringify(names.b)})</script>`;
      return void res.writeHead(200, { 'content-type': 'text/html' }).end(page);
    }
    const m = known[path];
    if (!m) return void res.writeHead(404).end();
    // (The names of its server's cookies: a port is none's own.)
    const who = Object.keys(names).find((n) => new URL(names[n]).host === req.headers.host);
    const from = origin ? ` from ${Object.keys(names).find((n) => names[n] === origin) || origin}` : '';
    (asked[`${who}: ${path}${url.search ? decodeURIComponent(url.search) : ''}`] ??= new Set()).add(`[${cookie.split('; ').map((c) => c.split('=')[0]).sort()}]${from} ${site} ${mode} ${dest}`);
    const headers = { 'content-type': 'text/javascript', 'cache-control': 'no-store' };
    if (m.allow) headers['access-control-allow-origin'] = m.allow;
    if (m.cookies) headers['access-control-allow-credentials'] = 'true';
    if (m.to) return void res.writeHead(302, { ...headers, location: encodeURI(m.to) }).end();
    res.writeHead(200, headers).end(m.text || `${m.first || ''}export const mail = 'read';`);
  };
  const [port, other] = [await onLoopbacks(answer), await onLoopbacks(answer)];
  names = { a: `http://127.0.0.1:${port}`, b: `http://localhost:${port}`, c: `http://localhost:${other}` };
  known = modules(names.a, names.b, names.c);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const run = async (load) => {
    for (const n of ['a', 'b']) {
      await load(`${names[n]}/sign`);
      await sleep(150);
    }
    await load(`${names.a}/`);
    for (let i = 0; i < 300 && !read; i++) await sleep(50);
    return { read: read || {}, asked: Object.fromEntries(Object.keys(asked).sort().map((k) => [k, [...asked[k]].sort().join(', ')])) };
  };
  return { run };
}

module.exports = { site };

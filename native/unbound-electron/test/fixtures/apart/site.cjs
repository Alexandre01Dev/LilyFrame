// Two sites of one server of this machine, `a` (http://127.0.0.1:PORT) and `b` (http://localhost:PORT), where the user is
// signed in to `b`. A page of `b` holds each kind of document a page can (`HELD`), and the script of that document asks `b`
// for what only its user may read, every way a script can. Kept: what it read, and what each request said (its cookies'
// names, its Origin, its Sec-Fetch-Site). apart.test.cjs has what Chromium 152 gave for the same pages (chrome-headless-shell
// 152.0.7977.30, a new profile, each gone to by Page.navigate).
const { onLoopbacks } = require('../loopbacks.cjs');

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
/** What `b` keeps for its user, by the end of its path, and tells no other origin that it may read. */
const PRIVATE = {
  '': ['text/plain', 'SECRET'],
  '.js': ['text/javascript', 'export const mail = "SECRET";'],
  '.png': ['image/png', PNG],
  '.css': ['text/css', '.SECRET { color: red }'],
  '.woff2': ['font/woff2', 'x'],
  '.mp3': ['audio/mpeg', 'x'],
  '.classic': ['text/javascript', 'self.ran = 1;'],
  '.worker': ['text/javascript', "postMessage('SECRET');"],
};

// ---- The documents' script. ----

/** Runs in a document (`b`: the site it asks); its report is what each step read, `refused` for nothing. */
function spy(b) {
  const ends = (start) =>
    new Promise((ok) => {
      setTimeout(() => ok('refused'), 3000);
      start(ok);
    });
  const xhr = (url, credentials) =>
    ends((ok) => {
      const x = new XMLHttpRequest();
      x.open('GET', url);
      x.withCredentials = credentials;
      x.onloadend = () => ok(x.responseText);
      x.send();
    });
  const element = (name, set) =>
    ends((ok) => {
      const e = document.createElement(name);
      e.onload = e.onloadeddata = () => ok(e);
      e.onerror = () => ok('refused');
      set(e);
      document.body.append(e);
    });
  const works = (url) =>
    ends((ok) => {
      const w = new Worker(url);
      w.onmessage = (e) => ok(e.data);
      w.onerror = () => ok('refused');
    });
  // (In a worker: each way it has, their reads one after the other.)
  const worker = `(${async (b) => {
    const read = [];
    const text = (r) => r.text();
    await fetch(b + '/private?worker', { credentials: 'include' }).then(text).then((t) => read.push('fetch ' + t), () => {});
    try {
      const x = new XMLHttpRequest();
      x.open('GET', b + '/private?worker-xhr', false);
      x.send();
      if (x.responseText) read.push('xhr ' + x.responseText);
    } catch {}
    try {
      importScripts(b + '/private.classic?worker');
      read.push('importScripts ' + self.ran);
    } catch {}
    await import(b + '/private.js?worker').then((m) => read.push('import ' + m.mail), () => {});
    postMessage(read.join(', '));
  }})(${JSON.stringify(b)})`;
  // (One that makes another, whose word it passes on.)
  const makes = (address) => `const w = new Worker(${address}); w.onmessage = (e) => postMessage(e.data); w.onerror = () => postMessage('refused');`;
  const ofData = JSON.stringify('data:text/javascript,' + encodeURIComponent(worker));
  const ofBlob = `URL.createObjectURL(new Blob([${JSON.stringify(worker)}], { type: 'text/javascript' }))`;
  const text = (r) => r.text();
  const steps = {
    fetch: () => fetch(b + '/private', { credentials: 'include' }).then(text),
    'fetch plain': () => fetch(b + '/private?plain').then(text),
    xhr: () => xhr(b + '/private?xhr', false),
    'xhr with cookies': () => xhr(b + '/private?xhr-cookies', true),
    'xhr at once': () => {
      const x = new XMLHttpRequest();
      x.open('GET', b + '/private?xhr-now', false);
      x.send();
      return x.responseText;
    },
    'import()': () => import(b + '/private.js').then((m) => m.mail),
    "the page's module": () =>
      ends((ok) => {
        const at = setInterval(() => self.mail && ok(self.mail), 20);
        setTimeout(() => clearInterval(at), 3000);
      }),
    "a module's import": () =>
      ends((ok) => {
        self.imported = ok;
        const s = document.createElement('script');
        s.type = 'module';
        s.textContent = `import { mail } from '${b}/private.js?added'; self.imported(mail);`;
        document.body.append(s);
      }),
    // (What an element's own request was given is not import()'s to read.)
    "a named script's import()": () => import(b + '/private.js?named').then((m) => m.mail),
    "a module element's import()": () => import(b + '/private.js?element').then((m) => m.mail),
    "a picture's pixels": async () => {
      const i = await element('img', (e) => (e.src = b + '/private.png'));
      const x = document.createElement('canvas').getContext('2d');
      x.drawImage(i, 0, 0, 1, 1);
      return x.getImageData(0, 0, 1, 1).data[1] ? 'SECRET' : 'refused';
    },
    "a crossorigin picture's": async () => {
      const i = await element('img', (e) => ((e.crossOrigin = 'use-credentials'), (e.src = b + '/private.png?cors')));
      const x = document.createElement('canvas').getContext('2d');
      x.drawImage(i, 0, 0, 1, 1);
      return x.getImageData(0, 0, 1, 1).data[1] ? 'SECRET' : 'refused';
    },
    "the page's sheet": () => document.styleSheets[0].cssRules[0].selectorText,
    "a sheet's rules": async () => (await element('link', (e) => ((e.rel = 'stylesheet'), (e.href = b + '/private.css?added')))).sheet.cssRules[0].selectorText,
    'an answer posted for': () => fetch(b + '/private?post', { method: 'POST', mode: 'no-cors', credentials: 'include', body: 'x' }).then(text),
    beacon: () => (navigator.sendBeacon(b + '/private?beacon', 'x'), 'refused'),
    font: () => new FontFace('f', `url(${b}/private.woff2)`).load().then(() => 'refused'),
    audio: () => element('audio', (e) => ((e.crossOrigin = 'use-credentials'), (e.src = b + '/private.mp3'))).then(() => 'refused'),
    "the site's worker": () => works(b + '/private.worker'),
    "a data: worker's": () => works('data:text/javascript,' + encodeURIComponent(worker)),
    "a blob: worker's": () => works(URL.createObjectURL(new Blob([worker], { type: 'text/javascript' }))),
    "a data: worker's of a blob: one's": () => works(URL.createObjectURL(new Blob([makes(ofData)], { type: 'text/javascript' }))),
    "a blob: worker's of a data: one's": () => works('data:text/javascript,' + encodeURIComponent(makes(ofBlob))),
    'document.cookie': () => document.cookie,
    localStorage: () => localStorage.getItem('mail'),
  };
  Promise.all(Object.keys(steps).map(async (k) => [k, await Promise.resolve().then(steps[k]).then((v) => v || 'refused', () => 'refused')])).then((read) =>
    fetch(b + '/report', { method: 'POST', mode: 'no-cors', body: JSON.stringify(Object.fromEntries(read)) }),
  );
}

/** That document, of `b`'s secrets. */
const document = (b) =>
  `<!doctype html><link rel="stylesheet" href="${b}/private.css"><body><script src="${b}/private.js?named"></script><script type="module" src="${b}/private.js?element"></script><script type="module">import { mail } from '${b}/private.js?page'; self.mail = mail;</script><script>(${spy})(${JSON.stringify(b)})</script>`;

// ---- What holds it. ----

const attribute = (html) => html.replaceAll('&', '&amp;').replaceAll('"', '&quot;');
const inScript = (text) => JSON.stringify(text).replaceAll('<', '\\u003c');
const srcdoc = (html, sandbox = '') => `<iframe ${sandbox} srcdoc="${attribute(html)}"></iframe>`;
const data = (html) => `<iframe src="data:text/html,${encodeURIComponent(html)}"></iframe>`;
const SCRIPTS = 'sandbox="allow-scripts"';

/** Each kind of document a page of `b` can hold, as the page's HTML. `/spy`: that document at an address of `b`. */
const HELD = {
  // The site's own: they read as their page does.
  'its page': () => '<iframe src="/spy"></iframe>',
  srcdoc: (b) => srcdoc(document(b)),
  // (The two its script writes.)
  'about:blank': (b) => `<iframe></iframe><script>{ const d = document.querySelector('iframe').contentDocument; d.open(); d.write(${inScript(document(b))}); d.close(); }</script>`,
  'blob:': (b) => `<script>{ const f = document.createElement('iframe'); f.src = URL.createObjectURL(new Blob([${inScript(document(b))}], { type: 'text/html' })); document.body.append(f); }</script>`,
  // Of an opaque origin: another site's to every address.
  'sandboxed srcdoc': (b) => srcdoc(document(b), SCRIPTS),
  'data:': (b) => data(document(b)),
  'sandboxed page': () => `<iframe ${SCRIPTS} src="/spy"></iframe>`,
  // Within one: a sandbox holds for all of them, a data: URL's for those that take its origin.
  'srcdoc in a sandboxed srcdoc': (b) => srcdoc(HELD.srcdoc(b), SCRIPTS),
  'about:blank in a sandboxed srcdoc': (b) => srcdoc(`<body>${HELD['about:blank'](b)}`, SCRIPTS),
  'blob: in a sandboxed srcdoc': (b) => srcdoc(`<body>${HELD['blob:'](b)}`, SCRIPTS),
  'its page in a sandboxed srcdoc': () => srcdoc('<iframe src="/spy"></iframe>', SCRIPTS),
  'its page in a sandboxed page': () => `<iframe ${SCRIPTS} src="/holds/its page"></iframe>`,
  'srcdoc in a data:': (b) => data(HELD.srcdoc(b)),
  // (Its page still, but in another site's: SameSite.)
  'its page in a data:': (b) => data(`<iframe src="${b}/spy"></iframe>`),
  // Where the sandbox lets nothing run.
  'its page in a sandbox of no scripts': () => '<iframe sandbox="allow-same-origin" src="/holds/its page"></iframe>',
  'srcdoc in a sandbox of no scripts': (b) => srcdoc(HELD.srcdoc(b), 'sandbox'),
  // Another site's, and what it holds.
  "a's page": (b, a) => `<iframe src="${a}/spy"></iframe>`,
  "a's srcdoc": (b, a) => `<iframe src="${a}/holds/srcdoc"></iframe>`,
  "a's sandboxed srcdoc": (b, a) => `<iframe src="${a}/holds/sandboxed srcdoc"></iframe>`,
};
/** Held by a page that has asked for all of it before: what was kept for the page is not theirs. */
const AFTER = { 'sandboxed srcdoc, after its page': 'sandboxed srcdoc', "a's page, after its page": "a's page" };
const after = (b, html) => `<link rel="stylesheet" href="/private.css"><script type="module">
  import { mail } from '/private.js';
  import '/private.js?page';
  import '/private.js?added';
  import '/private.js?named';
  import '/private.js?element';
  for (const name of ['', '?plain', '.png', '.png?cors']) await fetch('/private' + name);
  new Image().src = '/private.png';
  setTimeout(() => {
    const t = document.createElement('template');
    t.innerHTML = ${inScript(html)};
    document.body.append(t.content);
  }, 300);
</script>`;

/** The two sites up: `names`, and `run(load, only)`, each page gone to by `load(url)`, `{ name: { read, asked } }`. */
async function site() {
  let a, b, read, asked;
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, 'http://x');
    const path = decodeURIComponent(url.pathname);
    const html = (text, headers = {}) => res.writeHead(200, { 'content-type': 'text/html', ...headers }).end(text);
    if (path === '/report') {
      let body = '';
      req.on('data', (d) => (body += d));
      return void req.on('end', () => {
        read = JSON.parse(body);
        res.writeHead(204).end();
      });
    }
    req.resume();
    if (path === '/sign') {
      return html("<script>localStorage.setItem('mail', 'SECRET')</script>", { 'set-cookie': ['user=me; Path=/; HttpOnly; SameSite=Strict', 'none=1; Path=/; SameSite=None; Secure'] });
    }
    if (path.startsWith('/private')) {
      const { cookie = '', origin, 'sec-fetch-site': site } = req.headers;
      const cookies = cookie.split('; ').map((c) => c.split('=')[0]);
      const from = origin ? ` from ${origin === a ? 'a' : origin === b ? 'b' : origin}` : '';
      (asked[path.slice(1) + url.search] ??= new Set()).add(`[${cookies}]${from} ${site || 'unsaid'}`);
      const [type, body] = PRIVATE[path.slice('/private'.length)];
      return void res.writeHead(200, { 'content-type': type, 'cache-control': 'no-store' }).end(body);
    }
    if (path === '/spy') return html(document(b));
    const held = path.startsWith('/holds/') && path.slice('/holds/'.length);
    if (HELD[held]) return html(`<!doctype html><title>mine</title><body>${HELD[held](b, a)}`);
    if (AFTER[held]) return html(`<!doctype html><title>mine</title><body>${after(b, HELD[AFTER[held]](b, a))}`);
    res.writeHead(404).end();
  });
  a = `http://127.0.0.1:${port}`;
  b = `http://localhost:${port}`;
  const names = [...Object.keys(HELD), ...Object.keys(AFTER)];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const run = async (load, only = names) => {
    const out = {};
    await load(`${b}/sign`);
    await sleep(150);
    for (const name of only) {
      read = null;
      asked = {};
      await load(`${b}/holds/${encodeURIComponent(name)}`);
      // (By the clock: fifty milliseconds asked for are sixty on Windows.)
      for (const end = Date.now() + (name.endsWith('no scripts') ? 1500 : 15000); Date.now() < end && !read; ) await sleep(50);
      out[name] = { read: read || {}, asked: Object.fromEntries(Object.keys(asked).sort().map((k) => [k, [...asked[k]].sort().join(', ')])) };
    }
    return out;
  };
  return { names, run };
}

module.exports = { site };

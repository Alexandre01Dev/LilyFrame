'use strict';
// A page that asks for files of every kind, of its own site and of another, some sent on from one to the other, under one
// policy after another. `run(open, told)`: each page opened by `open(url)`, and once every file was asked for (nothing is
// refused: Chromium is given the policy to report only, ours traces it), what `told()` knows of it. chromium.json has what
// Chromium 152 reported (chrome-headless-shell 152.0.7977.30, a new profile, three runs alike): each directive with the
// number of the file it refuses, `elsewhere` for an iframe of another site, whose address it does not tell.
const { onLoopbacks } = require('../loopbacks.cjs');

/** Each file by its number: what it is, and where (`own`, `other`; `own-other`: asked of its own site, sent on to the other). */
const FILES = {
  1: 'css own', 2: 'css other', 3: 'font own', 4: 'font other', 5: 'img own', 6: 'img other', 7: 'css other',
  8: 'js own', 9: 'js other', 10: 'js own', 11: 'js other', 12: 'js other', 13: 'js other', 14: 'js other', 15: 'js own-other',
  16: 'img own', 17: 'img other', 18: 'img own-other', 19: 'img other-own', 20: 'img other', 21: 'img other', 22: 'img other',
  23: 'json own', 24: 'json other', 25: 'json own-other', 26: 'json other', 27: 'json other',
  28: 'page own', 29: 'page other', 30: 'page own-other', 31: 'film other', 32: 'film own', 33: 'css own-other', 34: 'img other', 35: 'js own',
};
const TYPES = { css: 'text/css', font: 'font/ttf', img: 'image/svg+xml', js: 'text/javascript', json: 'application/json', page: 'text/html', film: 'video/mp4' };
const POLICIES = {
  'nothing said of it': "object-src 'none'",
  'its own': "default-src 'self'",
  'pictures, by a path': "img-src 'self' OTHER/to/ OTHER/img/17",
  'one kind each': "script-src 'self'; style-src 'self'; frame-src 'self'",
  'none, but': "default-src 'none'; style-src *; script-src OTHER 'self'",
  'by their fallback': "child-src 'none'; connect-src OTHER; font-src http:; media-src 'self'",
  'two policies': "img-src OTHER, default-src 'self' OTHER; img-src 'self'",
};

async function site(header) {
  let port;
  const asked = new Set();
  const at = (n) => {
    const [kind, where] = FILES[n].split(' ');
    const [first, then] = where.split('-');
    return `http://${first === 'own' ? '127.0.0.1' : 'localhost'}:${port}/${then ? 'to' : kind}/${n}`;
  };
  const text = {
    1: () => `@import "${at(7)}"; @font-face { font-family: a; src: url("/font/3") } @font-face { font-family: b; src: url("${at(4)}") }
      #a { font-family: a; background: url("/img/5") } #b { font-family: b; background: url("${at(6)}") }`,
    10: () => `import "${at(12)}"; import("${at(14)}").catch(() => {});`,
  };
  const page = () => `<!doctype html><title>page</title><link rel="stylesheet" href="${at(1)}"><link rel="stylesheet" href="${at(2)}"><link rel="stylesheet" href="${at(33)}">
    <script src="${at(8)}"></script><script src="${at(9)}"></script><script type="module" src="${at(10)}"></script><script type="module" src="${at(11)}"></script>
    <p id="a">one</p><p id="b">two</p>
    ${[16, 17, 19].map((n) => `<img src="${at(n)}">`).join('')}<img srcset="${at(21)} 1x"><svg width="9" height="9"><image href="${at(22)}" width="9" height="9"/></svg>
    ${[28, 29, 30].map((n) => `<iframe src="${at(n)}"></iframe>`).join('')}<video src="${at(31)}" preload="auto" muted poster="${at(34)}"></video><audio src="${at(32)}" preload="auto"></audio>
    <script>
      // (Sent on, a file the preload scanner asked for is refused by Chromium but not reported: these two are put in.)
      for (const a of ["${at(13)}", "${at(15)}"]) { const s = document.createElement('script'); s.src = a; document.head.append(s); }
      for (const a of ["${at(18)}", "${at(20)}"]) new Image().src = a;
      for (const a of ["${at(23)}", "${at(24)}", "${at(25)}"]) fetch(a).catch(() => {});
      const x = new XMLHttpRequest(); x.open('GET', "${at(26)}"); x.send(); navigator.sendBeacon("${at(27)}", 'x');
      new Worker("${at(35)}");
    </script>`;
  port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, 'http://x');
    const head = { 'cache-control': 'no-store', 'access-control-allow-origin': '*' };
    if (url.pathname === '/page') {
      asked.clear();
      // (The page asks for much by an inline script: a policy that holds is to let it run, which judges no address.)
      const policy = POLICIES[url.searchParams.get('c')].replaceAll('OTHER', `http://localhost:${port}`)
        .replace(/(?:default|script)-src[^;,]*/g, (list) => (header === 'content-security-policy' ? `${list} 'unsafe-inline'` : list));
      res.writeHead(200, { ...head, 'content-type': 'text/html', [header]: policy }).end(`<script>const told = []; document.addEventListener('securitypolicyviolation', (e) => told.push(e.effectiveDirective + ' ' + (new URL(e.blockedURI).pathname.split('/').pop() || 'elsewhere')));</script>${page()}`);
      return;
    }
    const [, kind, n] = url.pathname.split('/');
    if (!FILES[n]) return void res.writeHead(404).end();
    if (kind === 'to') {
      const [what, where] = FILES[n].split(' ');
      return void res.writeHead(302, { ...head, location: `http://${where.endsWith('own') ? '127.0.0.1' : 'localhost'}:${port}/${what}/${n}` }).end();
    }
    asked.add(n);
    const body = text[n] ? text[n]() : kind === 'img' ? '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>' : kind === 'json' ? '{}' : '';
    res.writeHead(200, { ...head, 'content-type': TYPES[kind] }).end(body);
  });
  return {
    /** `held`: its policies refuse, and what they refuse never comes: a page is done when nothing more did for two seconds. */
    async run(open, told, held = false) {
      const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
      const found = {};
      for (const c of Object.keys(POLICIES)) {
        asked.clear();
        open(`http://127.0.0.1:${port}/page?c=${encodeURIComponent(c)}`);
        for (let i = 0, still = 0, had = 0; i < 300 && asked.size < Object.keys(FILES).length && !(held && still === 40); i++) {
          await sleep(50);
          still = asked.size && asked.size === had ? still + 1 : 0;
          had = asked.size;
        }
        await sleep(300);
        found[c] = { told: [...new Set(await told())].sort(), missing: Object.keys(FILES).filter((n) => !asked.has(n)) };
      }
      return found;
    },
  };
}
module.exports = { site };

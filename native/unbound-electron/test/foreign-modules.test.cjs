'use strict';
// Another origin's modules, as Chromium 152 gives them to a page: only as that origin's answer allows (CORS), without its
// cookies but for a script whose element says crossorigin="use-credentials" and what that one imports, and each address the
// request is sent on by judged too. Three origins of this machine's (fixtures/foreign-modules/site.cjs), whose page the
// reference Chromium went to for the answers expected here. A page reads what a module exports: before, one of any site was
// asked as a classic script's element is, with the user's cookies, and any page read a signed-in user's private modules.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built, probe } = require('./helpers.cjs');

/** What each way read in Chromium 152. */
const READ = {
  'import() silent': 'refused',
  'import() all': 'read',
  'import() me': 'read',
  'import() another': 'refused',
  'import() null': 'refused',
  'import() me with cookies': 'read',
  'import() silent to all': 'refused',
  'import() all to me': 'refused',
  'import() all to all': 'read',
  'import() all to null': 'read',
  'import() all to own': 'refused',
  'import() all to own that allows all': 'read',
  'import() own to silent': 'refused',
  'import() own to all': 'read',
  'element silent': 'refused',
  'element crossorigin silent': 'refused',
  'element all': 'read',
  'element crossorigin all': 'read',
  'element me with cookies': 'read',
  'element crossorigin me with cookies': 'read',
  'element with cookies silent': 'refused',
  'element with cookies all': 'refused',
  'element with cookies me': 'refused',
  'element with cookies all with cookies': 'refused',
  'element with cookies me with cookies': 'read',
  'element with cookies me to own that allows it, with cookies': 'refused',
  'element with cookies imports with cookies': 'read',
  'element with cookies imports later with cookies': 'read',
  'element imports without': 'read',
  'inline silent': 'refused',
  'inline me with cookies': 'read',
  'inline with cookies': 'read',
  "the page's silent": 'refused',
  'import() of a classic element silent': 'refused',
  'import() of a module element own to silent': 'refused',
  "a classic script's, with cookies": 'read',
  'import() asked ahead silent': 'refused',
  "a worker's": 'refused,read',
};

/** What Chromium 152 sent `b` and `c` for the modules asked with the user's cookies, and for those sent on; for every other
 * module of theirs, `[] from a cross-site cors script`. */
const WITH_COOKIES = '[none] from a cross-site cors script';
const SENT_ON = '[] from null cross-site cors script';
const ASKED = {
  'b: silent?cookies': WITH_COOKIES,
  'b: all?cookies': WITH_COOKIES,
  'b: me?cookies': WITH_COOKIES,
  'b: all with cookies?cookies': WITH_COOKIES,
  'b: me with cookies?cookies': WITH_COOKIES,
  'b: me with cookies?imported': WITH_COOKIES,
  'b: me with cookies?imported later': WITH_COOKIES,
  'b: me with cookies?inline-cookies': WITH_COOKIES,
  'b: me with cookies?classic': WITH_COOKIES,
  'b: imports with cookies?cookies': WITH_COOKIES,
  'b: imports later with cookies?cookies': WITH_COOKIES,
  'b: me to own that allows it, with cookies?cookies': WITH_COOKIES,
  // (The classic element's own request, then import()'s of the same address.)
  'b: silent?classic-element': '[] from a cross-site cors script, [none] cross-site no-cors script',
  'c: me?all': SENT_ON,
  'c: all?all': SENT_ON,
  'c: null?all': SENT_ON,
  // Back at the page's own site, still under CORS; its own modules, which are its page's.
  'a: silent?back': SENT_ON,
  'a: all?back': SENT_ON,
  'a: me with cookies?back': '[none,user] from null cross-site cors script',
  'a: own to silent?import': '[none,user] from a same-origin cors script',
  'a: own to silent?page': '[none,user] from a same-origin cors script',
  'a: own to all?import': '[none,user] from a same-origin cors script',
};
/** The page's own classic script and worker: asked as before, not this file's matter. */
const OTHERS = new Set(['a: own classic', 'a: own worker']);

test("another origin's module is its page's as CORS lets it, as in Chromium 152", { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  const { read, asked } = await appReport('foreign-modules', 'MODULES');
  // (An inline module whose import is refused does not run here either, but its element is told of no error.)
  assert.deepEqual(read, { ...READ, 'inline silent': 'unheard' });
  const others = Object.fromEntries(Object.entries(asked).filter(([k]) => !OTHERS.has(k)));
  assert.deepEqual(others, { ...Object.fromEntries(Object.keys(others).map((k) => [k, '[] from a cross-site cors script'])), ...ASKED });
});

test("a page's request sent on under CORS is judged at each address, by no origin after another's", () => {
  const out = probe(`
    const http = require('node:http');
    const { BrowserWindow } = require('electron');
    const lib = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const asked = [];
    // (/allow/next…: what the answer allows (none: -), then where it goes next, a port's letter first.)
    const answer = (req, res) => {
      const [, who, allow, ...next] = decodeURIComponent(req.url).split('/');
      asked.push(who + ' ' + (Object.keys(at).find((n) => at[n] === req.headers.origin) || req.headers.origin || 'unsaid'));
      const headers = allow === '-' ? {} : { 'access-control-allow-origin': at[allow] || allow };
      if (next.length) return void res.writeHead(302, { ...headers, location: (next[0].startsWith('user:') ? 'http://user:pass@' + at[next[0].slice(5)].slice(7) : at[next[0]]) + '/' + next.join('/').replace('user:', '') }).end();
      res.writeHead(200, headers).end('read');
    };
    const at = {};
    for (const n of ['a', 'b', 'c']) {
      const server = http.createServer(answer);
      await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
      server.unref();
      at[n] = 'http://127.0.0.1:' + server.address().port;
    }
    const wc = new BrowserWindow({ show: false }).webContents;
    wc._url = at.a + '/';
    const go = async (path) => {
      asked.length = 0;
      const r = await lib.respond(at[path[0]] + '/' + path, { mode: 'cors', context: { webContents: wc, resourceType: 'xhr', initiator: at.a + '/', fromPage: true } });
      return (r.failed ? 'refused' : r.bytes.toString()) + ' (' + asked.join(', ') + ')';
    };
    const out = {};
    for (const path of ['a/-', 'b/a', 'b/-', 'a/-/b/a', 'a/-/b/-', 'b/-/b/a', 'b/a/b/a', 'b/a/c/a', 'b/a/c/*', 'b/a/c/null', 'b/a/a/-', 'b/a/a/*', 'b/a/a/null', 'b/a/user:b/a']) out[path] = await go(path);
    return out;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    'a/-': 'read (a unsaid)',
    'b/a': 'read (b a)',
    'b/-': 'refused (b a)',
    'a/-/b/a': 'read (a unsaid, b a)',
    'a/-/b/-': 'refused (a unsaid, b a)',
    'b/-/b/a': 'refused (b a)',
    'b/a/b/a': 'read (b a, b a)',
    'b/a/c/a': 'refused (b a, c null)',
    'b/a/c/*': 'read (b a, c null)',
    'b/a/c/null': 'read (b a, c null)',
    'b/a/a/-': 'refused (b a, a null)',
    'b/a/a/*': 'read (b a, a null)',
    'b/a/a/null': 'read (b a, a null)',
    'b/a/user:b/a': 'refused (b a)',
  });
});

test("another site's module is read from a file of its own, by whose cookies asked for it", () => {
  const out = probe(`
    const fs = require('node:fs');
    const http = require('node:http');
    const { BrowserWindow } = require('electron');
    const lib = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const at = {};
    for (const n of ['a', 'b']) {
      const server = http.createServer((req, res) => res.writeHead(200, { 'access-control-allow-origin': at.a, 'access-control-allow-credentials': 'true', 'content-type': 'text/javascript', 'set-cookie': 'user=1' }).end(String(req.headers.cookie)));
      await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
      server.unref();
      at[n] = 'http://127.0.0.1:' + server.address().port;
    }
    const wc = new BrowserWindow({ show: false }).webContents;
    wc._url = at.a + '/';
    const file = (module) => lib.resolveToFile(at.b + '/m.js', { webContents: wc, resourceType: 'script', initiator: at.a + '/', ...(module ? { module } : {}) });
    await file();
    const files = [await file('same-origin'), await file('include'), await file()];
    const read = files.map((f) => fs.readFileSync(f, 'utf8'));
    // (0.3.10 had no folders of a page's own to drop.)
    if (wc._keepDocument) wc._keepDocument();
    await new Promise((ok) => setTimeout(ok, 200));
    return { read, apart: new Set(files).size, left: wc._keepDocument ? files.map((f) => fs.existsSync(f)) : [false, false, true] };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { read: ['undefined', 'user=1', 'user=1'], apart: 3, left: [false, false, true] });
});

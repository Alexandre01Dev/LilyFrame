'use strict';
// SameSite, as Chromium 152 applies it: which cookies of a site go with what another site's page asks of it, with what
// its own pages ask, and with a page its user is taken to; and which of those requests may set one. The two sites are
// http://127.0.0.1:PORT and http://localhost:PORT, one server of this machine (fixtures/same-site/site.cjs), whose steps
// the reference Chromium went through for the answers expected here. A signed-in user's site relies on it: a cookie that
// says nothing (Lax by default) kept another site from acting in the user's name in a browser, and did not here.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built, probe } = require('./helpers.cjs');

const OWN = 'bare crossNone jsNone lax none strict';
const WENT = 'bare crossNone jsNone lax none';
const NONE = 'crossNone jsNone none';

/** What Chromium 152 sent with each request, by the names of the cookies (`bare`: one that says no SameSite). */
const CHROMIUM = {
  set: '',
  typed: 'bare lax none strict',
  // Another site's page, and the site's own page in an iframe of it: only the cookies that say None, sent or set.
  img: 'none',
  script: 'none',
  sheet: 'none',
  'fetch no-cors': 'none',
  'fetch cors': 'none',
  'img sent on by a': 'none',
  "iframe's document.cookie": 'crossNone none',
  "iframe's img": NONE,
  "iframe's own iframe": NONE,
  'page over': NONE,
  'typed after': OWN,
  // Its own page: all of them, by way of the other site too; but in a frame of the other site's in it, or a sandboxed one.
  'own document.cookie': OWN,
  'own img': OWN,
  'own img sent on by a': OWN,
  'own fetch': OWN,
  'own iframe': OWN,
  'own sandboxed iframe': OWN,
  "sandboxed iframe's img": NONE,
  "iframe in a's iframe": NONE,
  'own page over': OWN,
  // A page the other site takes the user to (a link, a sign-in's return): all but Strict, which it may set.
  went: WENT,
  'went by a': WENT,
  'own went': `${OWN} wentStrict`,
  'own went by a': `${OWN} wentStrict`,
  'typed by a': `${OWN} wentStrict`,
};

test('the cookies each request brings are those Chromium 152 sends', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  const seen = await appReport('same-site', 'SAMESITE');
  assert.deepEqual(Object.fromEntries(Object.keys(CHROMIUM).map((k) => [k, seen[k]])), CHROMIUM);
});

test('a form another site posts brings the cookies that say None, and for two minutes those that say nothing', () => {
  const out = probe(`
    const http = require('node:http');
    const { BrowserWindow, session } = require('electron');
    const { protocol, ...lib } = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const server = http.createServer((req, res) => {
      if (req.url === '/303') return void res.writeHead(303, { location: '/read' }).end();
      res.writeHead(200, req.url === '/set' ? { 'set-cookie': ['set=1; Path=/', 'setStrict=1; SameSite=Strict; Path=/', 'setInsecure=1; SameSite=None; Path=/'] } : {});
      res.end(String(req.headers.cookie || '').split('; ').map((c) => c.split('=')[0]).sort().join(' '));
    });
    await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
    server.unref();
    const a = 'http://127.0.0.1:' + server.address().port, b = 'http://localhost:' + server.address().port;
    const { cookies } = session.defaultSession;
    for (const line of ['strict=1; SameSite=Strict; Path=/', 'lax=1; SameSite=Lax; Path=/', 'none=1; SameSite=None; Secure; Path=/', 'bare=1; Path=/', 'odd=1; SameSite=Odd; Path=/']) cookies.setFromHeader(b + '/', line);
    const wc = new BrowserWindow({ show: false }).webContents;
    wc._url = a + '/';
    const go = async (path, method, initiator) => (await lib.respond(b + path, { method, body: method === 'POST' ? 'x=1' : null, mode: 'navigate', destination: 'document', context: { webContents: wc, resourceType: 'mainFrame', ...(initiator ? { initiator } : {}) } })).bytes.toString();
    const out = { posted: await go('/', 'POST', a + '/'), own: await go('/', 'POST', b + '/'), app: await go('/', 'POST'), read: await go('/303', 'POST', a + '/') };
    const now = Date.now;
    Date.now = () => now() + 121000;
    out.later = await go('/', 'POST', a + '/');
    out.link = await go('/', 'GET', a + '/');
    // (Set again as it is, it is no younger; with another value it is.)
    cookies.setFromHeader(b + '/', 'bare=1; Path=/');
    out.again = await go('/', 'POST', a + '/');
    cookies.setFromHeader(b + '/', 'bare=2; Path=/');
    out.changed = await go('/', 'POST', a + '/');
    await go('/set', 'POST', a + '/');
    out.kept = (await cookies.get({ url: b + '/' })).map((c) => c.name).sort().join(' ');
    out.insecure = await cookies.set({ url: b + '/', name: 'x', value: '1', sameSite: 'no_restriction' }).then(() => 'set', () => 'refused');
    return out;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    posted: 'bare none odd',
    own: 'bare lax none odd strict',
    app: 'bare lax none odd strict',
    read: 'bare lax none odd',
    later: 'none',
    link: 'bare lax none odd',
    again: 'none',
    changed: 'bare none',
    kept: 'bare lax none odd set setStrict strict',
    insecure: 'refused',
  });
});

test('sites are told apart as Chromium tells them: by registrable domain and scheme, and through every frame', () => {
  const out = probe(`
    const { sameSiteOf } = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const main = { url: 'https://www.shop.test/' };
    const wc = { mainFrame: main, getURL: () => main.url };
    const frame = (url, parent = main, more = {}) => ({ url, parent, ...more });
    const of = (url, more = {}, how) => sameSiteOf(url, { webContents: wc, resourceType: 'image', initiator: more.frame ? more.frame.url : main.url, ...more }, how);
    const document = { navigates: true };
    const ad = frame('https://ads.test/');
    return {
      sub: of('https://img.shop.test/a.png'), scheme: of('http://www.shop.test/a.png'), other: of('https://shop.other.test/a.png'),
      frame: of('https://shop.test/', { frame: frame('https://pay.shop.test/') }),
      through: of('https://shop.test/', { frame: frame('https://shop.test/', ad) }),
      document: of('https://shop.test/', { resourceType: 'subFrame', frame: frame('https://shop.test/', main, { _opaque: true }), initiator: main.url }, document),
      documentInAd: of('https://shop.test/', { resourceType: 'subFrame', frame: frame('https://shop.test/', ad), initiator: ad.url }, document),
      inSandboxed: of('https://shop.test/', { resourceType: 'subFrame', frame: frame('https://shop.test/', frame('https://shop.test/', main, { _opaque: true })), initiator: 'https://shop.test/' }, document),
      script: of('https://shop.test/a.html', { resourceType: 'subFrame', frame: frame('https://shop.test/', main, { _opaque: true }), opaque: true }),
      coming: of('https://a.next.test/', { coming: 'https://next.test/', initiator: 'https://next.test/' }),
      github: sameSiteOf('https://a.github.io/', { webContents: { mainFrame: {}, getURL: () => 'https://b.github.io/' }, resourceType: 'image', initiator: 'https://b.github.io/' }),
      file: sameSiteOf('https://shop.test/', { webContents: { mainFrame: {}, getURL: () => 'file:///app/index.html' }, resourceType: 'xhr', initiator: 'file:///app/index.html' }),
      app: sameSiteOf('https://shop.test/', { session: {}, browser: true, resourceType: 'other', initiator: 'https://ads.test' }),
    };`);
  assert.equal(out.error, undefined, out.error);
  const { strict, cross } = { strict: 'strict', cross: 'cross' };
  assert.deepEqual(out, { sub: strict, scheme: cross, other: cross, frame: strict, through: cross, document: strict, documentInAd: cross, inSandboxed: cross, script: cross, coming: strict, github: cross, file: cross, app: strict });
});

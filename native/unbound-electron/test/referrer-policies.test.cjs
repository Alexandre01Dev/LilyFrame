'use strict';
// How much of a page's address goes with what it asks for: its `<meta name=referrer>`, its answer's Referrer-Policy, an element's
// `referrerpolicy`, a link's `rel=noreferrer`, a fetch's options, a redirect's own policy. (A page's meta was heard for its iframes alone, an
// element's attribute for an iframe's: a page that asks for no Referer had one sent with each of its pictures, scripts and links.) The cases,
// their servers and Chromium 152's answers are test/fixtures/referrer-policies; only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { appReport, built, probe } = require('./helpers.cjs');
const { headReader } = require('../lib/electron/early.cjs');
const { REFERRER_POLICIES, policyFor, policyNamed } = require('../lib/electron/network.cjs');

test('what a request says decides, else what its page was answered with', () => {
  const page = { _referrerPolicy: 'same-origin' };
  for (const word of [undefined, '', 'nonsense', null, 3]) assert.equal(policyFor(page, word), 'same-origin');
  assert.equal(policyFor(page, 'unsafe-url'), 'unsafe-url');
  assert.equal(policyFor({}, 'Origin'), '', 'said by a host, a policy is written as it is');
  assert.equal(policyFor(null), '');
});

test('a policy is read as markup writes it, the words of older pages where Chromium takes them', () => {
  for (const policy of REFERRER_POLICIES) assert.equal(policyNamed(policy.toUpperCase()), policy);
  for (const word of ['', undefined, null, 'nonsense', ' origin', 'origin, no-referrer', 'never', '__proto__']) assert.equal(policyNamed(word), '', String(word));
  const older = ['never', 'Default', 'always', 'origin-when-crossorigin', 'constructor'].map((word) => policyNamed(word, true));
  assert.deepEqual(older, ['no-referrer', 'strict-origin-when-cross-origin', 'unsafe-url', 'origin-when-cross-origin', '']);
});

test("a head's files are asked for early as the page says where they are", () => {
  const found = {};
  const read = headReader('https://site.example/', (address, _kind, said) => (found[address.split('/').pop()] = said));
  read(`<head><link rel=stylesheet href=a.css><meta name=REFERRER content=Never><link rel=stylesheet href=b.css>
    <link rel=preload as=font href=c.woff2 referrerpolicy=origin><link rel=stylesheet href=d.css referrerpolicy=never><meta name=referrer content=nonsense>
    <meta name=description content=unsafe-url><!-- <meta name=referrer content=unsafe-url> --><link rel=stylesheet href=e.css><meta content="same-origin" name="referrer"><link rel=stylesheet href=f.css></head>`);
  assert.deepEqual(found, { 'a.css': undefined, 'b.css': 'no-referrer', 'c.woff2': 'origin', 'd.css': 'no-referrer', 'e.css': 'no-referrer', 'f.css': 'same-origin' });
});

test("what a page's head names is asked for while the page still comes, as the page itself would", () => {
  const out = probe(`
    const http = require('node:http');
    const { BrowserWindow } = require('electron');
    const heard = {};
    const server = http.createServer((req, res) => {
      if (req.url.startsWith('/page')) {
        const headers = { 'content-type': 'text/html', 'set-cookie': 'own=1; SameSite=Strict', 'referrer-policy': 'origin' };
        return void res.writeHead(200, headers).end('<link rel=stylesheet href=/a.css><meta name=referrer content=no-referrer><link rel=stylesheet href=/b.css><link rel=stylesheet href=/c.css referrerpolicy=unsafe-url>');
      }
      heard[req.url] = (req.headers.referer || 'nobody').replace(at, '') + ' ' + (req.headers.cookie || 'no cookie');
      res.writeHead(200, { 'content-type': 'text/css' }).end();
    });
    await new Promise((ok) => server.listen(0, ok));
    server.unref();
    const at = 'http://localhost:' + server.address().port;
    const win = new BrowserWindow({ show: false });
    // (Taken by the app once it is here: no page is shown, and FrogLight is not started.)
    await win._navigate(at + '/page?whole', false, {}, { take: () => true });
    for (let i = 0; i < 200 && Object.keys(heard).length < 3; i++) await new Promise((ok) => setTimeout(ok, 10));
    return heard;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { '/a.css': '/ own=1', '/b.css': 'nobody own=1', '/c.css': '/page?whole own=1' });
});

test("a request sent on goes by the policy of the answer that sends it, never saying more than it did", () => {
  const out = probe(`
    const http = require('node:http');
    const { BrowserWindow } = require('electron');
    const lib = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const heard = [];
    // (/origin/no-referrer: sent on with the first word as its policy, then with the next.)
    const server = http.createServer((req, res) => {
      heard.push((req.headers.referer || 'nobody').replace(at, ''));
      const [, policy, ...next] = req.url.split('/');
      if (policy === 'end') return void res.end('read');
      res.writeHead(302, { ...(policy === '-' ? {} : { 'referrer-policy': policy }), location: there + '/' + next.join('/') }).end();
    });
    await new Promise((ok) => server.listen(0, ok));
    server.unref();
    const at = 'http://localhost:' + server.address().port, there = 'http://127.0.0.1:' + server.address().port;
    const wc = new BrowserWindow({ show: false }).webContents;
    const out = {};
    for (const [of, said, path] of [['', '', '-/end'], ['', '', 'unsafe-url/end'], ['', '', 'no-referrer/-/end'], ['', '', 'origin/unsafe-url/end'], ['', '', 'nonsense/end'], ['', '', 'no-referrer/unsafe-url/end'],
      ['no-referrer', '', 'unsafe-url/end'], ['no-referrer', 'unsafe-url', '-/end'], ['unsafe-url', 'no-referrer', 'unsafe-url/end'], ['unsafe-url', '', 'same-origin/end'], ['origin', 'nonsense', '-/end']]) {
      wc._url = at + '/page?whole';
      wc._referrerPolicy = of;
      heard.length = 0;
      await lib.respond(at + '/' + path, { mode: 'no-cors', context: { webContents: wc, resourceType: 'image', initiator: wc._url, fromPage: true, said } });
      out[[of || '-', said || '-', path].join(' ')] = heard.join(' > ');
    }
    return out;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    '- - -/end': '/page?whole > /',
    '- - unsafe-url/end': '/page?whole > /page?whole',
    '- - no-referrer/-/end': '/page?whole > nobody > nobody',
    '- - origin/unsafe-url/end': '/page?whole > / > /',
    '- - nonsense/end': '/page?whole > /',
    '- - no-referrer/unsafe-url/end': '/page?whole > nobody > nobody',
    'no-referrer - unsafe-url/end': 'nobody > nobody',
    'no-referrer unsafe-url -/end': '/page?whole > /page?whole',
    'unsafe-url no-referrer unsafe-url/end': 'nobody > nobody',
    'unsafe-url - same-origin/end': '/page?whole > nobody',
    'origin nonsense -/end': '/ > /',
  });
});

test('a navigation is judged where every one of them goes through, whoever asks for it', () => {
  const out = probe(`
    const http = require('node:http');
    const { BrowserWindow } = require('electron');
    const lib = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const heard = [];
    const server = http.createServer((req, res) => {
      if (req.url === '/favicon.ico') return void res.writeHead(404).end();
      const from = (address) => (address === undefined ? 'nobody' : address.replace(at, '').replace(there, 'there')) || 'our origin';
      heard.push(from(req.headers.referer) + (req.method === 'POST' ? ', origin ' + from(req.headers.origin) : ''));
      const [, policy, ...next] = req.url.split('/');
      if (policy !== 'to') return void res.writeHead(204).end();
      res.writeHead(307, { 'referrer-policy': next[0], location: (next[1] === 'there' ? there : at) + '/end' }).end();
    });
    await new Promise((ok) => server.listen(0, ok));
    server.unref();
    const at = 'http://localhost:' + server.address().port, there = 'http://127.0.0.1:' + server.address().port, page = at + '/page?whole';
    const win = new BrowserWindow({ show: false }), wc = win.webContents;
    const go = async (url, { answer = '', meta = '', by = page, referrer = by, post, ...how } = {}) => {
      Object.assign(wc, { _url: page, _referrerPolicy: answer, _pagePolicy: meta });
      heard.length = 0;
      await win._navigate(url, false, { httpReferrer: referrer, ...(post ? { postData: [{ type: 'rawData', bytes: Buffer.from('a=b') }] } : {}) }, { ...(by ? { initiator: by } : {}), ...how }).catch(() => {});
      return heard.join(' > ');
    };
    const out = {
      'nothing said': await go(there + '/end'),
      'its answer': await go(there + '/end', { answer: 'no-referrer' }),
      'its meta over its answer': await go(there + '/end', { answer: 'no-referrer', meta: 'unsafe-url' }),
      'the caller over both': await go(there + '/end', { answer: 'origin', meta: 'unsafe-url', referrerPolicy: 'no-referrer' }),
      'the caller says none': await go(at + '/end', { meta: 'no-referrer', referrerPolicy: '' }),
      'a script changed its address': await go(at + '/end', { meta: 'origin', by: at + '/another' }),
      'another page asks': await go(at + '/end', { meta: 'unsafe-url', by: there + '/other' }),
      'the app asks': await go(at + '/end', { meta: 'no-referrer', by: '', referrer: page }),
      "the app's own Referrer": await go(there + '/end', { by: '', referrer: { url: page, policy: 'no-referrer' } }),
    };
    // (What the page that is reached has as its document.referrer.)
    for (const [said, referrerPolicy] of [['unsafe-url', ''], ['no-referrer', ''], ['unsafe-url', 'unsafe-url'], ['origin', 'unsafe-url']]) {
      const { referrer } = await lib.loadPage(at + '/to/' + said + '/there', { webContents: wc, initiator: page }, { referrer: page, referrerPolicy });
      out['its page hears, sent on "' + said + '" by "' + referrerPolicy + '"'] = referrer.replace(at, '') || 'nobody';
    }
    const post = true;
    for (const meta of ['', 'no-referrer', 'same-origin', 'origin']) for (const [where, origin] of [['here', at], ['there', there]]) out['posts ' + where + ' "' + meta + '"'] = await go(origin + '/end', { post, meta });
    out['posts, nobody asked'] = await go(at + '/end', { post, by: '' });
    for (const said of ['no-referrer', 'unsafe-url']) for (const where of ['here', 'there']) out['posts, sent on ' + where + ' "' + said + '"'] = await go(at + '/to/' + said + '/' + where, { post });
    out['posts, sent on from nobody'] = await go(at + '/to/unsafe-url/here', { post, meta: 'no-referrer' });
    // (An iframe's page that sends the window elsewhere: by what that page says, or was answered with.)
    wc._askers.set(7, { url: at + '/frame?whole', _referrerPolicy: 'same-origin' });
    const sent = async (policy, more) => {
      Object.assign(wc, { _url: page, _referrerPolicy: 'no-referrer', _pagePolicy: 'no-referrer' });
      heard.length = 0;
      win._pageNavigation({ url: there + '/end', by: 7, ...more }, () => {}, policy);
      for (let i = 0; i < 200 && !heard.length; i++) await new Promise((ok) => setTimeout(ok, 10));
      return heard.join(' > ');
    };
    out['an iframe sends the window'] = await sent('unsafe-url');
    out['an iframe that says nothing sends the window'] = await sent(undefined);
    out['an iframe of no origin sends the window'] = await sent('unsafe-url', { byOpaque: true });
    // (An app that prevents will-navigate and loads the address itself, as a browser does.)
    let from = page;
    wc.on('will-navigate', (e, url) => (e.preventDefault(), (went = go(url, { meta: 'origin', by: from }))));
    let went;
    const link = (policy) => {
      Object.assign(wc, { _url: page, _pagePolicy: 'origin' });
      win._pageNavigation({ url: there + '/end' }, () => {}, policy);
      return went;
    };
    out['a link, taken by the app'] = await link('unsafe-url');
    out['a link that says nothing of it, taken by the app'] = await link('');
    from = at + '/frame?whole';
    win._pageNavigation({ url: there + '/end', by: 7 }, () => {}, 'unsafe-url');
    out['an iframe sends the window, taken by the app'] = await went;
    out['after a link'] = await go(there + '/end', { meta: 'origin' });
    Object.assign(wc, { _referrerPolicy: 'same-origin', _pagePolicy: 'origin' });
    out['for another window'] = ['Unsafe-URL', '', 'nonsense', undefined, null].map((word) => wc._policyOf(word)).join(' ');
    wc._pagePolicy = '';
    out['for another window, its answer'] = wc._policyOf();
    return out;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    'nothing said': '/',
    'its answer': 'nobody',
    'its meta over its answer': '/page?whole',
    'the caller over both': 'nobody',
    'the caller says none': '/page?whole',
    'a script changed its address': '/',
    'another page asks': 'there/',
    'the app asks': '/page?whole',
    "the app's own Referrer": 'nobody',
    'its page hears, sent on "unsafe-url" by ""': '/',
    'its page hears, sent on "no-referrer" by ""': 'nobody',
    'its page hears, sent on "unsafe-url" by "unsafe-url"': '/page?whole',
    'its page hears, sent on "origin" by "unsafe-url"': '/',
    'posts here ""': '/page?whole, origin our origin',
    'posts there ""': '/, origin our origin',
    'posts here "no-referrer"': 'nobody, origin null',
    'posts there "no-referrer"': 'nobody, origin null',
    'posts here "same-origin"': '/page?whole, origin our origin',
    'posts there "same-origin"': 'nobody, origin null',
    'posts here "origin"': '/, origin our origin',
    'posts there "origin"': '/, origin our origin',
    'posts, nobody asked': 'nobody, origin null',
    'posts, sent on here "no-referrer"': '/page?whole, origin our origin > nobody, origin our origin',
    'posts, sent on there "no-referrer"': '/page?whole, origin our origin > nobody, origin null',
    'posts, sent on here "unsafe-url"': '/page?whole, origin our origin > /page?whole, origin our origin',
    'posts, sent on there "unsafe-url"': '/page?whole, origin our origin > /page?whole, origin null',
    'posts, sent on from nobody': 'nobody, origin null > nobody, origin null',
    'an iframe sends the window': '/frame?whole',
    'an iframe that says nothing sends the window': 'nobody',
    'an iframe of no origin sends the window': 'nobody',
    'a link, taken by the app': '/page?whole',
    'a link that says nothing of it, taken by the app': '/',
    'an iframe sends the window, taken by the app': '/frame?whole',
    'after a link': '/',
    'for another window': 'unsafe-url origin origin origin origin',
    'for another window, its answer': 'same-origin',
  });
});

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test('a page says of itself what Chromium 152 has it say, to each it asks', { skip, timeout: 300000 }, async () => {
  const lines = (file) => fs.readFileSync(path.join(__dirname, 'fixtures', 'referrer-policies', file), 'utf8').trimEnd().split(/\r?\n/).filter((line) => !line.startsWith('#'));
  // (`here.txt`: the cases that are not as in Chromium, each with why.)
  const here = new Map(lines('here.txt').map((row) => [row.split(' | ')[0], row]));
  const expected = new Map(lines('chromium.txt').map((row) => [row.split(' | ')[0], here.get(row.split(' | ')[0]) ?? row]));
  // `left`: the navigations left to the engine; `taken`: those the app takes and makes itself, as a browser does.
  const { left, taken } = await appReport('referrer-policies', 'REFERRERS', {}, 280000);
  const forms = [...expected.keys()].filter((name) => name.startsWith('a form'));
  assert.deepEqual([...Object.keys(left), ...forms].sort(), [...expected.keys()].sort(), 'each case, but the forms, which wait for the engine to send them');
  assert.ok(forms.length > 0 && forms.every((name) => name in taken), 'a form goes by the preload of the app');
  const rows = [...Object.entries(left).map(([name, row]) => ['left', name, row]), ...Object.entries(taken).map(([name, row]) => ['taken', name, row])];
  const differing = rows.filter(([, name, row]) => expected.get(name) !== row).map(([by, name, row]) => `${by}, expected: ${expected.get(name)}\n    here: ${row}`);
  assert.equal(differing.length, 0, `${differing.length} of ${rows.length} differ:\n${differing.join('\n')}`);
});

'use strict';
// What a page asks as it is left (lib/electron/windows.cjs, `_outliving`): a beacon and a fetch with `keepalive` go out in
// that page's name, whatever its window shows by the time they are sent; a plain request does not. Chromium 152's server
// received what is written here (chrome-headless-shell 152.0.7977.30, a new profile, the pages of fixtures/last-words,
// three runs: every beacon and every `keepalive` of the four events and of the script that leaves, in each of them).
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { appReport, built, probe } = require('./helpers.cjs');

/** A window whose page is played (left-page.test.cjs), and a server that keeps what it is asked: `said`. */
const PLAYED = `
  const { BrowserWindow, session } = require('electron');
  const { EventEmitter } = require('node:events');
  const { FROM_WINDOW } = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'transport.cjs'))});
  const { onLoopbacks } = require(${JSON.stringify(path.join(__dirname, 'fixtures', 'loopbacks.cjs'))});
  const later = (ms) => new Promise((done) => setTimeout(done, ms));
  let said = [];
  const ends = {};
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, own);
    let length = 0;
    req.on('data', (d) => (length += d.length)).on('end', async () => {
      const at = (v) => String(v ?? '-').replaceAll(own, 'OWN').replaceAll(other, 'OTHER');
      said.push([url.pathname, at(req.headers.origin), at(req.headers.referer), (req.headers.cookie || '-').split('; ').sort().join(' '), length]);
      const to = url.searchParams.get('to');
      if (to) await later(80);
      res.on('close', () => (ends[req.url] = true));
      if (url.pathname === '/held') return;
      if (url.pathname === '/endless') {
        const more = setInterval(() => res.write('x'.repeat(8192)), 5);
        res.on('close', () => clearInterval(more));
        return;
      }
      const cookie = ['/before/on', '/near'].includes(url.pathname) ? { 'set-cookie': 'answered=1; Path=/' } : {};
      res.writeHead(to ? 307 : 200, to ? { location: to } : cookie).end('an answer');
    });
  });
  const own = 'http://127.0.0.1:' + port, other = 'http://localhost:' + port;
  const page = (win, url, policy = '') => {
    const link = Object.assign(new EventEmitter(), { sent: [], sendJson() {}, send() {}, reply(id, text) { this.sent.push(text); return !this.closed; },
      replyBytes(id, text) { this.sent.push(text); return !this.closed; }, async replyStream(id, text, stream) { this.sent.push(text); stream.destroy(); }, widenSoon() {},
      close() { if (!this.closed) { this.closed = true; this.emit('close'); } } });
    let n = 0;
    link.frame = (kind, m) => link.emit('frame', kind, m);
    link.event = (m) => link.frame(FROM_WINDOW.EVENT, Buffer.from(JSON.stringify(m)));
    link.asks = (url, how = {}, more = {}) => {
      const id = Buffer.alloc(8);
      id.writeUInt32LE(++n);
      const request = { url, method: 'POST', headers: { 'content-type': 'text/plain' }, body: 'text', credentials: 'include', mode: 'no-cors', keepalive: true, ...how };
      link.frame(FROM_WINDOW.REQUEST, Buffer.concat([id, Buffer.from(JSON.stringify({ t: 'protocol-fetch', request, ...more }))]));
      return () => link.frame(FROM_WINDOW.FORGET, id);
    };
    Object.assign(win.webContents, { _url: url, _referrerPolicy: policy });
    win._child = { pid: 1, kill() {}, once() {} };
    win._attach(link, { pid: 1 });
    link.sent.length = 0;
    return link;
  };
  // (As a navigation does it: its address, then its frames, then its process.)
  const leave = (win, url, policy = '') => { Object.assign(win.webContents, { _url: url, _referrerPolicy: policy }); win.webContents._dropSubframes(); win._respawning = true; win._kill(); };
  const cookies = async (ses, tag) => { for (const url of [own, other]) for (const [name, sameSite] of [['strict', 'strict'], ['lax', 'lax'], ['none', 'no_restriction']])
    await ses.cookies.set({ url, name: name + tag, value: '1', sameSite, ...(sameSite === 'no_restriction' ? { secure: true } : {}) }); };`;

test('what a page asks as it goes is judged from what it was, not from the page shown', () => {
  const out = probe(`${PLAYED}
    const ses = session.fromPartition('private one');
    await cookies(session.defaultSession, 'Default');
    await cookies(ses, '');
    const win = new BrowserWindow({ show: false, webPreferences: { session: ses } }), wc = win.webContents;
    const seen = [];
    ses.webRequest.onBeforeRequest((d, go) => { seen.push([new URL(d.url).pathname, d.frame === null, d.webContentsId === wc.id, d.initiator === own]); go({}); });
    const old = page(win, own + '/old?x=1');
    old.event({ ev: 'last-events' });
    // (Sent on after its page was left.)
    old.asks(own + '/before?to=' + encodeURIComponent(own + '/before/on'));
    await later(20);
    leave(win, other + '/new', 'unsafe-url');
    const next = page(win, other + '/new', 'unsafe-url');
    old.asks(own + '/own');
    old.asks(other + '/other');
    old.asks(own + '/raw', {}, { raw: true })();
    old.asks(own + '/plain', { keepalive: undefined });
    old.asks(own + '/plain', { keepalive: 'true' });
    old.frame(FROM_WINDOW.REQUEST, Buffer.concat([Buffer.alloc(8), Buffer.from(JSON.stringify({ t: 'cookie-get', url: own + '/' }))]));
    old.event({ ev: 'left' });
    const closed = old.closed;
    // (Ended, and its socket still brings what it asked before that; not for longer than the time it had.)
    old.asks(own + '/still');
    await later(130);
    old.asks(own + '/late');
    await later(200);
    const sorted = (rows) => rows.sort((a, b) => (a[0] < b[0] ? -1 : 1));
    const kept = await ses.cookies.get({ name: 'answered' });
    return { said: sorted(said), seen: sorted(seen), closed, next: next.sent, refused: old.sent.filter((t) => t.includes('was left')).length,
      kept: kept.length, elsewhere: (await session.defaultSession.cookies.get({ name: 'answered' })).length };`);
  assert.equal(out.error, undefined, out.error);
  const all = 'lax=1 none=1 strict=1';
  const page = 'OWN/old?x=1';
  assert.deepEqual(out, {
    said: [
      ['/before', 'OWN', page, all, 4],
      ['/before/on', 'OWN', page, all, 4],
      ['/other', 'OWN', 'OWN/', 'none=1', 4],
      ['/own', 'OWN', page, all, 4],
      ['/raw', 'OWN', page, all, 4],
      ['/still', 'OWN', page, all, 4],
    ],
    seen: [
      ['/before', false, true, true],
      ['/before/on', true, true, true],
      ['/other', true, true, true],
      ['/own', true, true, true],
      ['/raw', true, true, true],
      ['/still', true, true, true],
    ],
    closed: true,
    next: [],
    refused: 4,
    kept: 1,
    elsewhere: 0,
  });
});

test('a page that sends itself elsewhere is heard to the end of its script', () => {
  const out = probe(`${PLAYED}
    const told = {};
    for (const way of ['the app', 'the page', 'a reload', 'refused']) {
      const win = new BrowserWindow({ show: false });
      win._navigate = async () => {};
      if (way === 'refused') win.webContents.on('will-navigate', (e) => e.preventDefault());
      const old = page(win, own + '/old');
      said = [];
      if (way !== 'the app') {
        old.frame(FROM_WINDOW.REQUEST, Buffer.concat([Buffer.alloc(8), Buffer.from(JSON.stringify({ t: 'navigate', request: { url: own + '/new', reload: way === 'a reload' } }))]));
        await later(20);
      }
      leave(win, own + '/new');
      page(win, own + '/new');
      const before = !!old.closed;
      if (!before) old.asks(own + '/word');
      old.event({ ev: 'left' });
      const after = !!old.closed;
      await later(100);
      told[way] = [before, after, said.map(([path]) => path).join()];
    }
    // (One whose script does not end holds nothing.)
    const win = new BrowserWindow({ show: false });
    win._navigate = async () => {};
    const old = page(win, own + '/old');
    old.frame(FROM_WINDOW.REQUEST, Buffer.concat([Buffer.alloc(8), Buffer.from(JSON.stringify({ t: 'navigate', request: { url: own + '/new' } }))]));
    await later(20);
    leave(win, own + '/new');
    await later(150);
    told['no end'] = [old.closed];
    return told;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    'the app': [true, true, ''],
    'the page': [false, true, '/word'],
    'a reload': [false, true, '/word'],
    refused: [true, true, ''],
    'no end': [true],
  });
});

test("an iframe's last words are the iframe's, one of no origin's nobody's", () => {
  const out = probe(`${PLAYED}
    const win = new BrowserWindow({ show: false }), wc = win.webContents;
    await cookies(wc.session, '');
    const old = page(win, own + '/old');
    old.event({ ev: 'last-events' });
    const framed = async (url, more = {}) => { win._frameLoad({ url, name: '', ...more }, () => {}); await later(150); return wc._subframes.at(-1).routingId; };
    const near = await framed(own + '/near');
    const far = await framed(other + '/far');
    const none = await framed(own + '/none', { opaque: true });
    said = [];
    leave(win, other + '/new');
    page(win, other + '/new');
    old.asks(own + '/by-near', {}, { frame: near });
    old.asks(other + '/by-far', {}, { frame: far });
    old.asks(own + '/by-none', {}, { frame: none });
    old.asks(own + '/by-nobody', {}, { frame: 4 });
    await later(200);
    return said.sort((a, b) => (a[0] < b[0] ? -1 : 1));`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, [
    // (Its own site's cookies in another's page: those of no restriction.)
    ['/by-far', 'OTHER', 'OTHER/far', 'none=1', 4],
    ['/by-near', 'OWN', 'OWN/near', 'answered=1 lax=1 none=1 strict=1', 4],
    ['/by-nobody', 'null', '-', 'none=1', 4],
    ['/by-none', 'null', '-', 'none=1', 4],
  ]);
});

test('what outlives a page is waited for 30 seconds, its answer read by nobody', () => {
  const out = probe(`${PLAYED}
    // (Chromium 152's 30 s, a tenth of a second here.)
    const real = setTimeout;
    globalThis.setTimeout = (f, ms, ...rest) => real(f, ms === 30000 ? 300 : ms, ...rest);
    const win = new BrowserWindow({ show: false });
    const old = page(win, own + '/old');
    old.event({ ev: 'last-events' });
    // (A page that stays is answered at the headers, and waits as long as its server takes.)
    old.asks(own + '/endless?stays', { unread: true });
    old.asks(own + '/held?stays');
    await later(500);
    const stays = { ends: { ...ends }, answers: old.sent.splice(0).map((t) => JSON.parse(t).status) };
    leave(win, other + '/new');
    old.asks(own + '/endless?beacon', { unread: true });
    old.asks(own + '/endless?fetch', {}, { raw: true });
    old.asks(own + '/held?beacon', { unread: true });
    old.asks(own + '/held?fetch', {}, { raw: true });
    await later(150);
    const soon = { ...ends };
    await later(350);
    return { stays, soon: Object.keys(soon).sort(), late: Object.keys(ends).sort() };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    stays: { ends: { '/endless?stays': true }, answers: [200] },
    soon: ['/endless?beacon', '/endless?fetch', '/endless?stays'],
    late: ['/endless?beacon', '/endless?fetch', '/endless?stays', '/held?beacon', '/held?fetch', '/held?stays'],
  });
});

test('64 KiB under way for a document, 256 requests for a page', () => {
  const out = probe(`${PLAYED}
    const win = new BrowserWindow({ show: false });
    const old = page(win, own + '/old');
    old.event({ ev: 'last-events' });
    leave(win, other + '/new');
    const refused = () => old.sent.splice(0).filter((t) => t === 'null').length;
    old.asks(own + '/held', { body: 'x'.repeat(65000) });
    old.asks(own + '/held', { body: 'x'.repeat(537) });
    old.asks(own + '/held', { body: null, body64: Buffer.alloc(537).toString('base64') });
    old.asks(own + '/held', { body: null, body64: Buffer.alloc(536).toString('base64') });
    const bytes = refused();
    for (let n = 0; n < 300; n++) old.asks(own + '/held', { body: null });
    await later(50);
    return { bytes, many: refused() };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { bytes: 2, many: 300 - (256 - 2) });
});

const EVENTS = ['pagehide', 'visibilitychange hidden', 'unload'];
/** What the other site is told of the page: its origin, but for the policies that say more or nothing. */
const REFERERS = { 'a link, the page no-referrer': ['-', '-'], 'a link, the page origin': ['OWN/', 'OWN/'], 'a link, the page unsafe-url': [null, null] };

test('in a window: the beacons and the keepalive fetches of a page that is left reach the server', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 60000 }, async () => {
  const report = await appReport('last-words', 'LAST');
  const ways = Object.keys(report);
  assert.equal(ways.length, 8);
  for (const way of ways) {
    const said = report[way];
    const page = `OWN/page?${new URLSearchParams({ way, more: 'of the address' })}`;
    const [own, other] = (REFERERS[way] || [null, 'OWN/']).map((r) => r ?? page);
    // (Its window's: no script of its own leaves.)
    const script = way === 'the address bar' || way === 'closed' ? [] : ['the script'];
    const went = said.filter((m) => m.how !== 'plain').map((m) => `${m.n} ${m.when}, ${m.to} ${m.how}`);
    const all = ['beforeunload', ...script, ...EVENTS].flatMap((when, i) => ['own', 'other'].flatMap((to) => ['beacon', 'keepalive'].map((how) => `${i + 1} ${when}, ${to} ${how}`)));
    assert.deepEqual(went.sort(), all.sort(), way);
    for (const { n, when, how, to, ...m } of said) {
      assert.deepEqual(m, { method: 'POST', origin: 'OWN', referer: to === 'own' ? own : other, cookies: to === 'own' ? 'lax=1 plain=1 strict=1' : '-', type: 'text/plain;charset=UTF-8', length: 9 }, `${way}: ${when}, ${to} ${how}`);
      // (The page shown by then is another's.)
      if (how === 'plain' && way !== 'closed') assert.ok(!EVENTS.includes(when), `${way}: a plain request of ${when} went out`);
    }
  }
});

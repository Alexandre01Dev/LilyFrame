'use strict';
// The last events of a page that is left (HTML's "unload a document and its descendants"): `beforeunload` as it is asked to
// go, `pagehide`, `visibilitychange` and `unload` once it goes (lilyframe-jsbridge's 07-window.js, lib/electron/windows.cjs).
// None was ever fired: a page that says or keeps something on its way out did neither. What a page did in Chromium 152 is
// written here as measured (chrome-headless-shell 152.0.7977.30, a new profile, the pages of fixtures/last-events, three
// runs alike).
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { appReport, built, probe } = require('./helpers.cjs');

/** A window whose page is played, as left-page.test.cjs has it: what its link is sent and what became of it, in order. */
const PLAYED = `
  const { BrowserWindow } = require('electron');
  const { EventEmitter } = require('node:events');
  const { FROM_WINDOW } = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'transport.cjs'))});
  const later = (ms, value) => new Promise((done) => setTimeout(done, ms, value));
  const win = new BrowserWindow({ show: false }), wc = win.webContents;
  const page = (url, hears) => {
    const did = [];
    const link = Object.assign(new EventEmitter(), {
      did, sendJson(kind, m) { if (m.op) did.push(m.op + (m.frames ? ' in its iframes' : m.close ? ' and close' : '')); }, send() {}, reply() {},
      close() { if (!this.closed) { this.closed = true; did.push('closed'); this.emit('close'); } },
    });
    link.event = (m) => link.emit('frame', FROM_WINDOW.EVENT, Buffer.from(JSON.stringify(m)));
    wc._url = url;
    win._child = { pid: 1, kill() { did.push('ended'); }, once() {} };
    win._attach(link, { pid: 1 });
    did.length = 0;
    if (hears) link.event({ ev: 'last-events' });
    return link;
  };
  const leave = (url) => { wc._url = url; win._respawning = true; win._kill(); };`;

test('a page that listens to its last events is ended once it had them, another at once', () => {
  const out = probe(`${PLAYED}
    const deaf = page('http://a.test/', false);
    leave('http://b.test/');
    const atOnce = [...deaf.did];
    const hears = page('http://b.test/', true);
    leave('http://c.test/');
    const waits = [...hears.did];
    hears.event({ ev: 'left' });
    const had = [...hears.did];
    // (One that does not come back from them.)
    const endless = page('http://c.test/', true);
    const asked = wc.executeJavaScript('1').then(() => 'answered', () => 'refused');
    endless.did.length = 0;
    leave('http://d.test/');
    // (What it was asked is refused as soon as of any page that is left; its events have longer to come.)
    const answer = await Promise.race([asked, later(500, 'none')]);
    await later(300);
    const held = endless.did.length;
    await later(700);
    return { atOnce, waits, had, answer, held, endless: endless.did };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    atOnce: ['closed', 'ended'],
    waits: ['leave'],
    had: ['leave', 'closed', 'ended'],
    answer: 'refused',
    held: 1,
    endless: ['leave', 'closed', 'ended'],
  });
});

test('a page is asked to go before the next is asked for, by its script or by its window', () => {
  const out = probe(`${PLAYED}
    const first = page('http://127.0.0.1:9/', true);
    // (Nothing answers there: the page stays where the app asked for it, and is left for an empty one where it went by itself.)
    await win.loadURL('http://127.0.0.1:9/next').catch(() => {});
    first.emit('frame', FROM_WINDOW.REQUEST, Buffer.concat([Buffer.alloc(8), Buffer.from(JSON.stringify({ t: 'navigate', url: 'http://127.0.0.1:9/link' }))]));
    await later(50);
    const deaf = page('http://127.0.0.1:9/', false);
    await win.loadURL('http://127.0.0.1:9/next').catch(() => {});
    return { first: first.did.filter((d) => d !== 'closed'), deaf: deaf.did };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { first: ['beforeunload', 'beforeunload in its iframes', 'leave'], deaf: [] });
});

test("a window's page has its last events between its `close` and its `closed`; destroyed, it has none", () => {
  const out = probe(`${PLAYED}
    const first = page('http://a.test/', true);
    const happened = [];
    for (const e of ['close', 'closed']) win.on(e, () => happened.push(e));
    win.close();
    win.close();
    const asked = [...first.did];
    happened.push('asked');
    first.event({ ev: 'left' });
    const other = new BrowserWindow({ show: false });
    other._attach(Object.assign(new EventEmitter(), { sent: [], sendJson(kind, m) { if (m.op) this.sent.push(m.op); }, send() {}, reply() {}, close() {} }), { pid: 1 });
    const { _link: link } = other;
    link.sent.length = 0;
    link.emit('frame', FROM_WINDOW.EVENT, Buffer.from('{"ev":"last-events"}'));
    other.destroy();
    return { asked, happened, destroyed: link.sent };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { asked: ['leave and close'], happened: ['close', 'asked', 'closed'], destroyed: ['destroy'] });
});

test("a view's page that runs in a process of its own is out of its window as soon as it is asked to close", () => {
  const out = probe(`${PLAYED}
    const { WebContentsView } = require('electron');
    const shown = page('http://a.test/', false);
    const view = new WebContentsView(), host = view.webContents._win;
    win.contentView.addChildView(view);
    const its = [];
    const link = Object.assign(new EventEmitter(), { sendJson(kind, m) { if (m.op) its.push(m.op); }, send() {}, reply() {}, close() {} });
    Object.assign(host, { _remote: true, _hostWindow: win, _site: { file: '' }, _child: { pid: 2, kill() {}, once() {} } });
    win._hosted.add(host);
    host._attach(link, { pid: 2 });
    link.emit('frame', FROM_WINDOW.EVENT, Buffer.from('{"ev":"last-events"}'));
    await later(20);
    its.length = shown.did.length = 0;
    view.webContents.once('destroyed', () => shown.did.push('destroyed'));
    view.webContents.close();
    // (Its view is still in the window, which is laid out meanwhile: it is not shown again.)
    win._scheduleLayout();
    await later(20);
    link.emit('frame', FROM_WINDOW.EVENT, Buffer.from('{"ev":"left"}'));
    return { its, window: shown.did.filter((d) => d !== 'viewLayout') };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { its: ['leave', 'destroy'], window: ['viewPageDrop', 'destroyed'] });
});

/** What Chromium's listeners were told of each event: once by addEventListener's, once by its attribute's. */
const EVENTS = {
  beforeunload: { persisted: 'undefined', cancelable: 'true', bubbles: 'false', target: 'document', state: 'visible' },
  pagehide: { persisted: 'false', cancelable: 'true', bubbles: 'true', target: 'document', state: 'visible' },
  visibilitychange: { persisted: 'undefined', cancelable: 'false', bubbles: 'true', target: 'document', state: 'hidden' },
  unload: { persisted: 'undefined', cancelable: 'false', bubbles: 'false', target: 'document', state: 'hidden' },
};
const heardBy = (frame, ...types) => types.flatMap((what) => ['listener', 'attribute'].map((how) => ({ frame, what, how, ...EVENTS[what] })));

test("in a window: a page's last events, its iframes', and what of it still runs", { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 60000 }, async () => {
  const report = await appReport('last-events', 'LAST');
  const heard = (page) => report[page].said;
  // (Each document before its iframes. `c` is of another site: Chromium's, in another process, came among the others in no
  // order.)
  const LAST = ['pagehide', 'visibilitychange', 'unload'];
  const frames = ['top', 'a', 'a1', 'b', 'c'];
  assert.deepEqual(heard('frames'), [...frames.flatMap((f) => heardBy(f, 'beforeunload')), ...frames.flatMap((f) => heardBy(f, ...LAST))]);
  // The promises an event settles run on, no timer, frame nor message of it does.
  assert.deepEqual(heard('after').map((m) => m.what), ['pagehide', 'unload'].flatMap((e) => [e, `${e}, a promise`, `${e}, a microtask`, `${e}, the next`]));
  // 64 KiB under way for a document, an iframe's its own: of three beacons of 30 KiB, then of three fetches of 1500 bytes.
  assert.deepEqual(heard('much').map((m) => `${m.frame} ${m.what}`).sort(), ['a', 'top'].flatMap((f) => ['beacon 1', 'beacon 2', 'small 1', 'small 2'].map((what) => `${f} ${what}`)));
  // One that never ends is cut, the next page there meanwhile.
  assert.deepEqual(heard('endless').map((m) => m.what), ['pagehide']);
  // One that would stay goes all the same.
  assert.deepEqual(heard('stays').map((m) => m.what), ['beforeunload', 'pagehide']);
});

test('a window that closes leaves the screen before its page has its last events', { skip: (!built && 'FrogLight, the engine or the JS bridge is not built') || (process.platform !== 'darwin' && "macOS's window server is asked"), timeout: 60000 }, async () => {
  const report = await appReport('closed-at-once', 'CLOSED', { UNBOUND_ELECTRON_FROGLIGHT_ARGS: '[]' });
  assert.equal(report.shown, true);
  // (Its page takes 600 ms over them; AppKit's own way out, an animation, came after those: 929 ms, with `closed` at 604.)
  assert.ok(report.gone !== null && report.closed - report.gone > 300, JSON.stringify(report));
  assert.deepEqual(report.events, ['close', 'closed']);
  // It hears that it is hidden after `pagehide`, as it does when its window was not put out of sight.
  assert.deepEqual(report.said, ['beforeunload visible', 'pagehide visible', 'visibilitychange hidden']);
});

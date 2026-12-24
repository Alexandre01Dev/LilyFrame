'use strict';
// A page that is left, another put in its window (lib/electron/windows.cjs, `_leavePage`): what it was asked is answered or
// refused, never left open, and what it still says or asks is its own, never the next page's.
// - The answer of a script that clicked a link was lost with the page 4 times in 120: it came 1 ms after the navigation.
// - The next page numbers what it asks from 1 again: it was given the answer the page before was waiting for.
// - A page's last messages were heard as the next page's: its address, its navigations, the end of its load.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { appReport, built, probe } = require('./helpers.cjs');

const CODEC = path.join(__dirname, '..', 'lib', 'codec.cjs');
/** What Electron says of a question whose page is gone (electron_api_web_frame_main.h). */
const GONE = 'Render frame was disposed before the request completed';

/** A window whose page is played: `page(url)` puts one in it, its link recording what the window sends it. */
const PLAYED = `
  const { BrowserWindow, ipcMain } = require('electron');
  const { EventEmitter } = require('node:events');
  const { codec } = require(${JSON.stringify(CODEC)});
  const { FROM_WINDOW } = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'transport.cjs'))});
  const later = (ms, v) => new Promise((done) => setTimeout(done, ms, v));
  const win = new BrowserWindow({ show: false }), wc = win.webContents;
  const page = (url) => {
    const link = Object.assign(new EventEmitter(), { sent: [], open: true, ended: 0, sendJson(kind, m) { this.sent.push(m); }, send() {}, reply(id, text) { this.sent.push(text); }, close() { this.open = false; }, widenSoon() {} });
    link.says = (m) => link.emit('frame', FROM_WINDOW.FROM_PAGE, Buffer.from(JSON.stringify(m)));
    link.event = (m) => link.emit('frame', FROM_WINDOW.EVENT, Buffer.from(JSON.stringify(m)));
    link.asks = (m) => link.emit('frame', FROM_WINDOW.REQUEST, Buffer.concat([Buffer.alloc(8), Buffer.from(JSON.stringify(m))]));
    wc._url = url;
    win._child = { pid: 1, kill() { link.ended = Date.now(); } };
    win._attach(link, { pid: 1 });
    return link;
  };
  const leave = (url) => { wc._url = url; win._respawning = true; win._kill(); };`;

test('what a page was asked is answered or refused once it is left', () => {
  const out = probe(`${PLAYED}
    const first = page('http://a.test/');
    const said = [];
    const ask = (code) => wc.executeJavaScript(code).then((v) => said.push([code, v]), (e) => said.push([code, e.message]));
    ['one', 'two', 'three', 'four'].forEach(ask);
    const id = (code) => first.sent.find((m) => m.t === 'exec' && m.code === code).id;
    first.says({ t: 'exec-result', id: id('one'), ok: true, v: codec.encode(1) });
    await later(0);
    const left = Date.now();
    leave('http://b.test/');
    const kept = { open: first.open, ended: first.ended };
    ask('for the next page');
    await later(20);
    first.says({ t: 'exec-result', id: id('two'), ok: true, v: codec.encode(2) });
    await later(400);
    const bound = first.ended - left;
    const second = page('http://b.test/');
    // (Too late: refused already.)
    first.says({ t: 'exec-result', id: id('three'), ok: true, v: codec.encode(3) });
    const next = second.sent.find((m) => m.t === 'exec');
    second.says({ t: 'exec-result', id: next.id, ok: true, v: codec.encode(5) });
    await later(10);
    // (Nothing asked: ended at once.)
    leave('http://c.test/');
    return { said, kept, inTime: bound >= 80 && bound < 350, open: first.open, waiting: wc._execs.size, asked: second.sent.filter((m) => m.t === 'exec').map((m) => m.code), atOnce: second.ended > 0 && !second.open };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    said: [['one', 1], ['two', 2], ['three', GONE], ['four', GONE], ['for the next page', 5]],
    kept: { open: true, ended: 0 },
    inTime: true,
    open: false,
    waiting: 0,
    asked: ['for the next page'],
    atOnce: true,
  });
});

test('a page answered all it was asked is ended then, not at the end of the time it has', () => {
  const out = probe(`${PLAYED}
    const first = page('http://a.test/');
    const answer = wc.executeJavaScript('one');
    leave('http://b.test/');
    const left = Date.now();
    first.says({ t: 'exec-result', id: first.sent.find((m) => m.t === 'exec').id, ok: true, v: codec.encode('clicked') });
    const ended = first.ended > 0 && first.ended - left < 50;
    // (One whose process is gone, its link closed: nothing more to wait for.)
    const second = page('http://b.test/');
    const alone = wc.executeJavaScript('two').catch((e) => e.message);
    second.closed = true;
    second.emit('close');
    return { answer: await answer, ended, open: first.open, alone: await Promise.race([alone, later(20, 'still open')]) };`);
  assert.deepEqual(out, { answer: 'clicked', ended: true, open: false, alone: GONE });
});

test("a page's last messages are its own, not the next page's", () => {
  const out = probe(`${PLAYED}
    const heard = [], happened = [];
    ipcMain.on('told', (event, what) => { heard.push([what, event.senderFrame.url, event.senderFrame.origin, event.senderFrame === wc.mainFrame]); event.reply('back'); });
    ipcMain.handle('slow', () => later(60, 'for the page before'));
    ipcMain.handle('slower', () => later(120, 'for this page'));
    for (const e of ['did-finish-load', 'will-navigate']) wc.on(e, () => happened.push(e));
    const told = (what) => ({ t: 'send', ch: 'told', a: codec.encodeArgs([what]) });
    const first = page('http://a.test/x');
    first.says({ t: 'invoke', id: 1, ch: 'slow', a: codec.encodeArgs([]) });
    leave('http://b.test/y');
    first.says(told('left'));
    first.event({ ev: 'did-finish-load' });
    first.asks({ t: 'navigate', url: 'http://evil.test/' });
    const second = page('http://b.test/y');
    first.says(told('later'));
    second.says(told('here'));
    second.says({ t: 'invoke', id: 1, ch: 'slower', a: codec.encodeArgs([]) });
    await later(250);
    return { heard, happened, answers: second.sent.filter((m) => m.t === 'invoke-result').map((m) => codec.decode(m.v)), replies: second.sent.filter((m) => m.t === 'send').length };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    heard: [
      ['left', 'http://a.test/x', 'http://a.test', false],
      ['later', 'http://a.test/x', 'http://a.test', false],
      ['here', 'http://b.test/y', 'http://b.test', true],
    ],
    happened: [],
    answers: ['for this page'],
    replies: 1,
  });
});

test('in a window: a link clicked with questions open, and a page gone before its answer', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 60000 }, async () => {
  assert.deepEqual(await appReport('left-page', 'LEFT'), {
    questions: [['refused', GONE], ['refused', GONE], ['answered', 'clicked']],
    after: ['answered', '/b'],
    invoked: ['answered', 'for this page'],
  });
});

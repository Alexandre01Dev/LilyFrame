'use strict';
// A view's page host started with its navigation, while the server answers (lib/prepare.cjs's `ahead`): it shows the page
// that comes, at its address and its view's size; a navigation that shows no page leaves no process behind, and the page
// before it as it was; one that dies meanwhile is started again. In real FrogLight processes, counted by the system.
const test = require('node:test');
const assert = require('node:assert/strict');
const { probe, built, noPageHosts } = require('./helpers.cjs');

const PAGES = `
  const http = require('node:http');
  const { execFileSync } = require('node:child_process');
  const { BrowserWindow, WebContentsView } = require('electron');
  const held = [];
  const server = http.createServer((req, res) => {
    const answer = () => { if (res.headersSent) return; res.writeHead(200, { 'content-type': 'text/html' }); res.end('<!doctype html><title>' + req.url + '</title><p>x<script>document.title += " ran"</script>'); };
    answer.url = req.url;
    if (req.url.startsWith('/slow')) held.push(answer); else answer();
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const base = 'http://127.0.0.1:' + server.address().port;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const children = () => execFileSync('/bin/ps', ['-Ao', 'pid=,ppid=,command=']).toString().split('\\n').map((l) => l.trim().split(/\\s+/))
    .filter((c) => Number(c[1]) === process.pid && /froglight/.test(c[2] || '')).map((c) => ({ pid: Number(c[0]), ahead: c.includes('--prepare-window') }));
  const until = async (n) => { for (let i = 0; i < 200 && children().length !== n; i++) await sleep(25); return children().length; };
  const win = new BrowserWindow({ width: 700, height: 500, show: false });
  const view = new WebContentsView();
  win.contentView.addChildView(view);
  view.setBounds({ x: 0, y: 40, width: 640, height: 400 });
  const wc = view.webContents;
  const said = () => wc.executeJavaScript('JSON.stringify([location.href, document.title, innerWidth, innerHeight])').then(JSON.parse);
  await win.loadURL('about:blank').catch(() => {});
`;

test('a navigation starts its page host while the server answers, and shows its page in it', { skip: noPageHosts || !built && 'FrogLight is not built', timeout: 90000 }, () => {
  const out = probe(
    `${PAGES}
    await wc.loadURL(base + '/one?q=1#h');
    const first = await said();
    const settled = await until(2);
    const slow = wc.loadURL(base + '/slow');
    const during = await until(3);
    const waiting = children().filter((c) => c.ahead).length;
    const before = await said();
    while (!held.length) await sleep(5);
    held.pop()();
    await slow;
    const out = { first, settled, during, waiting, before, after: await said(), end: await until(2) };
    server.close(); win.destroy(); wc.close();
    return JSON.parse(JSON.stringify(out).replaceAll(base, ''));`
  );
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.first, ['/one?q=1#h', '/one?q=1 ran', 640, 400]);
  assert.deepEqual([out.settled, out.during, out.end], [2, 3, 2]);
  assert.ok(out.waiting >= 1);
  assert.deepEqual(out.before, out.first, 'the page before goes on until the new one is there');
  assert.deepEqual(out.after, ['/slow', '/slow ran', 640, 400]);
});

test('a navigation that shows no page leaves no host; one whose host died is shown all the same', { skip: noPageHosts || !built && 'FrogLight is not built', timeout: 90000 }, () => {
  const out = probe(
    `${PAGES}
    await wc.loadURL(base + '/one');
    await until(2);
    const refused = await wc.loadURL('http://127.0.0.1:9/').then(() => 'loaded', (e) => e.code);
    const afterRefused = [await until(2), (await said())[1]];
    const slow = wc.loadURL(base + '/slow').then(() => 'loaded', (e) => e.code);
    await until(3);
    const two = wc.loadURL(base + '/two');
    const aborted = await slow.catch((e) => e.code);
    await two;
    const afterTwo = [await until(2), (await said())[1]];
    const dying = wc.loadURL(base + '/slow2');
    await until(3);
    const mine = new Set(children().map((c) => c.pid));
    const newest = Math.max(...mine);
    process.kill(newest, 'SIGKILL');
    await until(2);
    // (The one given up may never have reached the server.)
    while (!held.some((h) => h.url === '/slow2')) await sleep(5);
    held.find((h) => h.url === '/slow2')();
    await dying;
    const afterDead = [await until(2), (await said())[1]];
    held.forEach((answer) => answer());
    server.close(); win.destroy(); wc.close();
    return { refused, afterRefused, aborted, afterTwo, afterDead };`
  );
  assert.equal(out.error, undefined, out.error);
  assert.match(out.refused, /^ERR_/);
  assert.deepEqual(out.afterRefused, [2, '/one ran']);
  assert.equal(out.aborted, 'ERR_ABORTED');
  assert.deepEqual(out.afterTwo, [2, '/two ran']);
  assert.deepEqual(out.afterDead, [2, '/slow2 ran']);
});

test('a navigation expected: its host is there before it, taken by it, or ended when none comes', { skip: noPageHosts || !built && 'FrogLight is not built', timeout: 90000 }, () => {
  const out = probe(
    `${PAGES}
    await wc.loadURL(base + '/one');
    await until(2);
    wc.warmUp(20000);
    const warm = await until(3);
    const pid = children().find((c) => c.ahead).pid;
    wc.warmUp(20000);
    const again = [await until(3), children().some((c) => c.pid === pid)];
    await sleep(600);
    await wc.loadURL(base + '/two');
    const taken = [await until(2), children().some((c) => c.pid === pid), await said()];
    wc.warmUp(700);
    const second = await until(3);
    const cooled = [await until(2), (await said())[1]];
    wc.warmUp(20000);
    const third = await until(3);
    wc.coolDown();
    const ended = [third, await until(2), (await said())[1]];
    // (Beside a navigation: its own is enough.)
    const slow = wc.loadURL(base + '/slow');
    await until(3);
    wc.warmUp(20000);
    await sleep(300);
    const beside = children().length;
    while (!held.length) await sleep(5);
    held.pop()();
    await slow;
    const end = await until(2);
    wc.warmUp(20000);
    await until(3);
    wc.close();
    const closed = await until(1);
    server.close(); win.destroy();
    return JSON.parse(JSON.stringify({ warm, again, taken, second, cooled, ended, beside, end, closed }).replaceAll(base, ''));`
  );
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual([out.warm, out.again], [3, [3, true]], 'one, kept when asked for again');
  assert.deepEqual(out.taken, [2, true, ['/two', '/two ran', 640, 400]], 'the page shown in it');
  assert.deepEqual([out.second, out.cooled], [3, [2, '/two ran']], 'none came: ended, the page as it was');
  assert.deepEqual(out.ended, [3, 2, '/two ran'], 'no longer expected: ended at once');
  assert.deepEqual([out.beside, out.end, out.closed], [3, 2, 1]);
});

test('a host started ahead with other arguments than its page is given is not used', { skip: noPageHosts || !built && 'FrogLight is not built', timeout: 90000 }, () => {
  const out = probe(
    `${PAGES}
    const net = (local) => (process.env.UNBOUND_ELECTRON_VIEW_ARGS = JSON.stringify(['--net', '*,localNetwork=' + local]));
    net(false);
    const pid = () => children().map((c) => c.pid);
    await wc.loadURL(base + '/one');
    await until(2);
    net(false);
    wc.once('did-navigate', () => net(true));
    const slow = wc.loadURL(base + '/slow');
    await until(3);
    const early = pid();
    while (!held.length) await sleep(5);
    held.pop()();
    await slow;
    await until(2);
    const other = pid().filter((p) => !early.includes(p)).length;
    // Asked with the arguments its page is given: it is used.
    wc.warmUp(20000);
    await until(3);
    const warm = pid().find((p) => !early.includes(p) && children().find((c) => c.pid === p).ahead);
    await wc.loadURL(base + '/two');
    await until(2);
    const same = pid().includes(warm);
    server.close(); win.destroy(); wc.close();
    return { other, same };`
  );
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { other: 1, same: true });
});

// What a session keeps of a server's answers without being told, and what it asks again: each address asked twice or more, how many times it came to the
// server, with which condition, and what the page read. Electron 44's answers are in expected.json, recorded by running this file under it.
const { app, BrowserWindow, session } = require('electron'), http = require('node:http');
process.on('uncaughtException', (e) => { process.stdout.write(`KEPT ${JSON.stringify({ failed: e.stack })}\n`); app.exit(1); });
app.on('window-all-closed', () => {});
if (process.env.DATA) app.setPath('userData', process.env.DATA);
const LONG_AGO = 'Thu, 01 Jan 2015 00:00:00 GMT';
const ANSWERS = {
  fresh: { 'cache-control': 'max-age=600' }, private: { 'cache-control': 'private, max-age=600' }, public: { 'cache-control': 'public, max-age=600' }, immutable: { 'cache-control': 'max-age=600, immutable' },
  'no-store': { 'cache-control': 'no-store, max-age=600' }, 'no-cache': { 'cache-control': 'no-cache', etag: '"n"' }, 'no-cache without a tag': { 'cache-control': 'no-cache' }, pragma: { pragma: 'no-cache', etag: '"p"' },
  'stale, a tag': { 'cache-control': 'max-age=0', etag: '"s"' }, 'stale, a date': { 'cache-control': 'max-age=0', 'last-modified': LONG_AGO }, 'stale, nothing': { 'cache-control': 'max-age=0' }, 'must-revalidate': { 'cache-control': 'max-age=600, must-revalidate', etag: '"m"' },
  'nothing said': {}, 'a tag alone': { etag: '"a"' }, 'a date alone': { 'last-modified': LONG_AGO }, expires: { expires: 'SOON' }, 'expires past': { expires: LONG_AGO, etag: '"e"' }, 'expires 0': { expires: '0' },
  'vary, the same': { 'cache-control': 'max-age=600', vary: 'X-A' }, 'vary, another': { 'cache-control': 'max-age=600', vary: 'X-A' }, 'vary *': { 'cache-control': 'max-age=600', vary: '*' },
  cookie: { 'cache-control': 'max-age=600', 'set-cookie': 'kept=1' }, 'a 404': { 'cache-control': 'max-age=600' }, 'a 500': { 'cache-control': 'max-age=600' }, 'a 301': { location: '/end' }, 'a 302': { location: '/end' }, 'a 302 to keep': { location: '/end', 'cache-control': 'max-age=600' },
  'stale while asked': { 'cache-control': 'max-age=0, stale-while-revalidate=600', etag: '"w"' }, 'an age past': { 'cache-control': 'max-age=100', age: '200' }, 's-maxage': { 'cache-control': 's-maxage=600' },
};
const serve = () => new Promise((done) => {
  const came = new Map();
  const server = http.createServer((ask, answer) => {
    const name = decodeURIComponent(ask.url.slice(1).split('?')[0]), list = came.get(name) ?? came.set(name, []).get(name);
    if (name === '') { answer.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store' }); return answer.end('<!doctype html><title>x</title><p>x'); }
    // (In quirks mode, its files in its own markup, and the same page within it.)
    if (name === 'old') { answer.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store' }); return answer.end(`<title>old</title>${['fresh', 'no-store', 'pragma'].map((k) => `<script src="/q/${k}"></script><link rel=stylesheet href="/q/${k}?sheet"><img src="/q/${k}?picture">`).join('')}${ask.url.includes('in') ? '' : '<iframe src="/old?in"></iframe>'}`); }
    const had = ask.headers['if-none-match'] ?? ask.headers['if-modified-since'] ?? null;
    list.push([ask.method, name.startsWith('q/') ? ask.url.split('?')[1] ?? 'script' : null, had, ask.headers.range ?? null, ask.headers['cache-control'] ?? null].filter((v) => v !== null).join(' '));
    const kind = name.split('/').at(-1), says = { ...(ANSWERS[kind] ?? { 'cache-control': 'max-age=600' }) };
    if (says.expires === 'SOON') says.expires = new Date(Date.now() + 600e3).toUTCString();
    if (had && (had === says.etag || had === says['last-modified'])) { answer.writeHead(304, { ...says, 'x-time': 'again' }); return answer.end(); }
    const status = /^a (\d+)/.exec(kind)?.[1] ?? 200, type = { css: 'text/css', js: 'text/javascript', svg: 'image/svg+xml' }[name.split('.').at(-1)] ?? 'text/plain';
    const text = type === 'text/css' ? 'p { color: red }' : type === 'text/javascript' ? 'globalThis.ran = (globalThis.ran ?? 0) + 1' : type === 'image/svg+xml' ? '<svg xmlns="http://www.w3.org/2000/svg" width="3" height="3"/>' : `time ${list.length}`;
    if (ask.headers.range) { answer.writeHead(206, { ...says, 'content-range': `bytes 0-1/${text.length}`, 'content-type': type }); return answer.end(text.slice(0, 2)); }
    answer.writeHead(status, { ...says, 'content-type': type });
    answer.end(text);
  }).listen(0, '127.0.0.1', () => done({ server, came }));
});
async function page(kinds) {
  const out = {}, get = async (u, o) => { try { const r = await fetch(u, o); return `${r.status} ${await r.text()}`; } catch (e) { return e.name; } };
  const at = (k, more = '') => '/f/' + encodeURIComponent(k) + more;
  for (const k of kinds) out[k] = k.startsWith('vary') ? [await get(at(k), { headers: { 'x-a': '1' } }), await get(at(k), { headers: { 'x-a': k.endsWith('another') ? '2' : '1' } }), await get(at(k), { headers: { 'x-a': '1' } })] : [await get(at(k)), await get(at(k)), await get(at(k))];
  const twice = async (name, a, b) => { const u = '/m/' + encodeURIComponent(name); out['= ' + name] = [await get(u, a), await get(u, b), await get(u)]; };
  await twice('a post between', {}, { method: 'POST', body: 'x' });
  await twice('a put between', {}, { method: 'PUT', body: 'x' });
  await twice('a head between', {}, { method: 'HEAD' });
  await twice('a part between', {}, { headers: { range: 'bytes=0-1' } });
  await twice('a part first', { headers: { range: 'bytes=0-1' } }, {});
  await twice('with authorization', { headers: { authorization: 'Basic eA==' } }, {});
  await twice('without cookies', { credentials: 'omit' }, {});
  for (const cache of ['no-store', 'reload', 'no-cache', 'force-cache', 'only-if-cached']) await twice('asked ' + cache, {}, { cache, mode: 'same-origin' });
  await twice('asked only-if-cached, none kept', { cache: 'only-if-cached', mode: 'same-origin' }, {});
  await twice('another query', {}, {}); await get('/m/another%20query?b=1');
  const wait = (e) => new Promise((d) => { e.onload = e.onerror = () => d(); });
  for (let i = 0; i < 2; i++) for (const [tag, says] of [['script', { src: '/e/a.js' }], ['link', { rel: 'stylesheet', href: '/e/a.css' }], ['img', { src: '/e/a.svg' }]]) { const e = document.createElement(tag); const come = wait(e); Object.assign(e, says); document.head.append(e); await come; }
  out['= elements'] = [globalThis.ran];
  return out;
}
app.whenReady().then(async () => {
  const { server, came } = await serve(), at = `http://127.0.0.1:${server.address().port}/`, out = {};
  const told = (from = '') => Object.fromEntries([...came].filter(([k]) => k !== '' && k !== 'end' && k.startsWith(from)).map(([k, v]) => [k, v.splice(0)]));
  const win = new BrowserWindow({ show: false, webPreferences: { backgroundThrottling: false } });
  await win.loadURL(at);
  const kinds = Object.keys(ANSWERS);
  out.read = await win.webContents.executeJavaScript(`(${page})(${JSON.stringify(kinds)})`);
  await new Promise((d) => setTimeout(d, 300)); out.came = told();
  // (Another window of the session; the page read again; one of a session in memory, which keeps what it has as long as it lasts.)
  const two = ['fresh', 'stale, a tag', 'no-store'], more = (w) => w.webContents.executeJavaScript(`(async () => { const out = []; for (const k of ${JSON.stringify(two)}) out.push(await (await fetch('/f/' + encodeURIComponent(k))).text()); return out; })()`);
  const other = new BrowserWindow({ show: false }); await other.loadURL(at); out['another window'] = [(await more(other)).length, told('f/')];
  await win.loadURL(at); out['the page again'] = [(await more(win)).length, told('f/')];
  await win.loadURL(at + 'old'); await new Promise((d) => setTimeout(d, 400)); out['a page in quirks mode, and one in it'] = Object.fromEntries(Object.entries(told('q/')).map(([k, v]) => [k, v.sort()]));
  await win.loadURL(at);
  out.size = (await session.defaultSession.getCacheSize()) > 0;
  await session.defaultSession.clearCache(); out['once it is cleared'] = [(await more(win)).length, told('f/'), (await session.defaultSession.getCacheSize()) >= 0];
  await new Promise((d) => process.stdout.write(`KEPT ${JSON.stringify(out)}\n`, d)); app.exit(0);
}).catch((e) => { process.stdout.write(`KEPT ${JSON.stringify({ failed: e.stack })}\n`); app.exit(1); });

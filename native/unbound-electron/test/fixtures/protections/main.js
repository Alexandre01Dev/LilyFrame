// What a page's own words hold back: a file whose hash is not the one its element says, a redirect a fetch does not want, a script served as something
// else, a worker of another site. Electron 44's answers are in expected.json, recorded by running this file under it.
const { app, BrowserWindow } = require('electron'), http = require('node:http'), crypto = require('node:crypto');
process.on('uncaughtException', (e) => { process.stdout.write(`PROTECTIONS ${JSON.stringify({ failed: e.stack })}\n`); app.exit(1); });
app.on('window-all-closed', () => {});
const hash = (kind, text) => `${kind}-${crypto.createHash(kind).update(text).digest('base64')}`;
// (Its bytes are no ASCII, one has a mark at its beginning and one is no UTF-8: the hash is of the bytes that came, not of the text made of them.)
const SCRIPTS = { a: "ran('a');", b: "ran('b');", mark: '\ufeffran("mark é");', old: Buffer.from("ran('old \xe9'.length);", 'latin1'), mod: "ran('mod');export const x = 1;" };
const SHEETS = { s: '#p { margin-left: 11px }', t: '#p { margin-left: 22px }', ...Object.fromEntries(['o0', 'o1', 'o2', 'e0', 'e1', 'e2'].map((n) => [n, `#${n} { margin-left: 33px }`])) };
const serve = () => new Promise((done) => {
  const server = http.createServer((ask, answer) => {
    const u = new URL(ask.url, 'http://x'), p = u.searchParams, head = { 'cache-control': 'no-store' };
    if (p.has('cors')) head['access-control-allow-origin'] = '*';
    if (p.has('nosniff')) head['x-content-type-options'] = 'nosniff';
    const kind = p.get('as');
    if (u.pathname === '/to') { answer.writeHead(+(p.get('code') || 302), { ...head, location: p.get('to') }); return answer.end('on its way'); }
    // (In quirks mode, its sheets in its own markup: asked for before its window has the page, `early.cjs`.)
    if (u.pathname === '/old') { const other = `http://localhost:${ask.socket.localPort}`; answer.writeHead(200, { 'content-type': 'text/html' }); return answer.end(`<title>old</title><style>p { margin-left: 0 }</style>${['text/plain', 'text/css', 'image/png&nosniff'].map((as, i) => `<link rel=stylesheet href="/o${i}?as=${as}"><link rel=stylesheet href="${other}/e${i}?as=${as}">`).join('')}<script src="/a?as=text/plain"></script>${[0, 1, 2].map((i) => `<p id=o${i}>x<p id=e${i}>x`).join('')}`); }
    if (u.pathname === '/') { answer.writeHead(200, { 'content-type': 'text/html' }); return answer.end('<!doctype html><title>x</title><p id=p>x</p>'); }
    const name = u.pathname.slice(1), text = SCRIPTS[name] ?? SHEETS[name] ?? (name === 'worker' ? 'postMessage("runs " + self.origin)' : name === 'imports' ? `try { importScripts(${JSON.stringify(p.get('file'))}); postMessage("imported " + self.got); } catch (e) { postMessage(e.name); }` : name === 'got' ? 'self.got = 1; self.ran = () => {};' : 'text');
    const type = kind === 'none' ? null : kind ?? (name in SHEETS ? 'text/css' : 'text/javascript');
    answer.writeHead(200, { ...head, ...(type === null ? {} : { 'content-type': type }) });
    answer.end(text);
  }).listen(0, '127.0.0.1', () => done(server));
});
/** Run in the page: each case by its name, in turn. */
async function cases(OTHER, hashes) {
  const out = {}, said = [];
  globalThis.ran = (what) => said.push(what);
  const wait = (ms) => new Promise((d) => setTimeout(d, ms));
  const put = (tag, says) => new Promise((d) => { const e = document.createElement(tag); for (const [k, v] of Object.entries(says)) e.setAttribute(k, v); e.onload = () => d('load'); e.onerror = () => d('error'); document.head.append(e); });
  const script = async (says) => { said.length = 0; const how = await Promise.race([put('script', says), wait(3000).then(() => 'nothing')]); await wait(0); return [how, ...said].join(' '); };
  const sheet = async (says) => { const how = await Promise.race([put('link', { rel: 'stylesheet', ...says }), wait(3000).then(() => 'nothing')]); const at = getComputedStyle(document.getElementById('p')).marginLeft; document.head.querySelector('link')?.remove(); return how + ' ' + at; };
  const name = (e) => e.name ?? String(e);
  const ask = async (u, o) => { try { const r = await fetch(u, o); return [r.type, r.status, r.ok, r.redirected, r.url.replace(/^https?:\/\/[^/]+/, ''), await r.text(), [...r.headers].length > 0, r.body === null].join('|'); } catch (e) { return name(e); } };
  const h = hashes, last = h.a256.slice(0, -2) + (h.a256.at(-2) === 'A' ? 'B' : 'A') + '=';
  // ---- integrity: a script's
  const held = {
    right: h.a256, wrong: h.b256, 'right 384': h.a384, 'right 512': h.a512, 'a letter off': last,
    'the strongest wrong': `${h.a256} ${h.b384}`, 'the strongest right': `${h.b256} ${h.a384}`, 'one of two': `${h.b384} ${h.a384}`, 'none of two': `${h.b256} ${h.b256.replace('sha256-', 'sha256-A')}`,
    malformed: 'sha256-!!!', 'a word': 'nonsense', 'a kind it does not know': 'md5-AAAA', 'an old kind': 'sha1-AAAA', empty: '', spaces: '   ', 'a malformed one and a right one': `sha512-*** ${h.a256}`, 'a malformed one and a wrong one': `sha512-*** ${h.b256}`,
    'with an option': h.a256 + '?ct=application/javascript', 'wrong with an option': h.b256 + '?x', 'in capitals': h.a256.replace('sha', 'SHA'), 'for addresses': h.a256.replaceAll('+', '-').replaceAll('/', '_'), 'without its end': h.a256.replace(/=+$/, ''), 'in lines': `\n ${h.b256}\t\n${h.a256} `, 'nothing after its name': 'sha256-',
    'wrong in capitals': h.b256.replace('sha', 'SHA'), 'wrong for addresses': h.b256.replaceAll('+', '-').replaceAll('/', '_'), 'wrong without its end': h.b256.replace(/=+$/, ''), 'too short': 'sha256-AAAA', 'too short, and a right one': `sha512-AAAA ${h.a256}`, 'too many letters': h.b256.replace('=', 'AAA='), 'glued': h.a256 + ',' + h.b256, 'an option without a letter': h.b256 + '?', 'a space no space': h.a256 + '\u00a0' + h.b256,
  };
  for (const [k, integrity] of Object.entries(held)) out['a script, ' + k] = await script({ src: '/a', integrity });
  out['a script with a mark'] = await script({ src: '/mark', integrity: h.mark });
  out['a script that is no UTF-8'] = await script({ src: '/old', charset: 'windows-1252', integrity: h.old });
  out['a script had before, wrong'] = [await script({ src: '/b' }), await script({ src: '/b', integrity: h.a256 })].join(', ');
  out['a module, right'] = await script({ type: 'module', src: '/mod', integrity: h.mod });
  out['a module, wrong'] = await script({ type: 'module', src: '/mod?2', integrity: h.a256 });
  out['a script at a data: address, wrong'] = await script({ src: "data:text/javascript,ran('data')", integrity: h.a256 });
  const blob = URL.createObjectURL(new Blob(["ran('blob')"], { type: 'text/javascript' }));
  out['a script at a blob: address, wrong'] = await script({ src: blob, integrity: h.a256 });
  out['a script sent on, right'] = await script({ src: '/to?to=/a', integrity: h.a256 });
  // (Of another site: only one it lets be read has its hash looked at.)
  out['another site’s, right, without CORS'] = await script({ src: OTHER + '/a', integrity: h.a256 });
  out['another site’s, right, under CORS'] = await script({ src: OTHER + '/a?cors', integrity: h.a256, crossorigin: '' });
  out['another site’s, wrong, under CORS'] = await script({ src: OTHER + '/a?cors', integrity: h.b256, crossorigin: '' });
  out['another site’s, right, CORS refused'] = await script({ src: OTHER + '/a', integrity: h.a256, crossorigin: '' });
  out['another site’s, a word, without CORS'] = await script({ src: OTHER + '/a', integrity: 'nonsense' });
  out['another site’s, without a word'] = await script({ src: OTHER + '/a' });
  // ---- a sheet's
  out['a sheet, right'] = await sheet({ href: '/s', integrity: h.s256 });
  out['a sheet, wrong'] = await sheet({ href: '/t', integrity: h.s256 });
  out['a sheet, malformed'] = await sheet({ href: '/t?2', integrity: 'sha384-!' });
  out['another site’s sheet, without CORS'] = await sheet({ href: OTHER + '/s', integrity: h.s256 });
  out['another site’s sheet, under CORS'] = await sheet({ href: OTHER + '/s?cors', integrity: h.s256, crossorigin: '' });
  out['another site’s sheet, wrong, under CORS'] = await sheet({ href: OTHER + '/t?cors', integrity: h.s256, crossorigin: '' });
  // ---- a fetch's
  out['a fetch, right'] = await ask('/a', { integrity: h.a256 });
  out['a fetch, wrong'] = await ask('/a', { integrity: h.b256 });
  out['a fetch, the strongest wrong'] = await ask('/a', { integrity: `${h.a256} ${h.b512}` });
  out['a fetch, malformed'] = await ask('/a', { integrity: 'sha256-***' });
  out['a fetch of another site, right'] = await ask(OTHER + '/a?cors', { integrity: h.a256 });
  out['a fetch of another site, wrong'] = await ask(OTHER + '/a?cors', { integrity: h.b256 });
  out['a fetch of another site, without CORS'] = await ask(OTHER + '/a', { integrity: h.a256, mode: 'no-cors' });
  out['a request says it'] = [new Request('/a', { integrity: 'x y' }).integrity, new Request(new Request('/a', { integrity: 'x' })).integrity, new Request('/a').integrity].join('|');
  // ---- redirects
  const to = encodeURIComponent, other = to(OTHER + '/a?cors');
  for (const redirect of ['follow', 'error', 'manual']) {
    out[`redirect ${redirect}`] = await ask('/to?to=/a', { redirect });
    out[`redirect ${redirect}, none came`] = await ask('/a', { redirect });
    out[`redirect ${redirect}, a post, 307`] = await ask('/to?code=307&to=/a', { redirect, method: 'POST', body: 'x' });
    out[`redirect ${redirect}, to another site`] = await ask('/to?to=' + other, { redirect });
    out[`redirect ${redirect}, from another site`] = await ask(OTHER + '/to?cors&to=' + to('/a?cors'), { redirect });
    out[`redirect ${redirect}, from another site, refused`] = await ask(OTHER + '/to?to=' + to('/a?cors'), { redirect });
    out[`redirect ${redirect}, no-cors`] = await ask('/to?to=/a', { redirect, mode: 'no-cors' });
    out[`redirect ${redirect}, a status alone`] = await ask('/to?code=304', { redirect });
  }
  out['redirect, a word it does not know'] = await ask('/a', { redirect: 'maybe' });
  out['redirect, what a request says'] = [new Request('/a', { redirect: 'error' }).redirect, new Request('/a').redirect].join('|');
  // ---- what a script is served as
  const TYPES = ['none', '', 'text/javascript', 'application/javascript; charset=utf-8', 'application/x-javascript', 'text/ecmascript', 'text/plain', 'text/html', 'text/xml', 'application/json', 'application/octet-stream', 'text/css', 'image/png', 'image/svg+xml', 'IMAGE/GIF', 'audio/mpeg', 'video/mp4', 'text/csv', 'font/woff2', 'application/pdf', 'application/zip', 'application/wasm', 'multipart/form-data', 'nonsense', 'text', 'binary/octet-stream', 'application/x-sh'];
  let n = 0;
  for (const as of TYPES) for (const nosniff of ['', '&nosniff']) {
    const at = (path, more = '') => `${path}?as=${to(as)}${nosniff}${more}&n=${n++}`, key = `${as || 'an empty type'}${nosniff ? ', nosniff' : ''}`;
    const w = async (u, o) => { let worker; try { worker = new Worker(u, o); } catch (e) { return name(e); } const got = await Promise.race([new Promise((d) => { worker.onmessage = (e) => d(e.data.replace(location.origin, 'HERE')); worker.onerror = () => d('error'); }), wait(3000).then(() => 'nothing')]); worker.terminate(); return got; };
    out['as ' + key] = { script: await script({ src: at('/a') }), 'another site’s': await script({ src: at(OTHER + '/a') }), module: await script({ type: 'module', src: at('/mod') }), sheet: await sheet({ href: at('/s') }), worker: await w(at('/worker')), 'imported by a worker': await w('/imports?file=' + to(at('/got'))) };
  }
  // ---- a worker of another site: whether it runs, and where
  const worker = async (u, o) => { let w; try { w = new Worker(u, o); } catch (e) { return 'refused at once: ' + name(e); } const got = await Promise.race([new Promise((d) => { w.onmessage = (e) => d('runs, ' + e.data.replace(location.origin, 'HERE')); w.onerror = (e) => { e.preventDefault(); d(e.constructor.name); }; }), wait(3000).then(() => 'nothing')]); w.terminate(); return got; };
  out['a worker of this site'] = await worker('/worker');
  out['a worker of another site'] = await worker(OTHER + '/worker');
  out['a worker of another site, under CORS'] = await worker(OTHER + '/worker?cors');
  out['a module worker of another site, under CORS'] = await worker(OTHER + '/worker?cors', { type: 'module' });
  out['a worker sent on to another site'] = await worker('/to?to=' + to(OTHER + '/worker?cors'));
  out['a module worker sent on to another site'] = await worker('/to?to=' + to(OTHER + '/worker?cors'), { type: 'module' });
  out['a worker at a data: address'] = await worker('data:text/javascript,postMessage("runs " %2B self.origin)');
  out['a worker at a blob: address'] = await worker(URL.createObjectURL(new Blob(['postMessage("runs " + self.origin)'])));
  out['a worker at a file'] = await worker('file:///etc/hosts');
  out['a worker at no address'] = await worker('http://');
  return out;
}
app.whenReady().then(async () => {
  const server = await serve(), { port } = server.address();
  const hashes = { a256: hash('sha256', SCRIPTS.a), b256: hash('sha256', SCRIPTS.b), a384: hash('sha384', SCRIPTS.a), b384: hash('sha384', SCRIPTS.b), a512: hash('sha512', SCRIPTS.a), b512: hash('sha512', SCRIPTS.b), mark: hash('sha256', SCRIPTS.mark), old: hash('sha256', SCRIPTS.old), mod: hash('sha256', SCRIPTS.mod), s256: hash('sha256', SHEETS.s) };
  const win = new BrowserWindow({ show: false, webPreferences: { backgroundThrottling: false } });
  await win.loadURL(`http://127.0.0.1:${port}/`);
  const report = await win.webContents.executeJavaScript(`(${cases})('http://localhost:${port}', ${JSON.stringify(hashes)})`);
  await win.loadURL(`http://127.0.0.1:${port}/old`);
  report['a page in quirks mode, its sheets by their types'] = await win.webContents.executeJavaScript(`[document.compatMode, ...[...document.querySelectorAll('p')].map((p) => p.id + ' ' + getComputedStyle(p).marginLeft)].join(', ')`);
  await new Promise((d) => process.stdout.write(`PROTECTIONS ${JSON.stringify(report).replaceAll(`127.0.0.1:${port}`, 'HERE').replaceAll(`localhost:${port}`, 'THERE').replaceAll(`localhost%3A${port}`, 'THERE')}\n`, d));
  app.exit(0);
}).catch((e) => { process.stdout.write(`PROTECTIONS ${JSON.stringify({ failed: e.stack })}\n`); app.exit(1); });

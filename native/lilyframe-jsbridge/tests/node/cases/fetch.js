// run.sh env: NODE_EXTRA_CA_CERTS=../tls/build/ca.pem
// fetch, Request, Response, Headers and FormData, as Node's (undici's): against a local http server, and an https one
// whose CA the line above has run.sh give both runtimes (fetch takes no `ca`). Neither the boundary of a multipart body
// nor accept-encoding is printed: Node asks for gzip, deflate (and br, zstd over https), this runtime has no zlib.
const http = require('http');
const https = require('https');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const sum = (b) => crypto.createHash('sha256').update(b).digest('hex').slice(0, 16);
const big = Buffer.alloc(1 << 20);
for (let i = 0; i < big.length; i++) big[i] = (i * 13) & 255;
let port = 0;
const mask = (s) => String(s).split(String(port)).join('<port>').replace(/----formdata-undici-0\d{11}/g, '<boundary>');

const server = http.createServer((req, res) => {
  const u = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  const body = () => new Promise((resolve) => {
    const parts = [];
    req.on('data', (c) => parts.push(c));
    req.on('end', () => resolve(Buffer.concat(parts)));
  });
  const route = u.pathname.split('/')[1];
  if (route === 'headers') {
    const h = { ...req.headers };
    delete h['accept-encoding'];
    res.setHeader('Content-Type', 'application/json');
    res.end(mask(JSON.stringify({ method: req.method, url: req.url, headers: Object.fromEntries(Object.entries(h).sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))) })));
  } else if (route === 'echo') {
    body().then((b) => {
      res.setHeader('Content-Type', 'application/json');
      res.end(mask(JSON.stringify({ method: req.method, type: req.headers['content-type'], length: req.headers['content-length'], te: req.headers['transfer-encoding'], body: b.toString('latin1') })));
    }).catch((e) => res.destroy(e));
  } else if (route === 'chunked') {
    res.write('a,');
    res.write('b,');
    res.end('c');
  } else if (route === 'big') {
    res.writeHead(200, { 'Content-Length': big.length, 'Content-Type': 'application/octet-stream' });
    res.end(big);
  } else if (route === 'json') {
    res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
    res.end(JSON.stringify({ a: [1, 2], b: 'é' }));
  } else if (route === 'status') {
    const n = +u.pathname.split('/')[2];
    res.statusCode = n;
    res.end([204, 304].includes(n) ? undefined : `status ${n}`);
  } else if (route === 'cookies') {
    res.setHeader('Set-Cookie', ['a=1; Path=/', 'b=2']);
    res.setHeader('X-Multi', ['one', 'two']);
    res.end('ok');
  } else if (route === 'port') {
    res.end(String(req.socket.remotePort));
  } else if (route === 'redirect') {
    const n = +u.pathname.split('/')[2];
    body().then(() => {
      res.writeHead(n, { Location: u.searchParams.get('to') });
      res.end();
    }).catch((e) => res.destroy(e));
  } else if (route === 'loop') {
    res.writeHead(302, { Location: `/loop?n=${(+u.searchParams.get('n') || 0) + 1}` });
    res.end();
  } else if (route === 'slow') {
    res.writeHead(200, { 'Content-Type': 'text/plain' });
    res.write('part');
  } else if (route === 'hang') {
    // No answer: the client gives up.
  } else if (route === 'cut') {
    res.writeHead(200, { 'Content-Length': 100 });
    res.write('short', () => res.socket.destroy());
  } else if (route === 'auth') {
    res.end(JSON.stringify({ authorization: req.headers.authorization || null, cookie: req.headers.cookie || null, host: mask(req.headers.host) }));
  } else {
    res.end(`hello ${req.url}`);
  }
});

const show = (e) => {
  if (!e || typeof e !== 'object') return String(e);
  const cause = e.cause ? ` cause: ${e.cause.name || ''} ${e.cause.code || ''} ${e.cause.message ? e.cause.message.split('; ')[0].replace(/:\d+$/, ':<port>') : ''}` : '';
  return `${e.name}: ${mask(e.message)}${cause}`;
};
const attempt = async (what, f) => {
  try { console.log(what, '->', await f()); } catch (e) { console.log(what, 'threw', show(e)); }
};

server.listen(0, '127.0.0.1', async () => {
  port = server.address().port;
  const base = `http://127.0.0.1:${port}`;

  console.log('--- a GET, and what the server saw');
  {
    const r = await fetch(`${base}/headers?x=1`);
    console.log('status', r.status, r.ok, JSON.stringify(r.statusText), r.type, mask(r.url), r.redirected, r.bodyUsed, r.body instanceof ReadableStream);
    console.log('content-type', r.headers.get('content-type'), 'has date', r.headers.has('date'), 'connection', r.headers.get('connection'));
    console.log('seen', await r.text(), 'bodyUsed', r.bodyUsed);
    const own = await (await fetch(`${base}/headers`, { headers: { 'X-One': ' 1 ', 'User-Agent': 'mine', Accept: 'text/html' } })).json();
    console.log('own headers', JSON.stringify(own.headers));
    const viaRequest = await (await fetch(new Request(`${base}/headers`, { method: 'DELETE', headers: [['x-two', '2']] }))).json();
    console.log('a Request', viaRequest.method, viaRequest.headers['x-two']);
    const cached = await (await fetch(`${base}/headers`, { cache: 'no-store' })).json();
    console.log('no-store', cached.headers.pragma, cached.headers['cache-control']);
  }

  console.log('--- bodies sent');
  const echo = async (init) => JSON.stringify(await (await fetch(`${base}/echo`, { method: 'POST', ...init })).json());
  await attempt('string', () => echo({ body: 'hé' }));
  await attempt('URLSearchParams', () => echo({ body: new URLSearchParams({ a: '1', b: 'x y' }) }));
  await attempt('Blob', () => echo({ body: new Blob(['<b/>'], { type: 'image/svg+xml' }) }));
  await attempt('Uint8Array', () => echo({ body: new Uint8Array([104, 105]) }));
  await attempt('ArrayBuffer', () => echo({ body: new Uint8Array([33]).buffer }));
  await attempt('DataView', () => echo({ body: new DataView(new Uint8Array([65, 66, 67]).buffer, 1) }));
  await attempt('none, POST', () => echo({}));
  await attempt('none, PATCH', () => echo({ method: 'PATCH' }));
  await attempt('an own content-type', () => echo({ body: '{}', headers: { 'content-type': 'application/json' } }));
  const form = new FormData();
  form.append('a', '1');
  form.append('line\nbreak"', 'x\ny');
  form.append('file', new Blob(['file body'], { type: 'text/plain' }), 'notes.txt');
  form.append('untyped', new File(['raw'], 'raw.bin'));
  await attempt('FormData', () => echo({ body: form }));
  const stream = () => new ReadableStream({
    start(c) { c.enqueue(new TextEncoder().encode('stream ')); c.enqueue(new Uint8Array([111, 107])); c.close(); },
  });
  await attempt('ReadableStream', () => echo({ body: stream(), duplex: 'half' }));
  await attempt('ReadableStream without duplex', () => echo({ body: stream() }));
  await attempt('async iterable', () => echo({ body: (async function* () { yield new Uint8Array([49]); yield new Uint8Array([50]); })(), duplex: 'half' }));
  await attempt('GET with a body', () => echo({ method: 'GET', body: 'x' }));
  await attempt('a large body', async () => {
    const r = await (await fetch(`${base}/echo`, { method: 'PUT', body: big })).json();
    return `${r.length} ${sum(Buffer.from(r.body, 'latin1')) === sum(big)}`;
  });

  console.log('--- bodies received');
  {
    let r = await fetch(`${base}/chunked`);
    console.log('chunked', r.headers.get('transfer-encoding'), JSON.stringify(await r.text()));
    r = await fetch(`${base}/big`);
    const ab = await r.arrayBuffer();
    console.log('big', ab instanceof ArrayBuffer, ab.byteLength, sum(Buffer.from(ab)) === sum(big));
    r = await fetch(`${base}/big`);
    const reader = r.body.getReader();
    let total = 0;
    let chunks = 0;
    let allBytes = true;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      allBytes = allBytes && value instanceof Uint8Array;
      total += value.length;
      chunks++;
    }
    console.log('read by a reader', total, chunks > 1, allBytes, 'bodyUsed', r.bodyUsed);
    r = await fetch(`${base}/chunked`);
    let iterated = '';
    for await (const c of r.body) iterated += Buffer.from(c).toString();
    console.log('async iteration', iterated);
    r = await fetch(`${base}/json`);
    console.log('json', JSON.stringify(await r.json()));
    r = await fetch(`${base}/json`);
    const bytes = await r.bytes();
    console.log('bytes', bytes instanceof Uint8Array, bytes.length);
    r = await fetch(`${base}/json`);
    const blob = await r.blob();
    console.log('blob', blob instanceof Blob, blob.type, blob.size, await blob.text());
    r = await fetch(`${base}/chunked`);
    await r.text();
    await attempt('read twice', () => r.text());
    r = await fetch(`${base}/chunked`);
    const copy = r.clone();
    console.log('clone', await r.text(), await copy.text());
    r = await fetch(`${base}/status/204`);
    console.log('204', r.status, r.body, JSON.stringify(await r.text()));
    r = await fetch(`${base}/chunked`, { method: 'HEAD' });
    console.log('HEAD', r.status, r.body, r.headers.get('transfer-encoding'));
    r = await fetch(`${base}/status/404`);
    console.log('404', r.status, r.ok, r.statusText, await r.text());
    r = await fetch(`${base}/status/500`);
    console.log('500', r.status, r.ok, r.statusText);
    r = await fetch(`${base}/cookies`);
    console.log('set-cookie', JSON.stringify(r.headers.getSetCookie()), JSON.stringify(r.headers.get('set-cookie')), 'x-multi', JSON.stringify(r.headers.get('x-multi')));
    console.log('entries', JSON.stringify([...r.headers].filter(([k]) => k !== 'date')));
    await attempt('immutable headers', () => r.headers.set('x', 'y'));
    await r.text();
    r = await fetch(`${base}/cut`);
    await attempt('a body cut short', () => r.text());
  }

  console.log('--- a kept-alive connection');
  {
    // Undici may open a second connection while the first is being given back: fewer connections than requests.
    const ports = [];
    for (let i = 0; i < 6; i++) ports.push(await (await fetch(`${base}/port`)).text());
    console.log('connections kept alive', new Set(ports).size < ports.length);
  }

  console.log('--- redirects');
  {
    let r = await fetch(`${base}/redirect/302?to=/headers`);
    console.log('302', r.status, r.redirected, mask(r.url), JSON.parse(await r.text()).url);
    r = await fetch(`${base}/redirect/301?to=/echo`, { method: 'POST', body: 'gone' });
    console.log('301 POST', await r.text());
    r = await fetch(`${base}/redirect/303?to=/echo`, { method: 'PUT', body: 'gone' });
    console.log('303 PUT', await r.text());
    r = await fetch(`${base}/redirect/307?to=/echo`, { method: 'POST', body: 'kept' });
    console.log('307 POST', await r.text());
    r = await fetch(`${base}/redirect/308?to=${base}/echo`, { method: 'PUT', body: new Blob(['blob kept']) });
    console.log('308 PUT', await r.text());
    await attempt('307 with a stream', () => fetch(`${base}/redirect/307?to=/echo`, { method: 'POST', body: stream(), duplex: 'half' }));
    r = await fetch(`${base}/redirect/302?to=/headers`, { redirect: 'manual' });
    console.log('manual', r.status, r.type, r.redirected, r.headers.get('location'), mask(r.url));
    await attempt('error', () => fetch(`${base}/redirect/302?to=/headers`, { redirect: 'error' }));
    await attempt('a loop', () => fetch(`${base}/loop`));
    await attempt('to ftp', () => fetch(`${base}/redirect/302?to=ftp://127.0.0.1/`));
    r = await fetch(`${base}/redirect/302?to=${encodeURIComponent(`http://localhost:${port}/auth`)}`, { headers: { Authorization: 'Bearer t', Cookie: 'c=1' } });
    console.log('to another origin', await r.text());
    r = await fetch(`${base}/redirect/302?to=/auth`, { headers: { Authorization: 'Bearer t', Cookie: 'c=1' } });
    console.log('to the same origin', await r.text());
    r = await fetch(`${base}/redirect/302?to=/headers%23x`);
    console.log('a fragment kept', mask(r.url));
  }

  console.log('--- abort');
  {
    const ac = new AbortController();
    ac.abort();
    await attempt('aborted before', () => fetch(`${base}/headers`, { signal: ac.signal }));
    await attempt('an own reason', () => fetch(`${base}/headers`, { signal: AbortSignal.abort('why') }));
    const mid = new AbortController();
    const r = await fetch(`${base}/slow`, { signal: mid.signal });
    const reader = r.body.getReader();
    const first = await reader.read();
    console.log('first part', Buffer.from(first.value).toString());
    setTimeout(() => mid.abort(), 20);
    await attempt('aborted while reading', () => reader.read());
    await attempt('a timeout', () => fetch(`${base}/hang`, { signal: AbortSignal.timeout(50) }));
    const late = new AbortController();
    const done = await fetch(`${base}/chunked`, { signal: late.signal });
    const text = await done.text();
    late.abort();
    console.log('aborted after the end', text);
  }

  console.log('--- failures');
  {
    const closed = http.createServer();
    await new Promise((r) => closed.listen(0, '127.0.0.1', r));
    const dead = closed.address().port;
    await new Promise((r) => closed.close(r));
    await attempt('refused', () => fetch(`http://127.0.0.1:${dead}/`));
    await attempt('not a URL', () => fetch('nope'));
    await attempt('relative', () => fetch('/headers'));
    await attempt('ftp', () => fetch('ftp://127.0.0.1/'));
    await attempt('file', () => fetch('file:///etc/hosts'));
    await attempt('about', () => fetch('about:blank'));
    await attempt('blob', () => fetch('blob:nope'));
    await attempt('credentials', () => fetch(`http://u:p@127.0.0.1:${port}/`));
    await attempt('CONNECT', () => fetch(base, { method: 'CONNECT' }));
    await attempt('a bad method', () => fetch(base, { method: 'BAD METHOD' }));
    await attempt('a bad header', () => fetch(base, { headers: { 'bad name': '1' } }));
    await attempt('a bad header value', () => fetch(base, { headers: { x: 'a\nb' } }));
    await attempt('no-cors PUT', () => fetch(base, { method: 'PUT', mode: 'no-cors' }));
  }

  console.log('--- data: URLs');
  {
    for (const u of ['data:,hello%20world', 'data:text/plain;base64,aMOp', 'data:application/json;charset=utf-8,%7B%22a%22%3A1%7D', 'data:;base64,AAEC']) {
      const r = await fetch(u);
      console.log(u, r.status, JSON.stringify(r.statusText), r.headers.get('content-type'), JSON.stringify(Buffer.from(await r.arrayBuffer()).toString('latin1')), r.url === u);
    }
    await attempt('a POST', () => fetch('data:,x', { method: 'POST', body: 'y' }).then((r) => r.status));
    await attempt('not data', () => fetch('data:nocomma'));
  }

  console.log('--- https, trusted through NODE_EXTRA_CA_CERTS');
  {
    const dir = path.join(__dirname, '..', 'tls', 'build');
    const read = (n) => fs.readFileSync(path.join(dir, n));
    const secure = https.createServer({ key: read('localhost-key.pem'), cert: read('localhost.pem') }, (req, res) => {
      if (req.url === '/port') res.end(String(req.socket.remotePort));
      else res.end(`secure ${req.method} ${req.url} ${req.socket.encrypted}`);
    });
    await new Promise((r) => secure.listen(0, '127.0.0.1', r));
    const sp = secure.address().port;
    let r = await fetch(`https://localhost:${sp}/x?y=1`);
    console.log('https', r.status, await r.text(), r.url.replace(String(sp), '<port>'));
    r = await fetch(`https://127.0.0.1:${sp}/ip`, { method: 'POST', body: 'b' });
    console.log('by IP', await r.text());
    const ports = [];
    for (let i = 0; i < 6; i++) ports.push(await (await fetch(`https://localhost:${sp}/port`)).text());
    console.log('kept alive', new Set(ports).size < ports.length);
    const self = https.createServer({ key: read('self-key.pem'), cert: read('self.pem') }, (q, s) => s.end('self'));
    await new Promise((res) => self.listen(0, '127.0.0.1', res));
    await attempt('self-signed', () => fetch(`https://localhost:${self.address().port}/`));
    const other = https.createServer({ key: read('other-key.pem'), cert: read('other.pem') }, (q, s) => s.end('other'));
    await new Promise((res) => other.listen(0, '127.0.0.1', res));
    await attempt('another name', () => fetch(`https://localhost:${other.address().port}/`));
    self.close();
    other.close();
    secure.close();
  }

  console.log('--- Headers');
  {
    const h = new Headers({ B: '2', a: ' 1\t' });
    h.append('a', '3');
    h.append('Set-Cookie', 'x=1');
    h.append('set-cookie', 'y=2');
    console.log(JSON.stringify([...h]), h.get('A'), h.has('b'), JSON.stringify(h.getSetCookie()));
    h.delete('b');
    h.set('c', 'four');
    console.log(JSON.stringify([...h.keys()]), JSON.stringify([...h.values()]), String(h), Object.prototype.toString.call(h));
    const seen = [];
    h.forEach((v, k, self) => seen.push(`${k}=${v}:${self === h}`));
    console.log('forEach', seen.join(' '));
    console.log('from Headers', JSON.stringify([...new Headers(h)]), 'from pairs', JSON.stringify([...new Headers([['k', 'v']])]));
    for (const bad of [() => new Headers([['a']]), () => new Headers({ 'a b': 'c' }), () => h.get('é'), () => h.append('x', 'a\0b'), () => new Headers(5)]) {
      try { bad(); console.log('accepted'); } catch (e) { console.log(e.name, e.message); }
    }
  }

  console.log('--- Request and Response');
  {
    const q = new Request(`${base}/a/../b?c#d`, { method: 'post', body: 'payload', headers: { 'X-A': '1' } });
    console.log(mask(q.url), q.method, q.headers.get('x-a'), q.headers.get('content-type'), q.redirect, q.mode, q.credentials, q.cache, q.destination, JSON.stringify(q.referrer), q.duplex, q.signal instanceof AbortSignal, q.bodyUsed, q.keepalive);
    // Not 'patch': Node warns about it on stderr.
    console.log('methods', new Request(base, { method: 'propfind' }).method, new Request(base, { method: 'get' }).method, new Request(base, { method: 'Options' }).method);
    const q2 = q.clone();
    console.log('text', await q.text(), await q2.text(), q.bodyUsed);
    await attempt('init from a used one', () => new Request(q2.url, q2).method);
    await attempt('a used body', () => new Request(q, { method: 'POST' }).method);
    await attempt('a used body, another body', () => new Request(q, { method: 'POST', body: 'new' }).text());
    console.log('Request of a Request', mask(new Request(new Request(base, { method: 'PUT' })).method));
    const p = new Response('body', { status: 201, statusText: 'Made', headers: { 'X-B': '2' } });
    console.log(p.status, p.statusText, p.ok, p.type, JSON.stringify(p.url), p.redirected, p.headers.get('x-b'), p.headers.get('content-type'), await p.text());
    const j = Response.json({ a: 1 }, { status: 202 });
    console.log('json', j.status, j.headers.get('content-type'), await j.text());
    const e = Response.error();
    console.log('error', e.type, e.status, e.ok, JSON.stringify(e.statusText), e.body);
    const rd = Response.redirect('http://example.com/x', 301);
    console.log('redirect', rd.status, rd.headers.get('location'), rd.body);
    console.log('of a stream', await new Response(stream()).text(), 'of a Blob', await new Response(new Blob(['blob'], { type: 'a/b' })).blob().then((b) => `${b.type} ${b.size}`));
    console.log('of a form', (await new Response(new URLSearchParams('a=1&b=2')).formData()).get('b'));
    const multipart = await new Response(form).formData();
    console.log('multipart back', JSON.stringify([...multipart].map(([k, v]) => [k, typeof v === 'string' ? v : `${v.constructor.name} ${v.name} ${v.type} ${v.size}`])));
    console.log('null body', await new Response(null).text(), new Response().body, new Response('').body instanceof ReadableStream);
    for (const bad of [() => new Response('x', { status: 204 }), () => new Response(null, { status: 99 }), () => Response.redirect('https://a/', 200), () => new Response(null, { statusText: 'a\nb' }), () => Response.redirect('/rel')]) {
      try { bad(); console.log('accepted'); } catch (x) { console.log(x.name, x.message); }
    }
  }

  console.log('--- FormData');
  {
    const f = new FormData();
    f.append('a', '1');
    f.append('a', 2);
    f.set('b', new Blob(['x']), 'b.txt');
    console.log(f.getAll('a'), f.get('b') instanceof File, f.get('b').name, f.has('c'), JSON.stringify([...f.keys()]));
    f.delete('a');
    console.log(JSON.stringify([...f.keys()]), f.get('a'), String(f));
  }

  server.close(() => console.log('closed'));
});

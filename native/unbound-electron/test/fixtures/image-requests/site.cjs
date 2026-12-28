'use strict';
// Images of another origin, a page a case: what the pictures' server is asked, and what the page learns of it. Each case has two servers of
// its own (the page's on localhost, the pictures' on 127.0.0.1: two origins and two sites), so that no cache joins two cases.
// main.cjs loads the pages in an app's window; chromium.mjs in the browser whose answers chromium.txt has.
const http = require('node:http');
const zlib = require('node:zlib');

const part = (kind, data) => {
  const [length, sum, body] = [Buffer.alloc(4), Buffer.alloc(4), Buffer.concat([Buffer.from(kind), data])];
  length.writeUInt32BE(data.length);
  sum.writeUInt32BE(zlib.crc32(body));
  return Buffer.concat([length, body, sum]);
};
/** A grey PNG of `w` by `h` pixels: its size at byte 16, its pixels' part at byte 33. */
function png(w, h) {
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w);
  head.writeUInt32BE(h, 4);
  head.set([8, 2], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part('IHDR', head), part('IDAT', zlib.deflateSync(Buffer.alloc((w * 3 + 1) * h, 90))), part('IEND', Buffer.alloc(0))]);
}
const GIF = Buffer.from('R0lGODlhAwACAIAAAFpaWv///ywAAAAAAwACAAACAoRRADs=', 'base64');

// What the pictures' server answers `/<kind>-<w>x<h>[-<ms>].png` with, by its kind.
const KINDS = {
  plain: {},
  fresh: { headers: { 'Cache-Control': 'max-age=600' } },
  nostore: { headers: { 'Cache-Control': 'no-store' } },
  allowed: { headers: { 'Access-Control-Allow-Origin': '*' } },
  gone: { status: 404, headers: { 'Content-Type': 'text/plain' }, body: Buffer.from('no') },
  gonepicture: { status: 404 },
  notone: { body: Buffer.from('this is no picture') },
  cutearly: { cut: 40 },
  cutlate: { cut: 45 },
  cutgif: { body: GIF.subarray(0, 13), headers: { 'Content-Type': 'image/gif' } },
  halfgif: { body: GIF.subarray(0, 25), headers: { 'Content-Type': 'image/gif' } },
};

const img = (id, src, more = '') => `<img id=${id} src="${src}" ${more}>`;
const after = (ms, script) => `<script>setTimeout(()=>{${script}},${ms})</script>`;
const made = (id, src, more = '') => `const i=watch(new Image(),'${id}');${more}i.src='${src}';`;
/** The cases' markup, `C` the pictures' origin. */
const CASES = {
  plain: (C) => img('a', `${C}/plain-3x2.png`),
  'no extension': (C) => img('a', `${C}/plain-3x2`),
  'not to be stored': (C) => img('a', `${C}/nostore-3x2.png`),
  "a style's background": (C) => `<style>div{width:9px;height:9px;background:url(${C}/plain-3x2.png)}</style><div></div>`,
  'a background and an img': (C) => `<style>div{width:9px;height:9px;background:url(${C}/plain-3x2.png)}</style><div></div>${img('a', `${C}/plain-3x2.png`)}`,
  'a background a script sets': (C) => `<div id=d style="width:9px;height:9px"></div><script>d.style.backgroundImage='url(${C}/plain-3x2.png)'</script>`,
  "an svg's image": (C) => `<svg width=9 height=9><image href="${C}/plain-3x2.png" width=9 height=9 /></svg>`,
  'new Image, put nowhere': (C) => `<script>{${made('a', `${C}/plain-3x2.png`)}}</script>`,
  'new Image, put in the page': (C) => `<script>{${made('a', `${C}/plain-3x2.png`)}document.body.append(i)}</script>`,
  'new Image, put in it later': (C) => `<script>{${made('a', `${C}/plain-3x2.png`)}setTimeout(()=>document.body.append(i),300)}</script>`,
  'sent on to another origin': (C) => img('a', `${C}/to?${encodeURIComponent(`${C}/plain-3x2.png`)}`),
  "sent on to the page's": (C, own) => img('a', `${C}/to?${encodeURIComponent(`${own}/own-3x2.png`)}`),
  "the page's, sent on": (C) => img('a', `/to?${encodeURIComponent(`${C}/plain-3x2.png`)}`),
  "the page's, sent on and back": (C, own) => img('a', `/to?${encodeURIComponent(`${C}/to?${encodeURIComponent(`${own}/own-3x2.png`)}`)}`),
  'three origins on the way': (C, own) => img('a', `${C}/to?${encodeURIComponent(`${own}/to?${encodeURIComponent(`${C}/plain-3x2.png`)}`)}`),
  "the page's own": () => img('a', '/own-3x2.png'),
  "the page's own, under CORS": () => img('a', '/own-3x2.png', 'crossorigin'),
  "the page's own, a 404 that is a picture": () => img('a', '/gonepicture-3x2.png'),
  missing: (C) => img('a', `${C}/gone-1x1.png`),
  'a 404 that is a picture': (C) => img('a', `${C}/gonepicture-3x2.png`),
  'no picture': (C) => img('a', `${C}/notone-1x1.png`),
  'cut before its pixels': (C) => img('a', `${C}/cutearly-3x2.png`),
  'cut in its pixels': (C) => img('a', `${C}/cutlate-3x2.png`),
  'a gif cut before its picture': (C) => img('a', `${C}/cutgif-3x2.gif`),
  'a gif cut in it': (C) => img('a', `${C}/halfgif-3x2.gif`),
  'no server': () => img('a', 'http://127.0.0.1:9/plain-3x2.png'),
  srcset: (C) => img('a', `${C}/plain-1x1.png`, `srcset="${C}/plain-3x2.png 1x, ${C}/plain-9x6.png 9x"`),
  "a picture's source": (C) => `<picture><source srcset="${C}/plain-6x4.png">${img('a', `${C}/plain-3x2.png`)}</picture>`,
  'two imgs': (C) => img('a', `${C}/plain-3x2.png`) + img('b', `${C}/plain-3x2.png`),
  'two, not to be stored': (C) => img('a', `${C}/nostore-3x2.png`) + img('b', `${C}/nostore-3x2.png`),
  'a second one later': (C) => img('a', `${C}/plain-3x2.png`) + after(500, made('b', `${C}/plain-3x2.png`)),
  'a second one later, not to be stored': (C) => img('a', `${C}/nostore-3x2.png`) + after(500, made('b', `${C}/nostore-3x2.png`)),
  'its address again, not to be stored': (C) => img('a', `${C}/nostore-3x2.png`) + after(500, 'a.src=a.src'),
  'another address and back, not to be stored': (C) => img('a', `${C}/nostore-3x2.png`) + after(300, `a.src='${C}/plain-6x4.png'`) + after(600, `a.src='${C}/nostore-3x2.png'`),
  'under CORS, let through': (C) => img('a', `${C}/allowed-3x2.png`, 'crossorigin'),
  'under CORS, refused': (C) => img('a', `${C}/plain-3x2.png`, 'crossorigin'),
  'under CORS, with cookies': (C) => img('a', `${C}/allowed-3x2.png`, 'crossorigin=use-credentials'),
  'without and under CORS': (C) => img('a', `${C}/allowed-3x2.png`) + img('b', `${C}/allowed-3x2.png`, 'crossorigin'),
  'under CORS, then without': (C) => img('a', `${C}/allowed-3x2.png`, 'crossorigin') + after(500, made('b', `${C}/allowed-3x2.png`)),
  'without, then under CORS': (C) => img('a', `${C}/allowed-3x2.png`) + after(500, made('b', `${C}/allowed-3x2.png`, "i.crossOrigin='';")),
  'without and refused': (C) => img('a', `${C}/plain-3x2.png`) + img('b', `${C}/plain-3x2.png`, 'crossorigin'),
  'crossorigin after src': (C) => `<script>{const i=watch(new Image(),'a');i.src='${C}/allowed-3x2.png';i.crossOrigin='';document.body.append(i)}</script>`,
  'crossorigin given later': (C) => img('a', `${C}/allowed-3x2.png`) + after(500, "a.crossOrigin=''"),
  'crossorigin taken later': (C) => img('a', `${C}/allowed-3x2.png`, 'crossorigin') + after(500, "a.removeAttribute('crossorigin')"),
  'another address on its way': (C) => img('a', `${C}/plain-3x2-500.png`) + after(100, `a.src='${C}/plain-6x4.png'`),
  'another address on its way, and back': (C) => img('a', `${C}/plain-3x2-300.png`) + after(60, `a.src='${C}/plain-6x4-300.png'`) + after(120, `a.src='${C}/plain-3x2-300.png'`),
  'taken out on its way': (C) => img('a', `${C}/plain-3x2-300.png`) + after(60, 'a.remove()'),
  'decode()': (C) => `${img('a', `${C}/plain-3x2.png`)}<script>a.decode().then(()=>note('a','decoded'),(e)=>note('a','refused '+e.name))</script>`,
  'written with a space': (C) => img('a', `${C}/plain-3x2.png?a b`),
  'written with dots': (C) => img('a', `${C}/x/../plain-3x2.png`),
  'written with a fragment, and without': (C) => img('a', `${C}/plain-3x2.png#there`) + img('b', `${C}/plain-3x2.png`),
  'written with another case': (C) => img('a', `${C.replace('http:', 'HTTP:')}/plain-3x2.png`),
  'written without its scheme': (C) => img('a', `${C.slice(5)}/plain-3x2.png`),
  "named as a style sheet, then an img's": (C) => `<link rel=stylesheet media=print href="${C}/plain-3x2.png">` + after(300, made('a', `${C}/plain-3x2.png`)),
  'in an iframe with scripts': (C) => ({ page: '<iframe src="/inside"></iframe>', inside: img('a', `${C}/plain-3x2.png`) }),
};

// In the page: that its scripts run (a picture's delay is counted from there), each img's events in their order, then its state once all is over, and whether a canvas it is drawn into may be read.
const WATCH = `fetch('/runs');const notes={},note=(n,t)=>(notes[n]??=[]).push(t),seen=(i)=>i.naturalWidth+'x'+i.naturalHeight+(i.complete?'':' not complete'),had=new Set();
function watch(i,n){i.id=n;had.add(i);i.addEventListener('load',()=>note(n,'load '+seen(i)));i.addEventListener('error',()=>note(n,'error '+seen(i)));return i}
for(const k of ['load','error'])document.addEventListener(k,(e)=>{const i=e.target;if(i.localName==='img'&&!had.has(i))note(i.id,k+' '+seen(i))},true);
addEventListener('load',()=>setTimeout(()=>{if(document.querySelector('iframe'))return;for(const i of new Set([...had,...document.images])){let c;try{const v=document.createElement('canvas');v.width=v.height=9;const x=v.getContext('2d');x.drawImage(i,0,0);x.getImageData(0,0,1,1);c='read'}catch(e){c=e.name}note(i.id,'at the end '+seen(i)+', canvas '+c)}
fetch('/said',{method:'POST',body:JSON.stringify(notes)})},1100));`;

const listen = (server, host) => new Promise((resolve) => server.listen(0, host, () => resolve(`http://${host === '127.0.0.1' ? host : 'localhost'}:${server.address().port}`)));

/** The servers of the case `name`: { url (its page's), row(): its line of chromium.txt, once the page has said it all }. */
async function serve(name) {
  const hits = [];
  let own = '';
  let other = '';
  let said;
  const page = new Promise((resolve) => (said = resolve));
  // (Counted from the page's first script: a window that is still starting asks for the picture long before it runs one, and what
  // a script does to an img while its picture is on its way would be done after.)
  let runs;
  const running = Promise.race([new Promise((resolve) => (runs = resolve)), new Promise((resolve) => setTimeout(resolve, 5000).unref())]);
  const answer = (req, res, kind, w, h, ms) => {
    const k = KINDS[kind] || KINDS.gone;
    const send = () => {
      const body = k.body || png(+w, +h);
      res.writeHead(k.status || 200, { 'Content-Type': 'image/png', ...(k.headers || {}) });
      res.end(k.cut ? body.subarray(0, k.cut) : body);
    };
    if (ms) running.then(() => setTimeout(send, +ms));
    else send();
  };
  const names = (url) => url.replaceAll(own, 'OWN').replaceAll(other, 'OTHER');
  const ask = (req, res) => {
    const from = req.socket.localAddress && req.headers.host === other.slice(7) ? 'OTHER' : 'OWN';
    const h = req.headers;
    const accepts = { 'image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8': 'pictures', 'image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8': 'pictures' }[h.accept] || h.accept;
    const at = req.url.startsWith('/to?') ? '/to' : req.url;
    hits.push(`${from}${at} [${h['sec-fetch-dest']} ${h['sec-fetch-mode']} ${h['sec-fetch-site']}, accepts ${accepts}, from ${names(h.referer || 'nobody')}${h.origin ? `, origin ${names(h.origin)}` : ''}]`);
    if (req.url.startsWith('/to?')) {
      res.writeHead(302, { Location: decodeURIComponent(req.url.slice(4)) });
      return res.end();
    }
    const [, kind, w, hh, ms] = /^\/(\w+)-(\d+)x(\d+)(?:-(\d+))?/.exec(req.url) || [0, 'gone', 1, 1];
    return answer(req, res, kind === 'own' ? 'plain' : kind, w, hh, ms);
  };
  const html = (body) => `<!doctype html><meta charset=utf-8><link rel=icon href="data:,"><script>${WATCH}</script><body>${body}`;
  const pages = http.createServer((req, res) => {
    if (req.url === '/runs') return (runs(), res.end());
    if (req.url === '/said') {
      let body = '';
      req.on('data', (d) => (body += d));
      req.on('end', () => (res.end('ok'), said(JSON.parse(body))));
      return;
    }
    if (req.url !== '/' && req.url !== '/inside') return ask(req, res);
    const markup = CASES[name](other, own);
    res.writeHead(200, { 'Content-Type': 'text/html' });
    res.end(html(req.url === '/inside' ? markup.inside : markup.page || markup));
  });
  const pictures = http.createServer(ask);
  other = await listen(pictures, '127.0.0.1');
  own = await listen(pages, 'localhost');
  const row = async (most = 20000) => {
    const notes = await Promise.race([page, new Promise((resolve) => setTimeout(resolve, most, null))]);
    for (const server of [pages, pictures]) (server.closeAllConnections(), server.close());
    const events = notes ? Object.keys(notes).sort().map((id) => `${id}: ${notes[id].join(', ')}`).join('; ') : 'nothing said';
    return `${name} | ${hits.length}: ${hits.join(' ')} | ${events}`;
  };
  return { url: `${own}/`, row };
}

module.exports = { CASES, serve };

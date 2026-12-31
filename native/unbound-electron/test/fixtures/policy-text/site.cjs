'use strict';
// A page whose text runs scripts of every kind, under one Content-Security-Policy after another, given by its answer's header
// or by a `<meta>` of its head: which of them ran. And one that asks for a file of each kind, for what the console says of
// each that is refused. Only servers of this machine. chromium.json: what chromium.mjs recorded.
const { createHash } = require('node:crypto');
const { onLoopbacks } = require('../loopbacks.cjs');

const ran = (name) => `(self.ran = self.ran || []).push('${name}')`;
const hash = (text) => `'sha256-${createHash('sha256').update(text).digest('base64')}'`;
/** What a script that runs tries of the text it makes: each way named after it. */
const evals = (by) => `
  try { eval(${JSON.stringify(ran(`${by}: eval`))}) } catch (e) { ${ran(`${by}: eval `).slice(0, -1)} + e.name) }
  try { new Function(${JSON.stringify(ran(`${by}: Function`))})() } catch (e) { ${ran(`${by}: Function `).slice(0, -1)} + e.name) }
  try { setTimeout(${JSON.stringify(ran(`${by}: setTimeout`))}, 0) } catch (e) { ${ran(`${by}: setTimeout `).slice(0, -1)} + e.name) }
  try { new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0])); ${ran(`${by}: wasm`)} } catch (e) { ${ran(`${by}: wasm `).slice(0, -1)} + e.name) }`;
/** What it puts in the page: a script with a text, one with a file. */
const makes = (by) => `
  { const s = document.createElement('script'); s.textContent = ${JSON.stringify(ran(`${by}: makes a text`))}; document.head.append(s); }
  { const s = document.createElement('script'); s.src = '/js/made-by-${by}.js'; document.head.append(s); }`;

const HASHED = ran('hashed'), ATTRIBUTE = ran('attribute, hashed'), URL_HASHED = ran('javascript:, hashed');
const POLICIES = {
  'nothing said of it': "img-src *",
  none: "script-src 'none'",
  self: "script-src 'self'",
  inline: "script-src 'unsafe-inline'",
  'self, inline': "script-src 'self' 'unsafe-inline'",
  'self, eval': "script-src 'self' 'unsafe-eval'",
  'self, wasm': "script-src 'self' 'wasm-unsafe-eval'",
  nonce: "script-src 'nonce-good'",
  'nonce, inline': "script-src 'nonce-good' 'unsafe-inline'",
  'nonce, eval': "script-src 'nonce-good' 'unsafe-eval'",
  'nonce, strict-dynamic': "script-src 'nonce-good' 'strict-dynamic' 'self'",
  hash: `script-src ${hash(HASHED)}`,
  'hash, inline': `script-src ${hash(HASHED)} 'unsafe-inline'`,
  'hashes of attributes': `script-src ${hash(ATTRIBUTE)} ${hash(URL_HASHED)}`,
  'hashes of attributes, unsafe-hashes': `script-src ${hash(ATTRIBUTE)} ${hash(URL_HASHED)} 'unsafe-hashes'`,
  'default-src': "default-src 'self'",
  'default-src, another script-src': "default-src 'self' 'unsafe-inline'; script-src 'self'",
  'elements and attributes': "script-src-elem 'self'; script-src-attr 'unsafe-inline'",
  'elements over scripts': "script-src 'self'; script-src-elem 'unsafe-inline'",
  'two policies': "script-src 'self' 'unsafe-inline', script-src 'self' 'nonce-good'",
  'only told': null,
};

const page = (meta) => `<!doctype html><html><head><title>page</title>${meta === null ? '' : `<script>${ran('before the meta')}</script><meta http-equiv="Content-Security-Policy" content="${meta}">`}
<script>${ran('text')}</script><script nonce="good">${ran('nonce')};${evals('nonce')}${makes('nonce')}</script><script nonce="bad">${ran('another nonce')}</script>
<script>${HASHED}</script><script type="module">${ran('module')}</script><script type="module" nonce="good">${ran('module, nonce')}</script>
<script src="/js/own.js"></script><script src="/js/own-nonce.js" nonce="good"></script></head><body>
<button id="a" onclick="${ran('attribute')}">a</button><button id="b" onclick="${ATTRIBUTE}">b</button>
<a id="c" href="javascript:void ${ran('javascript:')}">c</a><a id="d" href="javascript:${URL_HASHED}">d</a>
<iframe srcdoc="<script>(parent.ran = parent.ran || []).push('srcdoc')</script><script nonce=good>(parent.ran = parent.ran || []).push('srcdoc, nonce')</script>"></iframe></body></html>`;
/** Run in the page once it is loaded: the elements whose words are scripts pressed. */
const PRESS = "for (const id of ['a', 'b', 'c', 'd']) document.getElementById(id).click();";

const KINDS = { image: "new Image().src = 'AT/img/1'", script: "document.head.append(Object.assign(document.createElement('script'), { src: 'AT/js/1' }))",
  sheet: "document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: 'AT/css/1' }))",
  font: "new FontFace('f', 'url(AT/font/1)').load().catch(() => {})", film: "document.body.append(Object.assign(document.createElement('video'), { src: 'AT/film/1' }))",
  fetch: "fetch('AT/json/1').catch(() => {})", frame: "document.body.append(Object.assign(document.createElement('iframe'), { src: 'AT/page/1' }))",
  worker: "try { new Worker('/js/worker.js') } catch {}", 'sent on': "new Image().src = '/to/img/1'" };
const REFUSING = { 'by its own directive': "script-src 'unsafe-inline'; style-src 'none'; img-src 'self'; font-src 'none'; media-src 'none'; connect-src 'none'; frame-src 'none'; worker-src 'none'",
  'by default-src': "default-src 'unsafe-inline' 'self'" };

/** A page whose policy lets its pictures come from 'self' alone, and iframes of every origin in it, each asking for a picture
 *  of the page's own site and for one of another: whom 'self' is. */
const selves = (other) => {
  const asks = (name) => `<img src='/img/${name}'><img src='${other}/img/${name}-other'>`;
  return `<!doctype html><title>page</title><body>${asks('page')}<iframe src="/inner/framed"></iframe><iframe sandbox="allow-scripts" src="/inner/sandboxed"></iframe>
    <iframe srcdoc="${asks('srcdoc')}"></iframe><iframe sandbox="allow-scripts" srcdoc="${asks('sandboxed-srcdoc')}"></iframe>
    <iframe src="data:text/html,${encodeURIComponent(asks('data').replaceAll("'/img", "'AT/img"))}"></iframe>`;
};

async function site() {
  let port;
  const asked = new Set();
  const other = () => `http://localhost:${port}`;
  port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, 'http://x'), [, kind, name] = url.pathname.split('/');
    const head = { 'cache-control': 'no-store', 'access-control-allow-origin': '*' };
    if (kind === 'text') {
      const policy = POLICIES[url.searchParams.get('c')], by = url.searchParams.get('by');
      const headers = policy === null ? { 'content-security-policy-report-only': "script-src 'none'" } : by === 'header' ? { 'content-security-policy': policy } : {};
      return void res.writeHead(200, { ...head, 'content-type': 'text/html', ...headers }).end(page(by === 'meta' ? policy : null));
    }
    if (kind === 'asks') {
      const [as, what] = [url.searchParams.get('c'), url.searchParams.get('kind')];
      return void res.writeHead(200, { ...head, 'content-type': 'text/html', 'content-security-policy': REFUSING[as] }).end(`<!doctype html><title>page</title><body><script>${KINDS[what].replace('AT', other())}</script>`);
    }
    if (kind === 'selves' || kind === 'inner') {
      const text = kind === 'selves' ? selves(other()).replaceAll('AT', `http://127.0.0.1:${port}`) : `<img src='/img/${name}'><img src='${other()}/img/${name}-other'>`;
      return void res.writeHead(200, { ...head, 'content-type': 'text/html', 'content-security-policy': "img-src 'self'" }).end(text);
    }
    if (kind === 'img') asked.add(name);
    if (kind === 'to') return void res.writeHead(302, { ...head, location: `${other()}/img/1` }).end();
    if (kind === 'js') return void res.writeHead(200, { ...head, 'content-type': 'text/javascript' }).end(name === 'own.js' ? `${ran('own')};${evals('own')}${makes('own')}` : ran(name.replace('.js', '')));
    res.writeHead(200, { ...head, 'content-type': 'text/plain' }).end('x');
  });
  const at = `http://127.0.0.1:${port}`;
  const cases = Object.keys(POLICIES).flatMap((c) => (POLICIES[c] === null ? ['header'] : ['header', 'meta']).map((by) => ({ name: `${c} (${by})`, url: `${at}/text?by=${by}&c=${encodeURIComponent(c)}` })));
  const asks = Object.keys(REFUSING).flatMap((c) => Object.keys(KINDS).map((kind) => ({ name: `${kind}, ${c}`, url: `${at}/asks?c=${encodeURIComponent(c)}&kind=${encodeURIComponent(kind)}` })));
  /** A line of the console as the fixture keeps it: no port of this run's. */
  const plain = (line) => line.replaceAll(`localhost:${port}`, 'other.test').replaceAll(`127.0.0.1:${port}`, 'page.test');
  return { cases, asks, plain, asked, selves: `${at}/selves` };
}

module.exports = { site, PRESS, REFUSING };

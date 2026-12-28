'use strict';
// What a page's request says it is for (`Sec-Fetch-Dest`, its mode, what it accepts): what asked for it, never the end of its address. Each case
// is a page that asks in one way, by addresses that end with nothing, with the ending of their kind, and with another kind's.
const http = require('node:http');

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><g id="g"><rect width="9" height="9"/></g></svg>';
// What `/<kind>…` answers with, whatever its address ends with.
const KINDS = {
  sheet: ['text/css', 'p{color:red}'],
  imports: ['text/css', (at) => `@import url("/sheet-imported${at}");p{color:red}`],
  files: ['text/css', (at) => `p{background:url("/image-of-a-sheet${at}")}@font-face{font-family:of-a-sheet;src:url("/font-of-a-sheet${at}")}p{font-family:of-a-sheet}`],
  script: ['text/javascript', '1'],
  importer: ['text/javascript', (at) => `import '/script-imported${at}'`],
  worker: ['text/javascript', (at) => `importScripts('/script-of-a-worker${at}');fetch('/data-of-a-worker${at}')`],
  image: ['image/png', PNG],
  svg: ['image/svg+xml', SVG],
  font: ['font/woff2', ''],
  page: ['text/html', '<p>x'],
  track: ['text/vtt', 'WEBVTT\n'],
  data: ['text/plain', 'x'],
};
const made = (tag, words, more = '') => `<script>{const e=document.createElement('${tag}');Object.assign(e,${JSON.stringify(words)});${more}document.body.append(e)}</script>`;

/** The cases: their markup, `at` what each address ends with, by the kind of what it names. */
const CASES = {
  'a style sheet': (at) => `<link rel=stylesheet href="/sheet${at('css')}"><p>x`,
  'a style sheet for print': (at) => `<link rel=stylesheet media=print href="/sheet${at('css')}"><p>x`,
  'a style sheet in the body': (at) => `<body><p>x<link rel=stylesheet href="/sheet${at('css')}">`,
  'a style sheet a script puts in': (at) => `<body><p>x${made('link', { rel: 'stylesheet', href: `/sheet${at('css')}` })}`,
  'a style sheet under CORS': (at) => `<link rel=stylesheet crossorigin href="/sheet${at('css')}"><p>x`,
  "a style's @import": (at) => `<style>@import "/sheet${at('css')}";</style><p>x`,
  "a sheet's @import": (at) => `<link rel=stylesheet href="/imports${at('css')}"><p>x`,
  "a sheet's own files": (at) => `<link rel=stylesheet href="/files${at('css')}"><p>x`,
  'a script': (at) => `<body><script src="/script${at('js')}"></script>`,
  'a script, deferred, and one that does not wait': (at) => `<script defer src="/script-deferred${at('js')}"></script><script async src="/script-async${at('js')}"></script>`,
  'a script another puts in': (at) => `<body>${made('script', { src: `/script${at('js')}` })}`,
  'a script under CORS': (at) => `<body><script crossorigin src="/script${at('js')}"></script>`,
  'a module and what it imports': (at) => `<script type=module src="/importer${at('js')}"></script>`,
  'an import()': (at) => `<script>import('/script${at('js')}').catch(()=>{})</script>`,
  "an svg's script": (at) => `<svg><script href="/script${at('js')}"></script></svg>`,
  'a worker and what it asks for': (at) => `<script>new Worker('/worker${at('js')}')</script>`,
  'a module worker': (at) => `<script>new Worker('/script${at('js')}',{type:'module'})</script>`,
  'an image': (at) => `<img src="/image${at('png')}">`,
  "an image's srcset, and a picture's": (at) => `<img srcset="/image-srcset${at('png')} 1x"><picture><source srcset="/image-source${at('png')}"><img></picture>`,
  'an image a script makes': (at) => `<script>new Image().src='/image${at('png')}'</script>`,
  'an image under CORS': (at) => `<img crossorigin src="/image${at('png')}">`,
  "a style's pictures": (at) => `<style>p{background:url("/image-background${at('png')}")}p::before{content:url("/image-content${at('png')}")}li{list-style-image:url("/image-list${at('png')}")}</style><p>x<li>y`,
  "an element's style": (at) => `<p style="background-image:url(/image${at('png')})">x`,
  "a style a script gives": (at) => `<p id=p>x<script>p.style.backgroundImage='url(/image${at('png')})'</script>`,
  "a style's mask": (at) => `<style>p{mask-image:url("/image${at('png')}")}</style><p>x`,
  "an svg's image": (at) => `<svg width=9 height=9><image width=9 height=9 href="/image${at('png')}"/></svg>`,
  "an svg's use of another file": (at) => `<svg width=9 height=9><use href="/svg${at('svg')}#g"/></svg>`,
  'an image button': (at) => `<input type=image src="/image${at('png')}">`,
  "a style's font": (at) => `<style>@font-face{font-family:f;src:url("/font${at('woff2')}")}p{font-family:f}</style><p>x`,
  'a font a script makes': (at) => `<script>new FontFace('f','url(/font${at('woff2')})').load().catch(()=>{})</script>`,
  'files asked for ahead': (at) =>
    `<link rel=preload as=style href="/sheet${at('css')}"><link rel=preload as=script href="/script${at('js')}"><link rel=preload as=image href="/image${at('png')}">` +
    `<link rel=preload as=font crossorigin href="/font${at('woff2')}"><link rel=preload as=fetch crossorigin href="/data${at('txt')}"><link rel=modulepreload href="/script-module${at('js')}">`,
  'a film, its picture and its text': (at) => `<video controls preload=auto poster="/image${at('png')}" src="/data-film${at('mp4')}"><track default src="/track${at('vtt')}"></video>`,
  'a sound': (at) => `<audio controls preload=auto src="/data-sound${at('mp3')}"></audio>`,
  'an iframe': (at) => `<iframe src="/page${at('html')}"></iframe>`,
  'an object and an embed': (at) => `<object data="/page-object${at('html')}"></object><embed src="/svg-embed${at('svg')}">`,
  'what a script asks for': (at) =>
    `<script>fetch('/data-fetch${at('txt')}');{const x=new XMLHttpRequest();x.open('GET','/data-xhr${at('txt')}');x.send()}navigator.sendBeacon('/data-beacon${at('txt')}','x');new EventSource('/data-events${at('txt')}')</script>`,
};
const ENDINGS = { nothing: () => '', 'its own': (kind) => `.${kind}`, "another's": (kind) => (kind === 'png' ? '.js' : '.png') };
const ACCEPTS = {
  // (On Windows, unbound-electron names no AVIF: network.cjs, ACCEPT.)
  'image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8': 'pictures',
  'image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8': 'pictures',
  'text/css,*/*;q=0.1': 'sheets',
  '*/*': 'anything',
  'text/event-stream': 'events',
};

/** The server of the case `name`: { url, rows(): its lines of chromium.txt, one for each ending, once nothing more is asked }. */
async function serve(name) {
  const hits = Object.fromEntries(Object.keys(ENDINGS).map((e) => [e, new Map()]));
  let last = Date.now();
  const server = http.createServer((req, res) => {
    const at = decodeURIComponent(req.url.slice(1));
    const turn = Object.keys(ENDINGS).find((e) => at === `turn-${e}`);
    last = Date.now();
    if (turn) return res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(`<!doctype html><link rel=icon href="data:,">${CASES[name](ENDINGS[turn])}`);
    // (The page that asked: what is asked by a sheet, a module or a worker names it, asked from the page itself all the same.)
    const h = req.headers;
    const [, kind, ending] = /^([a-z]+)[^.]*(\..*)?$/.exec(at) || [null, 'data', ''];
    const mode = Object.keys(ENDINGS).find((e) => hits[e].open);
    const accept = ACCEPTS[h.accept] || (String(h.accept).startsWith('text/html') ? 'pages' : h.accept);
    if (mode) hits[mode].set(`/${at.split('.')[0]}`, `${h['sec-fetch-dest'] || 'nothing'} ${h['sec-fetch-mode'] || 'nothing'}, accepts ${accept}`);
    const [type, body] = KINDS[kind] || KINDS.data;
    res.writeHead(200, { 'Content-Type': type, 'Cache-Control': 'no-store' }).end(typeof body === 'function' ? body(ending ?? '') : body);
  });
  await new Promise((resolve) => server.listen(0, 'localhost', resolve));
  const origin = `http://localhost:${server.address().port}`;
  const turns = Object.keys(ENDINGS);
  return {
    /** The page of each ending in turn: `next(url)` shows it. */
    async rows(next) {
      const said = {};
      for (const turn of turns) {
        hits[turn].open = true;
        last = Date.now();
        await next(`${origin}/${encodeURIComponent(`turn-${turn}`)}`);
        const most = Date.now() + 9000;
        while (Date.now() < most && (Date.now() - last < 900 || !hits[turn].size)) await new Promise((resolve) => setTimeout(resolve, 50));
        hits[turn].open = false;
        said[turn] = [...hits[turn]].sort(([a], [b]) => (a < b ? -1 : 1)).map(([at, how]) => `${at} [${how}]`).join(' ') || 'nothing asked';
      }
      server.closeAllConnections();
      server.close();
      return turns.map((turn) => `${name}, its address ending with ${turn} | ${said[turn]}`);
    },
  };
}

module.exports = { CASES, serve };

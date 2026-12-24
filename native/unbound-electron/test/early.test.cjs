'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const zlib = require('node:zlib');
const { Early, headReader } = require('../lib/electron/early.cjs');

const read = (page, parts, url = 'https://site.example/a/b.html') => {
  const found = [];
  const more = headReader(url, (address, kind) => found.push(`${kind} ${address}`));
  let over = false;
  for (const part of parts || [page]) over = !more(part);
  return { found, over };
};

test('the sheets and the fonts a head names, in order, against its base', () => {
  const page = `<!doctype html><html><head><meta charset=utf-8>
    <link rel=stylesheet href=one.css><LINK REL="preload stylesheet" HREF='/two.css?a=1&amp;b=2#x'>
    <link rel="alternate stylesheet" href="no.css"><link rel=preload as=script href=no.js>
    <link rel=preload as=font crossorigin href="https://cdn.example/f.woff2">
    <base href="https://other.example/dir/"><link href="three.css" rel="stylesheet" media="print">
    </head><body><link rel=stylesheet href=late.css>`;
  const { found, over } = read(page);
  assert.deepEqual(found, [
    'style https://site.example/a/one.css',
    'style https://site.example/two.css?a=1&b=2',
    'font https://cdn.example/f.woff2',
    'style https://other.example/dir/three.css',
  ]);
  assert.equal(over, true);
});

test('what is no markup names nothing: comments, scripts, styles, noscript, templates', () => {
  const link = '<link rel=stylesheet href=no.css>';
  const { found } = read(`<!-- ${link} --><script>"${link}"</script><style>/*${link}*/</style><noscript>${link}</noscript>
    <template>${link}</template><title>${link}</title><link rel=stylesheet href=yes.css title="a > b">`);
  assert.deepEqual(found, ['style https://site.example/a/yes.css']);
});

test('the same files whatever the pieces the page comes in', () => {
  const page = `<!doctype html><!-- a --- b --><script>if (a < b) "</scripty>"</script ><link data-x='">' rel="stylesheet" href="a.css"><style>x{}</style><link rel=stylesheet href=b.css></head>`;
  for (let size = 1; size < 40; size++) {
    const parts = page.match(new RegExp(`[\\s\\S]{1,${size}}`, 'g'));
    assert.deepEqual(read(null, parts).found, ['style https://site.example/a/a.css', 'style https://site.example/a/b.css'], `pieces of ${size}`);
  }
});

test('an address of a page of the network never names a file of the disk, nor one a secure page cannot read', () => {
  const { found } = read('<link rel=stylesheet href="file:///etc/x.css"><link rel=stylesheet href="http://site.example/x.css"><link rel=stylesheet href="data:text/css,a{}"><link rel=stylesheet href="//site.example/y.css">');
  assert.deepEqual(found, ['style https://site.example/y.css']);
});

test('an endless head, an endless tag and too many files end the reading', () => {
  assert.equal(read(null, Array(20).fill(`<meta content="${'x'.repeat(60000)}">`)).over, true);
  assert.equal(read(null, [`<link href="${'x'.repeat(70000)}`]).over, true);
  const { found, over } = read('<link rel=stylesheet href=a.css>'.repeat(1000));
  assert.equal(over, true);
  assert.equal(found.length, 64);
});

test('a compressed answer is heard as it comes; each file is given once, to its own page', async () => {
  const asked = [];
  const early = new Early((address, kind, page) => (asked.push([address, kind, page]), Promise.resolve(address)));
  const at = 'https://site.example/';
  for (const [name, pack] of [['br', zlib.brotliCompressSync], ['gzip', zlib.gzipSync], ['', (b) => b]]) {
    asked.length = 0;
    early.head(at, 200, { 'content-type': 'text/html; charset=utf-8', 'content-encoding': name });
    const bytes = pack(Buffer.from(`<link rel=stylesheet href=a.css><link rel=stylesheet href=a.css>${'<meta name=x content=y>'.repeat(500)}</head>`));
    for (let i = 0; i < bytes.length; i += 7) early.body(bytes.subarray(i, i + 7));
    for (let i = 0; i < 50 && !asked.length; i++) await new Promise((r) => setTimeout(r, 5));
    assert.deepEqual(asked, [['https://site.example/a.css', 'style', at]], name);
    assert.equal(early.take('https://site.example/a.css', 'https://other.example/', 'style'), null);
    assert.equal(early.take('https://site.example/a.css', at, 'script'), null, 'asked for as a style sheet');
    assert.equal(await early.take('https://site.example/a.css', at, 'style'), 'https://site.example/a.css');
    assert.equal(early.take('https://site.example/a.css', at, 'style'), null);
  }
});

test('nothing is asked for a redirect, another kind of file, or bytes that do not decode', async () => {
  const early = new Early(() => assert.fail('asked'));
  const page = Buffer.from('<link rel=stylesheet href=a.css>');
  early.head('https://a.example/', 302, { 'content-type': 'text/html' });
  early.body(page);
  early.head('https://a.example/', 200, { 'content-type': 'text/plain' });
  early.body(page);
  early.head('https://a.example/', 200, { 'content-type': 'text/html', 'content-encoding': 'br' });
  early.body(Buffer.from('not brotli at all'));
  early.body(page);
  early.head('https://a.example/', 200, { 'content-type': 'text/html', 'content-encoding': 'unknown' });
  early.body(page);
  await new Promise((r) => setTimeout(r, 30));
});

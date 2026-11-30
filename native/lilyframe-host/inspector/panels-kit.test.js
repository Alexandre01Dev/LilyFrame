// What the panels share (panels-kit.js) under Node: sizes and times as DevTools writes them, a file's language, and
// the colouring of code (a page's <style> and <script> bodies in their own language; every piece of the text kept, in
// order, whatever the text). Run by inspect_panels_tests.rs (`node panels-kit.test.js`); prints "panels-kit.js: all
// passed" and exits 0 when everything holds.
'use strict';
const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

// The inspector, as little of it as the kit reads on loading.
const esc = (v) => String(v).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
globalThis.__inspector = { $: () => null, $$: () => [], esc };
vm.runInThisContext(fs.readFileSync(path.join(__dirname, 'panels-kit.js'), 'utf8'), { filename: 'panels-kit.js' });
const K = globalThis.__panelsKit;

// Sizes (1 kB = 1000 B) and times.
assert.deepStrictEqual([0, 999, 1500, 15000, 2.5e6, 25e6].map(K.bytes), ['0 B', '999 B', '1.5 kB', '15 kB', '2.5 MB', '25 MB']);
assert.deepStrictEqual([12.4, 1500, 12500].map(K.ms), ['12 ms', '1.50 s', '12.5 s']);
assert.strictEqual(K.ms(-1), '');
assert.match(K.clock(Date.UTC(2026, 10, 30, 9, 41, 7, 5)), /^\d\d:\d\d:07\.005$/);

// A file's language, from its type or else its name.
assert.deepStrictEqual(
  [['application/json', 'x'], ['', 'lib/a.mjs?v=2'], ['text/css', ''], ['image/svg+xml', ''], ['', 'index.htm'], ['', 'README'], ['', 'app.js.map']].map(([m, p]) => K.langOf(m, p)),
  ['json', 'js', 'css', 'html', 'html', 'text', 'json'],
);

// What a piece of text is coloured as, in a language.
const classOf = (text, lang, piece) => {
  const found = K.tokens(text, lang).find(([, t]) => t === piece);
  assert.ok(found, `${JSON.stringify(piece)} is a piece of ${JSON.stringify(text)}`);
  return found[0];
};
assert.strictEqual(classOf('const a = f(1) // x', 'js', 'const'), 't-k');
assert.strictEqual(classOf('const a = f(1) // x', 'js', 'f'), 't-f');
assert.strictEqual(classOf('const a = f(1) // x', 'js', '// x'), 't-c');
assert.strictEqual(classOf('a { color: #fff; }', 'css', 'color'), 't-p');
assert.strictEqual(classOf('a { color: #fff; }', 'css', '#fff'), 't-n');
assert.strictEqual(classOf('{"a": [1, true]}', 'json', '"a"'), 't-p');
assert.strictEqual(classOf('{"a": [1, true]}', 'json', 'true'), 't-l');

// A page's <style> is CSS, its <script> JavaScript (a JSON one JSON, a template plain text); the page around them stays
// HTML, a script that loads a file has no body to colour.
const page = '<html><head><style>:root { --accent: #3d7bfd; }</style>' +
  '<script>const n = 1;</script><script type="application/ld+json">{"k": 2}</script>' +
  '<script type="text/template"><b>const</b></script><script src="app.js"></script></head></html>';
assert.strictEqual(classOf(page, 'html', '--accent'), 't-p');
assert.strictEqual(classOf(page, 'html', '#3d7bfd'), 't-n');
assert.strictEqual(classOf(page, 'html', 'const'), 't-k');
assert.strictEqual(classOf(page, 'html', '"k"'), 't-p');
assert.strictEqual(classOf(page, 'html', '<b>const</b>'), '');
assert.strictEqual(classOf(page, 'html', '<style'), 't-t');
assert.strictEqual(classOf(page, 'html', '</script'), 't-t');
assert.strictEqual(classOf(page, 'html', '"app.js"'), 't-s');
// Before, a <style>'s rules were HTML: their quoted font a string, the rest plain.
assert.strictEqual(classOf('<style>body { font: 14px "Segoe UI"; }</style>', 'html', 'font'), 't-p');
// An unclosed <style> runs to the end, as a browser reads it.
assert.strictEqual(classOf('<style>a { color: red }', 'html', 'color'), 't-p');

// Lines: a comment over several lines is closed and opened again on each; `max` cuts.
const lines = K.codeLines('/* a\nb */ x\ny', 'js');
assert.deepStrictEqual(lines, ['<span class="t-c">/* a</span>', '<span class="t-c">b */</span> x', 'y']);
assert.strictEqual(K.codeLines('1\n2\n3\n4', 'text', 2).length, 2);
assert.deepStrictEqual(K.codeLines('<a>', 'text'), ['&lt;a&gt;']);

// Whatever the text, the pieces are all of it, in order, and the lines as many as the text has (seeded: the same
// texts on every run).
function random(seed) {
  let s = seed >>> 0;
  return () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 2 ** 32);
}
const next = random(20261130);
const bits = ['<', '>', '</', '<style>', '</style>', '<script>', '</script>', '<script type="x/json">', '"', "'", '`', '/*', '*/', '//',
  '<!--', '-->', '{', '}', ':', ';', '\n', ' ', 'a', 'const', '1.5', '#fff', '--x', '\\', '=', 'é', '\u00a0', '${', '@media'];
for (let i = 0; i < 3000; i++) {
  let text = '';
  const length = Math.floor(next() * 24);
  for (let j = 0; j < length; j++) text += bits[Math.floor(next() * bits.length)];
  for (const lang of ['html', 'css', 'js', 'json', 'text']) {
    const pieces = K.tokens(text, lang);
    assert.strictEqual(pieces.map(([, t]) => t).join(''), text, `${lang}: ${JSON.stringify(text)}`);
    assert.ok(pieces.every(([c, t]) => typeof c === 'string' && t.length > 0 || text === ''), `${lang}: an empty piece in ${JSON.stringify(text)}`);
    assert.strictEqual(K.codeLines(text, lang).length, text.split('\n').length, `${lang} lines: ${JSON.stringify(text)}`);
  }
}

console.log('panels-kit.js: all passed');

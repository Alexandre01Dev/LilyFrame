'use strict';
// What a page is told, and what its requests say, of where they come from: the Referer header, `document.referrer` and
// `location.ancestorOrigins`, of a window's page and of the iframes in it (test/fixtures/referrer). Every value is what
// Chromium 152 gave for the same pages. Our iframes' documents were asked for without a Referer and told nothing: a
// game's server that shows its game only in its own site's page answered another page. The live test is skipped when
// FrogLight, the engine or the JS bridge is not built. Only a local server is used.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { appReport, built } = require('./helpers.cjs');
const { referrerFor, referrerPolicyOf } = require('../lib/electron/network.cjs');

test('each referrer policy says what the standard has it say', () => {
  // (The bridge's network has the same rule, tested with the same lines: net/cors.rs.)
  const lines = fs.readFileSync(path.join(__dirname, 'fixtures', 'referrer-policies', 'rule.txt'), 'utf8').trimEnd().split(/\r?\n/).filter((l) => !l.startsWith('#'));
  assert.equal(lines.length, 34);
  for (const line of lines) {
    const [policy, page, to, said] = line.split(' ');
    assert.equal(referrerFor(page, to, policy === '-' ? '' : policy) ?? '-', said, line);
  }
  // (A long address is its origin's alone.)
  assert.equal(referrerFor(`https://a.test/${'x'.repeat(5000)}`, 'https://a.test/x', 'unsafe-url'), 'https://a.test/');
  assert.equal(referrerPolicyOf({ 'Referrer-Policy': 'no-referrer, Same-Origin, whatever' }), 'same-origin');
  assert.equal(referrerPolicyOf({ 'referrer-policy': 'whatever' }), '');
  assert.equal(referrerPolicyOf(undefined), '');
});

test('live: iframes and pages are told where they come from, as in Chromium', { skip: !built }, async () => {
  const report = await appReport('referrer', 'REFERRER', {});
  const PAGE = 'PAGE', OTHER = 'OTHER';
  assert.deepEqual(report.top, {
    blank: ['PAGE/top', PAGE],
    'PAGE/same?a=1&b#top': ['PAGE/top', PAGE],
    'OTHER/cross?b': ['PAGE/', PAGE],
    'PAGE/deep?f': ['OTHER/', OTHER, PAGE],
    'OTHER/schemeless': ['PAGE/', PAGE],
    'OTHER/none': ['', PAGE],
    'OTHER/unsafe': ['PAGE/top', PAGE],
    'OTHER/boxed': ['PAGE/', PAGE],
    'OTHER/in-boxed': ['', 'null', PAGE],
    'PAGE/sent-3': ['PAGE/', PAGE],
    'PAGE/gone': ['PAGE/top', PAGE],
    srcdoc: ['PAGE/', PAGE],
    'PAGE/in-srcdoc': ['PAGE/top', PAGE, PAGE],
    'boxed srcdoc': ['PAGE/', PAGE],
    'OTHER/in-boxed-srcdoc': ['', 'null', PAGE],
    data: ['PAGE/', PAGE],
    'OTHER/in-data': ['', 'null', PAGE],
  });
  assert.deepEqual(report.meta, { 'OTHER/by-meta': ['', PAGE] });
  assert.deepEqual(report.head, { 'PAGE/by-head': ['PAGE/', PAGE] });
  assert.deepEqual(report.next, ['PAGE/', 0]);
  assert.deepEqual(report.lists, ['[object DOMStringList]']);
  // Each document asked for at its own address, its Referer what the document was told. (An iframe's of the page's own
  // origin twice, its page's realm having a copy of its own: known, `lilyframe-host/src/frames.rs`.)
  assert.deepEqual(Object.fromEntries(Object.entries(report.asked).map(([url, from]) => [url, [...new Set(from)]])), {
    '/top': [null],
    '/same?a=1&b': ['PAGE/top'],
    '/cross?b': ['PAGE/'],
    '/deep?f': ['OTHER/'],
    '/schemeless': ['PAGE/'],
    '/none': [null],
    '/unsafe': ['PAGE/top'],
    '/boxed': ['PAGE/'],
    '/in-boxed': [null],
    '/sent': ['PAGE/top'],
    '/sent-2': ['PAGE/'],
    '/sent-3': ['PAGE/'],
    '/gone': ['PAGE/top'],
    '/in-srcdoc': ['PAGE/top'],
    '/in-boxed-srcdoc': [null],
    '/in-data': [null],
    '/meta': [null],
    '/by-meta': [null],
    '/head': [null],
    '/by-head': ['PAGE/'],
    '/early.css': ['PAGE/'],
    '/next': ['PAGE/'],
  });
});

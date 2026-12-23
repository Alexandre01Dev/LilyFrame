'use strict';
// What a page is told, and what its requests say, of where they come from: the Referer header, `document.referrer` and
// `location.ancestorOrigins`, of a window's page and of the iframes in it (test/fixtures/referrer). Every value is what
// Chromium 152 gave for the same pages. Our iframes' documents were asked for without a Referer and told nothing: a
// game's server that shows its game only in its own site's page answered another page. The live test is skipped when
// FrogLight, the engine or the JS bridge is not built. Only a local server is used.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
const { referrerFor, referrerPolicyOf } = require('../lib/electron/network.cjs');

test('each referrer policy says what the standard has it say', () => {
  const page = 'https://user:key@a.test/dir/page?q=1#part';
  const whole = 'https://a.test/dir/page?q=1';
  const to = { same: 'https://a.test/x', cross: 'https://b.test/x', lower: 'http://b.test/x' };
  const table = {
    '': [whole, 'https://a.test/', null],
    'strict-origin-when-cross-origin': [whole, 'https://a.test/', null],
    'no-referrer': [null, null, null],
    'no-referrer-when-downgrade': [whole, whole, null],
    'same-origin': [whole, null, null],
    origin: ['https://a.test/', 'https://a.test/', 'https://a.test/'],
    'strict-origin': ['https://a.test/', 'https://a.test/', null],
    'origin-when-cross-origin': [whole, 'https://a.test/', 'https://a.test/'],
    'unsafe-url': [whole, whole, whole],
  };
  for (const [policy, expected] of Object.entries(table)) {
    assert.deepEqual(Object.values(to).map((url) => referrerFor(page, url, policy)), expected, policy || 'none given');
  }
  // (A long address is its origin's alone, and what is not a page of the web says nothing.)
  assert.equal(referrerFor(`https://a.test/${'x'.repeat(5000)}`, to.same, 'unsafe-url'), 'https://a.test/');
  assert.equal(referrerFor('file:///etc/hosts', to.cross, 'unsafe-url'), null);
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

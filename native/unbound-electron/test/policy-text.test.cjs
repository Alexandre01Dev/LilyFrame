'use strict';
// The texts of a page that are scripts (an element's, an attribute's, a javascript: address's) under the Content-Security-Policy
// of its answer: those that run are those that Chromium 159 runs of the same pages (fixtures/policy-text/site.cjs).
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
const CHROMIUM = require('./fixtures/policy-text/chromium.json');

/** What is judged: the page's own texts. Not yet eval and its like, nor a file by its script's nonce. */
const TEXTS = ['text', 'nonce', 'another nonce', 'hashed', 'module', 'module, nonce', 'srcdoc', 'srcdoc, nonce', 'nonce: makes a text', 'attribute', 'attribute, hashed', 'javascript:', 'javascript:, hashed'];

test('a text of a page runs under its policy where it does in Chromium', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  const found = await appReport('policy-text', 'TEXTS');
  const texts = (ran) => TEXTS.filter((text) => ran.includes(text));
  for (const [name, ran] of Object.entries(CHROMIUM.text)) if (name.endsWith('(header)')) assert.deepEqual(texts(found[name]), texts(ran), name);
});

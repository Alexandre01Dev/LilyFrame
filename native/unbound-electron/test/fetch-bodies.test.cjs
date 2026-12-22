'use strict';
// A page from the web is given each body byte for byte (test/fixtures/fetch-bodies): the main process sends it beside
// the answer's text (lib/transport.cjs, REPLY_BYTES), whatever its bytes, its length, its status, from the network or
// from the cache, as they come (REPLY_START and its pieces); one cut midway fails its request, one its page leaves is
// asked no further; another origin's only when that origin allows it. Skipped when FrogLight, the engine or the JS bridge
// is not built. Only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test('a page takes every body as the bytes its server sent', { skip, timeout: 90000 }, async () => {
  const seen = await appReport('fetch-bodies', 'BODIES', {});
  assert.deepEqual(seen, {
    every: 'basic 200 exact',
    empty: 'basic 200 exact',
    large: 'basic 200 exact',
    read: 'exact',
    kept: ['basic 200 exact', 'basic 200 exact'],
    error: 'basic 503 exact',
    xhr: '200 exact',
    xhrEmpty: '200 exact',
    allowed: 'cors 200 exact',
    refused: 'TypeError',
    opaque: 'opaque 0 exact',
    aborted: 'AbortError',
    after: 'basic 200 exact,basic 200 exact,basic 200 exact',
    zipped: 'basic 200 exact',
    unsaid: 'basic 200 exact',
    moved: ['basic 200 exact', 'basic 200 exact'],
    cut: 'TypeError',
    together: 'basic 200 exact',
    left: 'AbortError',
    leftSoon: 'ended',
    askedKept: 1,
    askedMoved: 1,
  });
});

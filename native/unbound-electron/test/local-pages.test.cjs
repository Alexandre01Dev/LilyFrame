'use strict';
// A page of the app's own that sends its window to another of its own (location, a link, a reload): the window goes, with
// the same preload, the same session and the same folder served. Before, the first of them closed it. What such a page may
// not reach keeps it, read to its end: a file out of that folder (Electron goes there), a file from the app's scheme or
// from the web, a scheme nobody answers.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');

test('a local page goes to another in its window', { skip: !built && 'FrogLight is not built', timeout: 180000 }, async () => {
  const report = await appReport('local-pages', 'LOCAL', {}, 170000);
  const shown = (url, title, ...events) => ({ url, page: `${title}, complete, the preload`, events });
  const went = (url, title) => shown(url, title, `will-navigate ${url}`, `did-start-navigation ${url}`, 'did-finish-load');
  assert.deepEqual(report, {
    'location.href': went('two.html', 'two'),
    'a link, to a folder': went('sub/three.html?a=1#text', 'three'),
    'a link, back out of it': went('one.html', 'one'),
    'location.reload()': shown('one.html', 'one', 'did-start-navigation one.html', 'did-finish-load'),
    'location.replace': went('two.html', 'two'),
    // (One `localStorage` for all of them.)
    storage: 'one two three one one two ',
    prevented: shown('two.html', 'two', 'will-navigate one.html'),
    'a file that is not there': shown('two.html', 'two', 'will-navigate gone.html', 'did-fail-load gone.html -6'),
    'out of the folder': shown('two.html', 'two', 'will-navigate ../outside.html'),
    'out of it by a link': shown('two.html', 'two', 'will-navigate link.html'),
    'a folder': shown('two.html', 'two', 'will-navigate sub/'),
    'no scheme of the app': shown('two.html', 'two', 'will-navigate nobody://a/b.html'),
    'kept as it is read, it is read to its end': shown('early.html', 'early'),
    "to the app's scheme": went('shown://a/one.html', 'shown /one.html'),
    'from it to another page of it': went('shown://a/two.html', 'shown /two.html'),
    'from it to a file': shown('shown://a/two.html', 'shown /two.html', 'will-navigate one.html'),
    'from it to nothing': shown('shown://a/none.html', '', 'will-navigate shown://a/none.html', 'did-fail-load shown://a/none.html -302', 'did-start-navigation shown://a/none.html'),
    "a view's": ['two.html', 'two', 'shown://a/none.html'],
    'from the web to a file': shown('web/', 'web'),
    "from the web to the app's scheme": shown('web/', 'web'),
    'from the web, reloaded': shown('web/', 'web', 'did-start-navigation web/', 'did-navigate web/', 'did-finish-load'),
  });
});

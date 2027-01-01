'use strict';
// What an application's session.webRequest forbids does not leave, whatever road its page takes and whatever the page is: a file, a page of
// its own scheme, one from the web, one that was there before its session listened (test/fixtures/session-filter). expected.json: what each road is called under Electron 44.10.2, where each
// was cancelled, and the other let through with the header its listener adds.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport, probe } = require('./helpers.cjs');
const EXPECTED = require('./fixtures/session-filter/expected.json');
/** Roads no page has here, so that nothing leaves by them (docs/electron-compat.md): an event stream's anywhere; what an application's own page
 *  names of another origin in its markup, and what its workers ask. */
const NOWHERE = ['eventSource'];
const MARKUP = ['background', 'font', 'iframe', 'img', 'imgCors', 'module', 'script', 'sheet', 'sheetImport', 'video'];
const NOT_ITS_OWN = ['background', 'font', 'iframe', 'import', 'importScripts', 'module', 'script', 'sheet', 'sheetImport', 'workerFetch'];

test('what a session\'s listener cancels does not leave, by any road a page has', { skip: built ? false : 'FrogLight, the engine or the JS bridge not built', timeout: 120000 }, async () => {
  const report = await appReport('session-filter', 'FILTERED', {}, 110000);
  assert.equal(report.error, undefined);
  for (const [kind, apart] of Object.entries({ file: NOT_ITS_OWN, 'own scheme': NOT_ITS_OWN, web: [], late: MARKUP })) {
    const none = [...NOWHERE, ...apart];
    for (const [road, as] of Object.entries(EXPECTED)) {
      if (none.includes(road)) assert.equal(report[kind][road], undefined, `${kind}, ${road}: a road that was not there`);
      else assert.deepEqual(report[kind][road], { as, cancelled: true, other: 'with the header' }, `${kind}, ${road}`);
    }
  }
});

test('a session says whether it listens to requests of the web, and when that changes', () => {
  const out = probe(`
    const { session } = require('electron');
    const { hearing } = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const s = session.fromPartition('apart'), out = [];
    let heard = 0;
    hearing.add(() => heard++);
    const now = (what) => out.push([what, s._filtersWeb]);
    const go = (d, back) => back({});
    now('nothing');
    for (const urls of [['app-x://*/*'], ['<all_urls>'], ['*://*/*'], ['app-x://*/*', 'https://a.test/*'], ['wss://a.test/*'], []]) { s.webRequest.onBeforeRequest({ urls }, go); now(urls.join()); }
    s.webRequest.onBeforeRequest(null); now('none');
    s.webRequest.onCompleted(() => {}); now('one that changes nothing');
    s.webRequest.onCompleted(null);
    s.protocol.handle('app-x', () => new Response('')); now('a handler of its scheme');
    s.protocol.handle('https', () => new Response('')); now('one of https');
    s.protocol.unhandle('https'); now('no more');
    return { out, heard, other: session.defaultSession._filtersWeb };
  `);
  assert.deepEqual(out.out, [
    ['nothing', false], ['app-x://*/*', false], ['<all_urls>', true], ['*://*/*', true], ['app-x://*/*,https://a.test/*', true], ['wss://a.test/*', true], ['', true],
    ['none', false], ['one that changes nothing', true], ['a handler of its scheme', false], ['one of https', true], ['no more', false],
  ]);
  assert.deepEqual([out.heard, out.other], [12, false]);
});

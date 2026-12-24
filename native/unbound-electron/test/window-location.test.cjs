'use strict';
// `window.location = address`: the page goes there, however it is written, and keeps its `location`; it reaches no page it may
// not send elsewhere.
const test = require('node:test');
const assert = require('node:assert/strict');
const { built, appReport } = require('./helpers.cjs');
// Chromium 152's own answers to the same.
const written = require('./fixtures/window-location/chromium.json');
const went = require('./fixtures/window-location/chromium-site.json');
const read = require('./fixtures/window-location/chromium-stays.json');

/** A page read to its end, as if it had written nothing. */
const WHOLE = 'there: the rest, loading, the next script, DOMContentLoaded, load, complete';
/** Where a page here is not left for what Chromium leaves it, or stops at it: it is read to its end then, never half. */
const KEPT = {
  // (Chromium stops there, whether or not a program takes the address.)
  mailto: [WHOLE],
  tel: [WHOLE],
  'a scheme nobody handles': [WHOLE],
  // (No page of theirs in a window here.)
  'about:blank': [WHOLE],
  'a blob': [WHOLE],
  // (Chromium gives up the first for a mail, and stays half read.)
  'a page, then mailto': ['asked for 1', 'left: the rest, complete, complete', 'came 1'],
};

test('a page goes where its window’s location is written', { skip: !built && 'FrogLight is not built', timeout: 280000 }, async () => {
  const report = await appReport('window-location', 'WHERE', {}, 270000);
  // (An iframe's window, nothing run in it yet, has its `location` as a plain property: written, it goes there all the same.)
  assert.deepEqual(report.written, { ...written, property: { ...written.property, 'in an iframe': 'undefined,undefined,true' } });
  for (const [name, { asked, said }] of Object.entries(went)) {
    assert.deepEqual(report.went[name].asked, asked, name);
    // (What an iframe may not do comes to nothing, and is not a SecurityError yet, as it is in Chromium.)
    if (/iframe|sandboxed|another site/.test(name)) assert.ok(!report.went[name].said.some((what) => what.startsWith('ran')), name);
    else assert.deepEqual(report.went[name].said, said, name);
  }
  for (const [name, said] of Object.entries(read)) assert.deepEqual(report.read[name], KEPT[name] || said, name);
  // The app's own answer to will-navigate: a page it keeps is whole, one it sends there itself goes.
  assert.deepEqual(report.read['kept by the app'], [WHOLE]);
  assert.deepEqual(report.read['loaded by the app itself'], ['asked for 2', 'left: the rest, complete, complete', 'came 2']);
  // Nothing came: the window is at that address, empty.
  assert.deepEqual(report.empty, {
    'refused by nobody there': ['ERR_CONNECTION_REFUSED', 'http://127.0.0.1:port/', 0],
    'a host not found': ['ERR_NAME_NOT_RESOLVED', 'http://unbound-test.invalid/', 0],
    'a port never asked': ['ERR_UNSAFE_PORT', 'http://127.0.0.1:port/', 0],
  });
  for (const [to, told] of Object.entries(report.own)) assert.equal(told, 'the rest, loading, the next script, DOMContentLoaded, load', to);
});

'use strict';
// What a window does when a call it starts on its own fails: webContents.replace() (Electron's, which returns nothing)
// says so on stderr, and a frame load the page asked for (`frame-load`) is answered with the error instead of never.
// No FrogLight: the window is not shown and its link is a stub.
const test = require('node:test');
const assert = require('node:assert/strict');

// (The app stays when a test's window closes, as an app that listens to window-all-closed does: no quit mid-run.)
require('../lib/electron/app.cjs').app.on('window-all-closed', () => {});

/** What `f` writes to stderr, the turns of the loop it needs included. */
async function stderrOf(f) {
  const written = [];
  const write = process.stderr.write;
  process.stderr.write = (chunk, ...rest) => {
    written.push(String(chunk));
    return typeof rest[rest.length - 1] === 'function' ? (rest[rest.length - 1](), true) : true;
  };
  try {
    await f();
    await new Promise((resolve) => setImmediate(resolve));
  } finally {
    process.stderr.write = write;
  }
  return written.join('');
}

test('webContents.replace: a failed edit is reported on stderr', async () => {
  const { BrowserWindow } = require('../lib/electron/windows.cjs');
  const win = new BrowserWindow({ show: false, width: 320, height: 200 });
  try {
    const wc = win.webContents;
    wc.executeJavaScript = () => Promise.reject(new Error('the page is gone'));
    const said = await stderrOf(() => {
      assert.equal(wc.replace('text'), undefined);
    });
    assert.match(said, new RegExp(`unbound-electron: webContents ${wc.id}: replace: the page is gone`));
  } finally {
    win.destroy();
  }
});

test('frame-load: a load that throws is answered with its error', async () => {
  const { BrowserWindow } = require('../lib/electron/windows.cjs');
  const protocol = require('../lib/electron/protocol.cjs');
  const loadPage = protocol.loadPage;
  const win = new BrowserWindow({ show: false, width: 320, height: 200 });
  try {
    protocol.loadPage = () => Promise.reject(new Error('the spool is gone'));
    const answers = [];
    // (A timer keeps the loop alive: a request left unanswered fails here rather than ending the run quietly.)
    let timer;
    await new Promise((resolve, reject) => {
      timer = setTimeout(() => reject(new Error('frame-load was never answered')), 2000);
      win._request({ t: 'frame-load', url: 'https://example.test/frame.html', name: 'f' }, (text) => {
        answers.push(JSON.parse(text));
        resolve();
      });
    }).finally(() => clearTimeout(timer));
    assert.deepEqual(answers, [{ error: 'the spool is gone' }]);
  } finally {
    protocol.loadPage = loadPage;
    win.destroy();
  }
});

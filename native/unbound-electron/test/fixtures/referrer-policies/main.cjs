'use strict';
// Each case of site.cjs in a window of its own, four at a time; its line, as chromium.txt has it, in the report `REFERRERS`:
// `left` the pages' navigations to the engine, `taken` those the app takes to load the address itself, as a browser does
// (`will-navigate` prevented, a form heard by its preload; Unbound's tools/browser/live/tab.cjs).
const path = require('node:path');
const { app, BrowserWindow } = require('electron');
const { CASES, serve } = require('./site.cjs');

/** `window` sends its page elsewhere itself: who asked is said, and not by what policy. */
function takes(window) {
  const contents = window.webContents;
  const go = (url, { post, noreferrer, from = contents.getURL() } = {}) => {
    const options = { ...(noreferrer ? {} : { httpReferrer: from }), ...(post ? { postData: [{ type: 'rawData', bytes: Buffer.from('a=b') }], extraHeaders: 'Content-Type: application/x-www-form-urlencoded' } : {}) };
    window._navigate(url, false, options, { initiator: from }).catch(() => {});
  };
  contents.on('will-navigate', (event, url) => {
    event.preventDefault();
    // (An iframe's page may be who asks.)
    go(url, { from: event.initiator?.url });
  });
  contents.ipc.on('form', (_event, asked) => go(asked.url, asked));
}

app.whenReady().then(async () => {
  const only = process.env.REFERRER_POLICIES_CASES;
  const names = only ? only.split('|') : Object.keys(CASES);
  const goes = (name) => typeof CASES[name]('', '') === 'object';
  // (A form goes nowhere yet by the engine alone: it tells the page's preload, which sends it.)
  const left = names.filter((name) => !name.startsWith('a form'));
  const turns = [...left.map((name) => ['left', name]), ...names.filter(goes).map((name) => ['taken', name])];
  const rows = { left: {}, taken: {} };
  const next = async () => {
    for (let turn; (turn = turns.shift()) !== undefined; ) {
      const [by, name] = turn;
      const { url, row } = await serve(name);
      const taken = by === 'taken';
      const window = new BrowserWindow({ width: 400, height: 300, show: false, ...(taken ? { webPreferences: { preload: path.join(__dirname, 'browser.cjs') } } : {}) });
      if (taken) takes(window);
      window.loadURL(url).catch(() => {});
      rows[by][name] = await row();
      window.destroy();
    }
  };
  // (The windows destroyed between two cases are not the app's end.)
  app.on('window-all-closed', () => {});
  await Promise.all([next(), next(), next(), next()]);
  process.stdout.write(`REFERRERS ${JSON.stringify(rows)}\n`);
  app.quit();
});

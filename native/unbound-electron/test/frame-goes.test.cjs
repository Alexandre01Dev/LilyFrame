'use strict';
// An iframe whose page goes elsewhere, as sign-in, payment and film embeds do: by its own script (location, history), a
// link, a form, a <meta refresh>, or the page around it writing its `src` or its `contentWindow.location`; and a page
// within another that sends the one around it. test/fixtures/frame-goes/site.cjs has the cases, played on localhost
// (http://127.0.0.1:PORT, and http://localhost:PORT for another site); `chromium.json` beside it is what Chromium 152
// answered to the same cases, two runs alike. Compared for each case:
// - what the server was asked: the method, the address, Sec-Fetch-Site and -User, Origin, Referer, the SameSite cookies
//   that came, the body;
// - what each page said, in its own order: `load` of the iframe's element, history.length, the address read from
//   around, `src`, document.referrer, window.name, its last events, what its script was refused.
// The order in which two pages speak to each other is not compared: it is not steady in Chromium either.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
const CHROMIUM = require('./fixtures/frame-goes/chromium.json');

/** The cases that are not Chromium's, with what is done here (docs/electron-compat.md, "An iframe goes elsewhere"). */
// (The window's own history is counted from each page it opens, `history.length` 1, whoever sent it there.)
const counted = ({ asked, said }) => ({ asked, said: said.map((s) => s.replace('length 2, name , top true', 'length 1, name , top true')) });
// (Where a script sends its page is asked for once the script has ended: the last place alone, and none for an iframe taken
// out meanwhile. Chromium has sent the first request by then, and gives it up.)
const askedLate = ({ asked, said }) => ({ asked: asked.filter((a) => !a.includes('/slow')), said });
const OURS = {
  'twice at once': askedLate,
  'then taken out': askedLate,
  'a link to _parent': counted,
  'a link to _top': counted,
  'a form to _top': counted,
  'the page around, from ours': counted,
  'the page around, from another site to its own': counted,
  'the page around, from another site, clicked': counted,
  'sandboxed: the page around, allowed': counted,
  'sandboxed: the page around, allowed, no origin': counted,
  'sandboxed: the page around, by the user, clicked': counted,
  // (What such an address gives is not shown: `document.write` does nothing once a page is read. The first page stays.)
  'javascript: that writes, by its own link': ({ asked, said }) => ({ asked, said: said.slice(0, 1) }),
  'javascript: that writes, by its own link, of another site': ({ asked, said }) => ({ asked, said: said.slice(0, 1) }),
  'javascript: that writes': ({ asked, said }) => ({
    asked,
    said: [said[0], "top: text a link\n  \n    const END = '/end?c=' + c;\n    addEventListener('load', () => setTimeout(() => {  }, 60));"],
  }),
  // (Its script reloads a page that came by a form: Chromium sends the form once more without a word, a payment perhaps. The
  // page stays.)
  'a form posted, then reloaded': ({ asked, said }) => ({ asked: asked.slice(0, 2), said: [...said.slice(0, 3), 'end: still there'] }),
};

/** What a case gave, each page's words in its own order. */
const byPage = ({ asked, said }) => ({ asked, ...Object.fromEntries(['top', 'first', 'end'].map((who) => [who, said.filter((s) => s.startsWith(`${who}:`))])) });

test("an iframe's page goes elsewhere as Chromium's does", { skip: !built && 'not built', timeout: 180000 }, async (t) => {
  const report = await appReport('frame-goes', 'GOES', {}, 170000);
  assert.deepEqual(Object.keys(report), Object.keys(CHROMIUM), 'each case was gone through');
  for (const [name, answer] of Object.entries(report)) {
    const wanted = OURS[name] ? OURS[name](CHROMIUM[name]) : CHROMIUM[name];
    await t.test(name, () => assert.deepEqual(byPage(answer), byPage(wanted)));
  }
});

test('Electron says who goes where, and an app may keep it from going', { skip: !built && 'not built', timeout: 90000 }, async () => {
  const report = await appReport('frame-goes', 'EVENTS', { GOES_EVENTS: '1' });
  assert.deepEqual(report.events, [
    'did-frame-navigate /top, 200, main',
    'will-frame-navigate /first, sub, the iframe at /first, by the page',
    'did-frame-navigate /first, 200, sub',
    'will-frame-navigate /prevented-early, sub, the iframe at /first, by the iframe at /first',
    'will-frame-navigate /prevented, sub, the iframe at /first, by the iframe at /first',
    'will-frame-navigate /next, sub, the iframe at /first, by the iframe at /first',
    'did-frame-navigate /next, 200, sub',
    'will-frame-navigate /top-prevented, main, the page, by the iframe at /next',
    'will-frame-navigate /last, main, the page, by the iframe at /next',
    'will-navigate /last, main, the page, by the iframe at /next',
    'did-frame-navigate /last, 200, main',
  ]);
  assert.deepEqual(report.asked, ['/top', '/first', '/next', '/last'], 'what was prevented is not asked for');
  assert.equal(report.frames, 1);
});

'use strict';
// By whom a document may be framed, as Chromium 152 has it: X-Frame-Options, or the frame-ancestors of its
// Content-Security-Policy, against every page around it. Before, neither was looked at: any site could show another's page
// where the user is signed in and lay its own over it, whose click was then the other's button's (clickjacking).
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
const { refusal } = require('../lib/electron/framing.cjs');
const CHROMIUM = require('./fixtures/framing/chromium.json');

const HERE = 'http://127.0.0.1:4000';
const THERE = 'http://localhost:4000';
const NAMES = { x: 'X-Frame-Options', c: 'content-security-policy', r: 'Content-Security-Policy-Report-Only' };
const filled = (s) => s.replaceAll('THERE', THERE).replaceAll('HERE', HERE).replaceAll('PORT', '4000').trim();

test("what an answer says of who frames it is read as Chromium 152 reads it", () => {
  for (const [end, answers] of Object.entries(CHROMIUM.answers)) {
    for (const lines of answers) {
      const headers = {};
      for (const line of lines) (headers[NAMES[line[0]]] ||= []).push(filled(line.slice(2)));
      assert.equal(refusal(`${THERE}/framed`, headers, [HERE]) ? 'refused' : 'shown', end, JSON.stringify(lines));
    }
  }
});

test('a frame-ancestors matches the hosts, ports and schemes it matches in Chromium 152', () => {
  for (const [pages, ends] of Object.entries(CHROMIUM.hosts)) {
    const [around, framed] = pages.split(' ');
    for (const [end, values] of Object.entries(ends)) {
      for (const value of values) {
        const why = refusal(`${framed}/framed`, { 'content-security-policy': [`frame-ancestors ${value}`] }, [around]);
        assert.equal(why ? 'refused' : 'shown', end, `${framed} in ${around}: ${value}`);
      }
    }
  }
});

test('the console says why, as Chromium', () => {
  const why = (headers) => refusal(`${THERE}/framed?mail=1`, headers, [HERE]);
  assert.equal(why({ 'x-frame-options': ['DENY'] }), `Refused to display '${THERE}/' in a frame because it set 'X-Frame-Options' to 'deny'.`);
  assert.equal(why({ 'content-security-policy': ["frame-ancestors 'self'"] }), `Framing '${THERE}/' violates the following Content Security Policy directive: "frame-ancestors 'self'". The request has been blocked.`);
  // (A window's own page is in no other: nothing of this holds for it.)
  assert.equal(refusal(`${THERE}/`, { 'x-frame-options': ['DENY'] }, []), null);
});

/** What Chromium 152 showed of the documents in each kind of iframe (fixtures/framing/site.cjs's `WAYS` and `SAID`). */
const ANOTHERS = ['nothing', 'no word of it', '*', 'HERE', 'HERE THERE', 'DENY, and HERE'];
const OWN = ['nothing', 'SAMEORIGIN', 'no word of it', "'self'", '*', 'HERE', 'HERE THERE', 'DENY, and HERE'];
// (An opaque origin around it, which is no site's: not even `*` names it.)
const IN_NONE = ['nothing', 'no word of it'];
const SHOWN = {
  "another site's": ANOTHERS,
  "its own site's": OWN,
  "its own site's, in another's page": ['nothing', 'no word of it', '*', 'HERE THERE'],
  "its own site's, in a srcdoc": OWN,
  "its own site's, sandboxed": OWN,
  "its own site's, in a sandboxed page": IN_NONE,
  "its own site's, in a sandboxed srcdoc": IN_NONE,
  "its own site's, in a data:": IN_NONE,
  // (Only the last answer counts.)
  'one sent on by a page that says it': ['nothing', 'DENY', 'SAMEORIGIN', 'in conflict', 'no word of it', "'self'", "'none'", '*', 'HERE', 'THERE', 'HERE THERE', 'DENY, and HERE'],
  'one sent on to': ANOTHERS,
};

test('a document is shown in an iframe only where it says it may be', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  assert.deepEqual(await appReport('framing', 'FRAMING'), SHOWN);
});

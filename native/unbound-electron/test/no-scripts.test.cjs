'use strict';
// What runs in an iframe whose sandbox gives no scripts, whatever its page puts in it and however (fixtures/no-scripts/site.cjs): what
// runs there in Chromium 159, the page's own functions alone. A mail reader shows so the letters it does not trust.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');
const CHROMIUM = require('./fixtures/no-scripts/chromium.json');

/** What runs in Chromium and not here: never more there than here. */
const FILLED = ["a sheet's onload", "an iframe's onload"];
// (A page of no script of its own but these: its host gives it a window without scripts.)
const ADDRESSES = ['a javascript: form', 'a javascript: link', 'a javascript: link of an area', 'an iframe of a javascript: address', "an svg's onload"];
const LACKING = {
  // (The page here reaches no iframe within such an iframe, which is not drawn while nothing runs in it.)
  'no scripts, by hand': ["a listener of the page's, an animation's end", "in its own iframe, a listener of the page's"],
  'scripts, innerHTML': FILLED,
  'scripts, insertAdjacentHTML': FILLED,
  'scripts, nodes brought in': FILLED,
  'scripts, nodes moved in': FILLED,
  'scripts, write': ["a sheet's onload", "an svg's onload"],
  'scripts, srcdoc': ADDRESSES,
  'scripts, a page': ADDRESSES,
  'scripts, by hand': ["a body's handler", 'a file made there', 'a module made there', 'a script made in the page', 'a script made there', "a script's onload", 'in its own iframe, a click',
    "in its own iframe, a listener of the page's", 'in its own iframe, a script', 'its location, a javascript: address', 'its src, a javascript: address'],
};
/** What throws here, and so does not run. */
const THROWS = /^in its own iframe, .*, threw TypeError$/;

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';
for (const sandbox of ['no scripts', 'scripts']) {
  test(`an iframe with ${sandbox}: what its page puts in it runs as in Chromium`, { skip, timeout: 120000 }, async () => {
    const found = await appReport('no-scripts', 'RAN', { NO_SCRIPTS_ONLY: sandbox }, 110000);
    for (const [name, theirs] of Object.entries(CHROMIUM.ran)) {
      if (!name.startsWith(`${sandbox},`)) continue;
      const lacking = LACKING[name] || [];
      assert.deepEqual(found[name].filter((r) => !THROWS.test(r)), theirs.filter((r) => !lacking.includes(r)), name);
    }
  });
}

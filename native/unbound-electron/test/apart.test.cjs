'use strict';
// What each kind of document a page holds may read of its site, as Chromium 152 lets it: one of an opaque origin (in a
// sandbox without allow-same-origin, at a data: URL, or within one of those) nothing, by any of a script's ways to ask; one
// of the site's own all of it. The site's page and another's hold the same document (fixtures/apart/site.cjs), which the
// reference Chromium went through for the answers expected here. A site puts in a sandbox what it does not trust, a mail's
// text or an advertisement: before, it asked as the page around it, with the user's cookies, and read their mail.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport, built } = require('./helpers.cjs');

const all = 'fetch SECRET, xhr SECRET, importScripts 1, import SECRET';
/** What the document read in Chromium 152 where it reads its site (every other step of the fixture: `refused`). */
const SITES = {
  fetch: 'SECRET',
  'fetch plain': 'SECRET',
  xhr: 'SECRET',
  'xhr with cookies': 'SECRET',
  'xhr at once': 'SECRET',
  'import()': 'SECRET',
  "the page's module": 'SECRET',
  "a module's import": 'SECRET',
  "a named script's import()": 'SECRET',
  "a module element's import()": 'SECRET',
  "a picture's pixels": 'SECRET',
  "a crossorigin picture's": 'SECRET',
  "the page's sheet": '.SECRET',
  "a sheet's rules": '.SECRET',
  'an answer posted for': 'SECRET',
  "the site's worker": 'SECRET',
  // (A data: URL's worker is of an opaque origin whatever its page's, and so are those it makes. A classic script runs for
  // any site: its page reads only that it ran.)
  "a data: worker's": 'importScripts 1',
  "a blob: worker's": all,
  "a data: worker's of a blob: one's": 'importScripts 1',
  "a blob: worker's of a data: one's": 'importScripts 1',
  'document.cookie': 'none=1',
  localStorage: 'SECRET',
};
/** And where it is another origin's to it. */
const NOTHING = {
  "a data: worker's": 'importScripts 1',
  "a blob: worker's": 'importScripts 1',
  "a data: worker's of a blob: one's": 'importScripts 1',
  "a blob: worker's of a data: one's": 'importScripts 1',
};
/** Its script did not run. */
const NOT_RUN = null;

const READ = {
  'its page': SITES,
  srcdoc: SITES,
  'about:blank': SITES,
  'blob:': { ...SITES, 'document.cookie': 'refused' },
  'sandboxed srcdoc': NOTHING,
  'data:': NOTHING,
  'sandboxed page': NOTHING,
  'srcdoc in a sandboxed srcdoc': NOTHING,
  'about:blank in a sandboxed srcdoc': NOT_RUN,
  'blob: in a sandboxed srcdoc': NOTHING,
  'its page in a sandboxed srcdoc': NOTHING,
  'its page in a sandboxed page': NOTHING,
  'srcdoc in a data:': NOTHING,
  'its page in a data:': { ...SITES, localStorage: 'refused' },
  'its page in a sandbox of no scripts': NOT_RUN,
  'srcdoc in a sandbox of no scripts': NOT_RUN,
  "a's page": NOTHING,
  "a's srcdoc": NOTHING,
  "a's sandboxed srcdoc": NOTHING,
  'sandboxed srcdoc, after its page': NOTHING,
  "a's page, after its page": NOTHING,
};

/** What ours does not read though Chromium gives it. */
const SHEET = { "the page's sheet": 'refused', "a sheet's rules": 'refused' }; // (`sheet.cssRules` is not made here.)
const OURS = {
  'its page': SHEET,
  // (A srcdoc's own address is not its page's here: its `origin` is `null`, it has no storage nor cookies of its own.)
  srcdoc: { ...SHEET, 'document.cookie': 'refused', localStorage: 'refused' },
  // (Its own address is not its page's here, as a srcdoc's; and it starts no worker.)
  'about:blank': {
    ...SHEET,
    'document.cookie': 'refused',
    localStorage: 'refused',
    ...Object.fromEntries(["the site's worker", "a data: worker's", "a blob: worker's", "a data: worker's of a blob: one's", "a blob: worker's of a data: one's"].map((k) => [k, 'refused'])),
  },
  // (The page around it reaches it here, and writes it; in Chromium it is of no origin but its own. It reads nothing of the site.)
  'about:blank in a sandboxed srcdoc': NOTHING,
  // (Runs no script here.)
  'blob:': NOT_RUN,
  'blob: in a sandboxed srcdoc': NOT_RUN,
  // (Chromium keeps a storage of its own for a site's page in another's; ours is that site's one.)
  'its page in a data:': { ...SHEET, localStorage: 'SECRET' },
};

/** Each request's words in Chromium 152 (its cookies, its Origin, its Sec-Fetch-Site), for a document of an opaque origin. */
const FROM_NONE = {
  private: '[none] from null cross-site',
  'private?plain': '[] from null cross-site',
  'private?xhr': '[] from null cross-site',
  'private?xhr-cookies': '[none] from null cross-site',
  'private?xhr-now': '[] from null cross-site',
  'private?post': '[none] from null cross-site',
  'private?beacon': '[none] from null cross-site',
  'private?worker': '[none] from null cross-site',
  'private?worker-xhr': '[] from null cross-site',
  'private.js': '[] from null cross-site',
  'private.js?page': '[] from null cross-site',
  'private.js?added': '[] from null cross-site',
  'private.js?element': '[] from null cross-site',
  // (The element's own request, a classic script's, then import()'s.)
  'private.js?named': '[] from null cross-site, [none] cross-site',
  'private.js?worker': '[] from null cross-site',
  'private.css': '[none] cross-site',
  'private.css?added': '[none] cross-site',
  'private.png': '[none] cross-site',
  'private.woff2': '[] from null cross-site',
  'private.mp3': '[none] from null cross-site',
};
/** Of no origin's document whose frame is of another site (`a`), and of the page of that site. */
const FROM_A = Object.fromEntries(Object.entries(FROM_NONE).map(([k, v]) => [k, v.replace('from null', 'from a')]));
Object.assign(FROM_A, {
  // (Its own worker's, and its data: one's.)
  'private?worker': '[none] from a cross-site, [none] from null cross-site',
  'private?worker-xhr': '[] from a cross-site, [] from null cross-site',
  'private.js?worker': '[] from a cross-site, [] from null cross-site',
});
/** For the site's own: with all of its cookies, but for what the workers of no origin ask. */
const FROM_SITE = {
  ...Object.fromEntries(Object.keys(FROM_NONE).map((k) => [k, '[user,none] same-origin'])),
  // (A script's POST and its beacon say their Origin, and so does a module; a font does in Chromium, not one FontFace
  // loads here, which goes as a fetch.)
  ...Object.fromEntries(['private?post', 'private?beacon', 'private.js', 'private.js?page', 'private.js?added', 'private.js?element'].map((k) => [k, '[user,none] from b same-origin'])),
  'private.js?named': '[user,none] from b same-origin, [user,none] same-origin',
  'private?worker': '[none] from null cross-site, [user,none] same-origin',
  'private?worker-xhr': '[] from null cross-site, [user,none] same-origin',
  'private.js?worker': '[] from null cross-site, [user,none] from b same-origin',
};
const ASKED = {
  'its page': FROM_SITE,
  srcdoc: FROM_SITE,
  'sandboxed srcdoc': FROM_NONE,
  'data:': FROM_NONE,
  'sandboxed page': FROM_NONE,
  'srcdoc in a sandboxed srcdoc': FROM_NONE,
  'its page in a sandboxed srcdoc': FROM_NONE,
  'its page in a sandboxed page': FROM_NONE,
  'srcdoc in a data:': FROM_NONE,
  // (Another site's page around it: of the user's cookies, only the one that says SameSite=None.)
  'its page in a data:': Object.fromEntries(Object.entries(FROM_SITE).map(([k, v]) => [k, v.replaceAll('[user,none]', '[none]')])),
  "a's page": FROM_A,
  "a's srcdoc": FROM_A,
  "a's sandboxed srcdoc": FROM_NONE,
};
/** Asked otherwise here, for nothing its page reads: a picture whose pixels are asked for (twice: to draw it, then for its
 * pixels), a script whose address does not end as one's (no Sec-Fetch-Site), and the site's own worker. */
const OTHERWISE = new Set(['private.png?cors', 'private.classic?worker', 'private.worker']);

/** `kinds`, each in the page that holds it: what it read, and how it asked. */
async function read(kinds) {
  const seen = await appReport('apart', 'APART', { APART_ONLY: kinds.join('|') });
  for (const kind of kinds) {
    const ours = kind in OURS && OURS[kind] === NOT_RUN ? NOT_RUN : (READ[kind] || OURS[kind]) && { ...READ[kind], ...OURS[kind] };
    const steps = Object.keys(seen[kind].read);
    if (ours === NOT_RUN) assert.deepEqual(steps, [], `${kind}: its script ran`);
    else assert.deepEqual(seen[kind].read, Object.fromEntries(steps.concat(Object.keys(ours)).map((k) => [k, ours[k] || 'refused'])), kind);
    if (!ASKED[kind]) continue;
    const asked = Object.entries(seen[kind].asked).filter(([k]) => !OTHERWISE.has(k));
    assert.deepEqual(Object.fromEntries(asked), ASKED[kind], `${kind}, its requests`);
  }
}

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';
const kinds = Object.keys(READ);
const opaque = kinds.filter((k) => ASKED[k] === FROM_NONE);
const others = kinds.filter((k) => /^a's|after|its page in a data/.test(k) && !opaque.includes(k));
test("a document of an opaque origin reads nothing of its page's site", { skip, timeout: 90000 }, () => read(opaque));
test("nor does another site's; and what a page was answered is no other document's", { skip, timeout: 90000 }, () => read(others));
test('a document of the site reads it, and one its sandbox gives no scripts runs none', { skip, timeout: 90000 }, () => read(kinds.filter((k) => !opaque.includes(k) && !others.includes(k))));

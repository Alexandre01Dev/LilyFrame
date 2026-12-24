'use strict';
// Whether an iframe's document may be shown within the pages around it, by what its answer says: X-Frame-Options, or the
// frame-ancestors of a Content-Security-Policy, which counts alone where there is one. A site says so against a page that
// lays its own over a button of the user's (clickjacking). As Chromium's AncestorThrottle and its
// content_security_policy.cc judge it, on the last answer, a redirect's own headers not looked at, every page around counted;
// test/framing.test.cjs has what Chromium 152 does with each. The policy itself is read and matched in csp.cjs.

const { valueOf, policiesIn, lets, partsOf } = require('./csp.cjs');

/** X-Frame-Options, read: `deny`, `sameorigin`, `allowall`, `invalid` (ignored), `conflict` (values that differ: refused), or null. */
function frameOptions(value) {
  if (value === null) return null;
  const said = new Set(value.split(',').map((v) => v.trim().toLowerCase()).map((v) => (['deny', 'sameorigin', 'allowall'].includes(v) ? v : 'invalid')));
  return said.size > 1 ? 'conflict' : [...said][0];
}

/**
 * Why the document at `url`, whose answer has `headers`, is not shown within pages of the origins `ancestors` (each page
 * around it, up to the window's), as Chromium's console says it; null when it is.
 */
function refusal(url, headers, ancestors) {
  const options = valueOf(headers, 'x-frame-options');
  const lists = policiesIn(headers).map((p) => p.directives.get('frame-ancestors')).filter(Boolean);
  if (!ancestors.length || (options === null && !lists.length)) return null;
  const self = new URL(url);
  const shown = `${self.origin}/`;
  if (lists.length) {
    const refused = lists.find((sources) => !ancestors.every((origin) => origin !== 'null' && lets('frame-ancestors', sources, partsOf(origin), partsOf(url))));
    return refused ? `Framing '${shown}' violates the following Content Security Policy directive: "frame-ancestors ${refused.join(' ') || "'none'"}". The request has been blocked.` : null;
  }
  const said = frameOptions(options);
  if (said === 'conflict') return `Refused to display '${shown}' in a frame because it set multiple 'X-Frame-Options' headers with conflicting values ('${options}'). Falling back to 'deny'.`;
  if (said === 'deny' || (said === 'sameorigin' && !ancestors.every((origin) => origin === self.origin))) return `Refused to display '${shown}' in a frame because it set 'X-Frame-Options' to '${said}'.`;
  return null;
}

module.exports = { refusal };

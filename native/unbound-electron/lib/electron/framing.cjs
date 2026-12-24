'use strict';
// Whether an iframe's document may be shown within the pages around it, by what its answer says: X-Frame-Options, or the
// frame-ancestors of a Content-Security-Policy, which counts alone where there is one. A site says so against a page that
// lays its own over a button of the user's (clickjacking). As Chromium's AncestorThrottle and its
// content_security_policy.cc judge it, on the last answer, a redirect's own headers not looked at, every page around counted;
// test/framing.test.cjs has what Chromium 152 does with each. Of the policy, nothing else is read here.

const PORTS = { 'http:': '80', 'https:': '443', 'ws:': '80', 'wss:': '443' };

/** A header's value, its lines joined by a comma (one an app's listener wrote in other letters counted), or null. */
function valueOf(headers, name) {
  const lines = Object.entries(headers || {}).filter(([k]) => k.toLowerCase() === name).flatMap(([, v]) => v);
  return lines.length ? lines.join(', ') : null;
}

/** X-Frame-Options, read: `deny`, `sameorigin`, `allowall`, `invalid` (ignored), `conflict` (values that differ: refused), or null. */
function frameOptions(value) {
  if (value === null) return null;
  const said = new Set(value.split(',').map((v) => v.trim().toLowerCase()).map((v) => (['deny', 'sameorigin', 'allowall'].includes(v) ? v : 'invalid')));
  return said.size > 1 ? 'conflict' : [...said][0];
}

/** One source of a list, `{ scheme, host, any (hosts that end so), port, path }` (each '' when not said); null for what is none. */
function sourceOf(text) {
  const m = /^(?:([a-z][a-z0-9+.-]*):(?:$|\/\/))?(.*)$/.exec(text.toLowerCase());
  const scheme = m[1] ? `${m[1]}:` : '';
  if (scheme && !m[2]) return text.endsWith(':') ? { scheme, host: '', any: true, port: '*', path: '' } : null;
  const h = /^(\*|(?:\*\.)?[a-z0-9-]+(?:\.[a-z0-9-]+)*\.?)(?::(\*|\d+))?(\/.*)?$/.exec(m[2]);
  if (!h) return null;
  const any = h[1].startsWith('*');
  // (A path is told apart by its letters' case; of its query and fragment, nothing.)
  const path = h[3] ? text.slice(text.length - h[3].length).split(/[?#]/)[0] : '';
  return { scheme, host: any ? h[1].slice(1) : h[1], any, port: h[2] === undefined || h[2] === '*' ? h[2] || '' : String(Number(h[2])), path };
}

/** Whether a source is `at`'s, an origin's URL, for a document at `self`: its scheme or a safer one, its host, its port. */
function matches(source, at, self) {
  const scheme = source.scheme || self.protocol;
  const safer = at.protocol !== scheme;
  if (safer && !(scheme === 'http:' && at.protocol === 'https:') && !(scheme === 'ws:' && at.protocol === 'wss:')) return false;
  if (source.any ? !at.hostname.endsWith(source.host) : at.hostname !== source.host) return false;
  // (An origin has no path: a source that names one, but `/`, is no origin's.)
  if (source.path && source.path !== '/') return false;
  const port = at.port || PORTS[at.protocol] || '';
  if (source.port === '*') return true;
  if (!source.port) return !at.port;
  return safer ? source.port === '80' && port === '443' : source.port === port;
}

/** The sources of the first frame-ancestors of each policy of `value` that has one. */
function ancestorLists(value) {
  const lists = [];
  for (const policy of (value || '').split(',')) {
    const directive = policy.split(';').map((d) => d.split(/[\t\n\f\r ]+/).filter(Boolean)).find(([name]) => name && name.toLowerCase() === 'frame-ancestors');
    if (directive) lists.push(directive.slice(1));
  }
  return lists;
}

function urlOf(origin) {
  try {
    return origin === 'null' ? null : new URL(origin);
  } catch {
    return null;
  }
}

/** Whether a list of sources lets the document at `self` be within a page of `origin` ('null', an opaque one: never). */
function allows(sources, origin, self) {
  const at = urlOf(origin);
  if (!at) return false;
  return sources.some((s) => {
    if (s === '*') return /^https?:$/.test(at.protocol) || at.protocol === self.protocol;
    if (s.toLowerCase() === "'self'") return matches({ scheme: self.protocol, host: self.hostname, any: false, port: self.port, path: '' }, at, self);
    const source = sourceOf(s);
    return !!source && matches(source, at, self);
  });
}

/**
 * Why the document at `url`, whose answer has `headers`, is not shown within pages of the origins `ancestors` (each page
 * around it, up to the window's), as Chromium's console says it; null when it is.
 */
function refusal(url, headers, ancestors) {
  const options = valueOf(headers, 'x-frame-options');
  const lists = ancestorLists(valueOf(headers, 'content-security-policy'));
  if (!ancestors.length || (options === null && !lists.length)) return null;
  const self = new URL(url);
  const shown = `${self.origin}/`;
  if (lists.length) {
    const refused = lists.find((sources) => !ancestors.every((origin) => allows(sources, origin, self)));
    return refused ? `Framing '${shown}' violates the following Content Security Policy directive: "frame-ancestors ${refused.join(' ') || "'none'"}". The request has been blocked.` : null;
  }
  const said = frameOptions(options);
  if (said === 'conflict') return `Refused to display '${shown}' in a frame because it set multiple 'X-Frame-Options' headers with conflicting values ('${options}'). Falling back to 'deny'.`;
  if (said === 'deny' || (said === 'sameorigin' && !ancestors.every((origin) => origin === self.origin))) return `Refused to display '${shown}' in a frame because it set 'X-Frame-Options' to '${said}'.`;
  return null;
}

module.exports = { refusal };

'use strict';
// What a Content-Security-Policy lets a document ask for: the policies of its answer's headers, read, and an address
// judged by the directive of what it is for. As Chromium reads them (services/network/public/cpp/content_security_policy,
// csp_source.cc, and Blink's of the same rules); test/csp.test.cjs has what Chromium 152 does with each. What needs the
// page's own text (an inline script, a nonce, a hash) is not judged here: `asks` says so.

/** What a directive that is not there leaves the word to, in turn (CSP3, "Get fetch directive fallback list"). */
const AFTER = {
  'script-src-elem': ['script-src', 'default-src'],
  'script-src-attr': ['script-src', 'default-src'],
  'style-src-elem': ['style-src', 'default-src'],
  'style-src-attr': ['style-src', 'default-src'],
  'worker-src': ['child-src', 'script-src', 'default-src'],
  'frame-src': ['child-src', 'default-src'],
};
for (const own of ['script-src', 'style-src', 'img-src', 'font-src', 'media-src', 'object-src', 'connect-src', 'manifest-src', 'child-src']) AFTER[own] = ['default-src'];
AFTER['form-action'] = AFTER['base-uri'] = [];

const DEFAULT_PORT = { http: '80', https: '443', ws: '80', wss: '443' };
const SAFER = { http: 'https', ws: 'wss' };

/** One source of a list: `{ scheme, host, any, port, path }`, each '' when not said (`any`: every host that ends so;
 *  `port` '*': every one); null for what is no address (a keyword, a nonce, what cannot be read). */
function sourceOf(text) {
  const only = /^([a-z][a-z0-9+.-]*):$/i.exec(text);
  if (only) return { scheme: only[1].toLowerCase(), host: '', any: false, port: '', path: '', whole: true };
  const m = /^(?:([a-z][a-z0-9+.-]*):\/\/)?(\*|(?:\*\.)?[a-z0-9-]+(?:\.[a-z0-9-]+)*\.?)(?::(\*|\d+))?(\/.*)?$/i.exec(text);
  if (!m) return null;
  const port = m[3] === undefined || m[3] === '*' ? m[3] || '' : String(Number(m[3]));
  const host = m[2].toLowerCase(), any = host.startsWith('*');
  let path = (m[4] || '').split(/[?#]/)[0];
  try {
    path = decodeURIComponent(path);
  } catch { /* as written */ }
  return { scheme: (m[1] || '').toLowerCase(), host: any ? host.slice(1) : host, any, port, path };
}

/** A header's value, its lines joined by a comma (one an app's listener wrote in other letters counted), or null. */
function valueOf(headers, name) {
  const lines = Object.entries(headers || {}).filter(([k]) => k.toLowerCase() === name).flatMap(([, v]) => v);
  return lines.length ? lines.join(', ') : null;
}

/** The policies of a header's value (null: none), each `{ directives: Map of a name to its words }`: a comma parts two of
 *  them, the first of a name counts, one with letters that are not ASCII is left out. */
function policiesOf(value) {
  const policies = [];
  for (const text of (value || '').split(',')) {
    const directives = new Map();
    for (const part of text.split(';')) {
      const [name, ...words] = part.split(/[\t\n\f\r ]+/).filter(Boolean);
      if (!name || directives.has(name.toLowerCase()) || /[^\t\n\f\r -~]/.test(part)) continue;
      directives.set(name.toLowerCase(), words);
    }
    if (directives.size) policies.push({ directives });
  }
  return policies;
}

/** What Chromium's own process judges, before any page has it: where an iframe and a form go, and who frames a document. The
 *  rest is judged by the page's renderer, whose matcher lets two things more through: a source of http on 443 stands for
 *  https, and 'self' for https on http's own port (Chromium 152, 56 lists on 42 addresses by each). */
const ITS_BROWSERS = new Set(['frame-src', 'form-action', 'frame-ancestors']);

/** How a source's port stands to an address's: 'no', 'any' (none said, or every one), 'exact', 'safer' (80 said, 443 asked). */
function portStands(port, scheme, at, strict) {
  if (port === '*') return 'any';
  const asked = at.port, own = asked || DEFAULT_PORT[at.scheme] || '';
  if (port === asked) return port === '' ? 'any' : 'exact';
  if ((port === '80' || ((port === '' || (port === '443' && !strict)) && scheme === 'http') || (port === '' && scheme === 'ws')) && own === '443') return 'safer';
  if (port === '') return own === DEFAULT_PORT[at.scheme] ? 'any' : 'no';
  return port !== own ? 'no' : strict ? 'exact' : 'any';
}

const hostStands = (source, host) => (source.any ? host.endsWith(source.host) : host === source.host);

function pathStands(path, at) {
  if (!path || path === '/') return true;
  let asked = at.path;
  try {
    asked = decodeURIComponent(asked);
  } catch { /* as written */ }
  return path.endsWith('/') ? asked.startsWith(path) : asked === path;
}

/** An address's parts, by which it is judged. */
function partsOf(url) {
  const u = new URL(url);
  return { scheme: u.protocol.slice(0, -1), host: u.hostname, port: u.port, path: u.pathname };
}

/** Whether the document at `self` (its parts; null: of no origin) lets a source stand for the address `at`. `sent`: a
 *  request was sent on there, and a source's path does not count (it would tell the page where to). */
function stands(source, at, self, sent, strict) {
  const scheme = source.scheme || (self ? self.scheme : '');
  const exact = scheme === at.scheme, safer = SAFER[scheme] === at.scheme;
  if (!exact && !safer) return false;
  if (source.whole) return true;
  const port = portStands(source.port, scheme, at, strict);
  if (port === 'no' || (safer && port === 'exact') || (port === 'safer' && !safer)) return false;
  return hostStands(source, at.host) && (sent || pathStands(source.path, at));
}

/** Whether `at` is the document's own origin's, or a safer way to it. */
function isSelf(at, self, strict) {
  if (!self || at.host !== self.host) return false;
  if (strict) return stands({ scheme: self.scheme, host: self.host, any: false, port: self.port, path: '' }, at, self, true, strict);
  const [mine, asked] = [self, at].map((p) => p.port || DEFAULT_PORT[p.scheme] || '');
  if (at.scheme === self.scheme) return mine === asked;
  const usual = (p) => !p.port || p.port === DEFAULT_PORT[p.scheme];
  return (mine === asked || (usual(self) && usual(at))) && (at.scheme === 'https' || at.scheme === 'wss' || self.scheme === 'http');
}

/** Whether the words of a directive for `name` let the document at `self` ask for `at`. */
function lets(name, words, at, self, sent) {
  const strict = ITS_BROWSERS.has(name);
  return words.some((word) => {
    // (`*` is the network's schemes and the document's own, an app's `app:` for one.)
    if (word === '*') return Object.hasOwn(DEFAULT_PORT, at.scheme) || (!!self && at.scheme === self.scheme);
    if (word.toLowerCase() === "'self'") return isSelf(at, self, strict);
    const source = sourceOf(word);
    return !!source && stands(source, at, self, sent, strict);
  });
}

/** The directive of `policy` that judges what `name` is for, `[its name, its words]`; null when none does. */
function directiveFor(policy, name) {
  const at = [name, ...AFTER[name]].find((n) => policy.directives.has(n));
  return at === undefined ? null : [at, policy.directives.get(at)];
}

/** What more than an address may let a script, a sheet or a worker through: its nonce, its hash (`integrity`), who put it in
 *  the page ('strict-dynamic'). */
const OF_THE_PAGE = /^'(?:nonce-|sha(?:256|384|512)-|strict-dynamic'$)/i;
const JUDGED_BY_MORE = new Set(['script-src-elem', 'style-src-elem', 'worker-src']);

/**
 * Which of `policies` refuses the document at `self` (its address; null for one of no origin) what is at `url`, asked for as
 * `name`'s ('img-src', 'script-src-elem'…): `{ policy, name, words }` of the first that does, null when none does. `sure`: a
 * directive that may let it through by what only the page knows (OF_THE_PAGE) refuses nothing.
 */
function refusal(policies, name, url, self, sent = false, sure = false) {
  if (!policies.length) return null;
  const at = partsOf(url), own = self ? partsOf(self) : null;
  for (const policy of policies) {
    const judge = directiveFor(policy, name);
    if (sure && judge && JUDGED_BY_MORE.has(name) && judge[1].some((word) => OF_THE_PAGE.test(word))) continue;
    if (judge && !lets(name, judge[1], at, own, sent)) return { policy, name: judge[0], words: judge[1] };
  }
  return null;
}

/** The directive a request is judged by, by what it is for, as Fetch names it (protocol.cjs, `destinationOf`). */
const FOR = {
  script: 'script-src-elem',
  style: 'style-src-elem',
  image: 'img-src',
  font: 'font-src',
  video: 'media-src',
  audio: 'media-src',
  worker: 'worker-src',
  iframe: 'frame-src',
  empty: 'connect-src',
};

/** The policies the document answered with `headers` is held to. */
const policiesIn = (headers) => policiesOf(valueOf(headers, 'content-security-policy'));

module.exports = { FOR, sourceOf, valueOf, policiesOf, policiesIn, directiveFor, lets, partsOf, refusal };

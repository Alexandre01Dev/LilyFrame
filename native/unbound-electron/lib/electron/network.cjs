'use strict';
// The network of an Electron app's windows: the main process makes their http and https requests, as Chromium's network
// service makes a renderer's. A window's page loaded from the web (`win.loadURL('https://…')`), its scripts, style
// sheets, images and fonts, and its fetch() and XMLHttpRequest are asked of the main process over the window's link
// (lib/electron/windows.cjs), which answers them here, through the window's session (lib/electron/protocol.cjs's
// respond: its webRequest listeners, its `protocol.handle('https')`, its cookies and its user agent).
//
// What is Chromium's here: the request headers a browser adds (Accept by the resource's type, Accept-Language,
// Referer by strict-origin-when-cross-origin, Origin, Cookie), the headers a page may not set itself (the forbidden
// ones) left out, redirects followed (the method changed as fetch's spec says; 20 at most), a network failure named by
// Chromium's error code (`net::ERR_NAME_NOT_RESOLVED`, -105), and CORS for a page's request to another origin
// (the preflight, Access-Control-Allow-Origin and -Credentials, the headers exposed); Fetch Metadata (Sec-Fetch-Site,
// -Mode, -Dest, -User: services/network/sec_header_helpers.cc), Accept-Encoding by what the response can be decoded
// from (gzip, deflate, br, zstd: net/http/http_request_headers.cc), a reload's Cache-Control
// (net/http/http_network_transaction.cc), and HTTP/2 when the server picks it by ALPN, as Chromium offers it
// (`h2`, `http/1.1`). The request is sent with exactly these headers, by Node's own http, https and http2 (send).
// The HTTP cache and the preflights remembered are the session's, before this file (http-cache.cjs, protocol.cjs).
// Not here: HTTP authentication's prompts, client certificates, a proxy (the
// requests go direct), Chromium's TLS stack (BoringSSL: Node's OpenSSL makes the connection, as it is), client hints
// (Sec-CH-UA: the engine has no navigator.userAgentData to agree with), and Upgrade-Insecure-Requests (the engine
// does not honour the CSP directive the header says it honours).
//
// The requests go through Node's own http, https and http2 (send), or through Chromium's own network when the process
// chose it (lib/electron/cronet.cjs, docs/cronet.md: the lilyframe_cronet package, LILYFRAME_CRONET, LILYFRAME_NETWORK).

const http = require('node:http');
const https = require('node:https');
const net = require('node:net');
const tls = require('node:tls');
const zlib = require('node:zlib');
const { PassThrough, Transform } = require('node:stream');
const { sameDomainOrHost } = require('./public-suffix.cjs');
const cronet = require('./cronet.cjs');

/**
 * The ports Chromium refuses to connect to, whatever the scheme (net/base/port_util.cc's kRestrictedPorts: Fetch's bad
 * ports, and 0). A request to one fails with ERR_UNSAFE_PORT (-312) before any connection, as URLRequestHttpJob's.
 * (An address without a port has its scheme's, 80 or 443, never one of these.)
 */
const RESTRICTED_PORTS = new Set([0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102, 103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465, 512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993, 995, 1719, 1720, 1723, 2049, 3659, 4045, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669, 6697, 10080]);

/** Chromium's network error codes (net/base/net_error_list.h) a failed request is told by. */
const NET_ERRORS = {
  FAILED: -2,
  ABORTED: -3,
  TIMED_OUT: -7,
  BLOCKED_BY_CLIENT: -20,
  BLOCKED_BY_RESPONSE: -27,
  BLOCKED_BY_CSP: -30,
  BLOCKED_BY_ORB: -32,
  CONNECTION_RESET: -101,
  CONNECTION_REFUSED: -102,
  NAME_NOT_RESOLVED: -105,
  INTERNET_DISCONNECTED: -106,
  SSL_PROTOCOL_ERROR: -107,
  ADDRESS_UNREACHABLE: -109,
  CONNECTION_TIMED_OUT: -118,
  TOO_MANY_REDIRECTS: -310,
  UNSAFE_REDIRECT: -311,
  UNSAFE_PORT: -312,
  INVALID_REDIRECT: -303,
  EMPTY_RESPONSE: -324,
  CONTENT_DECODING_FAILED: -330,
  CERT_COMMON_NAME_INVALID: -200,
  CERT_DATE_INVALID: -201,
  CERT_AUTHORITY_INVALID: -202,
  CERT_INVALID: -207,
  UNKNOWN_URL_SCHEME: -302,
};

/** A failure as Chromium names it: { errno, code } (`code` without `net::`). */
function failure(name) {
  return { errno: NET_ERRORS[name], code: `ERR_${name}` };
}

/** The error codes of a failed fetch (Node's: its cause, or the causes of an AggregateError), as Chromium's. */
function netError(e) {
  // Chromium's network names its failures itself.
  if (e && e.netError) return e.netError;
  const causes = [];
  for (let c = e; c && causes.length < 8; c = c.cause) {
    causes.push(c);
    if (Array.isArray(c.errors)) causes.push(...c.errors);
  }
  const codes = causes.map((c) => String((c && c.code) || '')).filter(Boolean);
  const messages = causes.map((c) => String((c && c.message) || '')).join(' ');
  const has = (...list) => codes.some((c) => list.includes(c));
  if (e && e.name === 'AbortError') return failure('ABORTED');
  if (has('ERR_CONTENT_DECODING_FAILED')) return failure('CONTENT_DECODING_FAILED');
  if (has('ERR_UNSAFE_PORT')) return failure('UNSAFE_PORT');
  if (has('ENOTFOUND', 'EAI_AGAIN', 'EAI_NONAME', 'EAI_NODATA')) return failure('NAME_NOT_RESOLVED');
  if (has('ECONNREFUSED')) return failure('CONNECTION_REFUSED');
  if (has('ECONNRESET', 'EPIPE', 'UND_ERR_SOCKET')) return failure('CONNECTION_RESET');
  if (has('ENETUNREACH', 'EHOSTUNREACH', 'EADDRNOTAVAIL')) return failure('ADDRESS_UNREACHABLE');
  if (has('ENETDOWN')) return failure('INTERNET_DISCONNECTED');
  if (has('UND_ERR_CONNECT_TIMEOUT', 'ETIMEDOUT')) return failure('CONNECTION_TIMED_OUT');
  if (has('UND_ERR_HEADERS_TIMEOUT', 'UND_ERR_BODY_TIMEOUT')) return failure('TIMED_OUT');
  if (has('ERR_TLS_CERT_ALTNAME_INVALID', 'HOSTNAME_MISMATCH')) return failure('CERT_COMMON_NAME_INVALID');
  if (has('CERT_HAS_EXPIRED', 'CERT_NOT_YET_VALID')) return failure('CERT_DATE_INVALID');
  if (has('DEPTH_ZERO_SELF_SIGNED_CERT', 'SELF_SIGNED_CERT_IN_CHAIN', 'UNABLE_TO_VERIFY_LEAF_SIGNATURE', 'UNABLE_TO_GET_ISSUER_CERT_LOCALLY', 'UNABLE_TO_GET_ISSUER_CERT', 'CERT_UNTRUSTED')) return failure('CERT_AUTHORITY_INVALID');
  if (codes.some((c) => c.startsWith('ERR_SSL') || c.startsWith('ERR_TLS'))) return failure('SSL_PROTOCOL_ERROR');
  if (/bad port/i.test(messages)) return failure('UNSAFE_PORT');
  if (has('UND_ERR_INFO') || /other side closed|socket hang up/i.test(messages)) return failure('EMPTY_RESPONSE');
  return failure('FAILED');
}

/** What a browser accepts for a resource of each webRequest type (Chromium's Accept). */
const ACCEPT = {
  mainFrame: 'text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7',
  subFrame: 'text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7',
  stylesheet: 'text/css,*/*;q=0.1',
  // (Windows reads an AVIF only with an extension of the Microsoft Store, and the page compiler passes over a picture's AVIF there: a
  // server that chooses by this header sends another format. A page's own Accept stays Chromium's, which some sites check.)
  image: `${process.platform === 'win32' ? '' : 'image/avif,'}image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8`,
};

/** Accept-Language for a locale (`fr-FR` → `fr-FR,fr;q=0.9`), as Chromium writes it from its languages. */
function acceptLanguage(locale) {
  const tag = String(locale || 'en-US').replace(/_/g, '-');
  const base = tag.split('-')[0];
  return base && base !== tag ? `${tag},${base};q=0.9` : tag;
}

/** Request headers a page may not set (fetch's forbidden request-headers): the browser's own. */
const FORBIDDEN_REQUEST = new Set([
  'accept-charset',
  'accept-encoding',
  'access-control-request-headers',
  'access-control-request-method',
  'connection',
  'content-length',
  'cookie',
  'cookie2',
  'date',
  'dnt',
  'expect',
  'host',
  'keep-alive',
  'origin',
  'referer',
  'set-cookie',
  'te',
  'trailer',
  'transfer-encoding',
  'upgrade',
  'via',
]);

function forbiddenRequestHeader(name) {
  const n = String(name).toLowerCase();
  return FORBIDDEN_REQUEST.has(n) || n.startsWith('proxy-') || n.startsWith('sec-');
}

/** The origin of an address (`null` for one without, an opaque origin). */
function originOf(url) {
  try {
    const o = new URL(url).origin;
    return o && o !== 'null' ? o : null;
  } catch {
    return null;
  }
}

const REFERRER_POLICIES = new Set([
  'no-referrer',
  'no-referrer-when-downgrade',
  'same-origin',
  'origin',
  'strict-origin',
  'origin-when-cross-origin',
  'strict-origin-when-cross-origin',
  'unsafe-url',
]);
/** The policy `word` is, as markup writes it; '' for none. `older`: the words older pages have for some count too, in a
 *  `<meta name=referrer>` and in an img's and an iframe's `referrerpolicy` (Chromium 152; in no other element's). */
function policyNamed(word, older = false) {
  const named = String(word ?? '').toLowerCase();
  const policy = (older && OLDER_WORDS[named]) || named;
  return REFERRER_POLICIES.has(policy) ? policy : '';
}
const OLDER_WORDS = { __proto__: null, never: 'no-referrer', default: 'strict-origin-when-cross-origin', always: 'unsafe-url', 'origin-when-crossorigin': 'origin-when-cross-origin' };

/** The policy an answer's Referrer-Policy header gives its document: the last of its words that is one, else ''. */
function referrerPolicyOf(headers) {
  let policy = '';
  for (const [name, value] of Object.entries(headers || {})) {
    if (name.toLowerCase() !== 'referrer-policy') continue;
    for (const word of String(value).split(',')) if (REFERRER_POLICIES.has(word.trim().toLowerCase())) policy = word.trim().toLowerCase();
  }
  return policy;
}

/**
 * The policy a request goes by: `said`, what its element or its page's `<meta name=referrer>` says (the window's host tells
 * which, electron.rs's `policy_of`); else what the answer of `asker` said, a WebContents, a frame or a page that was left
 * (its Referrer-Policy). A word that is no policy counts for nothing.
 */
function policyFor(asker, said) {
  return REFERRER_POLICIES.has(said) ? said : (asker && asker._referrerPolicy) || '';
}

/**
 * The Referer a request of `url` from a page at `from` carries (Referrer Policy, "determine request's referrer"; `policy`:
 * strict-origin-when-cross-origin, a browser's own, unless one is given), or null.
 */
function referrerFor(from, url, policy = '') {
  let f;
  let u;
  try {
    f = new URL(from);
    u = new URL(url);
  } catch {
    return null;
  }
  if (!/^https?:$/.test(f.protocol)) return null;
  const same = f.origin === u.origin;
  // (From a secure page to an insecure address: nothing, but by the policies that say so.)
  const lower = f.protocol === 'https:' && u.protocol === 'http:';
  if (policy === 'no-referrer' || (policy === 'same-origin' && !same)) return null;
  if (lower && !['origin', 'origin-when-cross-origin', 'unsafe-url'].includes(policy)) return null;
  f.hash = '';
  f.username = '';
  f.password = '';
  const whole = policy === 'unsafe-url' || policy === 'no-referrer-when-downgrade' || (same && policy !== 'origin' && policy !== 'strict-origin');
  // (A long one is its origin's alone: 4,096 characters at most, as Chromium's.)
  return whole && f.href.length <= 4096 ? f.href : f.origin + '/';
}

/** Request headers fetch's CORS lets through without a preflight (with a safe value). */
function simpleHeader(name, value) {
  const n = String(name).toLowerCase();
  if (n === 'accept' || n === 'accept-language' || n === 'content-language') return String(value).length <= 128;
  if (n === 'content-type') {
    const type = String(value).split(';')[0].trim().toLowerCase();
    return ['application/x-www-form-urlencoded', 'multipart/form-data', 'text/plain'].includes(type);
  }
  if (n === 'range') return /^bytes=\d+-\d*$/.test(String(value));
  return false;
}

/** Response headers a page reads of another origin's answer without Access-Control-Expose-Headers. */
const SAFE_RESPONSE = new Set(['cache-control', 'content-language', 'content-length', 'content-type', 'expires', 'last-modified', 'pragma']);

/** A header of a response's headers (lower-case keys) as a string, or ''. */
function header(headers, name) {
  const v = headers && headers[name];
  return v == null ? '' : Array.isArray(v) ? v.join(', ') : String(v);
}

/**
 * CORS's check of another origin's answer for a page at `origin` (fetch's CORS check): null when it passes, else what
 * the console says, as Chromium does.
 */
function corsCheck(url, origin, credentials, status, headers) {
  const allow = header(headers, 'access-control-allow-origin').trim();
  const from = `Access to fetch at '${url}' from origin '${origin}' has been blocked by CORS policy: `;
  if (!allow) return from + "No 'Access-Control-Allow-Origin' header is present on the requested resource.";
  if (allow === '*' ? credentials === 'include' : allow !== origin) {
    return allow === '*'
      ? from + "The value of the 'Access-Control-Allow-Origin' header in the response must not be the wildcard '*' when the request's credentials mode is 'include'."
      : from + `The 'Access-Control-Allow-Origin' header has a value '${allow}' that is not equal to the supplied origin.`;
  }
  if (credentials === 'include' && header(headers, 'access-control-allow-credentials').trim() !== 'true') {
    return from + "The value of the 'Access-Control-Allow-Credentials' header in the response is '' which must be 'true' when the request's credentials mode is 'include'.";
  }
  return null;
}

/** Another origin's answer's headers as the page reads them: the safe ones and those it exposes. */
function exposedHeaders(headers, credentials) {
  const list = header(headers, 'access-control-expose-headers')
    .split(',')
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);
  const all = list.includes('*') && credentials !== 'include';
  const out = {};
  for (const [k, v] of Object.entries(headers || {})) {
    const n = k.toLowerCase();
    if (n === 'set-cookie' || n === 'set-cookie2') continue;
    if (SAFE_RESPONSE.has(n) || all || list.includes(n)) out[k] = v;
  }
  return out;
}

/**
 * Whether a page's request to another origin needs a preflight (not a simple request): its method other than GET,
 * HEAD or POST, or a header that is not CORS-safelisted. Returns the names to preflight ([] for none), or null when the
 * method itself needs one with no header.
 */
function preflightNeeds(method, headers) {
  const names = Object.entries(headers || {})
    .filter(([k, v]) => !simpleHeader(k, v) && k.toLowerCase() !== 'user-agent')
    .map(([k]) => k.toLowerCase())
    .sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  const simpleMethod = ['GET', 'HEAD', 'POST'].includes(method);
  return { needed: !simpleMethod || names.length > 0, names };
}

/** Whether a preflight's answer lets the request through (fetch's CORS-preflight fetch): null, or what the console says. */
function preflightCheck(url, origin, credentials, method, names, status, headers) {
  const from = `Access to fetch at '${url}' from origin '${origin}' has been blocked by CORS policy: Response to preflight request doesn't pass access control check: `;
  if (status < 200 || status > 299) return from + 'It does not have HTTP ok status.';
  const failed = corsCheck(url, origin, credentials, status, headers);
  if (failed) return failed.replace('has been blocked by CORS policy: ', 'has been blocked by CORS policy: Response to preflight request doesn\'t pass access control check: ');
  const list = (name) =>
    header(headers, name)
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
  const methods = list('access-control-allow-methods');
  const wildcard = credentials !== 'include';
  if (!['GET', 'HEAD', 'POST'].includes(method) && !methods.includes(method) && !(wildcard && methods.includes('*'))) {
    return `Access to fetch at '${url}' from origin '${origin}' has been blocked by CORS policy: Method ${method} is not allowed by Access-Control-Allow-Methods in preflight response.`;
  }
  const allowed = list('access-control-allow-headers').map((s) => s.toLowerCase());
  for (const n of names) {
    if (!allowed.includes(n) && !(wildcard && allowed.includes('*') && n !== 'authorization')) {
      return `Access to fetch at '${url}' from origin '${origin}' has been blocked by CORS policy: Request header field ${n} is not allowed by Access-Control-Allow-Headers in preflight response.`;
    }
  }
  return null;
}

/** Whether an address is of this machine (net::IsLocalhost): localhost, a name under .localhost, 127/8, ::1. */
function isLocalhost(u) {
  const host = u.hostname.toLowerCase().replace(/\.$/, '');
  if (host === 'localhost' || host.endsWith('.localhost') || host === '[::1]') return true;
  return /^127\.\d+\.\d+\.\d+$/.test(host);
}

/** The app's folder, where its froglet.fletproj may list lilyframe_cronet (read once, on the first request). */
function appFolder() {
  return require('./app.cjs').app.getAppPath();
}

/**
 * Whether an address is potentially trustworthy (services/network/public/cpp/is_potentially_trustworthy.cc): https and
 * wss, or http and ws to this machine. Only such addresses are sent Fetch Metadata, br and zstd.
 */
function potentiallyTrustworthy(url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return false;
  }
  if (u.protocol === 'https:' || u.protocol === 'wss:') return true;
  return (u.protocol === 'http:' || u.protocol === 'ws:') && isLocalhost(u);
}

/**
 * The Accept-Encoding a request is sent with when it has none (net/http/http_request_headers.cc,
 * SetAcceptEncodingIfMissing): `identity` for a Range request; gzip and deflate; br and zstd only over https or to this
 * machine, where no proxy sees the bytes. Each is one send() decodes. null when the request already has one.
 */
function acceptEncoding(url, headers) {
  const names = Object.keys(headers || {}).map((k) => k.toLowerCase());
  if (names.includes('accept-encoding')) return null;
  if (names.includes('range')) return 'identity';
  let u;
  try {
    u = new URL(url);
  } catch {
    return 'gzip, deflate';
  }
  return u.protocol === 'https:' || u.protocol === 'wss:' || isLocalhost(u) ? 'gzip, deflate, br, zstd' : 'gzip, deflate';
}

/**
 * How `target` stands to `initiator`, as services/network/sec_header_helpers.cc's SecFetchSiteHeaderValue tells it:
 * 'same-origin'; 'same-site' for the same scheme and the same host or registrable domain
 * (net::registry_controlled_domains::SameDomainOrHost, INCLUDE_PRIVATE_REGISTRIES: the public suffix list with its
 * private section, public-suffix.cjs); 'cross-site' otherwise. An opaque initiator has no host, so it is cross-site.
 * So `a.example.com` and `b.example.com` are one site, while `a.github.io` and `b.github.io`, or `a.co.uk` and
 * `b.co.uk`, are two. An IP address or `localhost` is compared by its host alone.
 */
function originRelation(target, initiator) {
  let t;
  let i;
  try {
    t = new URL(target);
    i = new URL(initiator);
  } catch {
    return 'cross-site';
  }
  if (t.origin !== 'null' && t.origin === i.origin) return 'same-origin';
  if (i.origin === 'null' || t.protocol !== i.protocol) return 'cross-site';
  return sameDomainOrHost(t.hostname, i.hostname) ? 'same-site' : 'cross-site';
}

/** The order of the three relations, the furthest one of a chain winning (sec_header_helpers.cc). */
const RELATIONS = ['same-origin', 'same-site', 'cross-site'];

/**
 * A request's Fetch Metadata headers, as Chromium's network service sets them on each request and each redirect
 * (services/network/sec_header_helpers.cc, SetFetchMetadataHeaders), or null for an address that is not potentially
 * trustworthy, which is sent none. `chain`: the addresses the request was at before `url` (its redirects);
 * `initiator`: the address of the document that asked (none for the browser's own request: Sec-Fetch-Site `none`);
 * `mode` and `destination` the request's (fetch's: `navigate` and `document` for a page); `userActivation` true only
 * for a navigation the user's gesture started (Sec-Fetch-User).
 */
function fetchMetadata(url, { chain = [], initiator = null, mode, destination, userActivation = false } = {}) {
  if (!potentiallyTrustworthy(url)) return null;
  let site = 'none';
  if (initiator) {
    let worst = 0;
    for (const at of [...chain, url]) worst = Math.max(worst, RELATIONS.indexOf(originRelation(at, initiator)));
    site = RELATIONS[worst];
  }
  const out = { 'Sec-Fetch-Site': site, 'Sec-Fetch-Mode': mode };
  if (userActivation) out['Sec-Fetch-User'] = '?1';
  out['Sec-Fetch-Dest'] = destination || 'empty';
  return out;
}

/** How long a request may wait for the network before it fails (Chromium has none for a page; the window's link waits 30 s). */
const REQUEST_TIMEOUT_MS = 28000;
/** How long a streamed request (the main process's own) may wait for its headers: undici's headersTimeout, as before. Its
 * body has no timeout, as Chromium's. */
const STREAM_HEADERS_TIMEOUT_MS = 300000;
/** How long an HTTP/2 connection is kept with no request on it. */
const H2_IDLE_MS = 120000;

/** What a TLS connection offers by ALPN, as Chromium offers it (net/socket/ssl_client_socket.cc's next protos). */
const ALPN = ['h2', 'http/1.1'];

/**
 * How much an HTTP/2 server may send before it is told it was read, a stream and the whole connection: Chromium's
 * (http_network_session.cc, spdy_session.h). With the protocol's own 64 KB a connection gave 64 KB a round trip: the
 * 275 sheets and 311 scripts Discord's sign-in page names took 3.5 s to come, at 20 ms from its server.
 */
const H2_STREAM_WINDOW = 6 * 1024 * 1024;
const H2_SESSION_WINDOW = 15 * 1024 * 1024;
const H2_SETTINGS = { headerTableSize: 65536, enablePush: false, initialWindowSize: H2_STREAM_WINDOW, maxHeaderListSize: 262144 };

/**
 * What a request over HTTP/2 says of its place among the others (RFC 9218), by its destination, as Chromium does: what
 * the first picture waits for comes before the scripts, and those before the pictures.
 */
const H2_PRIORITY = { document: 'u=0, i', iframe: 'u=0, i', style: 'u=0', font: 'u=0', script: 'u=1', empty: 'u=1, i', image: 'i', video: 'i', audio: 'i' };

/** The HTTP/2 connections, one per origin, its requests multiplexed on it as Chromium's SpdySessionPool does. */
const h2Sessions = new Map();

function liveSession(origin) {
  const s = h2Sessions.get(origin);
  if (s && !s.closed && !s.destroyed && !s.unboundSocket.destroyed) return s;
  if (s) h2Sessions.delete(origin);
  return null;
}

/** A TLS connection whose server picked `h2` becomes the origin's HTTP/2 connection (or goes, when it has one). */
function adoptSession(origin, socket) {
  if (liveSession(origin)) {
    socket.destroy();
    return;
  }
  const session = require('node:http2').connect(origin, { createConnection: () => socket, settings: H2_SETTINGS, maxSessionMemory: 64 });
  session.once('connect', () => {
    if (!session.destroyed) session.setLocalWindowSize(H2_SESSION_WINDOW);
  });
  session.unboundActive = 0;
  // (Whether its server has been heard on it, what Chromium's SpdySession::IsReused reads: see lostRequest.)
  session.unboundHeard = false;
  session.once('remoteSettings', () => (session.unboundHeard = true));
  session.unboundSocket = socket;
  const drop = () => {
    if (h2Sessions.get(origin) === session) h2Sessions.delete(origin);
  };
  session.on('error', drop);
  session.on('goaway', drop);
  session.on('close', drop);
  session.setTimeout(H2_IDLE_MS, () => {
    if (!session.unboundActive) session.close();
  });
  session.unref();
  h2Sessions.set(origin, session);
}

/** The connections opened ahead (`preconnect`) to origins that speak HTTP/1.1, each kept a moment for its first request. */
const spareSockets = new Map();
const SPARE_MS = 10000;
const MOST_SPARES = 8;

function spareSocket(origin) {
  const spare = spareSockets.get(origin);
  if (!spare) return null;
  spareSockets.delete(origin);
  clearTimeout(spare.timer);
  spare.socket.removeListener('close', spare.gone);
  spare.socket.removeListener('error', spare.gone);
  if (spare.socket.destroyed || !spare.socket.writable) return null;
  spare.socket.ref();
  return spare.socket;
}

/**
 * A connection to an https address's origin opened before its first request (Session.preconnect, Chromium's
 * preconnect): its name, its TCP and its TLS cost three round trips, half a second to a far server. Nothing is sent
 * on it, no cookie and no address but the host's name. Nothing where one is open, or is being opened.
 */
function preconnect(url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return;
  }
  const { origin } = u;
  if (u.protocol !== 'https:' || (u.port !== '' && RESTRICTED_PORTS.has(Number(u.port)))) return;
  if (liveSession(origin) || probing.has(origin) || spareSockets.has(origin) || spareSockets.size >= MOST_SPARES) return;
  if (Object.keys(httpsAgent.freeSockets).some((name) => name.startsWith(`${u.hostname}:${u.port || 443}:`))) return;
  const opened = new Promise((resolve) => {
    const hostname = u.hostname.replace(/^\[|\]$/g, '');
    const socket = tls.connect({ host: hostname, port: Number(u.port) || 443, servername: net.isIP(hostname) ? '' : hostname, ALPNProtocols: ALPN });
    const gone = () => {
      clearTimeout(timer);
      if (spareSockets.get(origin)?.socket === socket) spareSockets.delete(origin);
      socket.destroy();
      resolve();
    };
    const timer = setTimeout(gone, SPARE_MS);
    timer.unref();
    // (What is wrong with it, the request itself will say.)
    socket.on('error', gone);
    socket.once('close', gone);
    socket.once('secureConnect', () => {
      if (socket.alpnProtocol === 'h2') {
        clearTimeout(timer);
        socket.removeListener('close', gone);
        socket.removeListener('error', gone);
        adoptSession(origin, socket);
      } else {
        socket.unref();
        spareSockets.set(origin, { socket, timer, gone });
      }
      resolve();
    });
  });
  // (A request made meanwhile waits for it, as for a first request's: `probing`.)
  probing.set(origin, opened);
  opened.then(() => {
    if (probing.get(origin) === opened) probing.delete(origin);
  });
}

/**
 * The https connections of HTTP/1.1, kept alive between requests: each made with ALPN offering h2 and http/1.1, as
 * Chromium's are. One whose server picks h2 is handed to the HTTP/2 connections, and the request it was made for is
 * sent there instead (UNBOUND_H2).
 */
class AlpnAgent extends https.Agent {
  createConnection(options, callback) {
    const ready = spareSocket(options.unboundOrigin);
    if (ready) {
      callback(null, ready);
      return;
    }
    const socket = tls.connect({
      host: options.host,
      port: options.port,
      servername: options.servername,
      ALPNProtocols: ALPN,
    });
    let told = false;
    const tell = (e, s) => {
      if (told) return;
      told = true;
      callback(e, s);
    };
    const failed = (e) => tell(e);
    socket.once('error', failed);
    socket.once('secureConnect', () => {
      socket.removeListener('error', failed);
      if (socket.alpnProtocol === 'h2') {
        adoptSession(options.unboundOrigin, socket);
        tell(Object.assign(new Error('the server speaks HTTP/2'), { code: 'UNBOUND_H2' }));
      } else tell(null, socket);
    });
  }
}

// (Six connections to an origin at most, as Chromium: a page asks for its images all at once.)
const httpAgent = new http.Agent({ keepAlive: true, maxSockets: 6 });
const httpsAgent = new AlpnAgent({ keepAlive: true, maxSockets: 6 });

/** The first request to an origin whose protocol is not known yet: the others wait for it (one connection, not many). */
const probing = new Map();

/**
 * The headers of a request in the order Chromium's HttpNetworkTransaction builds them (BuildRequestHeaders): Host,
 * Connection, Content-Length (a POST or PUT has one, 0 when empty), a reload's Cache-Control (LOAD_VALIDATE_CACHE:
 * `max-age=0`; LOAD_BYPASS_CACHE: Pragma and Cache-Control `no-cache`), then the request's own, each replacing one of
 * these by its name. [[name, value], …].
 */
function wireHeaders(u, upper, headers, length, cache) {
  const list = [
    ['Host', u.host],
    ['Connection', 'keep-alive'],
  ];
  if (length !== null) list.push(['Content-Length', String(length)]);
  else if (upper === 'POST' || upper === 'PUT') list.push(['Content-Length', '0']);
  if (cache === 'bypass') list.push(['Pragma', 'no-cache'], ['Cache-Control', 'no-cache']);
  else if (cache === 'validate') list.push(['Cache-Control', 'max-age=0']);
  for (const [k, v] of Object.entries(headers || {})) {
    if (v == null) continue;
    const value = Array.isArray(v) ? v.map(String).join(', ') : String(v);
    const at = list.findIndex(([n]) => n.toLowerCase() === k.toLowerCase());
    if (at >= 0) list[at] = [k, value];
    else list.push([k, value]);
  }
  return list;
}

/** Connection-specific headers HTTP/2 does not carry (RFC 9113 §8.2.2; Host is its :authority). */
const NOT_H2 = new Set(['host', 'connection', 'keep-alive', 'proxy-connection', 'transfer-encoding', 'upgrade']);

/**
 * The longest body gathered whole here, as it comes and once decoded: what a window may be given (transport.cjs's MAX_BYTES).
 * Without it, 492 bytes compressed twice were 200 MB of this process's, and a page could end the app with a few more.
 */
const MOST_BYTES = 384 * 1024 * 1024;
const tooLong = () => new RangeError(`an answer of more than ${MOST_BYTES} bytes`);

const zlibCall = (fn, bytes, options) => new Promise((resolve, reject) => fn(bytes, { maxOutputLength: MOST_BYTES, ...options }, (e, out) => (e ? reject(e) : resolve(out))));

/**
 * A response's body decoded from its Content-Encoding (net/filter: gzip and x-gzip, deflate with or without its zlib
 * wrapper, br, zstd; a truncated gzip or deflate stream given as far as it goes, as Chromium does). { bytes, decoded }:
 * an encoding Chromium does not know leaves the body as it came (decoded false). Throws ERR_CONTENT_DECODING_FAILED.
 */
async function decodeBody(bytes, encoding) {
  const list = String(encoding || '')
    .split(',')
    .map((s) => s.trim().toLowerCase())
    .filter((s) => s && s !== 'identity');
  if (!list.length || !bytes.length) return { bytes, decoded: true };
  let out = bytes;
  try {
    for (const name of list.reverse()) {
      const sync = { finishFlush: zlib.constants.Z_SYNC_FLUSH };
      if (name === 'gzip' || name === 'x-gzip') out = await zlibCall(zlib.gunzip, out, sync);
      else if (name === 'deflate') {
        // (With its zlib header, RFC 1950, or without it, raw RFC 1951, as servers send both.)
        const wrapped = out.length >= 2 && (out[0] & 0x0f) === 8 && ((out[0] << 8) | out[1]) % 31 === 0;
        out = await zlibCall(wrapped ? zlib.inflate : zlib.inflateRaw, out, sync);
      } else if (name === 'br') out = await zlibCall(zlib.brotliDecompress, out, { finishFlush: zlib.constants.BROTLI_OPERATION_FLUSH });
      else if (name === 'zstd') out = await zlibCall(zlib.zstdDecompress, out);
      else return { bytes, decoded: false };
    }
  } catch (e) {
    throw Object.assign(new Error(`the body could not be decoded (${list.join(', ')}): ${e.message}`), { code: 'ERR_CONTENT_DECODING_FAILED', cause: e });
  }
  return { bytes: out, decoded: true };
}

/** A response's headers as respond's answers have them (lower-case names, repeated ones joined), its Set-Cookie apart. */
async function answerOf(status, statusText, pairs, chunks, upper) {
  const headers = {};
  const setCookies = [];
  for (const [k, v] of pairs) {
    const name = k.toLowerCase();
    if (name.startsWith(':')) continue;
    if (name === 'set-cookie') {
      setCookies.push(...(Array.isArray(v) ? v : [v]).map(String));
      continue;
    }
    const value = Array.isArray(v) ? v.join(', ') : String(v);
    headers[name] = name in headers ? `${headers[name]}, ${value}` : value;
  }
  const raw = upper === 'HEAD' || status === 204 || status === 304 ? Buffer.alloc(0) : Buffer.concat(chunks);
  const { bytes, decoded } = await decodeBody(raw, headers['content-encoding']);
  if (decoded) delete headers['content-encoding'];
  delete headers['content-length'];
  return { status, statusText: statusText || '', headers, setCookies, bytes };
}

/** The names of a Content-Encoding to undo, the outermost last (identity left out). */
function encodingsOf(encoding) {
  return String(encoding || '')
    .split(',')
    .map((s) => s.trim().toLowerCase())
    .filter((s) => s && s !== 'identity');
}

/** A Transform inflating deflate with its zlib wrapper or without it, told by its first two bytes (as decodeBody). */
function inflateEither() {
  let inner = null;
  let head = Buffer.alloc(0);
  const start = (bytes, callback) => {
    const wrapped = bytes.length >= 2 && (bytes[0] & 0x0f) === 8 && ((bytes[0] << 8) | bytes[1]) % 31 === 0;
    const sync = { finishFlush: zlib.constants.Z_SYNC_FLUSH };
    inner = wrapped ? zlib.createInflate(sync) : zlib.createInflateRaw(sync);
    inner.on('data', (d) => out.push(d));
    inner.on('error', (e) => out.destroy(e));
    inner.write(bytes, () => callback());
  };
  const out = new Transform({
    transform(chunk, _encoding, callback) {
      if (inner) return inner.write(chunk, () => callback());
      head = Buffer.concat([head, chunk]);
      if (head.length < 2) return callback();
      start(head, callback);
    },
    flush(callback) {
      const end = () => {
        inner.once('end', () => callback());
        inner.end();
      };
      if (inner) end();
      else if (head.length) start(head, end);
      else callback();
    },
  });
  return out;
}

/**
 * A response's body as it comes, decoded from its Content-Encoding as decodeBody decodes it whole: { stream, decoded }.
 * A decoder's failure fails the stream with ERR_CONTENT_DECODING_FAILED; the stream destroyed early (a cancelled body)
 * cuts the connection's response.
 */
function decodeStream(source, encoding) {
  const list = encodingsOf(encoding);
  if (!list.length) return { stream: source, decoded: true };
  const stages = [];
  for (const name of list.slice().reverse()) {
    if (name === 'gzip' || name === 'x-gzip') stages.push(zlib.createGunzip({ finishFlush: zlib.constants.Z_SYNC_FLUSH }));
    else if (name === 'deflate') stages.push(inflateEither());
    else if (name === 'br') stages.push(zlib.createBrotliDecompress({ finishFlush: zlib.constants.BROTLI_OPERATION_FLUSH }));
    else if (name === 'zstd') stages.push(zlib.createZstdDecompress());
    else return { stream: source, decoded: false };
  }
  const out = new PassThrough();
  const all = [source, ...stages];
  const fail = (e, decoding) => {
    for (const x of all) x.destroy();
    out.destroy(decoding ? Object.assign(new Error(`the body could not be decoded (${list.join(', ')}): ${e.message}`), { code: 'ERR_CONTENT_DECODING_FAILED', cause: e }) : e);
  };
  source.on('error', (e) => fail(e, false));
  for (const stage of stages) stage.on('error', (e) => fail(e, true));
  out.on('close', () => {
    if (!out.readableEnded) for (const x of all) x.destroy();
  });
  let at = source;
  for (const stage of stages) at = at.pipe(stage);
  at.pipe(out);
  return { stream: out, decoded: true };
}

/** answerOf's answer with its body as it comes: `stream` (a Readable, decoded; null for HEAD, 204 and 304) for `bytes`. */
function streamAnswerOf(status, statusText, pairs, source, upper) {
  const headers = {};
  const setCookies = [];
  for (const [k, v] of pairs) {
    const name = k.toLowerCase();
    if (name.startsWith(':')) continue;
    if (name === 'set-cookie') {
      setCookies.push(...(Array.isArray(v) ? v : [v]).map(String));
      continue;
    }
    const value = Array.isArray(v) ? v.join(', ') : String(v);
    headers[name] = name in headers ? `${headers[name]}, ${value}` : value;
  }
  if (upper === 'HEAD' || status === 204 || status === 304) {
    source.resume();
    delete headers['content-length'];
    return { status, statusText: statusText || '', headers, setCookies, stream: null };
  }
  // (Its length as the reader will have it, where the server said it: `length`.)
  const length = encodingsOf(headers['content-encoding']).length ? 0 : Number(headers['content-length']) || 0;
  const { stream, decoded } = decodeStream(source, headers['content-encoding']);
  if (decoded) {
    delete headers['content-encoding'];
    delete headers['content-length'];
  }
  return { status, statusText: statusText || '', headers, setCookies, stream, length };
}

/** How many times a request its server refused is sent again (http_network_transaction.cc, kMaxRetryAttempts). */
const REFUSED_AGAIN = 2;

/** A failure a request on a connection kept alive or shared may meet when the server closed it meanwhile: sent again. */
function staleConnection(e) {
  const code = String((e && e.code) || '');
  return ['ECONNRESET', 'EPIPE', 'ERR_HTTP2_GOAWAY_SESSION', 'ERR_HTTP2_INVALID_SESSION', 'ERR_HTTP2_STREAM_CANCEL', 'UNBOUND_REFUSED_STREAM'].includes(code);
}

/**
 * Whether a request over HTTP/2 that ended before its answer is sent again, as HttpNetworkTransaction does (measured
 * beside Chromium 152): a stream its server refused was not looked at, and is (REFUSED_STREAM, or a GOAWAY that leaves
 * it out); one whose connection went away is when that connection had been heard before the request (`heard`), for its
 * server may have closed it meanwhile; one reset for any other reason is not. Node says a refused stream by an `error`
 * of its own code and a connection that closed by `close` alone: both are read here.
 */
function lostRequest(session, stream, heard, e) {
  const { constants } = require('node:http2');
  if (stream.rstCode === constants.NGHTTP2_REFUSED_STREAM) return Object.assign(e, { code: 'UNBOUND_REFUSED_STREAM', unboundStale: true });
  const code = String(e.code || '');
  const gone = session.destroyed || session.unboundSocket.destroyed || code === 'ECONNRESET' || code === 'EPIPE';
  e.unboundStale = gone ? heard : staleConnection(e);
  return e;
}

const timedOut = () => Object.assign(new Error('timed out'), { code: 'ETIMEDOUT' });
/** The error of an answer that began (its status and headers came) and did not come to its end. */
const cutShort = (e) => Object.assign(e, { unboundCut: true });
/** The error of a request its signal aborted (netError: ABORTED, -3). */
const abortedError = () => Object.assign(new Error('The operation was aborted.'), { name: 'AbortError', code: 'ABORT_ERR' });
/** `abort()` called when `signal` aborts, until `done()`; nothing without a signal. */
function onAbort(signal, abort) {
  if (!signal) return () => {};
  signal.addEventListener('abort', abort, { once: true });
  return () => signal.removeEventListener('abort', abort);
}

/** One request over HTTP/1.1 (http, or https whose server picked it), on a connection kept alive. */
/** An answer told to who listens to it as it comes (`heard`, protocol.cjs), beside who waits for it whole. */
function hear(heard, u, status, statusText, pairs, source) {
  const headers = {};
  const setCookies = [];
  for (const [k, v] of pairs) {
    const name = String(k).toLowerCase();
    if (name === 'set-cookie') setCookies.push(...[].concat(v).map(String));
    else if (name[0] !== ':') headers[name] = headers[name] === undefined ? String(v) : `${headers[name]}, ${v}`;
  }
  heard.head(u.href, status, statusText || '', headers, setCookies);
  source.on('data', (c) => heard.body(c));
}

/**
 * One request over HTTP/1.1 (a connection kept alive by the agent; over TLS, ALPN's first, AlpnAgent). `opts`:
 * { signal, stream }. Its answer once its body is whole (answerOf), or, with `stream`, as soon as its headers come, its
 * body a Readable (streamAnswerOf).
 */
function sendHttp1(u, upper, list, payload, opts = {}) {
  return new Promise((resolve, reject) => {
    const secure = u.protocol === 'https:';
    const hostname = u.hostname.replace(/^\[|\]$/g, '');
    let answered = false;
    const req = (secure ? https : http).request({
      host: hostname,
      port: u.port || (secure ? 443 : 80),
      method: upper,
      path: u.pathname + u.search,
      headers: list.flat(),
      agent: secure ? httpsAgent : httpAgent,
      servername: net.isIP(hostname) ? '' : hostname,
      unboundOrigin: u.origin,
    });
    const timer = setTimeout(() => req.destroy(timedOut()), opts.stream ? STREAM_HEADERS_TIMEOUT_MS : REQUEST_TIMEOUT_MS);
    const done = onAbort(opts.signal, () => req.destroy(abortedError()));
    req.on('error', (e) => {
      clearTimeout(timer);
      if (answered && opts.stream) return;
      done();
      if (!answered && req.reusedSocket && staleConnection(e)) e.unboundStale = true;
      reject(answered ? cutShort(e) : e);
    });
    req.on('response', (res) => {
      answered = true;
      const pairs = [];
      for (let i = 0; i + 1 < res.rawHeaders.length; i += 2) pairs.push([res.rawHeaders[i], res.rawHeaders[i + 1]]);
      if (opts.stream) {
        clearTimeout(timer);
        res.on('close', done);
        resolve(streamAnswerOf(res.statusCode, res.statusMessage, pairs, res, upper));
        return;
      }
      const chunks = [];
      let size = 0;
      if (opts.heard) hear(opts.heard, u, res.statusCode, res.statusMessage, pairs, res);
      res.on('data', (c) => {
        if ((size += c.length) > MOST_BYTES) return void req.destroy(tooLong());
        chunks.push(c);
      });
      res.on('error', (e) => {
        clearTimeout(timer);
        done();
        reject(cutShort(e));
      });
      res.on('end', () => {
        clearTimeout(timer);
        done();
        answerOf(res.statusCode, res.statusMessage, pairs, chunks, upper).then(resolve, reject);
      });
    });
    req.end(payload === null ? undefined : payload);
  });
}

/** One request on an origin's HTTP/2 connection (`opts` as sendHttp1's). */
function sendHttp2(session, u, upper, list, payload, opts = {}) {
  const { constants } = require('node:http2');
  return new Promise((resolve, reject) => {
    const headers = { ':method': upper, ':authority': u.host, ':scheme': 'https', ':path': u.pathname + u.search };
    for (const [k, v] of list) if (!NOT_H2.has(k.toLowerCase())) headers[k.toLowerCase()] = v;
    const priority = H2_PRIORITY[headers['sec-fetch-dest']];
    if (priority && headers.priority === undefined) headers.priority = priority;
    session.unboundActive++;
    session.ref();
    const heard = session.unboundHeard;
    let stream;
    try {
      stream = session.request(headers, { endStream: payload === null });
    } catch (e) {
      session.unboundActive--;
      e.unboundStale = true;
      reject(e);
      return;
    }
    let settled = false;
    let status = 0;
    let pairs = [];
    const chunks = [];
    const finish = (e, value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (!opts.stream || e) done();
      if (e) reject(e);
      else resolve(value);
    };
    const timer = setTimeout(() => {
      stream.close(constants.NGHTTP2_CANCEL);
      finish(timedOut());
    }, opts.stream ? STREAM_HEADERS_TIMEOUT_MS : REQUEST_TIMEOUT_MS);
    const done = onAbort(opts.signal, () => {
      stream.destroy(abortedError());
      finish(abortedError());
    });
    stream.on('response', (h) => {
      status = Number(h[':status']);
      pairs = Object.entries(h);
      if (opts.stream) finish(null, streamAnswerOf(status, '', pairs, stream, upper));
      else if (opts.heard) hear(opts.heard, u, status, '', pairs, stream);
    });
    let size = 0;
    if (!opts.stream) {
      stream.on('data', (c) => {
        if ((size += c.length) > MOST_BYTES) return void stream.destroy(tooLong());
        chunks.push(c);
      });
    }
    stream.on('end', () => {
      if (!status || opts.stream) return;
      answerOf(status, '', pairs, chunks, upper).then((a) => finish(null, a), (e) => finish(e));
    });
    stream.on('error', (e) => {
      finish(status ? cutShort(e) : lostRequest(session, stream, heard, e));
    });
    stream.on('close', () => {
      session.unboundActive--;
      if (!session.unboundActive) session.unref();
      if (opts.stream) done();
      if (!settled && !status) {
        const e = new Error(`the HTTP/2 stream was reset (${stream.rstCode})`);
        lostRequest(session, stream, heard, e);
        if (!e.code) e.code = 'ECONNRESET';
        finish(e);
      }
    });
    if (payload !== null) stream.end(payload);
  });
}

/**
 * One request over the network: Chromium's own when the process chose it (lib/electron/cronet.cjs), else nodeSend's.
 * Options and answers as nodeSend's. Chromium's network makes the connection and writes Host, Connection and
 * Content-Length itself, refuses an unsafe port or a scheme other than http's (ERR_UNSAFE_PORT,
 * ERR_DISALLOWED_URL_SCHEME), and reads a reload's Cache-Control and Pragma as its HTTP cache reads them
 * (http_cache_transaction.cc's special headers): `cache` becomes those headers. Its body comes whole from the network
 * service, so with `stream` it is handed over as a stream once whole, and the request's timeout
 * (STREAM_HEADERS_TIMEOUT_MS) covers all of it.
 */
async function send(url, init = {}) {
  const chosen = await cronet.network(appFolder);
  if (chosen.kind === 'unavailable') throw Object.assign(new Error(`Chromium's network is required and cannot be used (${chosen.why})`), { netError: failure('FAILED') });
  if (chosen.kind !== 'cronet') return nodeSend(url, init);
  const { cache = null, stream = false, signal = null, ...rest } = init;
  if (signal && signal.aborted) throw abortedError();
  const own = rest.headers || {};
  const has = (name) => Object.keys(own).some((k) => k.toLowerCase() === name && own[k] != null);
  const reload = {};
  if (cache === 'bypass' && !has('pragma')) reload.Pragma = 'no-cache';
  if (cache === 'bypass' && !has('cache-control')) reload['Cache-Control'] = 'no-cache';
  if (cache === 'validate' && !has('cache-control')) reload['Cache-Control'] = 'max-age=0';
  const headers = { ...reload, ...own };
  const answer = await cronet.send(chosen.service, url, { ...rest, headers, signal, timeoutMs: stream ? STREAM_HEADERS_TIMEOUT_MS : REQUEST_TIMEOUT_MS });
  // (A page's, whole already: given so.)
  if (!stream || stream === 'page') return answer;
  const { bytes, ...head } = answer;
  const upper = String(rest.method || 'GET').toUpperCase();
  if (upper === 'HEAD' || answer.status === 204 || answer.status === 304) return { ...head, stream: null };
  const body = new PassThrough();
  body.end(bytes);
  return { ...head, stream: body };
}

/**
 * One request over Node's own http, https and http2, as Chromium's network stack sends it: over HTTP/2 when the server picks it by ALPN
 * (one connection per origin, shared), else HTTP/1.1 on a connection kept alive; with exactly the headers given (after
 * Host, Connection, Content-Length and a reload's Cache-Control: `cache` 'validate' or 'bypass', wireHeaders), its
 * redirects not followed (respond follows them, through the session). A request on a connection the server had closed
 * meanwhile is sent again once, one its server refused twice (REFUSED_AGAIN), as HttpNetworkTransaction resends them. Answers { status, statusText, headers,
 * setCookies, bytes }, its body decoded (decodeBody: its Content-Encoding and Content-Length go). Throws what the
 * connection throws (ECONNREFUSED, ENOTFOUND, a certificate's error, ETIMEDOUT after REQUEST_TIMEOUT_MS, an AbortError
 * when `signal` aborts, its connection's request cut); netError names it. With `stream` (the main process's own
 * requests: net.fetch, net.request), it answers as soon as the headers come, its body a Readable `stream` for `bytes`
 * (streamAnswerOf), as Electron's net streams a response.
 */
async function nodeSend(url, { method = 'GET', headers = {}, body = null, cache = null, signal = null, stream = false, heard = null } = {}, again = 0) {
  const u = new URL(url);
  if (u.protocol !== 'http:' && u.protocol !== 'https:') throw Object.assign(new Error(`not an address of the web: ${url}`), { code: 'ERR_UNKNOWN_URL_SCHEME' });
  if (u.port !== '' && RESTRICTED_PORTS.has(Number(u.port))) throw Object.assign(new Error(`bad port: ${url}`), { code: 'ERR_UNSAFE_PORT' });
  if (signal && signal.aborted) throw abortedError();
  const upper = String(method || 'GET').toUpperCase();
  const hasBody = body != null && upper !== 'GET' && upper !== 'HEAD';
  const payload = !hasBody ? null : Buffer.isBuffer(body) ? body : ArrayBuffer.isView(body) ? Buffer.from(body.buffer, body.byteOffset, body.byteLength) : body instanceof ArrayBuffer ? Buffer.from(body) : Buffer.from(String(body));
  const list = wireHeaders(u, upper, headers, payload ? payload.length : null, cache);
  const opts = { signal, stream, heard };
  try {
    if (u.protocol === 'http:') return await sendHttp1(u, upper, list, payload, opts);
    const origin = u.origin;
    if (!liveSession(origin) && probing.has(origin)) await probing.get(origin).catch(() => {});
    const session = liveSession(origin);
    if (session) return await sendHttp2(session, u, upper, list, payload, opts);
    const first = !probing.has(origin);
    const sent = sendHttp1(u, upper, list, payload, opts);
    if (first) probing.set(origin, sent);
    try {
      return await sent;
    } catch (e) {
      const h2 = e && e.code === 'UNBOUND_H2' && liveSession(origin);
      if (h2) return await sendHttp2(h2, u, upper, list, payload, opts);
      throw e;
    } finally {
      if (probing.get(origin) === sent) probing.delete(origin);
    }
  } catch (e) {
    const most = e && e.code === 'UNBOUND_REFUSED_STREAM' ? REFUSED_AGAIN : 1;
    if (e && e.unboundStale && again < most && !(signal && signal.aborted)) return nodeSend(url, { method, headers, body, cache, signal, stream, heard }, again + 1);
    throw e;
  }
}

module.exports = {
  preconnect,
  NET_ERRORS,
  failure,
  netError,
  ACCEPT,
  acceptLanguage,
  forbiddenRequestHeader,
  originOf,
  referrerFor,
  referrerPolicyOf,
  policyFor,
  policyNamed,
  REFERRER_POLICIES,
  corsCheck,
  exposedHeaders,
  preflightNeeds,
  preflightCheck,
  potentiallyTrustworthy,
  acceptEncoding,
  originRelation,
  fetchMetadata,
  decodeBody,
  send,
};

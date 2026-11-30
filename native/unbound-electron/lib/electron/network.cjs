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
// (the preflight, Access-Control-Allow-Origin and -Credentials, the headers exposed). Not here: an HTTP cache, a
// preflight cache, HTTP authentication's prompts, client certificates, a proxy (Node's fetch goes direct).
//
// The requests go through Node's fetch, or through Chromium's own network when the process chose it
// (lib/electron/cronet.cjs, docs/cronet.md: the lilyframe_cronet package, LILYFRAME_CRONET, LILYFRAME_NETWORK).

const cronet = require('./cronet.cjs');

/** Chromium's network error codes (net/base/net_error_list.h) a failed request is told by. */
const NET_ERRORS = {
  FAILED: -2,
  ABORTED: -3,
  TIMED_OUT: -7,
  BLOCKED_BY_CLIENT: -20,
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
  image: 'image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8',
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

/** The Referer a request of `url` from a page at `from` carries (strict-origin-when-cross-origin), or null. */
function referrerFor(from, url) {
  let f;
  let u;
  try {
    f = new URL(from);
    u = new URL(url);
  } catch {
    return null;
  }
  if (!/^https?:$/.test(f.protocol)) return null;
  // (From a secure page to an insecure address: nothing.)
  if (f.protocol === 'https:' && u.protocol === 'http:') return null;
  if (f.origin === u.origin) {
    f.hash = '';
    f.username = '';
    f.password = '';
    return f.href;
  }
  return f.origin + '/';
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
    .sort();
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

/** How long a request may wait for the network before it fails (Chromium has none for a page; the window's link waits 30 s). */
const REQUEST_TIMEOUT_MS = 28000;

/** The app's folder, where its froglet.fletproj may list lilyframe_cronet (read once, on the first request). */
function appFolder() {
  return require('./app.cjs').app.getAppPath();
}

/**
 * One request over the network (Node's fetch, or Chromium's when the process chose it; its redirects not followed:
 * respond follows them, through the session), as respond's answers are: { status, statusText, headers, setCookies,
 * bytes }. Its body decoded (Node's fetch decodes gzip, deflate and br, Chromium's zstd too: their Content-Encoding and
 * Content-Length go). Throws what the network throws; netError names it.
 */
async function send(url, init = {}) {
  const chosen = await cronet.network(appFolder);
  if (chosen.kind === 'cronet') return cronet.send(chosen.service, url, { ...init, timeoutMs: REQUEST_TIMEOUT_MS });
  if (chosen.kind === 'unavailable') throw Object.assign(new Error(`Chromium's network is required and cannot be used (${chosen.why})`), { netError: failure('FAILED') });
  return nodeSend(url, init);
}

async function nodeSend(url, { method = 'GET', headers = {}, body = null } = {}) {
  const upper = String(method || 'GET').toUpperCase();
  const hasBody = body != null && upper !== 'GET' && upper !== 'HEAD';
  const signal = AbortSignal.timeout(REQUEST_TIMEOUT_MS);
  let response;
  try {
    response = await fetch(url, { method: upper, headers, body: hasBody ? body : undefined, redirect: 'manual', signal, duplex: hasBody ? 'half' : undefined });
  } catch (e) {
    if (e && (e.name === 'TimeoutError' || (e.cause && e.cause.name === 'TimeoutError'))) throw Object.assign(new Error('timed out'), { code: 'ETIMEDOUT' });
    throw e;
  }
  const out = {};
  for (const [k, v] of response.headers) {
    if (k === 'set-cookie' || k === 'content-encoding' || k === 'content-length') continue;
    out[k] = v;
  }
  const setCookies = typeof response.headers.getSetCookie === 'function' ? response.headers.getSetCookie() : [];
  const bytes = upper === 'HEAD' || !response.body ? Buffer.alloc(0) : Buffer.from(await response.arrayBuffer());
  return { status: response.status, statusText: response.statusText || '', headers: out, setCookies, bytes };
}

module.exports = {
  NET_ERRORS,
  failure,
  netError,
  ACCEPT,
  acceptLanguage,
  forbiddenRequestHeader,
  originOf,
  referrerFor,
  corsCheck,
  exposedHeaders,
  preflightNeeds,
  preflightCheck,
  send,
};

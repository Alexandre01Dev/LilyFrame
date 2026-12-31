'use strict';
// A session's cookies (Electron's `session.cookies`): one store per session, shared by every way a cookie comes and
// goes, as Chromium's cookie store is: what a server sets on a window's requests (the page, its files, its fetches,
// which the main process makes: network.cjs), what the page's `document.cookie` reads and writes (the window's REQUEST
// `cookie-get` / `cookie-set`), and what the app reads and changes here (`get`, `set`, `remove`, the `changed` event).
//
// The rules are RFC 6265's as Chromium applies them: a cookie is the server's host's alone unless it names a Domain
// the host is in, its Path defaults to the request's folder, Max-Age wins over Expires, a Secure cookie is set from
// and sent to secure addresses only, an HttpOnly cookie is never read nor written by a page's script. A Domain is
// checked against the public suffix list as Chromium checks it (cookieDomain). SameSite says which requests a cookie goes
// with, as net/cookies decides it for a cookie of any site: Strict, those of its own site; Lax, and a cookie that says
// nothing, a page the user is taken to besides; None, all of them, and it must be Secure. Who asks is the caller's to
// tell (protocol.cjs's `sameSiteOf`). A name that begins with `__Secure-` or `__Host-` is kept only when it is what it
// says, and what an insecure address sets never takes the place of a Secure cookie: a server cannot tell who set the one it
// is sent, and trusts these. Not applied: cookies partitioned by their page's site.
//
// A persistent session's cookies that outlive the process (an Expires or a Max-Age) are kept in its folder of the
// app's user data (`unbound-cookies.json`, Electron's `Cookies` database being Chromium's own), read when the store is
// first used and written soon after each change and at exit.

const { EventEmitter } = require('node:events');
const fs = require('node:fs');
const path = require('node:path');
const net = require('node:net');
const { domainAndRegistry } = require('./public-suffix.cjs');

/** The latest date a cookie keeps (Chromium caps an expiry at 400 days from now). */
const MAX_AGE_SECONDS = 400 * 24 * 3600;
/** How many cookies are kept in all; of one site (its registrable domain), and how many are left of it once it has more
 *  (cookie_monster.h: kDomainMaxCookies, kDomainPurgeCookies). */
const MAX_COOKIES = 3000;
const MAX_OF_SITE = 180;
const LEFT_OF_SITE = 150;
/** The longest cookie, its name and value together, and the longest value of an attribute (parsed_cookie.h). */
const MAX_PAIR = 4096;
const MAX_ATTRIBUTE = 1024;

/** A host in lower case, without the brackets of an IPv6 address. */
function canonicalHost(host) {
  return String(host || '').toLowerCase().replace(/^\[|\]$/g, '');
}

/**
 * The domain of a cookie set from `u` with the Domain attribute `attr` (canonical, its leading dot removed; '' for
 * none), as Chromium's net/cookies/cookie_util.cc GetCookieDomainWithString decides it: `{ domain, hostOnly }`, or
 * null when the cookie is refused. No Domain, or an IP address naming itself, is the host's cookie alone. Otherwise the
 * host and the Domain must have the same registrable domain (GetEffectiveDomain: the public suffix list's, private
 * registries included, for http, https, ws and wss; the name itself for another scheme) and the host be the Domain or
 * below it. A host that has no registrable domain (a public suffix itself, one label, an IP address) keeps a cookie
 * naming itself as its own alone and refuses any other: `co.uk` and `github.io` are refused as a Domain from
 * `a.co.uk` or `x.github.io`.
 */
function cookieDomain(u, attr) {
  const host = canonicalHost(u.hostname);
  if (!attr || (net.isIP(host) && host === attr)) return { domain: host, hostOnly: true };
  const scheme = u.protocol.replace(/:$/, '');
  const effective = (name) => (['http', 'https', 'ws', 'wss'].includes(scheme) ? domainAndRegistry(name) : name);
  const hostDomain = effective(host);
  if (!hostDomain) return host === attr ? { domain: host, hostOnly: true } : null;
  if (effective(attr) !== hostDomain) return null;
  if (host !== attr && !host.endsWith('.' + attr)) return null;
  return { domain: attr, hostOnly: false };
}

/**
 * Whether a cookie may have its name, by the prefix it begins with (cookie_util.cc, IsCookiePrefixValid): `__Secure-`, a
 * Secure one; `__Host-`, one with no Domain and the Path `/` besides, its host's alone. One without a name whose value begins so
 * would be read by a server as if it had that name. `domain` and `path`: as they were asked for, '' for none.
 */
function prefixStands({ name, value, secure }, domain, path) {
  const [, prefix] = /^(__secure-|__host-)/i.exec(name || value) || [];
  if (!prefix) return true;
  if (!name || !secure) return false;
  return prefix.length === '__secure-'.length || (!domain && path === '/');
}

/** RFC 6265's domain-match: `host` is `domain` or a name below it (an IP address only itself). */
function domainMatch(host, domain) {
  if (host === domain) return true;
  return !net.isIP(host) && host.endsWith('.' + domain);
}

/** RFC 6265's default-path: the request path's folder ("/" for none). */
function defaultPath(pathname) {
  if (!pathname || pathname[0] !== '/') return '/';
  const i = pathname.lastIndexOf('/');
  return i <= 0 ? '/' : pathname.slice(0, i);
}

/** RFC 6265's path-match. */
function pathMatch(requestPath, cookiePath) {
  if (requestPath === cookiePath) return true;
  if (!requestPath.startsWith(cookiePath)) return false;
  return cookiePath.endsWith('/') || requestPath[cookiePath.length] === '/';
}

/** Whether an address is a secure one for cookies: https, wss, or this machine (Chromium treats it as trustworthy). */
function secureURL(u) {
  if (u.protocol === 'https:' || u.protocol === 'wss:') return true;
  const host = canonicalHost(u.hostname);
  return host === 'localhost' || host.endsWith('.localhost') || host === '::1' || /^127\./.test(host);
}

function parseURL(url) {
  try {
    const u = url instanceof URL ? url : new URL(String(url));
    return /^(https?|wss?):$/.test(u.protocol) ? u : null;
  } catch {
    return null;
  }
}

/**
 * How a request (or a page's script) stands to the site of the address it is for, the nearest last (CookieOptions'
 * SameSiteCookieContext): `cross`; `lax-unsafe`, a window's page taken there from another site by a method that changes
 * something (POST); `lax`, by one that does not; `strict`, of the site itself.
 */
const NEAR = ['cross', 'lax-unsafe', 'lax', 'strict'];
/** How long a cookie that says no SameSite still goes with a `lax-unsafe` page (kLaxAllowUnsafeMaxAge: two minutes). */
const LAX_UNSAFE_MS = 2 * 60 * 1000;

/** Whether `cookie` goes with what stands so to its site (cookie_base.cc, IncludeForRequestURL). */
function sentTo(cookie, site) {
  const near = NEAR.indexOf(site);
  if (cookie.sameSite === 'no_restriction') return cookie.secure;
  if (cookie.sameSite === 'strict') return near === 3;
  const young = cookie.sameSite === 'unspecified' && Date.now() - cookie.created <= LAX_UNSAFE_MS;
  return near >= (young ? 1 : 2);
}

const SAME_SITE = { strict: 'strict', lax: 'lax', none: 'no_restriction' };

class CookieStore extends EventEmitter {
  /**
   * `file`: where a persistent session keeps its cookies (null: memory only), or a function giving it when the store is
   * first used (the app may move its user data, app.setPath('userData'), after its sessions are made).
   */
  constructor(file = null) {
    super();
    this._fileOf = typeof file === 'function' ? file : () => file;
    this._file = null;
    this._cookies = null; // [cookie], loaded on first use
    this._saveTimer = null;
    this._nextCreation = 1;
  }

  _all() {
    if (this._cookies) return this._cookies;
    this._cookies = [];
    try {
      this._file = this._fileOf() || null;
    } catch {
      this._file = null;
    }
    if (this._file) {
      try {
        const saved = JSON.parse(fs.readFileSync(this._file, 'utf8'));
        const now = Date.now() / 1000;
        for (const c of Array.isArray(saved) ? saved : []) {
          if (c && typeof c.name === 'string' && typeof c.domain === 'string' && c.expirationDate > now) {
            // (Written as Electron tells a Domain cookie's domain, after a dot. Kept with it, the cookie went to no address
            // after a restart, and had a dot more after each: of two that are then one, the last is its site's.)
            const cookie = { ...c, domain: c.hostOnly ? c.domain : c.domain.replace(/^\.+/, ''), session: false, creation: this._nextCreation++ };
            const older = this._cookies.findIndex((o) => o.name === cookie.name && o.domain === cookie.domain && o.path === cookie.path);
            if (older >= 0) this._cookies.splice(older, 1);
            this._cookies.push(cookie);
          }
        }
      } catch {}
      const file = this._file;
      this._home = fs.existsSync(path.dirname(file));
      // (At exit only what was not written yet: a store flushed, its folder since deleted, is not written again.)
      process.once('exit', () => {
        if (this._unsaved) this._saveNow(file);
      });
    }
    return this._cookies;
  }

  /** The cookies alive now (the expired ones taken out, `changed` told). */
  _live() {
    const all = this._all();
    const now = Date.now() / 1000;
    for (let i = all.length - 1; i >= 0; i--) {
      if (!all[i].session && all[i].expirationDate <= now) {
        const [gone] = all.splice(i, 1);
        this._changed(gone, 'expired', true);
      }
    }
    return all;
  }

  _changed(cookie, cause, removed) {
    if (!cookie.session) this._scheduleSave();
    if (this.listenerCount('changed')) this.emit('changed', { preventDefault() {}, defaultPrevented: false }, publicCookie(cookie), cause, removed);
  }

  _scheduleSave() {
    if (!this._file) return;
    this._unsaved = true;
    if (this._saveTimer) return;
    this._saveTimer = setTimeout(() => {
      this._saveTimer = null;
      this._saveNow(this._file);
    }, 1000);
    this._saveTimer.unref();
  }

  _saveNow(file) {
    if (!file || !this._cookies) return;
    this._unsaved = false;
    const keep = this._cookies.filter((c) => !c.session).map((c) => ({ ...publicCookie(c), created: c.created }));
    try {
      if (!keep.length && !fs.existsSync(file)) return;
      // (A profile that was there and is no more was taken away, as an app does of one it made for a visit: not made again.)
      if (this._home && !fs.existsSync(path.dirname(file))) return;
      // (The user's alone to read: who has them is signed in as them. Whole, or as it was.)
      fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o700 });
      fs.writeFileSync(`${file}.new`, JSON.stringify(keep), { mode: 0o600 });
      fs.renameSync(`${file}.new`, file);
    } catch {}
  }

  /**
   * Keeps a cookie (a parsed one, `record`), replacing the one of the same name, domain and path; `http` false for a
   * page's script, which may neither set an HttpOnly cookie nor replace one; `u`: the address that sets it. Returns
   * whether it was kept.
   */
  _put(record, http, u) {
    const all = this._live();
    // (cookie_monster.cc, IsEquivalentForSecureCookieMatching: whoever is on the way to an http address answers for it.)
    if (!record.secure && !secureURL(u)) {
      const hides = (c) => c.secure && c.name === record.name && (domainMatch(c.domain, record.domain) || domainMatch(record.domain, c.domain)) && pathMatch(record.path, c.path);
      if (all.some(hides)) return false;
    }
    const at = all.findIndex((c) => c.name === record.name && c.domain === record.domain && c.path === record.path);
    if (at >= 0) {
      const old = all[at];
      if (!http && old.httpOnly) return false;
      record.creation = old.creation;
      if (old.value === record.value) record.created = old.created;
      all.splice(at, 1);
      this._changed(old, 'overwrite', true);
    } else {
      record.creation = this._nextCreation++;
    }
    // (An expiry in the past removes the cookie: the one it replaced is gone, nothing is added.)
    if (!record.session && record.expirationDate <= Date.now() / 1000) return true;
    all.push(record);
    this._bound(record);
    this._changed(record, 'explicit', false);
    return true;
  }

  /**
   * The store kept within its bounds after `record` came: its site's oldest cookies go, those that are not Secure first; past the
   * bound of all, those of the site that has the most. (The oldest of all went before: a page that set 3,000 of its own
   * signed the user out of every other site.)
   */
  _bound(record) {
    const all = this._cookies;
    const drop = (site, left) => {
      const own = all.filter((c) => siteOf(c) === site && c !== record).sort((a, b) => a.secure - b.secure || a.creation - b.creation);
      for (const c of own.slice(0, Math.max(0, own.length + (siteOf(record) === site) - left))) {
        all.splice(all.indexOf(c), 1);
        this._changed(c, 'evicted', true);
      }
    };
    const site = siteOf(record);
    if (all.length > MAX_OF_SITE && all.reduce((n, c) => n + (siteOf(c) === site), 0) > MAX_OF_SITE) drop(site, LEFT_OF_SITE);
    if (all.length <= MAX_COOKIES) return;
    const many = new Map();
    for (const c of all) many.set(siteOf(c), (many.get(siteOf(c)) || 0) + 1);
    const [most, count] = [...many].reduce((a, b) => (b[1] > a[1] ? b : a));
    drop(most, count - 1);
  }

  /**
   * A cookie line (a Set-Cookie header's value, or what a page's script assigns to document.cookie) for the address
   * `url`, kept when RFC 6265 allows it; `http` false for a script's; `site`: how what sets it stands to its site
   * (NEAR). Returns whether it was kept.
   */
  setFromHeader(url, line, { http = true, site = 'strict' } = {}) {
    const u = parseURL(url);
    if (!u) return false;
    const record = parseCookieLine(String(line), u, http);
    // (Set by another site's request, only one that says None (cookie_base.cc, IsSetPermittedInContext).)
    if (!record || (record.sameSite !== 'no_restriction' && NEAR.indexOf(site) < 2)) return false;
    return this._put(record, http, u);
  }

  /**
   * The Cookie header for a request of `url`: the name=value pairs of the cookies sent to it, longest path first, then
   * oldest; `http` false for document.cookie (no HttpOnly cookie); `site`: how the request stands to its site (NEAR).
   * '' when none.
   */
  header(url, { http = true, site = 'strict' } = {}) {
    const u = parseURL(url);
    if (!u) return '';
    return this._matching(u, http)
      .filter((c) => sentTo(c, site))
      .map((c) => (c.name === '' ? c.value : `${c.name}=${c.value}`))
      .join('; ');
  }

  _matching(u, http) {
    const host = canonicalHost(u.hostname);
    const secure = secureURL(u);
    const pathname = u.pathname || '/';
    return this._live()
      .filter((c) => (c.hostOnly ? host === c.domain : domainMatch(host, c.domain)) && pathMatch(pathname, c.path) && (!c.secure || secure) && (http || !c.httpOnly))
      .sort((a, b) => b.path.length - a.path.length || a.creation - b.creation);
  }

  // ---- Electron's Cookies ----

  /** The cookies matching `filter` ({ url, name, domain, path, secure, session, httpOnly }), as Electron gives them. */
  get(filter = {}) {
    filter = filter || {};
    let list;
    if (filter.url) {
      const u = parseURL(filter.url);
      list = u ? this._matching(u, true) : [];
    } else list = this._live().slice();
    if (typeof filter.name === 'string') list = list.filter((c) => c.name === filter.name);
    if (typeof filter.domain === 'string') {
      const d = canonicalHost(filter.domain.replace(/^\./, ''));
      list = list.filter((c) => domainMatch(c.domain, d));
    }
    if (typeof filter.path === 'string') list = list.filter((c) => c.path === filter.path);
    for (const key of ['secure', 'session', 'httpOnly']) if (typeof filter[key] === 'boolean') list = list.filter((c) => c[key] === filter[key]);
    return Promise.resolve(list.map(publicCookie));
  }

  /** Sets a cookie from Electron's details ({ url, name, value, domain, path, secure, httpOnly, expirationDate, sameSite }). */
  set(details = {}) {
    const u = parseURL(details && details.url);
    if (!u) return Promise.reject(new Error('Failed to set cookie with an invalid url'));
    // (CanonicalCookie::CreateSanitizedCookie: the same rule as a Set-Cookie line's Domain.)
    const named = cookieDomain(u, details.domain ? canonicalHost(String(details.domain).replace(/^\./, '')) : '');
    if (!named) return Promise.reject(new Error('Failed to set cookie with an invalid domain attribute'));
    const { domain, hostOnly } = named;
    const secure = !!details.secure;
    if (secure && !secureURL(u)) return Promise.reject(new Error('Failed to set cookie with the secure attribute on an insecure address'));
    const expiration = Number(details.expirationDate);
    const record = {
      name: String(details.name ?? ''),
      value: String(details.value ?? ''),
      domain,
      hostOnly,
      path: typeof details.path === 'string' && details.path.startsWith('/') ? details.path : defaultPath(u.pathname),
      secure,
      httpOnly: !!details.httpOnly,
      created: Date.now(),
      session: !Number.isFinite(expiration),
      expirationDate: Number.isFinite(expiration) ? Math.min(expiration, Date.now() / 1000 + MAX_AGE_SECONDS) : undefined,
      sameSite: ['unspecified', 'no_restriction', 'lax', 'strict'].includes(details.sameSite) ? details.sameSite : 'lax',
    };
    if (record.sameSite === 'no_restriction' && !secure) return Promise.reject(new Error('Failed to set cookie: SameSite=None asks for Secure'));
    if (/[;\x00-\x08\x0a-\x1f\x7f]/.test(record.name + record.value)) return Promise.reject(new Error('Failed to set cookie with an invalid name or value'));
    if (!prefixStands(record, details.domain, details.path)) return Promise.reject(new Error('Failed to set cookie: its name has a prefix that says what it is not'));
    if (record.name.length + record.value.length > MAX_PAIR) return Promise.reject(new Error('Failed to set cookie: its name and value are too long'));
    this._put(record, true, u);
    return Promise.resolve();
  }

  /** Removes the cookies named `name` that `url` would be sent. */
  remove(url, name) {
    const u = parseURL(url);
    if (!u) return Promise.resolve();
    const all = this._all();
    for (const c of this._matching(u, true).filter((x) => x.name === String(name))) {
      const at = all.indexOf(c);
      if (at >= 0) all.splice(at, 1);
      this._changed(c, 'explicit', true);
    }
    return Promise.resolve();
  }

  flushStore() {
    if (this._saveTimer) {
      clearTimeout(this._saveTimer);
      this._saveTimer = null;
    }
    this._saveNow(this._file);
    return Promise.resolve();
  }
}

/** The site a cookie counts for: its domain's registrable one, or the domain itself (an IP address, a public suffix). */
function siteOf(c) {
  return (c.site ??= domainAndRegistry(c.domain) || c.domain);
}

/** A cookie as Electron's Cookie object (`domain` with a leading dot for a domain cookie). */
function publicCookie(c) {
  const out = { name: c.name, value: c.value, domain: c.hostOnly ? c.domain : '.' + c.domain, hostOnly: c.hostOnly, path: c.path, secure: c.secure, httpOnly: c.httpOnly, session: c.session, sameSite: c.sameSite };
  if (!c.session) out.expirationDate = c.expirationDate;
  return out;
}

/**
 * A Set-Cookie line read as RFC 6265's storage model reads it, for the address `u`: the cookie to keep, or null when
 * it must be ignored (a Domain the host is not in, a Secure cookie from an insecure address, an HttpOnly one from a
 * script, SameSite=None without Secure, a name or value with control characters, a name that is not what its prefix
 * says, one too long).
 */
function parseCookieLine(line, u, http) {
  const [pair, ...attributes] = line.split(';');
  const eq = pair.indexOf('=');
  const name = (eq < 0 ? '' : pair.slice(0, eq)).trim();
  const value = (eq < 0 ? pair : pair.slice(eq + 1)).trim();
  if ((name === '' && value === '') || name.length + value.length > MAX_PAIR) return null;
  if (/[\x00-\x08\x0a-\x1f\x7f]/.test(name + value)) return null;
  let domain = null;
  let cookiePath = null;
  let maxAge = null;
  let expires = null;
  let secure = false;
  let httpOnly = false;
  let sameSite = 'unspecified';
  for (const raw of attributes) {
    const i = raw.indexOf('=');
    const key = (i < 0 ? raw : raw.slice(0, i)).trim().toLowerCase();
    const v = i < 0 ? '' : raw.slice(i + 1).trim();
    if (v.length > MAX_ATTRIBUTE) continue;
    if (key === 'domain') {
      const d = canonicalHost(v.replace(/^\./, ''));
      if (d) domain = d;
    } else if (key === 'path') cookiePath = v.startsWith('/') ? v : null;
    else if (key === 'max-age') {
      if (/^-?\d+$/.test(v)) maxAge = Number(v);
    } else if (key === 'expires') {
      const t = Date.parse(v);
      if (Number.isFinite(t)) expires = t / 1000;
    } else if (key === 'secure') secure = true;
    else if (key === 'httponly') httpOnly = true;
    else if (key === 'samesite') sameSite = SAME_SITE[v.toLowerCase()] || 'unspecified';
  }
  if (httpOnly && !http) return null;
  if (secure && !secureURL(u)) return null;
  if (sameSite === 'no_restriction' && !secure) return null;
  if (!prefixStands({ name, value, secure }, domain, cookiePath)) return null;
  // (A Domain the host is not in, or a public suffix, is refused: cookieDomain.)
  const named = cookieDomain(u, domain || '');
  if (!named) return null;
  const now = Date.now() / 1000;
  let expirationDate;
  if (maxAge !== null) expirationDate = maxAge <= 0 ? 0 : now + maxAge;
  else if (expires !== null) expirationDate = expires;
  const session = expirationDate === undefined;
  if (!session) expirationDate = Math.min(expirationDate, now + MAX_AGE_SECONDS);
  return { name, value, domain: named.domain, hostOnly: named.hostOnly, path: cookiePath || defaultPath(u.pathname), secure, httpOnly, created: Date.now(), session, expirationDate, sameSite };
}

module.exports = { CookieStore, parseCookieLine, domainMatch, pathMatch, defaultPath, secureURL };

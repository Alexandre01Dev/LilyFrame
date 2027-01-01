'use strict';
// What a page's head names, asked for while the page itself is still arriving, as a browser's preload scanner does
// (Blink's HTMLPreloadScanner): its style sheets and the fonts it says it is about to draw with. Its window takes each
// answer when it asks for the file (windows.cjs, `protocol`), the same request made a moment sooner: before, nothing was
// asked until the whole page had come and its window had read it.

const zlib = require('node:zlib');
const { policyNamed } = require('./network.cjs');

// (A head's worth: past them the page's own parser asks.)
const MOST_TEXT = 1024 * 1024;
const MOST_FILES = 64;
const MOST_TAG = 64 * 1024;
const RAW = new Set(['script', 'style', 'noscript', 'template', 'title', 'textarea', 'iframe', 'xmp', 'noembed', 'noframes']);
const TAG = /<(\/?)([a-z][^\s/>]*)((?:[^>"']|"[^"]*"|'[^']*')*)>/iy;
const ATTRIBUTE = /([^\s"'>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;

/** The attributes of a tag's inside, by lower-case name, the first of a name kept. */
function attributes(text) {
  const found = new Map();
  for (const m of text.matchAll(ATTRIBUTE)) {
    const name = m[1].toLowerCase();
    if (!found.has(name)) found.set(name, m[2] ?? m[3] ?? m[4] ?? '');
  }
  return found;
}

/** An address as the HTML parser reads it: the entities an address has (`&amp;`, a number's). */
function address(value) {
  return value
    .replace(/&(?:amp|AMP);?/g, '&')
    .replace(/&#(?:x([0-9a-f]{1,6})|(\d{1,7}));?/gi, (all, hex, decimal) => {
      const c = parseInt(hex || decimal, hex ? 16 : 10);
      return c > 0 && c <= 0x10ffff ? String.fromCodePoint(c) : all;
    })
    .trim();
}

/** Reads a page's head as its text comes (`read`): `found(address, kind, said)` for each file it names, in order, `kind` a
 * `style` or a `font`, the address against the page's base, `said` its request's own word for what it says of the page
 * (network.cjs, `policyFor`): its `referrerpolicy`, else the last `<meta name=referrer>` before it, undefined for neither.
 * `read` returns false once the head is over. */
function headReader(url, found) {
  let rest = '';
  let raw = null;
  let base = null;
  let said;
  let taken = 0;
  let files = 0;
  let over = false;
  const name = (href, kind, own) => {
    let to;
    try {
      to = new URL(address(href), base || url);
    } catch {
      return;
    }
    if (/[^\x00-\x7f]/.test(href) || (to.protocol !== 'https:' && to.protocol !== new URL(url).protocol)) return;
    to.hash = '';
    files++;
    found(to.href, kind, policyNamed(own) || said);
  };
  const tag = (closing, what, inside) => {
    if (closing) return what === 'head';
    if (what === 'body' || what === 'frameset') return true;
    if (RAW.has(what)) raw = what;
    else if (what === 'base') {
      const href = attributes(inside).get('href');
      if (base === null && href !== undefined) {
        try {
          base = new URL(address(href), url).href;
        } catch {}
      }
    } else if (what === 'meta') {
      const a = attributes(inside);
      if ((a.get('name') || '').toLowerCase() === 'referrer') said = policyNamed(a.get('content'), true) || said;
    } else if (what === 'link') {
      const a = attributes(inside);
      const rel = (a.get('rel') || '').toLowerCase().split(/\s+/);
      const href = a.get('href');
      if (!href) return false;
      if (rel.includes('stylesheet') && !rel.includes('alternate') && !a.has('disabled')) name(href, 'style', a.get('referrerpolicy'));
      else if (rel.includes('preload') && (a.get('as') || '').trim().toLowerCase() === 'font') name(href, 'font', a.get('referrerpolicy'));
    }
    return false;
  };
  return (text) => {
    if (over) return false;
    taken += text.length;
    rest += text;
    let at = 0;
    while (!over) {
      if (raw) {
        // (Its text is no markup: on to its end tag.)
        const end = new RegExp(`</${raw}(?=[\\s/>])`, 'gi');
        end.lastIndex = at;
        const m = end.exec(rest);
        if (!m) {
          at = Math.max(at, rest.length - raw.length - 3);
          break;
        }
        at = m.index;
        raw = null;
      }
      const open = rest.indexOf('<', at);
      if (open < 0) {
        at = rest.length;
        break;
      }
      at = open;
      if (rest.startsWith('<!--', open)) {
        const end = rest.indexOf('-->', open + 4);
        if (end < 0) break;
        at = end + 3;
        continue;
      }
      if (rest.length - open < 4) break;
      if (!/[a-z/]/i.test(rest[open + 1])) {
        at = open + 1;
        continue;
      }
      TAG.lastIndex = open;
      const m = TAG.exec(rest);
      if (!m) {
        if (rest.length - open > MOST_TAG) over = true;
        break;
      }
      at = open + m[0].length;
      if (tag(m[1] === '/', m[2].toLowerCase(), m[3])) over = true;
      if (files >= MOST_FILES) over = true;
    }
    rest = rest.slice(at);
    if (taken > MOST_TEXT) over = true;
    if (over) rest = '';
    return !over;
  };
}

/** A decoder of one Content-Encoding for as much of a body as is needed: null for an encoding it does not read. */
function decoder(encoding) {
  switch (String(encoding || 'identity').trim().toLowerCase()) {
    case '':
    case 'identity':
      return undefined;
    case 'gzip':
    case 'x-gzip':
      return zlib.createGunzip({ finishFlush: zlib.constants.Z_SYNC_FLUSH });
    case 'br':
      return zlib.createBrotliDecompress({ finishFlush: zlib.constants.BROTLI_OPERATION_FLUSH });
    case 'zstd':
      return zlib.createZstdDecompress ? zlib.createZstdDecompress() : null;
    default:
      return null;
  }
}

/**
 * What hears a page's answer as it comes (network.cjs, `heard`): `head(url, status, headers)`, its headers by lower-case
 * name, then `body(chunk)`, the bytes as the server sent them. `ask(address, kind, page, said)` starts a file's request and gives its
 * promise. `take(address, page, kind)`: that promise, once; nothing for a file not asked, or as another kind, or another page's.
 */
class Early {
  constructor(ask) {
    this._ask = ask;
    this._files = new Map();
    this._read = null;
    this._decode = undefined;
    this.page = null;
    this.headers = {};
    this._first = '';
  }
  head(url, status, headers) {
    this._end();
    this._files.clear();
    this.page = url;
    this.headers = headers;
    if ((status >= 300 && status < 400) || status === 204 || !/^\s*text\/html\b/i.test(String(headers['content-type'] || ''))) return;
    const decode = decoder(headers['content-encoding']);
    if (decode === null) return;
    this._first = '';
    this._read = headReader(url, (address, kind, said) => {
      if (this._files.has(address)) return;
      const asked = this._ask(address, kind, url, said);
      // (Taken or not, a failure is the window's own request's to say.)
      asked.catch(() => {});
      this._files.set(address, { kind, asked });
    });
    this._decode = decode;
    if (!decode) return;
    decode.on('data', (text) => this._text(text));
    decode.on('error', () => this._end());
  }
  body(chunk) {
    if (!this._read) return;
    if (this._decode) this._decode.write(chunk);
    else this._text(chunk);
  }
  _text(bytes) {
    const text = bytes.toString('latin1');
    // (Its doctype comes before any file it names.)
    if (this._first.length < 4096) this._first += text.slice(0, 4096);
    // (An address outside ASCII is written in the page's own encoding: left to its parser.)
    if (this._read && !this._read(text)) this._end();
  }
  /** Whether the page that comes is in quirks mode (served-as.cjs). */
  get quirks() {
    return require('./served-as.cjs').inQuirks(Buffer.from(this._first, 'latin1'));
  }
  _end() {
    this._read = null;
    if (this._decode) this._decode.destroy();
    this._decode = undefined;
  }
  take(address, page, kind) {
    const file = page === this.page ? this._files.get(address) : undefined;
    if (!file || file.kind !== kind) return null;
    this._files.delete(address);
    return file.asked;
  }
}

module.exports = { Early, headReader };

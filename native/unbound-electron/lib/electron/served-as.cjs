'use strict';
// What an answer may be taken for by the type it says it is of (Content-Type, `X-Content-Type-Options: nosniff`), as Chromium takes it: a script is
// none when it says it is a picture, a sound, a film or a table of values, whatever it holds; under `nosniff`, unless it says it is JavaScript.
// The kits' network has the same rules (lilyframe-embed's web/answer/served.rs). test/protections.test.cjs: Electron's own answers, type by type.

/** JavaScript's types (the MIME Sniffing standard's). */
const JAVASCRIPT = /^(?:(?:application|text)\/(?:x-)?(?:java|ecma)script|text\/(?:javascript1\.[0-5]|jscript|livescript))$/;
/** What a classic script is never. */
const NO_SCRIPT = /^(?:(?:image|audio|video)\/|text\/csv$)/;
const A_TYPE = /^[!#$%&'*+.^_`|~0-9a-z-]+\/[!#$%&'*+.^_`|~0-9a-z-]+$/;

const header = (headers, name) => {
  const key = Object.keys(headers || {}).find((k) => k.toLowerCase() === name);
  const value = key === undefined ? '' : headers[key];
  return String(Array.isArray(value) ? value[0] ?? '' : value);
};

/**
 * Why the answer at `url` is not for what asks (`as`: `script`, `worker`; `imported`, by a worker's importScripts; `style`), in Chromium's words, and what is
 * left of it: { why } for nothing at all, { why, empty: true } for a sheet that loads and styles nothing; null for an answer that is as it should be.
 * `quirks`: a page in quirks mode takes a sheet of its own origin whatever its type.
 */
function refusedAs(as, url, headers, quirks) {
  const type = header(headers, 'content-type').split(';')[0].trim().toLowerCase();
  const nosniff = header(headers, 'x-content-type-options').split(',')[0].trim().toLowerCase() === 'nosniff';
  const strictly = nosniff ? ', and strict MIME type checking is enabled' : '';
  if (as === 'style') {
    if (type === 'text/css') return null;
    if (nosniff) return { why: `Refused to apply style from '${url}' because its MIME type ('${type}') is not a supported stylesheet MIME type, and strict MIME checking is enabled.` };
    return A_TYPE.test(type) && !quirks ? { why: `Did not parse stylesheet at '${url}' because non CSS MIME types are not allowed in strict mode.`, empty: true } : null;
  }
  if (!['script', 'worker', 'imported'].includes(as) || JAVASCRIPT.test(type)) return null;
  return nosniff || as === 'imported' || NO_SCRIPT.test(type) ? { why: `Refused to execute script from '${url}' because its MIME type ('${type}') is not executable${strictly}.` } : null;
}

/** Whether a page's text has it in quirks mode, for the sheets of its origin: no doctype, or one of before HTML 4. */
function inQuirks(bytes) {
  const head = Buffer.from(bytes || '').subarray(0, 4096).toString('latin1').replace(/^\xef\xbb\xbf/, '').replace(/^(?:\s+|<!--[\s\S]*?-->|<\?[^>]*>)+/, '');
  return !/^<!doctype\s+html\s*(?:>|system\s*(["'])about:legacy-compat\1\s*>|public\s*(["'])[^"']*\2\s*(["'])[^"']*\3\s*>)/i.test(head);
}

module.exports = { refusedAs, inQuirks, JAVASCRIPT };

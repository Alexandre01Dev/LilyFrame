'use strict';
// Opaque Response Blocking (Chromium's services/network/orb): what another origin answers to a request made without CORS
// (an img, a script, a style sheet, a film) reaches the page's process only when it may be one of those. HTML, JSON and
// XML are none: the page's own user reads them signed in, in a tab of their own, and nothing asks for them so but a page
// that wants to know them. test/orb.test.cjs has what Chromium 152 does with each kind. Not written: whether an
// answer of no known type parses as a script, and the list of the films whose middle may be asked for (a film's player
// asks for its beginning first, a page cannot have it do otherwise).

const SAFE = new Set(['application/ogg', 'text/css', 'image/svg+xml', 'application/dash+xml', 'application/vnd.apple.mpegurl', 'application/x-mpegurl', 'audio/mpegurl', 'audio/x-mpegurl']);
const NEVER = new Set(['application/gzip', 'application/x-gzip', 'application/x-protobuf', 'application/zip', 'application/pdf', 'application/x-pdf', 'text/csv', 'text/event-stream', 'multipart/byteranges', 'multipart/signed',
  'application/msexcel', 'application/mspowerpoint', 'application/msword', 'application/msword-template', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/vnd.ms-word']);
const NEVER_BEGINS = ['application/vnd.openxmlformats-officedocument.', 'application/vnd.ms-excel.', 'application/vnd.ms-powerpoint.', 'application/vnd.ms-word.'];

/** The most bytes of an answer looked at (net::kMaxBytesToSniff). */
const MOST = 1024;

/** What a type says: `safe` (a sheet, an SVG, a playlist, a film or a sound, which only their readers read; and no type at
 *  all, as Chromium has it), `never` (no reader of a page's), `data` (HTML, JSON, XML), `plain`, or null (its first bytes
 *  tell, a script's too: a server may say so of anything). */
function kindOf(type) {
  const mime = String(type || '').split(';')[0].trim().toLowerCase();
  if (!/^[^\s/]+\/[^\s/]+$/.test(mime) || SAFE.has(mime) || /^(audio|video)\//.test(mime)) return 'safe';
  if (NEVER.has(mime) || NEVER_BEGINS.some((n) => mime.startsWith(n))) return 'never';
  if (mime === 'text/html' || mime === 'application/json' || mime === 'text/json' || mime === 'text/x-json' || mime === 'application/xml' || mime === 'text/xml' || /\+(json|xml)$/.test(mime)) return 'data';
  return mime === 'text/plain' ? 'plain' : null;
}

/** Whether the first bytes are HTML's, XML's or JSON's, or those a server puts before its JSON to keep a script from
 *  running it (cross_origin_read_blocking.cc's sniffers). */
function dataBegins(first) {
  let text = first.toString('latin1').replace(/^\xef\xbb\xbf/, '');
  if (/^\s*(?:\)\]\}'|\{\}\s*&&|for\s*\(;;\);|while\s*\(1\);)/.test(text)) return true;
  if (/^\s*\{\s*"(?:[^"\\]|\\.)*"\s*:/.test(text)) return true;
  if (/^\s*<\?xml/.test(text)) return true;
  for (let before = null; before !== text; ) text = (before = text).replace(/^\s*<!--[^]*?-->/, '');
  return /^\s*<(?:!doctype html|script|html|head|iframe|h1|div|font|table|a|style|title|b|body|br|p)(?=[\s>])/i.test(text);
}

/** Whether another origin's answer to a request without CORS is kept from the page: its status, its headers (`header` by
 *  name) and its first bytes. `film`: asked by a film's or a sound's player, which alone may be given a file's middle (it
 *  asks for one after its beginning, which was looked at). */
function refused(status, header, first, film = false) {
  const kind = kindOf(header('content-type'));
  if (kind === 'safe') return false;
  if (kind === 'never') return true;
  if (/^\s*nosniff\s*(?:,|$)/i.test(header('x-content-type-options')) && (kind === 'data' || kind === 'plain')) return true;
  const from = /^\s*bytes\s+(\d+)-/i.exec(header('content-range'));
  if (status === 206 && from && Number(from[1]) > 0) return !film;
  return dataBegins(first);
}

/** The first bytes of an answer's body ({ bytes } or { stream }), which its reader has whole after. */
async function firstBytes(answer) {
  if (!answer.stream) return (answer.bytes || Buffer.alloc(0)).subarray(0, MOST);
  const { stream } = answer;
  // (Put back before anything else reads: a stream that ended meanwhile takes nothing back.)
  return new Promise((ok) => {
    const come = () => {
      const bytes = stream.read();
      if (bytes === null && !stream.readableEnded && !stream.destroyed && !stream.errored) return;
      for (const event of ['readable', 'end', 'close', 'error']) stream.off(event, come);
      if (bytes && bytes.length) stream.unshift(bytes);
      ok((bytes || Buffer.alloc(0)).subarray(0, MOST));
    };
    for (const event of ['readable', 'end', 'close', 'error']) stream.on(event, come);
  });
}

/** `refused` of an answer as respondOnce has it, its body looked at only where its type does not tell. */
async function keepsFrom(answer, header, film) {
  if (answer.file) return false;
  const known = kindOf(header('content-type'));
  if (known === 'safe') return false;
  return refused(answer.status, header, known === 'never' ? Buffer.alloc(0) : await firstBytes(answer), film);
}

module.exports = { keepsFrom, refused };

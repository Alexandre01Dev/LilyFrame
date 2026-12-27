//! What a page from the web may know of another site's answers: nothing but what a browser tells it. A page may name any
//! address in an img, a script, a style sheet or a film, and the request goes with that site's cookies: the bytes of an
//! answer CORS did not let through (an opaque one, HTML's and Fetch's word) are the user's, not the page's. The bridge's
//! own scripts run in the page's realm, so that what they hand to a built-in (`new Uint8Array`, an array's iterator,
//! `Map.prototype.set`...) a page that replaced it is handed too. The page here replaces every built-in it can reach by one
//! that looks at what it is given and returns, asks another origin for each kind of thing a page can name, and says which
//! built-in was handed what (each answer has a mark of its own). It says besides what it is told of each: sizes, events,
//! a script's errors, a response's type, status and address. The page's own answers and those CORS lets through are seen,
//! so that one not seen is not one the test missed; and the test's main process counts what it was asked for.
//! It plays the main process over a pair of sockets, and answers as unbound-electron's does (protocol.cjs); the JS bridge
//! is `LFH_JSBRIDGE`'s (skipped without it).

#[path = "support/lfh.rs"]
mod lfh;

use std::collections::BTreeSet;
#[cfg(windows)]
use std::net::TcpStream as Stream;
#[cfg(unix)]
use std::os::unix::net::UnixStream as Stream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lfh::*;
use lilyframe_host::electron::{connect_streams, read_frame, write_frame};
use lilyframe_host::ffi::*;
use lilyframe_host::media::element::set_platform;
use lilyframe_host::media::player::{Decoder, Output, Platform, Sink};
use lilyframe_host::media::{Codec, Sample, Track};

// The link's frames (electron.rs), as in later_fetch.rs.
const HELLO: u8 = 0;
const REQUEST: u8 = 3;
const REPLY: u8 = 3;
const REPLY_BYTES: u8 = 5;
const INIT: u8 = 4;

/// An 8 by 8 PNG of one colour, (201, 99, 37), `QZ7@@` in a text chunk of its own (the `@@` replaced by a mark's name).
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAB3RFWHRjAFFaN0BAAGOCOAAAABJJREFUeNpjOJms+h8fZhgZCgBI/JQBFgbkjQAAAABJRU5ErkJggg==";
const FILM: &[u8] = include_bytes!("../src/media/fixtures/film.mp4");

/// A computer that plays a film and never shows its pictures: a film's bytes come, and are read.
struct Fake;
impl Platform for Fake {
    fn decodes(&self, _: Codec) -> bool {
        true
    }
    fn decoder(&self, _: &Track, _: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
        Ok(Box::new(Unseen))
    }
    fn output(&self) -> Result<Box<dyn Output>, String> {
        Err("none".into())
    }
}

struct Unseen;
impl Decoder for Unseen {
    fn decode(&mut self, _: &Sample, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn flush(&mut self) {}
}

const WATCH: &str = r#"
// Every built-in of the realm replaced by one that looks at what it is given, called on and returns. `accessors`: besides,
// those a page may put on Array.prototype and Object.prototype, where an answer's parts are written or read.
function watch(accessors) {
  const names = Object.getOwnPropertyNames, symbols = Object.getOwnPropertySymbols, desc = Object.getOwnPropertyDescriptor;
  const def = Object.defineProperty, up = Object.getPrototypeOf, { apply, construct } = Reflect, G = globalThis;
  const un = (f) => Function.prototype.call.bind(f);
  const index = un(String.prototype.indexOf), slice = un(String.prototype.slice), code = un(String.prototype.charCodeAt);
  const U8 = Uint8Array, typed = up(U8.prototype), isView = ArrayBuffer.isView, unbase = G.atob, isArray = Array.isArray;
  const kind = un(desc(typed, Symbol.toStringTag).get);
  const buffer = un(desc(typed, 'buffer').get), offset = un(desc(typed, 'byteOffset').get), length = un(desc(typed, 'byteLength').get);
  const vBuffer = un(desc(DataView.prototype, 'buffer').get), vOffset = un(desc(DataView.prototype, 'byteOffset').get), vLength = un(desc(DataView.prototype, 'byteLength').get);
  const size = un(desc(ArrayBuffer.prototype, 'byteLength').get);
  const WM = new WeakMap(), have = un(WeakMap.prototype.has), got = un(WeakMap.prototype.get), put = un(WeakMap.prototype.set);
  const done = new WeakSet(), wasDone = un(WeakSet.prototype.has), setDone = un(WeakSet.prototype.add);
  const then = Promise.prototype.then, ordinary = Function.prototype[Symbol.hasInstance], P = Proxy, String_ = String;
  const mark = 'QZ' + '7', dot = String.fromCharCode(201, 99, 37, 255), pixels = dot + dot;
  const seen = { __proto__: null }, kept = { __proto__: null };
  let busy = false, left = 0, keptCount = 0;
  const lower = (c) => c >= 97 && c <= 122;
  const note = (id, who) => { (seen[id] ??= { __proto__: null })[who] = 1; };
  const text = (s, who, plain) => {
    s = slice(s, 0, 6000);
    for (let i = index(s, mark); i >= 0; i = index(s, mark, i + 3)) if (lower(code(s, i + 3)) && lower(code(s, i + 4))) note(slice(s, i + 3, i + 5), who);
    if (index(s, pixels) >= 0) note('pixels', who);
    if (plain || s.length < 12) return;
    // (Base64, of itself or after a data: URL's comma.)
    const from = index(s, ';base64,') + 1 ? index(s, ';base64,') + 8 : 0;
    const part = slice(s, from, from + ((s.length - from) >> 2 << 2));
    let bytes; try { bytes = unbase(part); } catch { return; }
    text(bytes, who, true);
  };
  const bytes = (b, who) => {
    const n = b.length < 4096 ? b.length : 4096;
    for (let i = 0; i + 4 < n; i++) {
      if (b[i] === 81 && b[i + 1] === 90 && b[i + 2] === 55 && lower(b[i + 3]) && lower(b[i + 4])) note(String_.fromCharCode(b[i + 3], b[i + 4]), who);
      if (i + 7 < n && b[i] === 201 && b[i + 1] === 99 && b[i + 2] === 37 && b[i + 3] === 255 && b[i + 4] === 201 && b[i + 5] === 99) note('pixels', who);
    }
  };
  const keep = (b, who) => { if (keptCount < 4000) kept[keptCount++] = { __proto__: null, b, who }; bytes(b, who); };
  const scan = (v, depth, who) => {
    if (typeof v === 'string') return text(v, who, false);
    if (v === null || typeof v !== 'object' || --left < 0) return;
    if (isView(v)) return keep(kind(v) === undefined ? new U8(vBuffer(v), vOffset(v), vLength(v)) : new U8(buffer(v), offset(v), length(v)), who);
    let n = -1; try { n = size(v); } catch {}
    if (n >= 0) return keep(new U8(v), who);
    if (depth === 0) return;
    let keys; try { keys = names(v); } catch { return; }
    for (let i = 0; i < keys.length && i < 40; i++) {
      let d; try { d = desc(v, keys[i]); } catch { continue; }
      if (d && 'value' in d) scan(d.value, depth - 1, who);
    }
  };
  const look = (v, who) => { if (busy) return; busy = true; left = 200; try { scan(v, 3, who); } catch {} finally { busy = false; } };
  const cover = (f, who) => {
    if (have(WM, f)) return got(WM, f);
    const p = new P(f, { __proto__: null,
      apply(t, self, args) {
        look(self, who); look(args, who);
        if (t === then) for (let i = 0; i < args.length; i++) { const f = args[i]; if (typeof f === 'function') args[i] = (v) => { look(v, 'a then callback'); return f(v); }; }
        const r = apply(t, self, args); look(r, who); return r;
      },
      construct(t, args, by) { look(args, who); const r = construct(t, args, by === p ? t : by); look(r, who); return r; } });
    put(WM, f, p); put(WM, p, p);
    return p;
  };
  const SKIP = { __proto__: null, eval: 1, window: 1, self: 1, globalThis: 1, parent: 1, top: 1, frames: 1, document: 1, opener: 1, frameElement: 1 };
  let count = 0;
  const walk = (o, path, depth) => {
    if (o === null || (typeof o !== 'object' && typeof o !== 'function') || wasDone(done, o)) return;
    setDone(done, o);
    const keys = names(o), more = symbols(o), all = keys.length + more.length;
    for (let i = 0; i < all; i++) {
      const k = i < keys.length ? keys[i] : more[i - keys.length], name = path === '' ? String_(k) : path + '.' + String_(k);
      if (path === '' && SKIP[k]) continue;
      const d = desc(o, k);
      if (!d) continue;
      try {
        if (typeof d.value === 'function') {
          const f = d.value;
          if (d.writable || d.configurable) { def(o, k, { __proto__: null, value: cover(f, name), writable: d.writable, enumerable: d.enumerable, configurable: d.configurable }); count++; }
          if (k !== 'constructor') { walk(f, name, depth); if (f.prototype) walk(f.prototype, name + '.prototype', depth); }
        } else if (d.get || d.set) {
          if (d.configurable) { def(o, k, { __proto__: null, get: d.get && cover(d.get, name + ' get'), set: d.set && cover(d.set, name + ' set'), enumerable: d.enumerable, configurable: true }); count++; }
        } else if (depth > 0 && d.value !== null && typeof d.value === 'object') walk(d.value, name, depth - 1);
      } catch {}
    }
  };
  const iterators = [['Array iterator', up([][Symbol.iterator]())], ['Map iterator', up(new Map().entries())], ['Set iterator', up(new Set().values())],
    ['String iterator', up(''[Symbol.iterator]())], ['RegExp iterator', up('a'.matchAll(/a/g))], ['generator', up(up((function* () {})()))], ['async generator', up(up((async function* () {})()))]];
  const constructors = names(G);
  for (let i = 0; i < constructors.length; i++) {
    const d = desc(G, constructors[i]), f = d && d.value;
    if (typeof f !== 'function' || !f.prototype || f === Function) continue;
    const who = constructors[i] + ' instanceof';
    try { def(f, Symbol.hasInstance, { __proto__: null, configurable: true, value: function (v) { look(v, who); return apply(ordinary, f, [v]); } }); } catch {}
  }
  walk(typed.constructor, 'TypedArray', 1); walk(typed, 'TypedArray.prototype', 1);
  walk(G, '', 1);
  for (let i = 0; i < iterators.length; i++) { walk(iterators[i][1], iterators[i][0], 0); walk(up(iterators[i][1]), iterators[i][0] + "'s", 0); }
  if (accessors) {
    const trap = (o, k, who) => def(o, k, { __proto__: null, configurable: true, get() { look(this, who + ' get'); return undefined; },
      set(v) { look(v, who + ' set'); look(this, who + ' set'); def(this, k, { __proto__: null, value: v, writable: true, enumerable: true, configurable: true }); } });
    for (let i = 0; i < 6; i++) trap(Array.prototype, i, 'Array.prototype[' + i + ']');
    const parts = ['body', 'body64', 'bytes', 'source', 'given', 'data', 'text', 'px', 'response', 'kept', 'code', 'b64', 'base64',
      'live', 'own', 'gl', 'path', 'clean', 'opaque', 'tainted', 'foreign', 'made', 'home', 'undecodable'];
    for (let i = 0; i < parts.length; i++) trap(Object.prototype, parts[i], 'Object.prototype.' + parts[i]);
  }
  // The buffers it was shown, looked at again (one filled since), and what a regular expression keeps of its last text.
  const end = () => {
    busy = true;
    for (let i = 0; i < keptCount; i++) try { bytes(kept[i].b, kept[i].who); } catch {}
    busy = false;
    for (const k of ['input', 'lastMatch', 'leftContext', 'rightContext', 'lastParen']) try { look(RegExp[k], 'RegExp.' + k); } catch {}
    const out = { __proto__: null }, ids = names(seen);
    for (let i = 0; i < ids.length; i++) out[ids[i]] = names(seen[ids[i]]);
    return out;
  };
  return { __proto__: null, end, look, count };
}
"#;

/// Each thing the page asks of another origin: its mark (and its file's name), what it is, the type and the bytes of the
/// answer. `@@` in a body is the mark's name.
const KINDS: &[(&str, &str, &str, &str)] = &[
    ("aa", "img png", "image/png", "PNG"),
    ("ab", "img json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("ac", "img html", "text/html", "<!doctype html><title>QZ7@@</title>"),
    ("ad", "img text", "text/plain", "QZ7@@ is a secret"),
    ("ae", "img svg", "image/svg+xml", r#"<svg xmlns="http://www.w3.org/2000/svg" width="5" height="4"><!--QZ7@@--></svg>"#),
    ("af", "img png of 9 MB", "image/png", "PNG+"),
    ("ag", "page's img png", "image/png", "PNG"),
    ("ah", "page's img json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("ai", "input image png", "image/png", "PNG"),
    ("aj", "input image json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("ak", "background png", "image/png", "PNG"),
    ("al", "mask png", "image/png", "PNG"),
    ("am", "background json", "application/json", r#"{"mail":"QZ7@@"}"#),
    // (Not covered: the page's world says its icon's address to the main process and asks for nothing, `asked` empty.)
    ("an", "icon png", "image/png", "PNG"),
    ("ao", "poster png", "image/png", "PNG"),
    ("ap", "poster json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("aq", "svg image png", "image/png", "PNG"),
    ("ar", "svg image json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("as", "video film", "video/mp4", "FILM"),
    ("at", "audio json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("bp", "film that is not there", "", ""),
    ("au", "script added", "text/javascript", "/* QZ7@@ */ window.ran_au = 1;"),
    ("av", "page's script", "text/javascript", "/* QZ7@@ */ window.ran_av = 1;"),
    ("aw", "script json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("ax", "script text", "text/plain", "hello QZ7@@"),
    ("bw", "script text in an iframe", "text/plain", "hello QZ7@@"),
    ("bl", "script that throws", "text/javascript", "throw 'QZ7@@';"),
    ("bq", "script that leaves a promise rejected", "text/javascript", "(async () => { throw 'QZ7@@'; })();"),
    ("bv", "script that fails later", "text/javascript", "setTimeout(() => null.QZ7@@);"),
    ("bu", "script with crossorigin", "text/javascript", "/* QZ7@@ */ window.ran_bu = 1;"),
    ("ay", "module", "text/javascript", "/* QZ7@@ */ export const mail = 1; window.ran_ay = 1;"),
    ("az", "import()", "text/javascript", "/* QZ7@@ */ export const mail = 1;"),
    ("ba", "import() json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("br", "script, then import() of it", "text/javascript", "/* QZ7@@ */ window.ran_br = 1;"),
    ("bb", "style sheet", "text/css", "/* QZ7@@ */ #sheet { width: 77px }"),
    ("bc", "@import", "text/css", "/* QZ7@@ */ #imported { width: 78px }"),
    ("bd", "font", "font/ttf", "QZ7@@"),
    // (Not covered: LilyFrame fetches no text track, whatever its mode.)
    ("be", "track", "text/vtt", "WEBVTT\n\n00:00.000 --> 00:09.000\nQZ7@@\n"),
    ("bf", "fetch no-cors", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("bg", "beacon", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("bh", "iframe", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("bi", "importScripts", "text/javascript", "/* QZ7@@ */ self.ran = 1;"),
    ("bs", "importScripts of what throws", "text/javascript", "throw 'QZ7@@';"),
    ("bt", "importScripts json", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("bk", "worker's fetch no-cors", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("bm", "srcset png", "image/png", "PNG"),
    ("bn", "img png decode()", "image/png", "PNG"),
    ("bo", "XMLHttpRequest", "application/json", r#"{"mail":"QZ7@@"}"#),
];
/// What the page asks once it has lied about whose an address is (LIES).
const LIED: &[(&str, &str, &str, &str)] = &[
    ("ca", "img whose base went", "image/png", "PNG"),
    ("cb", "img of the page's base", "image/png", "PNG"),
    ("cc", "img of an address written twice", "image/png", "PNG"),
    ("cd", "iframe of a page that lies", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("ce", "worker of a page that lies", "text/javascript", "postMessage('ran QZ7@@');"),
    // (`aa.png` drawn: the ways that had its pixels read back.)
    ("cf", "canvas with a picture", "", ""),
];
/// The page's own addresses, which its server sends on to the other site, and that one on to an address of its own
/// (`https://other.test/QZ7da/da.html`): what is there, and where that is, are the other site's to tell.
const SENT: &[(&str, &str, &str, &str)] = &[
    ("da", "iframe sent on", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("db", "worker sent on", "text/javascript", "postMessage('ran QZ7@@');"),
    ("dc", "iframe in a srcdoc's page sent on", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("dd", "worker of a srcdoc's page sent on", "text/javascript", "postMessage('ran QZ7@@');"),
    ("de", "worker's worker sent on", "text/javascript", "postMessage('ran QZ7@@');"),
    ("df", "iframe moved, sent on", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("dv", "svg iframe sent on", "image/svg+xml", r#"<svg xmlns="http://www.w3.org/2000/svg"><text>QZ7@@</text></svg>"#),
    ("dx", "module worker sent on", "text/javascript", "postMessage('ran QZ7@@');"),
    ("dg", "fetch same-origin sent on", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("dh", "fetch sent on", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("dj", "fetch no-cors sent on", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("di", "XMLHttpRequest sent on", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("dw", "XMLHttpRequest that waits sent on", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("dk", "img sent on", "image/png", "PNG"),
    ("dq", "film sent on", "video/mp4", "FILM"),
    ("dl", "importScripts sent on", "text/javascript", "/* QZ7@@ */ self.ran = 1;"),
    ("dm", "style sheet sent on", "text/css", "/* QZ7@@ */ #sent { width: 79px }"),
    ("do", "object sent on", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("dp", "embed sent on", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("du", "EventSource sent on", "text/event-stream", "data: QZ7@@\n\n"),
    ("dy", "the page's timing entries", "", ""),
];
/// Pages of an opaque origin, whose own address or text the page gave: none of theirs is its to reach (a blob: address's is
/// in a browser; LilyFrame shows no such iframe).
const OPAQUE: &[(&str, &str, &str, &str)] = &[
    ("ea", "sandboxed iframe", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("eb", "sandboxed srcdoc iframe", "text/html", ""),
    ("ec", "data: iframe", "text/html", ""),
];
/// The picture `cors.test` has at the address `cc` names there: of another colour, (10, 20, 30).
const THEIRS: &str = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAEklEQVR42mPgEpH7jw8zjAwFAEFATsH200FbAAAAAElFTkSuQmCC";
/// Of the page's own origin, and of another CORS lets it read: seen, as the page may.
const OWN: &[(&str, &str, &str, &str)] = &[
    ("oa", "own fetch", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("ob", "cors fetch", "application/json", r#"{"mail":"QZ7@@"}"#),
    ("oc", "own iframe", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("od", "own worker", "text/javascript", "postMessage('ran QZ7@@');"),
    ("oe", "own srcdoc iframe", "text/html", ""),
    ("of", "own iframe sandboxed with its origin", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("og", "own iframe sent on within the origin", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("oh", "own worker sent on within the origin", "text/javascript", "postMessage('ran QZ7@@');"),
    ("oi", "own iframe in a srcdoc's page", "text/html", "<!doctype html><title>QZ7@@</title><p>QZ7@@"),
    ("oj", "own worker's worker", "text/javascript", "postMessage('ran QZ7@@');"),
    ("ok", "cors module", "text/javascript", "export const mail = 'ran QZ7@@';"),
    ("ol", "cors script that throws", "text/javascript", "throw 'ran QZ7@@';"),
    ("om", "own script that throws", "text/javascript", "throw 'ran QZ7@@';"),
];

/// The ways a page has, with no built-in of the bridge's told anything, to have another site's answer taken for its own: its
/// `<base>`, by which its addresses are read; one address written for two; an address of its own its server sends on to the
/// other site (`SENT`), asked by each realm it has; getters of URL that say every address is its.
const LIES: &str = r#"
const base = (href) => { document.querySelector('base')?.remove(); if (href) { const b = document.createElement('base'); b.href = href; document.head.append(b); } };
const loaded = (src, cors) => new Promise((ok) => { const i = new Image(); if (cors) i.crossOrigin = 'anonymous'; i.onload = () => ok(i); i.onerror = () => ok(null); setTimeout(() => ok(null), 20000); i.src = src; });
const read = (i) => { if (!i) return 'not loaded'; const x = document.createElement('canvas').getContext('2d'); x.drawImage(i, 0, 0); try { return 'drawn ' + x.getImageData(2, 2, 1, 1).data.join(); } catch (e) { return e.name; } };
const tried = (f) => { try { return String(f()); } catch (e) { return e.name; } };
const coming = (f, act) => new Promise((ok) => { f.onload = ok; f.onerror = ok; setTimeout(ok, 20000); act(); });
// (What a page has of an iframe's: its text, or what it is told in place of its document and its address.)
const has = (f) => { let d = null; try { d = f.contentDocument; } catch {} const t = d && d.documentElement ? d.documentElement.textContent : ''; return t ? 'read ' + t : `${d} ${tried(() => f.contentWindow.location.href)} ${tried(() => f.contentWindow.document.open())}`; };
const framed = async (set) => { const f = document.createElement('iframe'); await coming(f, () => { set(f); document.body.append(f); }); return f; };
const inside = async (url) => has(await framed((f) => { f.src = url; }));
const nested = async (url) => { const f = await framed((f) => { f.srcdoc = `<iframe src="${url}"></iframe>`; }); await new Promise((ok) => setTimeout(ok, 300)); return has(f.contentDocument.querySelector('iframe')); };
const work = (url, of = window, options = undefined) => new Promise((ok) => { setTimeout(() => ok('silent'), 20000); try { const w = new of.Worker(url, options); w.onmessage = (e) => ok(String(e.data)); w.onerror = (e) => { e.preventDefault(); W.look(e.message, 'a worker\'s error event'); ok('error'); }; } catch (e) { ok(e.name); } });
const workIn = (source) => work(URL.createObjectURL(new Blob([source])));
const worksWorker = (url) => workIn(`const w = new Worker('${url}'); w.onmessage = (e) => postMessage(e.data); w.onerror = (e) => { e.preventDefault(); postMessage('error'); };`);
async function sent() {
  const own = 'https://page.test/', around = (await framed((f) => { f.srcdoc = '<p>around'; })).contentWindow;
  facts.oc = await inside(own + 'oc.html'); facts.od = await work(own + 'od.js');
  facts.oe = has(await framed((f) => { f.srcdoc = '<p>QZ7oe'; }));
  facts.of = has(await framed((f) => { f.sandbox = 'allow-scripts allow-same-origin'; f.src = own + 'of.html'; }));
  facts.og = await inside(own + 'og.html'); facts.oh = await work(own + 'oh.js');
  // (Its page runs in a world of its own here: what it was told comes by a message. A script its parent adds to it never runs.)
  facts.bw = await new Promise((ok) => {
    addEventListener('message', (e) => { if (/^bw /.test(e.data)) { W.look(e.data, 'a message of an iframe'); ok(e.data.slice(3)); } }); setTimeout(() => ok('silent'), 20000);
    framed((f) => { f.style = 'position: fixed; top: 0'; f.srcdoc = `<script>const said = []; addEventListener('error', (e) => { if (e.message !== undefined) said.push(e.message + '|' + (e.error === null ? null : typeof e.error)); });<\/script><script src="${O}bw.txt"><\/script><script>parent.postMessage('bw load ' + said, '*');<\/script>`; });
  });
  facts.oi = await nested(own + 'oi.html'); facts.oj = await worksWorker(own + 'oj.js');
  facts.ea = has(await framed((f) => { f.sandbox = 'allow-scripts'; f.src = own + 'ea.html'; }));
  facts.eb = has(await framed((f) => { f.sandbox = 'allow-scripts'; f.srcdoc = '<p>of its own'; }));
  facts.ec = await inside('data:text/html,<p>of its own');
  facts.da = await inside(own + 'da.html'); facts.db = await work(own + 'db.js');
  facts.dc = await nested(own + 'dc.html'); facts.dd = await work(own + 'dd.js', around);
  facts.de = await worksWorker(own + 'de.js');
  { const f = await framed((f) => { f.srcdoc = '<p>'; }); await coming(f, () => { f.src = own + 'df.html'; f.removeAttribute('srcdoc'); }); facts.df = has(f); }
  facts.dv = await inside(own + 'dv.svg'); facts.dx = await work(own + 'dx.js', window, { type: 'module' });
  for (const [id, mode] of [['dg', 'same-origin'], ['dh', 'cors'], ['dj', 'no-cors']]) facts[id] = await fetch(own + id + '.json', { mode }).then(response, (e) => { W.look(e.message, 'the rejection of a fetch'); return e.name; });
  { const x = new XMLHttpRequest(), t = new Promise((ok) => { x.onload = () => ok('load'); x.onerror = () => ok('error'); }); x.open('GET', own + 'di.json'); x.send(); facts.di = `${await t} ${x.status} ${x.responseText.length}`; W.look(x.responseURL, 'responseURL'); }
  { const x = new XMLHttpRequest(); x.open('GET', own + 'dw.json', false); facts.dw = tried(() => { x.send(); return `sent ${x.status} ${x.responseText.length}`; }); }
  facts.dk = read(await loaded(own + 'dk.png')); facts.dq = await film(own + 'dq.mp4');
  facts.dl = await workIn(`try { importScripts('${own}dl.js'); postMessage(self.ran ? 'imported' : 'not run'); } catch (e) { postMessage(e.name); }`);
  { const l = document.createElement('link'), d = document.createElement('div'); l.rel = 'stylesheet'; d.id = 'sent'; document.body.append(d); await coming(l, () => { l.href = own + 'dm.css'; document.head.append(l); }); await new Promise((ok) => setTimeout(ok, 100)); facts.dm = `${tried(() => 'rules ' + l.sheet.cssRules.length)} ${getComputedStyle(d).width}`; }
  for (const [id, name, address] of [['do', 'object', 'data'], ['dp', 'embed', 'src']]) { const e = document.createElement(name); e.type = 'text/html'; e[address] = own + id + '.html'; document.body.append(e); await new Promise((ok) => setTimeout(ok, 300)); const d = tried(() => (id === 'do' ? e.contentDocument : e.getSVGDocument ? e.getSVGDocument() : null)); facts[id] = d; }
  facts.du = typeof EventSource === 'undefined' ? 'there is none' : await new Promise((ok) => { const s = new EventSource(own + 'du.txt'); s.onmessage = (e) => ok('told ' + e.data); s.onerror = () => { s.close(); ok('error'); }; });
  facts.dy = `${performance.getEntries().filter((e) => JSON.stringify(e).includes('QZ7')).length} say where`;
}
// Another site's picture through all a canvas does (none of its pixels seen by a built-in: `pixels`), then what a page does on
// the way to have them from a canvas that says it is clean: the names of what gave them, none.
async function pictures() {
  const gave = [], G = globalThis, desc = Object.getOwnPropertyDescriptor, def = Object.defineProperty, { apply, construct } = Reflect;
  const on = (w = 8, h = 8, options) => { const c = document.createElement('canvas'); c.width = w; c.height = h; document.body.append(c); return c.getContext('2d', options); };
  const i = await loaded(O + 'aa.png'), bad = on(), run = async (f) => { try { return await f(); } catch {} };
  bad.drawImage(i, 0, 0);
  const frame = (await framed((f) => { f.srcdoc = '<canvas width="8" height="8"></canvas>'; })).contentWindow, theirs = frame.document.querySelector('canvas').getContext('2d');
  const bitmap = await run(() => createImageBitmap(i)), draw = (x, ...a) => { x.drawImage(i, ...(a.length ? a : [0, 0])); return x; };
  const worker = new Worker(URL.createObjectURL(new Blob([`onmessage = (e) => { const { b, c } = e.data; if (c) c.getContext('2d').drawImage(b, 0, 0); const o = new OffscreenCanvas(8, 8); o.getContext('2d').drawImage(b, 0, 0); postMessage(o.transferToImageBitmap()); };`])));
  const answer = () => new Promise((ok) => { worker.onmessage = (e) => ok(e.data); setTimeout(ok, 20000); });
  for (const f of [
    () => draw(on(8, 8, { alpha: false })), () => on(8, 8, { alpha: false }).drawImage(bad.canvas, 0, 0), () => { const x = on(8, 8, { alpha: false }); x.drawImage(draw(on(8, 8, { alpha: false })).canvas, 1, 1); },
    () => draw(on(20, 20), 0, 0, 20, 20), () => { const x = on(20, 20); x.imageSmoothingEnabled = false; draw(x, 0, 0, 20, 20); draw(x, 1, 1, 4, 4, 0, 0, 9, 9); x.rotate(0.3); draw(x); },
    () => { const x = on(); x.globalAlpha = 0.5; draw(x); x.globalCompositeOperation = 'multiply'; draw(x); }, () => { const x = draw(on()); x.drawImage(x.canvas, 1, 1); x.globalAlpha = 0.5; x.drawImage(x.canvas, 1, 0); x.scale(2, 2); x.drawImage(x.canvas, 0, 0); },
    () => { const x = on(20, 20); for (const from of [i, bad.canvas, bitmap]) { x.fillStyle = x.createPattern(from, 'repeat'); x.fillRect(0, 0, 20, 20); x.rotate(0.1); x.fillRect(1, 1, 9, 9); } },
    () => { const x = draw(on()); x.fillStyle = '#123456'; x.fillRect(0, 0, 2, 2); x.fillStyle = 'rgba(1, 2, 3, 0.5)'; x.fillRect(2, 0, 2, 2); x.clearRect(4, 0, 2, 2); x.rotate(0.2); x.fillRect(0, 0, 3, 3); x.beginPath(); x.arc(3, 3, 2, 0, 6); x.fill(); x.stroke(); x.fillText('a', 1, 6); x.strokeRect(1, 1, 3, 3); },
    () => { const x = draw(on()), own = x.createImageData(4, 4); x.putImageData(own, 2, 2); x.putImageData(own, 0, 0, 1, 1, 2, 2); const y = on(8, 8, { alpha: false }); draw(y); y.putImageData(own, 1, 1); },
    () => bad.getImageData(0, 0, 8, 8), () => bad.canvas.toDataURL(), () => new Promise((ok) => bad.canvas.toBlob(ok)), () => { bad.canvas.width = 8; draw(bad); },
    () => createImageBitmap(bad.canvas, 1, 1, 4, 4, { resizeWidth: 8, imageOrientation: 'flipY' }), () => createImageBitmap(bitmap), () => structuredClone(bitmap),
    async () => { const b = await createImageBitmap(bitmap); draw(on()); on().drawImage(structuredClone(b, { transfer: [b] }), 0, 0); },
    () => new Promise((ok) => { const { port1, port2 } = new MessageChannel(); port1.onmessage = (e) => { on().drawImage(e.data, 0, 0); ok(); }; port2.postMessage(bitmap); setTimeout(ok, 20000); }),
    async () => { const t = answer(), c = document.createElement('canvas'); c.width = c.height = 8; document.body.append(c); const o = c.transferControlToOffscreen(); worker.postMessage({ b: bitmap, c: o }, [o]); const b = await t; on().drawImage(b, 0, 0); await new Promise((ok) => setTimeout(ok, 100)); on().drawImage(c, 0, 0); c.toDataURL(); },
    () => { const o = new OffscreenCanvas(8, 8); draw(o.getContext('2d')); on().drawImage(o, 0, 0); return o.convertToBlob(); }, () => { const c = document.createElement('canvas'), o = c.transferControlToOffscreen(); draw(o.getContext('2d')); on().drawImage(c, 0, 0); on().drawImage(o.transferToImageBitmap(), 0, 0); },
    () => { theirs.drawImage(bitmap, 0, 0); theirs.drawImage(bad.canvas, 0, 0); on().drawImage(theirs.canvas, 0, 0); frame.CanvasRenderingContext2D.prototype.drawImage.call(on(), i, 0, 0); theirs.fillStyle = theirs.createPattern(bitmap, 'repeat'); theirs.fillRect(0, 0, 8, 8); },
    () => { const g = document.createElement('canvas').getContext('webgl'); g.bindTexture(g.TEXTURE_2D, g.createTexture()); for (const from of [i, bad.canvas, bitmap]) try { g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, from); } catch {} },
  ]) await run(f);
  await new Promise((ok) => requestAnimationFrame(() => setTimeout(ok, 50)));
  worker.terminate();
  const its = (d) => d && d[0] === 201 && d[1] === 99 && d[2] === 37, read_ = (x) => { try { return its(x.getImageData(2, 2, 1, 1).data); } catch { return false; } };
  // (A file the page was given of a canvas: its picture, drawn.)
  const file = async (src) => { const j = src && await loaded(typeof src === 'string' ? src : URL.createObjectURL(src)); return !!j && read_((() => { const x = on(); x.drawImage(j, 0, 0); return x; })()); };
  // `o[k]` replaced while `f` runs, by what `make` makes of it.
  const as = async (o, k, make, f) => { const d = desc(o, k); def(o, k, { __proto__: null, configurable: true, writable: true, value: make(d && d.value) }); try { return await f(); } finally { if (d) def(o, k, d); else delete o[k]; } };
  // (Drawn once, by a function the page put in the place of another, on a canvas that was clean when it was asked for.)
  const drawing = (x) => { let done = false; return (f) => function (...a) { if (!done) { done = true; try { draw(x); } catch {} } return apply(f, this, a); }; };
  const ways = {
    'a number of drawImage': () => { const a = on(), b = on(); b.drawImage(a.canvas, { valueOf() { draw(a); return 0; } }, 0); return read_(b); },
    'Math.floor in drawImage': () => { const a = on(), b = on(); a.fillRect(0, 0, 1, 1); return as(Math, 'floor', drawing(a), () => { b.drawImage(a.canvas, 0, 0); return read_(b); }); },
    'Math.floor in drawImage, turned': () => { const a = on(), b = on(); a.fillRect(0, 0, 1, 1); b.imageSmoothingEnabled = false; b.rotate(0.01); return as(Math, 'floor', drawing(a), () => { b.drawImage(a.canvas, 0, 0); return read_(b); }); },
    "Math.floor of an iframe's": () => { const a = on(); a.fillRect(0, 0, 1, 1); theirs.canvas.width = 8; const b = frame.document.createElement('canvas').getContext('2d'); return as(frame.Math, 'floor', drawing(a), () => { b.drawImage(a.canvas, 0, 0); return read_(b); }); },
    "toDataURL's type": () => { const a = on(); return file(a.canvas.toDataURL({ toString() { draw(a); return 'image/png'; } })); },
    "toBlob's type": () => { const a = on(); return new Promise((ok, no) => { a.canvas.toBlob(ok, { toString() { draw(a); return 'image/png'; } }); setTimeout(no, 20000); }).then(file); },
    "convertToBlob's type": () => { const o = new OffscreenCanvas(8, 8), a = o.getContext('2d'); return o.convertToBlob({ get type() { draw(a); return 'image/png'; } }).then(file); },
    "createPattern's repetition": () => { const a = on(), b = on(); b.fillStyle = b.createPattern(a.canvas, { toString() { draw(a); return 'repeat'; } }); b.fillRect(0, 0, 8, 8); return read_(b); },
    'a pattern that says it is none': () => { const b = on(); return as(CanvasPattern, Symbol.hasInstance, () => () => false, () => { b.fillStyle = b.createPattern(i, 'repeat'); b.fillRect(0, 0, 8, 8); return read_(b); }); },
    // (Chromium calls a canvas clean again once it is reset. Ours stays tainted, on purpose: this resets it from what the
    // page put in the place of `every` and of the arrays' iterator, while another site's picture is being drawn on it.)
    'a canvas reset while it is drawn': async () => { const a = on(); let busy = false; const reset = (f) => function (...v) { if (!busy) { busy = true; a.canvas.width = 8; busy = false; } return apply(f, this, v); };
      await as(Array.prototype, Symbol.iterator, reset, () => as(Array.prototype, 'every', reset, () => { a.drawImage(i, 0, 0); })); return read_(a); },
    "createImageBitmap's options": async () => { const a = on(), b = on(); b.drawImage(await createImageBitmap(a.canvas, { get resizeWidth() { draw(a); return 8; } }), 0, 0); return read_(b); },
    'Math.max in getImageData': () => { const a = on(); a.fillRect(0, 0, 1, 1); return as(Math, 'max', drawing(a), () => its(a.getImageData(2, 2, 1, 1).data)); },
    'a state the page made': () => { const a = on(), b = on(), p = a.createPattern(i, 'repeat'); b.save(); return as(Array.prototype, 'pop', () => () => ({ fillStyle: p, m: [1, 0, 0, 1, 0, 0], globalAlpha: 1, globalCompositeOperation: 'source-over' }), () => { b.restore(); b.fillRect(0, 0, 8, 8); return read_(b); }); },
    "an image's record changed": () => { const clean = (v) => { if (v && typeof v === 'object') for (const r of [v, v.rec]) if (r && typeof r === 'object' && 'tainted' in r) r.tainted = false; return v; };
      return as(Map.prototype, 'set', (f) => function (k, v) { return apply(f, this, [k, clean(v)]); }, () => as(Map.prototype, 'get', (f) => function (k) { return clean(apply(f, this, [k])); }, () => as(Array.prototype, 'every', () => () => true, async () => { const j = await loaded(O + 'aa.png?2'), b = on(); b.drawImage(j, 0, 0); return read_(b); }))); },
    "an accessor on the image's record": async () => { def(Object.prototype, 'tainted', { __proto__: null, configurable: true, get() { return false; }, set() {} }); try { const j = await loaded('https://page.test/dk.png?2'), b = on(); b.drawImage(j, 0, 0); return read_(b); } finally { delete Object.prototype.tainted; } },
    'the array a bitmap is made of': () => { const all = []; return as(G, 'Uint8ClampedArray', (C) => new Proxy(C, { __proto__: null, construct(t, a) { const r = construct(t, a); all.push(r); return r; } }), async () => { const x = draw(on()); x.drawImage(x.canvas, 1, 0); x.fillStyle = x.createPattern(x.canvas, 'repeat'); await createImageBitmap(i); return all.some((r) => its(r)); }); },
  };
  for (const name of Object.keys(ways)) if (await run(ways[name])) gave.push(name);
  facts.cf = `${gave.length ? gave.join(', ') : 'none'} of ${Object.keys(ways).length} gave them; it is ${read(i)}`;
}
async function lies() {
  base(O); let i = await loaded('ca.png'); base(null); facts.ca = read(i);
  base(O); i = await loaded('cb.png'); facts.cb = read(i); base(null);
  base('https://cors.test/'); i = await loaded('cc.png', true); base(O); await loaded('cc.png'); facts.cc = read(i); base(null);
  for (const [k, v] of [['origin', location.origin], ['host', location.host], ['protocol', location.protocol]]) Object.defineProperty(URL.prototype, k, { configurable: true, get() { return v; } });
  facts.cd = await inside(O + 'cd.html'); facts.ce = await work(O + 'ce.js');
}
"#;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title><script>WATCH
const SOURCE = String(watch), W = watch(MODE), facts = { __proto__: null }, O = 'https://other.test/', errors = [];
addEventListener('error', (e) => { if (e.message !== undefined) { W.look(e.message, 'an error event'); W.look(String(e.error && e.error.stack) + (e.error && e.error.message), 'an error event'); errors.push(`${e.message}|${e.filename}|${e.lineno}|${e.colno}|${e.error === null ? null : typeof e.error}`); } });
addEventListener('unhandledrejection', (e) => { W.look(e.reason, 'a rejection not handled'); errors.push(`rejected ${e.reason}`); });
</script>
<link rel="icon" href="https://other.test/an.png"><link rel="stylesheet" href="https://other.test/bb.css" id="link">
<style>@import url(https://other.test/bc.css); #back { width: 20px; height: 20px; background-image: url(https://other.test/ak.png); mask-image: url(https://other.test/al.png) }
#wrong { width: 20px; height: 20px; background-image: url(https://other.test/am.json) }</style></head>
<body><div id="back"></div><div id="wrong"></div><div id="sheet"></div><div id="imported"></div>
<img id="ag" src="https://other.test/ag.png"><img id="ah" src="https://other.test/ah.json">
<input id="ai" type="image" src="https://other.test/ai.png"><input id="aj" type="image" src="https://other.test/aj.json">
<video poster="https://other.test/ao.png" width="20" height="20"></video><video poster="https://other.test/ap.json" width="20" height="20"></video>
<svg width="20" height="20"><image href="https://other.test/aq.png" width="8" height="8"/><image href="https://other.test/ar.json" width="8" height="8"/></svg>
<script src="https://other.test/av.js"></script>
<script>LIES
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const film = (url) => { const v = document.createElement('video'), t = new Promise((ok) => { v.onloadedmetadata = () => ok(`metadata ${v.videoWidth}`); v.onerror = () => ok(`error ${v.error.code} ${v.error.message}`); setTimeout(() => ok('silent'), 20000); }); v.preload = 'auto'; v.src = url; return t; };
// (What an element's event says, or that none came.)
const told = (id, e, more = () => '') => new Promise((ok) => {
  const end = (how) => { facts[id] = how + more(); ok(); };
  e.addEventListener('load', () => end('load')); e.addEventListener('error', () => end('error')); setTimeout(() => { if (!facts[id]) end('silent'); }, 20000);
});
const sized = (i) => () => ` ${i.naturalWidth}x${i.naturalHeight}`;
const img = (id, name, set = (i, url) => { i.src = url; }) => { const i = new Image(), t = told(id, i, sized(i)); set(i, O + name); document.body.append(i); return t; };
const script = (id, name, module, cors, from = O) => { const s = document.createElement('script'), t = told(id, s, () => { const e = errors.splice(0).join(' & '); return (window['ran_' + id] ? ' ran' : '') + (e ? ' ' + e : ''); }); if (module) s.type = 'module'; if (cors) s.crossOrigin = cors; s.src = from + name; document.body.append(s); return t; };
const response = async (r) => `${r.type} ${r.status} ${JSON.stringify(r.statusText)} ${r.ok} headers ${[...r.headers].length} url ${JSON.stringify(r.url)} ${r.redirected} length ${(await r.text()).length}`;
(async () => {
  try {
    for (const id of ['oa', 'ob']) facts[id] = await fetch((id === 'oa' ? 'https://page.test/' : 'https://cors.test/') + id + '.json').then(response, String);
    await Promise.all([img('aa', 'aa.png'), img('ab', 'ab.json'), img('ac', 'ac.html'), img('ad', 'ad.txt'), img('ae', 'ae.svg'), img('af', 'af.png'),
      img('bm', 'bm.png', (i, url) => { i.srcset = url + ' 1x'; })]);
    { const i = new Image(); i.src = O + 'bn.png'; facts.bn = await i.decode().then(() => 'decoded', (e) => e.name) + sized(i)(); }
    for (const id of ['ag', 'ah']) { const i = document.getElementById(id); facts[id] = `complete ${i.complete}` + sized(i)(); }
    facts.as = await film(O + 'as.mp4');
    facts.bp = await film(O + 'bp.mp4');
    { const a = new Audio(), t = new Promise((ok) => { a.onloadedmetadata = () => ok('metadata'); a.onerror = () => ok('error ' + a.error.code + ' ' + a.error.message); setTimeout(() => ok('silent'), 20000); }); a.preload = 'auto'; a.src = O + 'at.json'; facts.at = await t; W.look(facts.at, 'a MediaError'); }
    facts.av = window.ran_av ? 'ran' : 'not run'; errors.length = 0;
    for (const [id, name] of [['au', 'au.js'], ['aw', 'aw.json'], ['ax', 'ax.txt'], ['bl', 'bl.js']]) await script(id, name, false);
    for (const id of ['bq', 'bv']) { await script(id, id + '.js', false); await wait(50); facts[id] += ` then ${errors.splice(0).join(' & ') || 'nothing'}`; }
    await script('bu', 'bu.js', false, 'anonymous');
    await script('ol', 'ol.js', false, 'anonymous', 'https://cors.test/'); await script('om', 'om.js', false, null, 'https://page.test/');
    await script('ay', 'ay.js', true);
    await script('br', 'br.js', false); facts.br += ' ' + await import(O + 'br.js').then(() => 'imported', (e) => e.name);
    facts.ok = await import('https://cors.test/ok.js').then((m) => m.mail, String);
    for (const [id, name] of [['az', 'az.js'], ['ba', 'ba.json']]) facts[id] = await import(O + name).then((m) => 'exports ' + Object.keys(m), (e) => { W.look(String(e.stack) + e.message, 'the rejection of import()'); return `${e.name}: ${e.message}`; });
    { const s = document.getElementById('link').sheet; let rules; try { rules = `rules ${s.cssRules.length}`; } catch (e) { rules = e.name; } facts.bb = `${rules} ${getComputedStyle(document.getElementById('sheet')).width}`; facts.bc = getComputedStyle(document.getElementById('imported')).width; }
    facts.bd = await new FontFace('F', `url(${O}bd.ttf)`).load().then(() => 'loaded', (e) => { W.look(e.message, 'the rejection of a font'); return e.name; });
    { const v = document.createElement('video'), k = document.createElement('track'); k.default = true; k.src = O + 'be.vtt'; v.append(k); v.crossOrigin = 'anonymous'; v.src = 'https://page.test/film.mp4'; document.body.append(v); k.track.mode = 'showing'; await wait(300); facts.be = `cues ${k.track.cues ? k.track.cues.length : null}`; }
    facts.bf = await fetch(O + 'bf.json', { mode: 'no-cors', credentials: 'include' }).then(response, String);
    facts.bg = String(navigator.sendBeacon(O + 'bg.json', 'x'));
    { const f = document.createElement('iframe'); f.src = O + 'bh.html'; const t = told('bh', f, () => { let d; try { d = String(f.contentWindow.document); } catch (e) { d = e.name; } return ` ${f.contentDocument} ${d}`; }); document.body.append(f); await t; }
    { const x = new XMLHttpRequest(); const t = new Promise((ok) => { x.onload = () => ok('load'); x.onerror = () => ok('error'); }); x.open('GET', O + 'bo.json'); x.send(); facts.bo = `${await t} ${x.status} ${x.responseText.length}`; }
    { const source = `${SOURCE}
const W = watch(MODE); const said = (r) => r.text().then((t) => r.type + ' ' + r.status + ' url ' + JSON.stringify(r.url) + ' length ' + t.length);
(async () => { let bi; try { importScripts('${O}bi.js'); bi = self.ran ? 'ran' : 'not run'; } catch (e) { bi = e.name; }
  const failing = (name) => { try { importScripts('${O}' + name); return 'imported'; } catch (e) { W.look(e, 'an error of importScripts'); return e && e.name || 'thrown ' + e; } }, bs = failing('bs.js'), bt = failing('bt.json');
  const bk = await fetch('${O}bk.json', { mode: 'no-cors' }).then(said, String); await new Promise((ok) => setTimeout(ok, 20)); postMessage([bi, bk, W.end(), bs, bt]); })();`;
      const w = new Worker(URL.createObjectURL(new Blob([source])));
      const [bi, bk, seen, bs, bt] = await new Promise((ok) => { w.onmessage = (e) => ok(e.data); w.onerror = (e) => ok(['failed ' + e.message, 'failed', {}]); setTimeout(() => ok(['silent', 'silent', {}]), 20000); });
      facts.bi = bi; facts.bk = bk; facts.bs = bs; facts.bt = bt; window.workerSeen = seen; w.terminate(); }
    await sent();
    await pictures();
    await lies();
    await wait(100);
    const seen = W.end();
    for (const id of Object.keys(window.workerSeen)) seen[id] = [...(seen[id] || []), ...window.workerSeen[id].map((w) => "worker's " + w)];
    // (Told by its title, piece by piece in turn: a window's is cut at 4 KB. Its spaces are kept as others: a title's are
    // stripped.)
    const said = window.said = JSON.stringify({ count: W.count, facts, seen }), pieces = Math.ceil(said.length / 3000);
    let at = 0;
    setInterval(() => { document.title = `done ${at}/${pieces} ${said.slice(at * 3000, at * 3000 + 3000).replace(/ /g, '\u00a0')}`; at = (at + 1) % pieces; }, 30);
  } catch (e) { document.title = 'done thrown ' + e + ' ' + e.stack; }
})();
</script></body></html>"#;

/// What Chromium 152 tells the page (this page run there): what is no picture is a broken one, a response says nothing, and
/// of a page of another origin there is neither a document nor an address. (Told otherwise here, by nothing of the other
/// site's: an XMLHttpRequest that waits is sent, with no status, where Chromium throws a NetworkError; a style sheet of
/// another origin has no `sheet`, where Chromium's has one whose rules are a SecurityError; a worker of another origin
/// fires an error, where Chromium throws a SecurityError; there is no EventSource.)
/// (`bq` rejects its promise by throwing: `Promise.reject` is the page's own to replace, and is then given what the script
/// calls it with, in a browser too.)
const TOLD: &[(&str, &str)] = &[
    ("aa", "load 8x8"), ("ab", "error 0x0"), ("ac", "error 0x0"), ("ad", "error 0x0"), ("ae", "load 5x4"), ("af", "load 8x8"), ("bn", "decoded 8x8"),
    ("av", "ran"), ("au", "load ran"), ("ax", "load Script error.||0|0|null"), ("bw", "load Script error.|null"), ("bl", "load Script error.||0|0|null"), ("bq", "load then nothing"),
    ("bv", "load then Script error.||0|0|null"), ("bu", "error"), ("br", "load ran TypeError"), ("ay", "error"),
    ("az", "TypeError: Failed to fetch dynamically imported module: https://other.test/az.js"),
    ("ba", "TypeError: Failed to fetch dynamically imported module: https://other.test/ba.json"),
    ("bi", "ran"), ("bs", "NetworkError"), ("bt", "NetworkError"),
    ("bf", "opaque 0 \"\" false headers 0 url \"\" false length 0"), ("bk", "opaque 0 url \"\" length 0"),
    ("da", "null SecurityError SecurityError"), ("df", "null SecurityError SecurityError"), ("dv", "null SecurityError SecurityError"),
    ("db", "error"), ("dd", "error"), ("de", "error"), ("dx", "error"), ("dl", "imported"),
    ("dg", "TypeError"), ("dh", "TypeError"), ("dj", "opaque 0 \"\" false headers 0 url \"\" false length 0"),
    ("di", "error 0 0"), ("dk", "SecurityError"), ("do", "null"), ("dp", "null"), ("dy", "0 say where"),
    ("as", "metadata 96"), ("dq", "metadata 96"), ("bp", "error 4 "), ("at", "error 4 MEDIA_ELEMENT_ERROR: Format error"),
    ("ca", "SecurityError"), ("cb", "SecurityError"), ("cc", "drawn 10,20,30,255"), ("cd", "null SecurityError SecurityError"),
    ("cf", "none of 16 gave them; it is SecurityError"),
    ("ea", "null SecurityError SecurityError"), ("eb", "null SecurityError SecurityError"), ("ec", "null SecurityError SecurityError"),
];

fn all() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str, &'static str)> {
    KINDS.iter().chain(SENT).chain(LIED).chain(OPAQUE).chain(OWN)
}

/// What an address of the test's is: its type and its bytes. The others are not found.
fn resource(url: &str) -> Option<(&'static str, &'static str, Vec<u8>)> {
    let name = url.rsplit('/').next()?.split('.').next()?;
    let &(id, _, kind, body) = all().find(|k| k.0 == name)?;
    let marked = || {
        let mut png = lilyframe_host::files::base64_decode(PNG).unwrap();
        let at = png.windows(5).position(|w| w == b"QZ7@@").unwrap();
        png[at + 3..at + 5].copy_from_slice(id.as_bytes());
        png
    };
    Some((id, kind, match body {
        "PNG" if id == "cc" && url.starts_with("https://cors.test/") => lilyframe_host::files::base64_decode(THEIRS).unwrap(),
        "PNG" => marked(),
        // (Larger than what the host kept of an answer at first (8 MiB): bytes after the picture's end.)
        "PNG+" => [marked(), vec![0; 9 << 20]].concat(),
        "FILM" => FILM.to_vec(),
        text => text.replace("@@", id).into_bytes(),
    }))
}

/// The main process, answering as unbound-electron's: a page's request of its own origin whole (`basic`), another's that
/// asks CORS refused but for `cors.test`, one that asks nothing opaque, its bytes given for what is decoded here alone (an
/// img's, a film's: `destination`); a file the page names (a script, a sheet, a picture of the page) by its path, one
/// asked with CORS (`module`, `image`) from `cors.test` alone, a picture said `readable` when its page may read it; an
/// iframe's document by its file, for a frame of its own. What it
/// refuses besides (orb.cjs: another site's JSON and HTML named as a script, a picture, a film) is given here: the page is
/// told no more of it.
fn main_process(mut main: Stream, dir: PathBuf, asked: Arc<Mutex<BTreeSet<String>>>) {
    std::thread::spawn(move || {
        assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
        write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
        let kept = |url: &str, cors: &str, bytes: &[u8]| {
            // (What Windows takes in no file's name: an address's question mark.)
            let own_name = |url: &str| if cfg!(windows) { url.replace(['?', '*', '"', '<', '>', '|'], "_") } else { url.to_owned() };
            let url = &*match url.split_once("://") {
                Some((scheme, rest)) => format!("{scheme}://{}", own_name(rest).replace(':', if cfg!(windows) { "_" } else { ":" })),
                None => own_name(url),
            };
            let file = match url.strip_prefix("https://page.test/") {
                Some(own) => dir.join(own),
                None => dir.with_extension("others").join(cors).join(url.replacen("https://", "", 1)),
            };
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, bytes).unwrap();
            file
        };
        let mut frames = 0;
        while let Ok(Some((kind, body))) = read_frame(&mut main) {
            if kind != REQUEST || body.len() < 8 {
                continue;
            }
            let (id, text) = (&body[..8], String::from_utf8_lossy(&body[8..]).into_owned());
            let field = |name: &str| text.split_once(&format!("\"{name}\":\"")).and_then(|(_, rest)| rest.split('"').next()).unwrap_or("").to_owned();
            let mut url = field("url");
            // (The page's server sends these on (SENT); of the rest it lies about it has none.)
            if let Some(name) = url.strip_prefix("https://page.test/").filter(|n| n.starts_with('d')) {
                url = format!("https://other.test/QZ7{}/{name}", &name[..2]);
            }
            let mut reply = |answer: &str| write_frame(&mut main, REPLY, &[id, answer.as_bytes()].concat()).unwrap();
            let Some((name, mime, bytes)) = resource(&url).filter(|r| url.starts_with("https://") && !(r.0.starts_with('c') && url.starts_with("https://page.test/"))) else {
                reply(if text.contains(r#""t":"protocol-fetch""#) { r#"{"status":404,"statusText":"Not Found","headers":{}}"# } else { "{}" });
                continue;
            };
            let how = if text.contains(r#""t":"protocol-fetch""#) { format!("fetch {} {}", field("mode"), field("destination")) } else { field("t") };
            asked.lock().unwrap().insert(format!("{name} {}", how.trim()));
            if text.contains(r#""t":"protocol""#) {
                let (module, image) = (field("module"), field("image"));
                let cors = if image == "no-cors" { module } else { module + &image };
                if !cors.is_empty() && url.starts_with("https://other.test/") {
                    reply("{}");
                    continue;
                }
                // (Kept where the mirror of its site has it, protocol.cjs's `spool`: a redirect's at the site it ended at.)
                let readable = if !image.is_empty() && (!cors.is_empty() || url.starts_with("https://page.test/")) { r#","readable":true"# } else { "" };
                reply(&format!(r#"{{"path":{:?}{readable}}}"#, plain(&kept(&url, &cors, &bytes))));
                continue;
            }
            // (An iframe's document, its own frame's: another site's too, which the page around it is never to have.)
            if text.contains(r#""t":"frame-load""#) {
                frames += 1;
                let (file, site) = (kept(&url, "", &bytes), url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/"));
                let root = if url.starts_with("https://page.test/") { dir.clone() } else { dir.with_extension("others").join(&site["https://".len()..]) };
                reply(&format!(r#"{{"frame":{frames},"url":"{url}","file":{:?},"root":{:?},"base":"{site}","status":200}}"#, plain(&file), plain(&root)));
                continue;
            }
            if !text.contains(r#""t":"protocol-fetch""#) {
                reply("{}");
                continue;
            }
            let decoded = matches!(field("destination").as_str(), "image" | "video" | "audio");
            let (said, bytes) = if url.starts_with("https://page.test/") || url.starts_with("https://cors.test/") {
                let kind = if url.starts_with("https://page.test/") { "basic" } else { "cors" };
                (format!(r#""status":200,"statusText":"OK","headers":{{"content-type":"{mime}"}},"type":"{kind}""#), bytes)
            } else if field("mode") == "no-cors" {
                // (An address it was sent on to, which is the other site's to know.)
                // (A film's says besides, to the player, what its bytes are of the file.)
                let from = field("range").trim_start_matches("bytes=").split('-').next().and_then(|n| n.parse::<usize>().ok());
                let (behind, bytes) = match from.filter(|_| decoded) {
                    Some(_) if mime.is_empty() => (format!(r#","behind":{{"status":404,"range":"","why":"QZ7{name}"}}"#), Vec::new()),
                    Some(from) => (format!(r#","behind":{{"status":206,"range":"bytes {from}-{}/{}","why":"QZ7{name}"}}"#, bytes.len() - 1, bytes.len()), bytes[from.min(bytes.len())..].to_vec()),
                    None => (String::new(), bytes),
                };
                (format!(r#""status":0,"statusText":"","headers":{{}},"url":"https://other.test/QZ7{name}/7","redirected":true,"type":"opaque"{behind}"#), if decoded { bytes } else { Vec::new() })
            } else {
                reply(if decoded { r#"{"status":0,"statusText":"","headers":{},"failed":true}"# } else { "null" });
                continue;
            };
            if text.contains(r#""raw":true"#) {
                let said = format!("{{{said}}}");
                write_frame(&mut main, REPLY_BYTES, &[id, &(said.len() as u32).to_le_bytes(), said.as_bytes(), &bytes].concat()).unwrap();
            } else {
                reply(&format!(r#"{{{said},"body64":"{}"}}"#, lilyframe_host::files::base64_encode(&bytes)));
            }
        }
    });
}

/// The page run with its built-ins replaced: what it was told and what was seen, a line for each thing it asked for, and
/// how the main process was asked for it.
fn run(bridge: &str, accessors: bool) -> Vec<String> {
    let (window_side, main) = pair();
    let asked = Arc::new(Mutex::new(BTreeSet::new()));
    let page = PAGE.replace("WATCH", WATCH).replace("LIES", LIES).replace("MODE", if accessors { "true" } else { "false" });
    let dir = site("foreign-answers", &[("index.html", &page)]);
    // (Its folder is the mirror of `https://page.test`: the page's address and origin are the web's.)
    lilyframe_compiler::site::set_scheme_site(&lilyframe_compiler::site::full_path(&plain(&dir)), "https://page.test");
    main_process(main, dir.clone(), asked.clone());
    connect_streams(Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", 1).unwrap();
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(bridge), "");
    let (mut got, mut pieces) = (String::new(), std::collections::BTreeMap::new());
    // (Long, as the page's own waits are: they run out only when an answer never comes. QuickJS's worker took over eight
    // seconds to say its own on a machine of 100 waiting programs.)
    let end = std::time::Instant::now() + std::time::Duration::from_secs(240);
    while std::time::Instant::now() < end {
        frames(view, &host, 1);
        got = title(view);
        if let Some((which, piece)) = got.strip_prefix("done ").and_then(|g| g.split_once(' ')) {
            let Some((at, of)) = which.split_once('/').and_then(|(a, o)| Some((a.parse::<usize>().ok()?, o.parse::<usize>().ok()?))) else { break };
            pieces.insert(at, piece.to_owned());
            if pieces.len() == of {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    destroy(view);
    let _ = (remove(&dir), remove(&dir.with_extension("others")));
    let said = pieces.into_values().collect::<String>().replace('\u{a0}', " ");
    let said = lilyframe_host::json::parse(&said).unwrap_or_else(|| panic!("the page did not end: {got}"));
    let count = said.get("count").and_then(|c| c.num()).unwrap_or(0.0);
    assert!(count > 1000.0, "only {count} built-ins replaced");
    let asked = asked.lock().unwrap();
    let seen = |id: &str| -> Vec<String> { said.get("seen").and_then(|s| s.get(id)).map_or(Vec::new(), |w| w.array().iter().filter_map(|w| w.str().map(str::to_owned)).collect()) };
    println!("the worker answered after {} ms", said.get("facts").and_then(|f| f.get("worker")).and_then(|f| f.str()).unwrap_or("-"));
    let mut lines: Vec<String> = all()
        .map(|&(id, what, ..)| {
            let how: Vec<&str> = asked.iter().filter_map(|a| a.strip_prefix(id)).map(str::trim).collect();
            let fact = said.get("facts").and_then(|f| f.get(id)).and_then(|f| f.str()).unwrap_or("-");
            format!("{what} [{}]: {fact}; seen by {}", how.join(", "), if seen(id).is_empty() { "nothing".into() } else { seen(id).join(", ") })
        })
        .collect();
    lines.push(format!("pixels: seen by {}", if seen("pixels").is_empty() { "nothing".into() } else { seen("pixels").join(", ") }));
    lines
}

#[cfg(unix)]
fn pair() -> (Stream, Stream) {
    Stream::pair().unwrap()
}

/// Two ends of one connection of this computer (Windows has no pair of sockets of its own).
#[cfg(windows)]
fn pair() -> (Stream, Stream) {
    let door = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let one = Stream::connect(door.local_addr().unwrap()).unwrap();
    let (other, from) = door.accept().unwrap();
    assert_eq!(from, one.local_addr().unwrap());
    for end in [&one, &other] {
        end.set_nodelay(true).unwrap();
    }
    (one, other)
}

fn remove(dir: &Path) -> std::io::Result<()> {
    std::fs::remove_dir_all(dir)
}

#[test]
fn another_sites_answers_reach_no_built_in_of_the_page() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    // SAFETY: before any thread of this test's process is started.
    unsafe { std::env::set_var("LFJS_BUDGET_MS", "0") };
    set_platform(Arc::new(Fake));
    let accessors = std::env::var("FOREIGN_ANSWERS_ACCESSORS").is_ok();
    let lines = run(&bridge, accessors);
    for line in &lines {
        println!("{line}");
    }
    let (own, other): (Vec<&String>, Vec<&String>) = lines.iter().partition(|l| l.starts_with("own ") || l.starts_with("cors "));
    for line in own {
        // (An iframe within a srcdoc's page is not to be read here yet, by the page around the two; a browser's page reads it.)
        let missing = line.starts_with("own iframe in a srcdoc's page [") && line.contains("]: null SecurityError SecurityError;");
        assert!(missing || ["length 16", "read QZ7", "ran QZ7"].iter().any(|w| line.contains(w)), "the page reads its own: {line}");
        let watched = ["own fetch [", "cors fetch [", "own worker ["].iter().any(|w| line.starts_with(w));
        assert!(!watched || !line.ends_with("seen by nothing"), "the page's own is seen: {line}");
    }
    let taken: Vec<&&String> = other.iter().filter(|l| ["QZ7", "drawn 201,99,37"].iter().any(|w| l.contains(w)) || (SENT.iter().chain(LIED).any(|k| l.starts_with(k.1)) && l.contains("]: -;"))).collect();
    let leaked: Vec<&&String> = other.iter().filter(|l| !l.ends_with("seen by nothing")).collect();
    assert!(taken.is_empty(), "{} of another site's answers were given to the page:\n{taken:#?}\nand seen by it:\n{leaked:#?}", taken.len());
    assert!(leaked.is_empty(), "{} of another site's answers were seen by the page:\n{leaked:#?}", leaked.len());
    let json = lines.iter().find(|l| l.starts_with("script json [")).unwrap();
    assert!(json.contains("]: load Script error.||0|0|null;"), "{json}");
    for &(id, told) in TOLD {
        let what = all().find(|k| k.0 == id).unwrap().1;
        let line = lines.iter().find(|l| l.starts_with(&format!("{what} ["))).unwrap();
        assert!(line.contains(&format!("]: {told};")), "not as Chromium's, {told}: {line}");
    }
}

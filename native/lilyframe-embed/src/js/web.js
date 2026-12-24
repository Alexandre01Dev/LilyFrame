// Run in a page of the web, in its page host, before the page's own scripts: what the library (src/web/answer.rs) hears of
// the page besides its requests. Its address, its console, what the user copies, the forms that leave it.
// The first statement takes the engine's object away: with it a page could speak to the library as the page host does, and
// open the system's panels. The library ends a page host that says anything before `ready`.
// Everything used after that is kept aside now, before the page can change it. What is said is the site's word all the same.
// `bound`: the application bound this site to its view, and the page has its `lilyframe` (messages.js) from its start.
((bound, messages) => (address) => {
  'use strict';
  const engine = globalThis.lilyframe; delete globalThis.lilyframe;
  const link = engine && engine.plugins && engine.plugins.electron;
  if (!link) return;
  const G = globalThis, D = G.document, apply = Reflect.apply, define = Object.defineProperty, write = JSON.stringify, text = String;
  const { call, onEvent } = link;
  // (Without a prototype: a page's own `toJSON` is not asked.)
  const say = (message) => { call('send', write(message)); };
  say({ __proto__: null, t: 'ready' });

  const describe = Object.getOwnPropertyDescriptor, above = Object.getPrototypeOf;
  const getter = (of, name) => {
    for (let at = of; at; at = above(at)) {
      const found = describe(at, name);
      if (found) return found.get ? () => apply(found.get, of, []) : () => of[name];
    }
    return () => undefined;
  };
  const listen = (type, f) => { apply(G.addEventListener, G, [type, f]); };
  const sliced = String.prototype.slice, coded = String.prototype.charCodeAt, lowered = String.prototype.toLowerCase;
  const slice = (s, from, to) => apply(sliced, s, [from, to]), code = (s, i) => apply(coded, s, [i]), lower = (s) => apply(lowered, s, []);

  // The address. froglight makes a document's from its file's name: where the two differ, the network's counts.
  const href = getter(G.location, 'href');
  const replace = G.history.replaceState;
  if (href() !== address) { try { apply(replace, G.history, [G.history.state, '', address]); } catch { /* froglight's stays */ } }
  let known = address;
  const readdressed = () => {
    const now = href();
    if (now === known) return;
    known = now;
    say({ __proto__: null, t: 'address', url: now });
  };
  readdressed();
  for (const name of ['pushState', 'replaceState']) {
    const was = G.history[name];
    const { [name]: value } = { [name](data, unused, url) { const out = apply(was, this, arguments); readdressed(); return out; } };
    define(G.History ? G.History.prototype : G.history, name, { value, writable: true, enumerable: true, configurable: true });
  }
  let moved = 0;
  listen('popstate', () => { moved++; readdressed(); });
  listen('hashchange', readdressed);
  // The engine goes back and forward in this document only, and says nothing of the others: the library has their list.
  const later = G.setTimeout, went = G.history.go;
  const { go } = {
    go(steps) {
      const by = Number(steps) | 0, at = moved;
      apply(went, this, [by]);
      if (by !== 0) apply(later, G, [() => { if (moved === at) say({ __proto__: null, t: 'go', by }); }, 50]);
    },
  };
  define(G.History ? G.History.prototype : G.history, 'go', { value: go, writable: true, enumerable: true, configurable: true });

  // The console.
  const LONGEST = 16384;
  const Fault = Error, isArray = Array.isArray, tag = Object.prototype.toString, plain = Object.prototype;
  const shown = (value) => {
    if (typeof value === 'string') return value;
    if (typeof value === 'function') return `function ${value.name}`;
    if (typeof value !== 'object' || value === null) return text(value);
    try {
      if (value instanceof Fault) {
        const head = `${value.name}: ${value.message}`, stack = text(value.stack || '');
        return stack === '' || slice(stack, 0, head.length) === head ? stack || head : `${head}\n${stack}`;
      }
      const from = above(value);
      if (isArray(value) || from === plain || from === null) return write(value);
    } catch { /* it cannot be written: its kind, then */ }
    return apply(tag, value, []);
  };
  const line = (args) => {
    let out = '', next = 0;
    if (typeof args[0] === 'string') {
      const format = args[next++];
      let from = 0;
      for (let i = 0; i < format.length - 1; i++) {
        if (code(format, i) !== 37) continue;
        const what = slice(format, i + 1, i + 2);
        const known = what === 's' || what === 'd' || what === 'i' || what === 'f' || what === 'o' || what === 'O' || what === 'c';
        if (what !== '%' && (!known || next >= args.length)) continue;
        out += slice(format, from, i) + (what === '%' ? '%' : what === 'c' ? (next++, '') : shown(args[next++]));
        from = ++i + 1;
      }
      out += slice(format, from);
    }
    for (; next < args.length; next++) out += (next > 0 ? ' ' : '') + shown(args[next]);
    return out;
  };
  const tell = (level, message) => { say({ __proto__: null, t: 'console', level, message: slice(message, 0, LONGEST) }); };
  const levels = { __proto__: null, log: 0, info: 0, debug: 0, warn: 1, error: 2 };
  for (const name in levels) {
    const { [name]: value } = { [name](...args) { tell(levels[name], line(args)); } };
    define(G.console, name, { value, writable: true, enumerable: true, configurable: true });
  }
  listen('error', (e) => { if (e.message) tell(2, `Uncaught ${e.message}${e.filename ? ` (${e.filename}:${e.lineno})` : ''}`); });
  listen('unhandledrejection', (e) => { tell(2, `Uncaught (in promise) ${shown(e.reason)}`); });

  // What is copied: the wall keeps the system's clipboard from the page host. The library tells it only after a press or a key
  // of the user's; the page is told yes when it saw one too.
  const active = G.navigator.userActivation ? getter(G.navigator.userActivation, 'isActive') : () => false;
  const focused = getter(D, 'activeElement'), selection = G.getSelection, Later = Promise, resolve = Later.resolve, then = Later.prototype.then;
  const copied = (what) => { if (typeof what === 'string' && what !== '') say({ __proto__: null, t: 'copy', text: what }); };
  const selected = () => {
    const at = focused();
    if (at && typeof at.selectionStart === 'number' && typeof at.value === 'string') {
      return at.type === 'password' ? '' : slice(at.value, at.selectionStart, at.selectionEnd);
    }
    return text(apply(selection, G, []) || '');
  };
  const given = (e) => (e.clipboardData ? text(e.clipboardData.getData('text/plain')) : '');
  for (const type of ['copy', 'cut']) {
    listen(type, (e) => {
      if (!e.isTrusted) return;
      // (After every listener of the page has had its say.)
      const what = selected();
      apply(then, apply(resolve, Later, []), [() => { copied(e.defaultPrevented ? given(e) : what); }]);
    });
  }
  const clipboard = G.navigator.clipboard;
  if (clipboard) {
    const { writeText, write: writeItems } = clipboard;
    const put = (name, value) => { try { define(clipboard, name, { value, writable: true, enumerable: true, configurable: true }); } catch { /* the engine's stays: it refuses */ } };
    put('writeText', function (what) {
      if (!active()) return apply(writeText, clipboard, [what]);
      copied(text(what));
      return apply(resolve, Later, []);
    });
    put('write', async function (items) {
      if (!active()) return apply(writeItems, clipboard, [items]);
      const blob = await items[0].getType('text/plain');
      copied(await blob.text());
    });
  }
  const { execCommand } = D;
  define(G.Document ? G.Document.prototype : D, 'execCommand', {
    value(command, ...more) {
      const name = lower(text(command));
      if ((name !== 'copy' && name !== 'cut') || !active()) return apply(execCommand, this, [command, ...more]);
      let what = selected(), kept = true;
      try {
        const e = new G.ClipboardEvent(name, { bubbles: true, cancelable: true, composed: true, clipboardData: new G.DataTransfer() });
        kept = (focused() || D.body).dispatchEvent(e);
        if (!kept) what = given(e);
      } catch { /* the selection, then */ }
      copied(what);
      if (kept && name === 'cut') apply(execCommand, D, ['delete']);
      return what !== '';
    },
    writable: true, enumerable: true, configurable: true,
  });

  // A form that leaves the page: the engine only says so. Its fields are made into what a browser sends.
  const Form = G.FormData, each = Form.prototype.forEach, Address = G.URL, Bytes = G.TextEncoder, encode = Bytes.prototype.encode;
  const getAttribute = G.Element.prototype.getAttribute, attribute = (of, name) => (of ? apply(getAttribute, of, [name]) : null);
  const encoder = new Bytes(), base = getter(D, 'baseURI'), open = G.open, random = Math.random, named = D.getElementsByTagName;
  const HEX = '0123456789ABCDEF';
  let ASCII = '';
  for (let i = 32; i < 127; i++) ASCII += String.fromCharCode(i);
  const escaped = (value) => {
    const bytes = apply(encode, encoder, [value]);
    let out = '';
    for (let i = 0; i < bytes.length; i++) {
      const b = bytes[i];
      if ((b >= 48 && b <= 57) || (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b === 42 || b === 45 || b === 46 || b === 95) out += slice(ASCII, b - 32, b - 31);
      else out += b === 32 ? '+' : '%' + HEX[b >> 4] + HEX[b & 15];
    }
    return out;
  };
  // Every end of a line as CR LF; in a name, as `end`.
  const lines = (value, end) => {
    let out = '', from = 0;
    for (let i = 0; i < value.length; i++) {
      const c = code(value, i);
      if (c !== 10 && c !== 13) continue;
      out += slice(value, from, i) + end;
      if (c === 13 && code(value, i + 1) === 10) i++;
      from = i + 1;
    }
    return out + slice(value, from);
  };
  const quoted = (name) => {
    let out = '', from = 0;
    const whole = lines(name, '%0D%0A');
    for (let i = 0; i < whole.length; i++) if (code(whole, i) === 34) { out += slice(whole, from, i) + '%22'; from = i + 1; }
    return out + slice(whole, from);
  };
  const body = (form, submitter, type, boundary) => {
    let out = '', lost = false;
    apply(each, new Form(form, submitter || undefined), [(value, key) => {
      const name = text(key), file = typeof value !== 'string';
      if (file && value.size > 0) lost = true;
      if (type === 'multipart/form-data') {
        out += `--${boundary}\r\nContent-Disposition: form-data; name="${quoted(name)}"`;
        out += file ? '; filename=""\r\nContent-Type: application/octet-stream\r\n\r\n\r\n' : `\r\n\r\n${lines(value, '\r\n')}\r\n`;
      } else {
        const simple = lines(file ? value.name : value, '\r\n');
        if (type === 'text/plain') out += `${lines(name, '\r\n')}=${simple}\r\n`;
        else out += (out === '' ? '' : '&') + escaped(lines(name, '\r\n')) + '=' + escaped(simple);
      }
    }]);
    if (lost) tell(1, 'a form was sent without its files: a page of the web has no files here');
    return type === 'multipart/form-data' ? `${out}--${boundary}--\r\n` : out;
  };
  const isFrame = (name) => {
    const frames = apply(named, D, ['iframe']);
    for (let i = 0; i < frames.length; i++) if (attribute(frames[i], 'name') === name) return true;
    return false;
  };
  listen('lilyframe:form', (e) => {
    if (!e.isTrusted) return;
    const { form, submitter } = e.detail;
    const said = (name) => attribute(submitter, 'form' + name) ?? attribute(form, name) ?? '';
    const method = lower(said('method'));
    if (method === 'dialog') return;
    let action;
    try { action = new Address(said('action') || href(), base()).href; } catch { return; }
    const target = said('target'), here = target === '' || lower(target) === '_self' || lower(target) === '_top' || lower(target) === '_parent';
    if (!here && isFrame(target)) return tell(1, `a form was not sent: its answer is for the frame '${target}'`);
    if (method !== 'post') {
      const query = body(form, submitter, '', '');
      if (here) return say({ __proto__: null, t: 'form', action, method: 'get', type: '', body: query });
      const to = new Address(action);
      to.search = query;
      return apply(open, G, [to.href, '_blank']);
    }
    let type = lower(said('enctype'));
    if (type !== 'multipart/form-data' && type !== 'text/plain') type = 'application/x-www-form-urlencoded';
    let boundary = '----LilyFrameForm';
    for (let i = 0; i < 24; i++) boundary += HEX[(random() * 16) | 0];
    const written = body(form, submitter, type, boundary);
    if (type === 'multipart/form-data') type += `; boundary=${boundary}`;
    // (A form that asks for a new window and posts goes here: the user sees what they sent.)
    say({ __proto__: null, t: 'form', action, method: 'post', type, body: written });
  });

  // Two ways to another page the engine does not take: `<meta http-equiv=refresh>`, and `open` in this same window, which it
  // gave the application as a new one.
  const place = G.location, leads = place.assign, instead = place.replace, reload = place.reload;
  const { open: opens } = { open(url, target, ...more) {
    const where = target === undefined ? '' : lower(text(target)), named = url === undefined ? '' : text(url);
    if (named === '' || (where !== '_self' && where !== '_top' && where !== '_parent')) return apply(open, G, [url, target, ...more]);
    apply(leads, place, [new Address(named, base()).href]);
    return G;
  } };
  define(G, 'open', { value: opens, writable: true, enumerable: true, configurable: true });
  const matched = RegExp.prototype.exec, query = D.querySelectorAll;
  const REFRESH = /^\s*(\d+)[\d.]*(?:\s*[;,\s]\s*(?:url\s*=\s*)?(?:"([^"]*)|'([^']*)|(.*)))?/i;
  let refreshed = false;
  const refresh = () => {
    const metas = refreshed ? [] : apply(query, D, ['meta[http-equiv="refresh" i][content]']);
    if (metas.length === 0) return;
    const asked = apply(matched, REFRESH, [attribute(metas[0], 'content')]);
    if (!asked) return;
    refreshed = true;
    const named = asked[2] ?? asked[3] ?? asked[4] ?? '';
    let to = '';
    try { to = named === '' ? '' : new Address(named, base()).href; } catch { return; }
    apply(later, G, [() => { if (to === '' || to === href()) apply(reload, place, []); else apply(instead, place, [to]); }, asked[1] * 1000]);
  };
  listen('DOMContentLoaded', refresh);
  listen('load', refresh);

  // The hyphens the engine finds where a word may be cut are drawn by froglight in the middle of the lines too, over the
  // letters: a page of the web has none of them.
  try {
    const sheet = new G.CSSStyleSheet();
    sheet.replaceSync('* { hyphens: manual !important }');
    D.adoptedStyleSheets = [sheet];
  } catch { /* they are drawn, then */ }

  // What the application says to the page: words {t: 'lfe', c: what it is, p: its parts}. Each is told to be taken before the
  // page says anything after it, so the library knows which of the two came last. And what the page says to the application:
  // lines, numbered. The library says up to which it took them; past 1024 or 8 MB that it did not, there is no room.
  const TooMany = RangeError, evaluate = G.eval, readyState = getter(D, 'readyState'), root = getter(D, 'documentElement');
  const MOST = 1024, MOST_BYTES = 8380000, find = RegExp.prototype.exec, WIDE = /[^\x00-\x7f]/;
  const sizes = { __proto__: null }, answers = { __proto__: null }, early = { __proto__: null };
  let taken = 0, written = 0, freed = 0, bytes = 0, firstAnswer = 0, nextAnswer = 0, firstEarly = 0, nextEarly = 0;
  let page = null, parsed = false;
  const settle = () => {
    if (taken === 0) return;
    say({ __proto__: null, t: 'took', count: taken });
    taken = 0;
  };
  const sent = (what) => {
    settle();
    const whole = write({ __proto__: null, t: 'word', n: written + 1, line: what });
    // (The engine's encoder takes ten times as long as this look.)
    const size = apply(find, WIDE, [whole]) === null ? whole.length : apply(encode, encoder, [whole]).length;
    if (size > MOST_BYTES) throw new TooMany('lilyframe: this is more than 8 MB');
    if (written - freed >= MOST || bytes + size > MOST_BYTES) return false;
    sizes[++written] = size;
    bytes += size;
    call('send', whole);
    return true;
  };
  const site = {
    __proto__: null,
    say: (what) => { if (!sent(what)) throw new TooMany('lilyframe: too many messages at once'); },
    // (The application waits for it: it goes once there is room.)
    answer: (what) => { if (firstAnswer < nextAnswer || !sent(what)) answers[nextAnswer++] = what; },
  };
  const words = {
    __proto__: null,
    'lf:bind': () => { if (page === null) page = messages(site); },
    'lf:took': (upTo) => {
      while (freed < upTo && freed < written) {
        bytes -= sizes[++freed];
        delete sizes[freed];
      }
      while (firstAnswer < nextAnswer && sent(answers[firstAnswer])) delete answers[firstAnswer++];
      if (page !== null) page.more();
    },
    'lf:run': (number, script) => {
      const failed = (e) => {
        let why = 'the script threw what cannot be written';
        try { why = text(e && e.message || e); } catch { /* that, then */ }
        site.answer(`lf:throw [${number},"",${write(slice(why, 0, LONGEST))},"",0]`);
      };
      const good = (value) => {
        try { site.answer(`lf:return [${number},${write(value) || 'null'}]`); } catch (e) { failed(e); }
      };
      try {
        const value = evaluate(script);
        if (value && typeof value.then === 'function') value.then(good, failed); else good(value);
      } catch (e) { failed(e); }
    },
  };
  const act = (word) => {
    taken++;
    const own = words[word.c];
    try {
      if (own) apply(own, undefined, word.p); else if (page !== null) page.hear(word.c, word.p);
    } catch (e) { tell(2, shown(e)); }
  };
  const start = () => {
    parsed = true;
    while (firstEarly < nextEarly) {
      const word = early[firstEarly];
      delete early[firstEarly++];
      act(word);
    }
    settle();
  };
  // (What calls the page's functions waits for its scripts to have run, and for its own listeners of this.)
  listen('DOMContentLoaded', () => { apply(later, G, [start, 0]); });
  if (bound) words['lf:bind']();
  onEvent((all) => {
    if (!parsed && readyState() === 'complete') start();
    for (let i = 0; i < all.length; i++) {
      const word = all[i];
      if (!word || word.t !== 'lfe') continue;
      const waits = word.c === 'lf:call' || word.c === 'lf:run' || word.c === 'lf:message' || word.c === 'lf:style' && root() === null;
      if (waits && !parsed) early[nextEarly++] = word; else act(word);
    }
    settle();
  });
})(__BOUND__, __MESSAGES__)('__ADDRESS__');
//# sourceURL=lilyframe-web.js

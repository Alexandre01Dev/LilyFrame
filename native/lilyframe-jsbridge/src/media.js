// ---- HTMLMediaElement, Media Source Extensions and Media Capabilities (HTML §4.8.11, w3.org/TR/media-source-2,
// w3.org/TR/media-capabilities) over the host's players (lilyframe-host/src/media/element.rs, `media.*`). Compiled the
// first time a page has a media element with something to play, calls one, or reaches one of these interfaces
// (03-html.js: media()), never before: a page without media pays nothing for it.
//
// The element is the master: it chooses its source, asks for its bytes with the page's own requests (its cookies, its
// CORS, the private addresses refused as its other requests are) and gives them to its player, which opens nothing by
// itself; the player's state comes back at each turn of the event loop (`poll`) and becomes events here. ----
(function mediaSetup(d) {
  'use strict';
  const { G, N, ID, wrap, isHtml, getA, fail, hostCall, hostCallBytes, hostRequest, hostFetch,
    netRoute, netRequest, netAbort, queueTask, fireEvent, Event, EventTarget, defineHandlers, addTimer, dropTimer, requestFrame, urlOf, blobOf,
    newObjectURL, isConnected, windowed, indexed, childIds, parse, stringify } = d;
  const EMPTY = 0, IDLE = 1, LOADING = 2, NO_SOURCE = 3;
  const PIECE = 1 << 20;
  const tell = (op, ...fields) => hostCall('media.' + op, fields.join('\t'));
  // (A host without players: nothing plays, as before there were any.)
  const able = hostCall('media.can', '') !== undefined;
  const can = (type) => (able && tell('can', type)) || '';
  const segments = (type) => able && tell('mse', type) === '1';
  const illegal = () => new TypeError('Illegal constructor');
  let making = false;
  const make = (C, ...a) => { making = true; try { return new C(...a); } finally { making = false; } };
  const tag = (C, name) => Object.defineProperty(C.prototype, Symbol.toStringTag, { value: name, configurable: true });
  const microtask = (fn) => { Promise.resolve().then(fn); };

  // ---- TimeRanges, MediaError. ----
  const rangesOf = new WeakMap();
  class TimeRanges {
    constructor(list) { if (!making) throw illegal(); rangesOf.set(this, list); }
    get length() { return rangesOf.get(this).length; }
    start(i) { return bound(this, i, 0, 'start', arguments.length); }
    end(i) { return bound(this, i, 1, 'end', arguments.length); }
  }
  tag(TimeRanges, 'TimeRanges');
  function bound(o, i, side, what, given) {
    if (!given) throw new TypeError(`Failed to execute '${what}' on 'TimeRanges': 1 argument required, but only 0 present.`);
    const list = rangesOf.get(o);
    i >>>= 0;
    if (i >= list.length) throw fail('IndexSizeError', `Failed to execute '${what}' on 'TimeRanges': The index provided (${i}) is greater than or equal to the maximum bound (${list.length}).`);
    return list[i][side];
  }
  const ranges = (list) => make(TimeRanges, list);

  const errors = new WeakMap();
  class MediaError {
    constructor(code, message) { if (!making) throw illegal(); errors.set(this, { code, message }); }
    get code() { return errors.get(this).code; }
    get message() { return errors.get(this).message; }
  }
  tag(MediaError, 'MediaError');
  d.constants(MediaError, { MEDIA_ERR_ABORTED: 1, MEDIA_ERR_NETWORK: 2, MEDIA_ERR_DECODE: 3, MEDIA_ERR_SRC_NOT_SUPPORTED: 4 });

  // ---- An element's state. ----
  const states = new WeakMap(); // its wrapper -> its state
  // The players open: key -> the state, or a WeakRef to it for one nothing would hold in a browser either (out of the
  // document, not playing), closed when its element is gone.
  const players = new Map();
  const isMedia = (id) => N.kind(id) === 1 && (isHtml(id, 'video') || isHtml(id, 'audio'));
  function stateOf(el) {
    const known = states.get(el);
    if (known) return known;
    const id = el === null || typeof el !== 'object' ? undefined : el[ID];
    if (id === undefined || !isMedia(id)) throw new TypeError('Illegal invocation');
    const st = {
      el, id, video: isHtml(id, 'video'), key: 0, host: 0, epoch: 0, selection: 0,
      network: EMPTY, ready: 0, error: null, currentSrc: '', paused: true, ended: false, seeking: false, target: 0, start: 0, seeks: 0,
      autoplaying: true, loadedData: false, byMuted: false,
      rate: 1, defaultRate: 1, volume: 1, muted: getA(id, 'muted') !== null, pitch: true,
      pending: [], settles: [], duration: Number.NaN, width: 0, height: 0, buffered: [], played: [], from: null, clean: true, object: null,
      // Its resource: its address, its bytes when they are here whole, the piece asked for, what the player wants.
      url: '', cors: null, whole: null, asked: null, need: null, origin: null, deferred: null, tries: 0, told: 0, idle: false, pointer: 0,
      source: null, ticker: 0, frames: new Map(), presented: -1,
    };
    states.set(el, st);
    return st;
  }
  const ofId = (id) => stateOf(wrap(id));

  // A task of the element's: gone when it loads something else (HTML's "media element event task source").
  function later(st, fn) {
    const epoch = st.epoch;
    queueTask(() => { if (st.epoch === epoch) fn(); });
  }
  const fire = (st, type) => { fireEvent(st.el, new Event(type)); };
  const event = (st, type) => later(st, () => fire(st, type));

  // The promises play() gave, settled in a task of their own (at once when something else is loaded).
  function settle(st, error) {
    const promises = st.pending;
    if (!promises.length) return;
    st.pending = [];
    let done = false;
    const run = () => {
      if (done) return;
      done = true;
      for (const p of promises) if (error) p.reject(error); else p.resolve();
    };
    st.settles.push(run);
    queueTask(() => { const i = st.settles.indexOf(run); if (i >= 0) st.settles.splice(i, 1); run(); });
  }

  // Held while it plays, loads or is in the document.
  function hold(st) {
    if (!st.key) return;
    const held = isConnected(st.id) || !st.paused || st.ready === 0 || st.seeking || st.pending.length > 0 || typeof WeakRef !== 'function';
    players.set(st.key, held ? st : new WeakRef(st));
  }
  const alive = (v) => (typeof WeakRef === 'function' && v instanceof WeakRef ? v.deref() : v);
  function sweep() {
    for (const [key, v] of players) if (!alive(v)) { players.delete(key); tell('close', key); }
  }

  function closePlayer(st) {
    stopAsking(st);
    if (st.key) { players.delete(st.key); tell('close', st.key); }
    Object.assign(st, { key: 0, host: 0, whole: null, need: null, deferred: null, origin: null, seeks: 0, idle: false, tries: 0, presented: -1 });
    tick(st);
  }
  function stopAsking(st) {
    const a = st.asked;
    st.asked = null;
    if (!a) return;
    if (a.timer) dropTimer(a.timer);
    if (a.host && st.key) tell('ask', st.key, '');
    if (a.net) netAbort(a.net);
  }

  // ---- Loading (HTML §4.8.11.5): the media element load algorithm, resource selection, resource fetch. ----
  function load(st) {
    const was = st.network;
    st.epoch++;
    for (const run of st.settles.splice(0)) run();
    if (was === IDLE || was === LOADING) event(st, 'abort');
    if (was !== EMPTY) {
      event(st, 'emptied');
      if (st.source) detachSource(st);
      closePlayer(st);
      const moved = st.ready > 0 && position(st) > 0;
      const known = !Number.isNaN(st.duration);
      Object.assign(st, { network: EMPTY, ready: 0, seeking: false, ended: false, loadedData: false, target: 0, duration: Number.NaN, width: 0, height: 0, buffered: [], played: [], from: null, clean: true });
      if (moved) event(st, 'timeupdate');
      if (known) event(st, 'durationchange');
      if (!st.paused) {
        st.paused = true;
        const promises = st.pending;
        st.pending = [];
        for (const p of promises) p.reject(fail('AbortError', 'The play() request was interrupted by a new load request. https://goo.gl/LdLk22'));
      }
    }
    if (st.rate !== st.defaultRate) { st.rate = st.defaultRate; event(st, 'ratechange'); }
    st.error = null;
    st.autoplaying = true;
    select(st);
  }

  const sourcesOf = (st) => childIds(st.id).filter((c) => isHtml(c, 'source'));
  function select(st) {
    if (!able) return;
    st.network = NO_SOURCE;
    const token = ++st.selection;
    microtask(() => {
      if (st.selection !== token) return;
      const src = getA(st.id, 'src');
      const children = src === null ? sourcesOf(st) : null;
      if (children && !children.length) { st.network = EMPTY; return; }
      st.network = LOADING;
      event(st, 'loadstart');
      if (children) { st.pointer = 0; nextSource(st, token); return; }
      st.pointer = -1;
      // (In a document without a window every address is refused, a blob's too, and nothing is asked: Chromium 152.)
      const url = src.trim() === '' || !windowed(st.id) ? null : urlOf(st.id, src);
      if (!url) { refused(st, src.trim() === '' ? 'MEDIA_ELEMENT_ERROR: Empty src attribute' : 'MEDIA_ELEMENT_ERROR: Media load rejected by URL safety check'); return; }
      st.currentSrc = url;
      resource(st, url);
    });
  }
  // The next <source> that may play (`pointer`: the one tried before).
  function nextSource(st, token) {
    const list = sourcesOf(st);
    const at = st.pointer === 0 ? 0 : list.indexOf(st.pointer) + 1;
    for (const id of list.slice(at)) {
      st.pointer = id;
      const src = getA(id, 'src'), type = getA(id, 'type'), query = getA(id, 'media');
      const url = src === null || src.trim() === '' || !windowed(id) ? null : urlOf(id, src);
      if (url && !(type !== null && type.trim() !== '' && can(type) === '') && (query === null || d.matches(query))) {
        st.currentSrc = url;
        st.network = LOADING;
        resource(st, url);
        return;
      }
      later(st, () => fireEvent(wrap(id), new Event('error')));
    }
    if (st.selection === token || token === undefined) st.network = NO_SOURCE;
  }
  // "Dedicated media source failure steps", or the next <source>.
  function refused(st, why) {
    closePlayer(st);
    if (st.source) detachSource(st);
    if (st.pointer > 0) {
      const id = st.pointer;
      later(st, () => fireEvent(wrap(id), new Event('error')));
      nextSource(st);
      return;
    }
    st.error = make(MediaError, 4, why);
    st.network = NO_SOURCE;
    settle(st, fail('NotSupportedError', 'Failed to load because no supported source was found.'));
    event(st, 'error');
  }

  const preloadOf = (st) => {
    const v = getA(st.id, 'preload');
    if (getA(st.id, 'autoplay') !== null) return 'auto';
    return v === null ? 'metadata' : v.trim().toLowerCase() === 'none' ? 'none' : v === '' || v.trim().toLowerCase() === 'auto' ? 'auto' : 'metadata';
  };
  function resource(st, url) {
    st.url = url;
    st.clean = true;
    const cors = getA(st.id, 'crossorigin');
    st.cors = cors === null ? null : cors.trim().toLowerCase() === 'use-credentials' ? 'include' : 'same-origin';
    const at = /#(?:.*&)?t=(?:npt:)?(\d+(?:\.\d*)?)/.exec(url);
    if (at && !st.start) st.start = +at[1];
    const media = mediaURLs.get(url.replace(/#.*$/, ''));
    if (media) { attachSource(st, media); return; }
    if (preloadOf(st) === 'none' && st.paused) {
      st.network = IDLE;
      st.deferred = () => open(st, 'web');
      event(st, 'suspend');
      return;
    }
    open(st, 'web');
  }
  // Its player, and what the element asks of it.
  function open(st, kind) {
    st.deferred = null;
    if (!able) return;
    st.network = LOADING;
    const url = st.url.replace(/#.*$/, '');
    if (kind === 'web') {
      const blob = blobOf(url);
      if (blob === null) { refused(st, 'MEDIA_ELEMENT_ERROR: Media load rejected by URL safety check'); return; }
      if (blob) st.whole = blob;
      // (A site on this machine: the host reads its file itself.)
      else if (url.startsWith('file:')) kind = 'file';
    }
    sweep();
    const key = tell('open', kind, st.video ? 1 : 0, url);
    if (typeof key !== 'string' || !/^\+\d+$/.test(key)) { refused(st, `MEDIA_ELEMENT_ERROR: ${key || 'Media load rejected'}`); return; }
    st.key = +key;
    players.set(st.key, st);
    if (getA(st.id, 'loop') !== null) tell('loop', st.key, 1);
    if (st.rate !== 1) tell('rate', st.key, st.rate);
    volume(st);
    if (!st.paused) tell('play', st.key);
    place();
  }
  const volume = (st) => { if (st.key) tell('volume', st.key, st.volume, st.muted ? 1 : 0); };

  // ---- Its bytes: the pieces its player asks for, one at a time, each a request of the page's own. ----
  function feed(st) {
    if (!st.key || st.asked || !st.need || st.source) return;
    // (preload="metadata", not played: its first picture, then nothing more.)
    if (st.ready >= 2 && st.paused && !st.seeking && preloadOf(st) !== 'auto') { idle(st, true); return; }
    idle(st, false);
    const at = st.need[0];
    if (st.whole === true) {
      st.need = null;
      tell('give', st.key, at);
      return;
    }
    if (st.whole) {
      const end = Math.min(at + PIECE, st.whole.length);
      const parts = at < end ? st.whole.cut(at, end) : [];
      st.need = null;
      if (!parts.length) push(st, at, st.whole.length, new Uint8Array(0));
      let from = at;
      for (const p of parts) { push(st, from, st.whole.length, p); from += p.length; }
      return;
    }
    const url = st.url.replace(/#.*$/, '');
    const headers = [['range', `bytes=${at}-${at + PIECE - 1}`]];
    const asked = st.asked = { at, host: false, net: 0, timer: 0 };
    const done = (r) => { if (st.asked === asked) { st.asked = null; arrived(st, at, r); } };
    const mode = st.cors === null ? 'no-cors' : 'cors', credentials = st.cors === null ? 'include' : st.cors;
    // (A page from the web asks its app's main process, with CORS too: the bridge's own network hides the piece's place in
    // the file, Content-Range, which few servers expose.)
    if (!d.networkPage() && netRoute(url, { mode, credentials })) {
      let head = null;
      const chunks = [];
      let length = 0;
      try {
        asked.net = netRequest(url, 'GET', headers, null, {}, {
          head(ev) { head = ev; },
          data(ev, chunk) {
            chunks.push(chunk);
            length += chunk.length;
          },
          end() {
            const all = new Uint8Array(length);
            let to = 0;
            for (const c of chunks) { all.set(c, to); to += c.length; }
            const h = {};
            for (const [k, v] of head.headers) h[k] = v;
            done({ status: head.status, headers: h, bytes: all, url: head.url, type: 'cors' });
          },
          error(ev) { done({ failed: ev.message }); },
        });
      } catch (e) { queueTask(() => done({ failed: String(e && e.message) })); }
      return;
    }
    const extra = { mode, credentials, destination: st.video ? 'video' : 'audio' };
    // (A page from the web: its bytes go from its network to the player, never through this realm; what is said of them
    // comes with the player's news.)
    asked.host = tell('ask', st.key, stringify(hostRequest(url, 'GET', headers, null, extra))) === '1';
    if (!asked.host) queueTask(() => done(hostFetch(url, 'GET', headers, null, extra)));
  }
  const push = (st, at, total, bytes) => { hostCallBytes('media.data', `${st.key} ${at} ${total}\n`, bytes); };
  function idle(st, yes) {
    if (st.idle === yes) return;
    st.idle = yes;
    st.network = yes ? IDLE : LOADING;
    if (yes) event(st, 'suspend');
  }
  const header = (h, name) => { for (const k in h) if (k.toLowerCase() === name) return String(h[k]); return ''; };
  const originOf = (url) => { try { return new G.URL(url).origin; } catch { return 'null'; } };
  function arrived(st, at, r) {
    // (Another origin's answer, asked without CORS: the host read it and gave its bytes to the player; this realm, whose
    // built-ins the page may have replaced, has one word of what became of them.)
    const opaque = r && r.type === 'opaque';
    if (opaque) st.clean = false;
    const status = !r ? 0 : opaque ? r.did === 'failed' ? 400 : r.did === 'lost' || !r.did ? 0 : 200 : r.behind ? r.behind.status : r.status;
    if (!r || r.failed || !(status >= 200 && status < 300 || status === 416)) {
      // (A film under way asks again before it gives up.)
      if (st.ready > 0 && status < 400 && ++st.tries <= 3) {
        const asked = st.asked = { at, host: false, net: 0, timer: addTimer(() => { if (st.asked === asked) { st.asked = null; feed(st); } }, 500 * st.tries) };
        return;
      }
      // (Chromium's words, the same whether the answer was refused, was an error or never came.)
      broken(st, st.ready > 0 ? 2 : 4, opaque ? '' : `MEDIA_ELEMENT_ERROR: ${st.ready > 0 ? 'Network' : 'Format'} error`);
      return;
    }
    st.tries = 0;
    if (opaque) {
      if (r.did === 'moved') { broken(st, 2, ''); return; }
      st.need = null;
      if (r.did === 'whole') {
        st.whole = true;
        st.need = [at, true];
        feed(st);
      }
      progress(st);
      return;
    }
    // (HTML: every piece is of the origin the first came from: one site's bytes are not finished by another's.)
    const from = originOf(r.url || st.url);
    if (st.origin !== null && st.origin !== from && st.cors === null) { broken(st, 2, 'MEDIA_ELEMENT_ERROR: Origin changed'); return; }
    st.origin = from;
    const range = r.behind ? r.behind.range || '' : header(r.headers || {}, 'content-range');
    st.need = null;
    if (status === 416) {
      const total = /\*\/(\d+)/.exec(range);
      push(st, at, total ? +total[1] : at, new Uint8Array(0));
    } else if (status === 206) {
      const m = /^bytes (\d+)-(\d+)\/(\d+|\*)$/i.exec(range.trim());
      if (!m || +m[1] !== at) { broken(st, st.ready > 0 ? 2 : 4, 'MEDIA_ELEMENT_ERROR: Range error'); return; }
      const total = m[3] === '*' ? -1 : +m[3];
      if (r.bytes) push(st, at, total, r.bytes);
      else tell('take', st.key, at, total);
    } else if (!r.bytes) {
      // A server without ranges: all of it, kept by the host and given by pieces.
      st.whole = true;
      tell('whole', st.key);
      st.need = [at, true];
      feed(st);
    } else {
      const bytes = r.bytes;
      st.whole = { length: bytes.length, cut: (a, b) => [bytes.subarray(a, b)] };
      st.need = [at, true];
      feed(st);
    }
    progress(st);
  }
  function progress(st) {
    const now = Date.now();
    if (now - st.told > 350) { st.told = now; event(st, 'progress'); }
  }
  // It cannot go on (or never began: another source, or none).
  function broken(st, code, why) {
    if (code === 4 || st.ready === 0) { refused(st, why); return; }
    stopAsking(st);
    st.error = make(MediaError, code, why);
    st.network = IDLE;
    event(st, 'error');
  }

  // ---- What the players say. ----
  function poll() {
    if (!players.size) return;
    const keys = [];
    for (const [key, v] of players) {
      if (alive(v)) keys.push(key);
      else { players.delete(key); tell('close', key); }
    }
    const text = keys.length ? hostCall('media.poll', keys.join('\t')) : '';
    if (!text || text === '[]') return;
    for (const s of parse(text)) {
      const st = alive(players.get(s.id));
      if (st) news(st, s);
    }
  }
  function news(st, s) {
    for (const [what, value] of s.presses) press(st, what, value);
    if (st.key !== s.id) return;
    if (s.came !== undefined && st.asked && st.asked.host) {
      const { at } = st.asked;
      st.asked = null;
      arrived(st, at, s.came);
      if (st.key !== s.id) return;
      // (What it wants now comes with its next news.)
      s.need = s.came ? null : s.need;
    }
    st.buffered = s.buffered;
    st.need = s.need;
    if (s.error && !st.error) {
      for (const a of s.answers) answered(st, a);
      // (Why another origin's does not play is not the page's to know: Chromium says no more of it.)
      if (!st.clean) broken(st, s.error[0], s.error[0] === 4 || st.ready === 0 ? 'MEDIA_ELEMENT_ERROR: Format error' : '');
      else broken(st, s.error[0], (s.error[0] === 4 ? 'DEMUXER_ERROR_COULD_NOT_OPEN: ' : 'PIPELINE_ERROR_DECODE: ') + s.error[1]);
      return;
    }
    const duration = s.duration === null ? Number.NaN : s.duration < 0 ? Infinity : s.duration;
    if (s.ready > 0 && !Object.is(duration, st.duration)) { st.duration = duration; event(st, 'durationchange'); }
    if (s.ready > 0 && (s.width !== st.width || s.height !== st.height)) {
      st.width = s.width;
      st.height = s.height;
      if (st.video) event(st, 'resize');
    }
    if (s.seeks !== st.seeks) {
      st.seeks = s.seeks;
      if (st.seeking && !s.seeking) {
        st.seeking = false;
        ready(st, s.ready);
        event(st, 'timeupdate');
        event(st, 'seeked');
      } else if (!st.seeking && getA(st.id, 'loop') !== null) {
        // (It went back to its start by itself.)
        event(st, 'seeking');
        event(st, 'timeupdate');
        event(st, 'seeked');
      }
    }
    ready(st, s.ready);
    for (const a of s.answers) answered(st, a);
    if (s.ended && !st.ended && !st.seeking) {
      st.ended = true;
      later(st, () => {
        mark(st);
        fire(st, 'timeupdate');
        if (!st.paused) {
          st.paused = true;
          if (st.key) tell('pause', st.key);
          fire(st, 'pause');
          settle(st, fail('AbortError', 'The play() request was interrupted by a call to pause(). https://goo.gl/LdLk22'));
        }
        fire(st, 'ended');
        tick(st);
      });
    }
    tick(st);
    hold(st);
    feed(st);
    if (st.frames.size) watchFrames(st);
  }
  function ready(st, r) {
    const was = st.ready;
    if (r === was) return;
    st.ready = r;
    if (was === 0) {
      event(st, 'loadedmetadata');
      if (st.start > 0) { const t = st.start; st.start = 0; seek(st, t); }
    }
    if (r >= 2 && !st.loadedData) { st.loadedData = true; event(st, 'loadeddata'); }
    if (was >= 3 && r <= 2 && !st.paused && !st.ended) { event(st, 'timeupdate'); event(st, 'waiting'); }
    if (was <= 2 && r >= 3) {
      event(st, 'canplay');
      if (!st.paused) playing(st);
    }
    if (r === 4 && was < 4) {
      if (st.autoplaying && st.paused && getA(st.id, 'autoplay') !== null && allowed(st)) begin(st);
      event(st, 'canplaythrough');
    }
  }
  // "Notify about playing".
  function playing(st) {
    const promises = st.pending;
    st.pending = [];
    const run = () => { for (const p of promises.splice(0)) p.resolve(); };
    st.settles.push(run);
    later(st, () => fire(st, 'playing'));
    queueTask(() => { const i = st.settles.indexOf(run); if (i >= 0) st.settles.splice(i, 1); run(); });
    tick(st);
  }

  // timeupdate four times a second while it plays, and what was played.
  function tick(st) {
    const on = !!st.key && !st.paused && !st.ended && st.ready >= 3 && !st.seeking;
    if (on === (st.ticker !== 0)) return;
    if (!on) { dropTimer(st.ticker); st.ticker = 0; mark(st); st.from = null; return; }
    st.from = position(st);
    const beat = () => {
      st.ticker = addTimer(beat, 250);
      mark(st);
      fire(st, 'timeupdate');
    };
    st.ticker = addTimer(beat, 250);
  }
  function mark(st) {
    if (st.from === null || !st.key) return;
    const to = position(st);
    if (!(to > st.from)) return;
    const list = [...st.played, [st.from, to]].sort((a, b) => a[0] - b[0]), out = [];
    for (const r of list) {
      const last = out[out.length - 1];
      if (last && r[0] <= last[1]) last[1] = Math.max(last[1], r[1]);
      else out.push([r[0], r[1]]);
    }
    st.played = out;
    st.from = to;
  }
  function position(st) {
    if (st.ready === 0) return st.start;
    if (st.seeking) return st.target;
    const t = st.key ? Number.parseFloat(tell('time', st.key)) : 0;
    return Number.isNaN(t) ? 0 : t;
  }

  // ---- Playing, pausing, seeking. ----
  // A page from the web plays with sound once its user did something in it; a muted video at any time; an app's own page
  // always (Electron's autoplayPolicy, `no-user-gesture-required`).
  const allowed = (st) => !d.networkPage() || d.activated() || (st.video && st.muted);
  function begin(st) {
    st.paused = false;
    st.byMuted = !d.activated() && d.networkPage();
    if (st.key) tell('play', st.key);
    event(st, 'play');
    if (!able) return;
    if (st.ready < 3) event(st, 'waiting');
    else playing(st);
    hold(st);
    feed(st);
  }
  function start(st) {
    if (st.network === EMPTY) select(st);
    if (st.deferred) st.deferred();
    if (st.ended) seek(st, 0);
    if (st.paused) begin(st);
    else if (st.ready >= 3) settle(st, null);
    st.autoplaying = false;
  }
  function play(st) {
    if (st.error && st.error.code === 4) return Promise.reject(fail('NotSupportedError', 'The element has no supported sources.'));
    if (!allowed(st)) return Promise.reject(fail('NotAllowedError', "play() failed because the user didn't interact with the document first. https://goo.gl/xX8pDD"));
    return new Promise((resolve, reject) => {
      if (!able) { resolve(); if (st.paused) begin(st); return; }
      st.pending.push({ resolve, reject });
      start(st);
    });
  }
  function pause(st) {
    if (st.network === EMPTY) select(st);
    st.autoplaying = false;
    if (st.paused) return;
    st.paused = true;
    if (st.key) tell('pause', st.key);
    tick(st);
    event(st, 'timeupdate');
    event(st, 'pause');
    settle(st, fail('AbortError', 'The play() request was interrupted by a call to pause(). https://goo.gl/LdLk22'));
    hold(st);
  }
  function seek(st, to) {
    if (st.ready === 0) { st.start = to; return; }
    const end = Number.isFinite(st.duration) ? st.duration : Infinity;
    mark(st);
    st.from = null;
    Object.assign(st, { target: Math.min(Math.max(to, 0), end), seeking: true, ended: false });
    if (st.key) tell('seek', st.key, st.target);
    tick(st);
    event(st, 'seeking');
    hold(st);
    feed(st);
  }
  // A press on the controls the host draws: the user's own.
  function press(st, what, value) {
    d.activate();
    if (what === 'play') play(st).catch(() => {});
    else if (what === 'pause') pause(st);
    else if (what === 'seek') seek(st, value);
    else if (what === 'muted') setMuted(st, value !== 0);
    else if (what === 'volume') { if (value > 0) setMuted(st, false); setVolume(st, value); }
    else if (what === 'rate') setRate(st, value);
    else if (what === 'fullscreen') d.fullscreen(st.el);
  }
  function setMuted(st, m) {
    if (st.muted === m) return;
    st.muted = m;
    volume(st);
    event(st, 'volumechange');
    // (One that began because it was muted stops when a script gives it its sound: Chromium's autoplay policy.)
    if (!m && st.byMuted && !st.paused && !d.activated()) pause(st);
  }
  function setVolume(st, v) {
    if (st.volume === v) return;
    st.volume = v;
    volume(st);
    event(st, 'volumechange');
  }
  function setRate(st, v) {
    if (st.rate === v) return;
    st.rate = v;
    if (st.key) tell('rate', st.key, v);
    event(st, 'ratechange');
  }
  const number = (v, what, name = 'HTMLMediaElement') => {
    v = +v;
    if (!Number.isFinite(v)) throw new TypeError(`Failed to set the '${what}' property on '${name}': The provided double value is non-finite.`);
    return v;
  };
  const rate = (v, what) => {
    v = number(v, what);
    if (v !== 0 && (v < 0.0625 || v > 16)) throw fail('NotSupportedError', `Failed to set the '${what}' property on 'HTMLMediaElement': The provided playback rate (${v}) is not in the supported playback range.`);
    return v;
  };

  // The interface's members, called on the element by 03-html.js's prototypes.
  const element = {
    get error() { return stateOf(this).error; },
    get currentSrc() { return stateOf(this).currentSrc; },
    get networkState() { return stateOf(this).network; },
    get readyState() { return stateOf(this).ready; },
    get seeking() { return stateOf(this).seeking; },
    get paused() { return stateOf(this).paused; },
    get ended() { return stateOf(this).ended; },
    get duration() { return stateOf(this).duration; },
    get currentTime() { return position(stateOf(this)); },
    set currentTime(v) { seek(stateOf(this), number(v, 'currentTime')); },
    get volume() { return stateOf(this).volume; },
    set volume(v) {
      const st = stateOf(this);
      v = number(v, 'volume');
      if (v < 0 || v > 1) throw fail('IndexSizeError', `Failed to set the 'volume' property on 'HTMLMediaElement': The volume provided (${v}) is outside the range [0, 1].`);
      setVolume(st, v);
    },
    get muted() { return stateOf(this).muted; },
    set muted(v) { setMuted(stateOf(this), !!v); },
    get playbackRate() { return stateOf(this).rate; },
    set playbackRate(v) { setRate(stateOf(this), rate(v, 'playbackRate')); },
    get defaultPlaybackRate() { return stateOf(this).defaultRate; },
    set defaultPlaybackRate(v) {
      const st = stateOf(this);
      v = rate(v, 'defaultPlaybackRate');
      if (v !== st.defaultRate) { st.defaultRate = v; event(st, 'ratechange'); }
    },
    get preservesPitch() { return stateOf(this).pitch; },
    set preservesPitch(v) { stateOf(this).pitch = !!v; },
    get buffered() { return ranges(stateOf(this).buffered); },
    get played() { const st = stateOf(this); mark(st); return ranges(st.played); },
    get seekable() {
      const st = stateOf(this);
      if (st.ready === 0 || Number.isNaN(st.duration)) return ranges([]);
      if (Number.isFinite(st.duration)) return ranges(st.duration > 0 || !st.source ? [[0, st.duration]] : []);
      const live = st.source && sources.get(st.source).live, b = st.buffered;
      if (live) return ranges([[b.length ? Math.min(live[0], b[0][0]) : live[0], b.length ? Math.max(live[1], b[b.length - 1][1]) : live[1]]]);
      return ranges(b.length ? [[0, b[b.length - 1][1]]] : []);
    },
    get srcObject() { return stateOf(this).object; },
    set srcObject(v) {
      const st = stateOf(this);
      if (v !== null && v !== undefined) throw new TypeError("Failed to set the 'srcObject' property on 'HTMLMediaElement': Failed to convert value to 'MediaStream'.");
      st.object = null;
      load(st);
    },
    get mediaKeys() { stateOf(this); return null; },
    get videoWidth() { return stateOf(this).width; },
    get videoHeight() { return stateOf(this).height; },
    get webkitDecodedFrameCount() { return quality(stateOf(this))[0]; },
    get webkitDroppedFrameCount() { return quality(stateOf(this))[1]; },
    play() { try { return play(stateOf(this)); } catch (e) { return Promise.reject(e); } },
    pause() { pause(stateOf(this)); },
    load() { load(stateOf(this)); },
    fastSeek(t) { seek(stateOf(this), number(t, 'fastSeek')); },
    canPlayType(type) {
      if (!arguments.length) throw new TypeError("Failed to execute 'canPlayType' on 'HTMLMediaElement': 1 argument required, but only 0 present.");
      return can(String(type));
    },
    setMediaKeys(keys) { return keys === null ? Promise.resolve() : Promise.reject(fail('NotSupportedError', 'Media keys are not supported.')); },
    getVideoPlaybackQuality() {
      const [total, dropped] = quality(stateOf(this));
      return make(VideoPlaybackQuality, { creationTime: G.performance.now(), totalVideoFrames: total, droppedVideoFrames: dropped, corruptedVideoFrames: 0 });
    },
    requestVideoFrameCallback(callback) {
      const st = stateOf(this);
      if (typeof callback !== 'function') throw new TypeError("Failed to execute 'requestVideoFrameCallback' on 'HTMLVideoElement': parameter 1 is not of type 'Function'.");
      const id = ++frameCallback;
      st.frames.set(id, callback);
      watchFrames(st);
      return id;
    },
    cancelVideoFrameCallback(id) { stateOf(this).frames.delete(+id); },
  };
  const quality = (st) => (st.key && parse(tell('quality', st.key) || '[0,0]')) || [0, 0];
  const qualities = new WeakMap();
  class VideoPlaybackQuality {
    constructor(q) { if (!making) throw illegal(); qualities.set(this, q); }
  }
  for (const k of ['creationTime', 'totalVideoFrames', 'droppedVideoFrames', 'corruptedVideoFrames'])
    Object.defineProperty(VideoPlaybackQuality.prototype, k, { get() { return qualities.get(this)[k]; }, enumerable: true, configurable: true });
  tag(VideoPlaybackQuality, 'VideoPlaybackQuality');

  // requestVideoFrameCallback: looked at each frame of the page while a callback waits and pictures may come.
  let frameCallback = 0;
  function watchFrames(st) {
    if (st.watching || !st.key || st.ready < 2 || !st.frames.size) return;
    st.watching = true;
    requestFrame((now) => {
      st.watching = false;
      if (!st.key || !st.frames.size) return;
      const [count, time] = parse(tell('shown', st.key) || '[0,null]');
      if (count !== st.presented && time !== null) {
        st.presented = count;
        const callbacks = [...st.frames.values()];
        st.frames.clear();
        for (const f of callbacks) {
          queueTask(() => f(now, { presentationTime: now, expectedDisplayTime: now, width: st.width, height: st.height, mediaTime: time, presentedFrames: count }));
        }
      }
      if (!st.paused || st.seeking || st.presented < 0) watchFrames(st);
    });
  }

  // The picture shown now, for a canvas: its pixels, whether they may be read back. Null when there is none yet.
  function picture(el) {
    const st = stateOf(el);
    if (st.ready < 2 || !st.key) return null;
    const text = tell('picture', st.key);
    if (!text) return null;
    const [w, h, , b64] = text.split(' ');
    return { px: d.bytesOf(b64), w: +w, h: +h, clean: st.clean, opaque: true };
  }

  // Where each player is shown: its element's name at the host (0, the document's, for none: a script's elements have
  // negative ones).
  function place() {
    for (const v of players.values()) {
      const st = alive(v);
      if (!st) continue;
      const host = d.hostOf(st.id) || 0;
      if (host !== st.host) { st.host = host; tell('at', st.key, host); }
    }
  }

  // ---- What the document does to an element. ----
  // It, or a <source> of its, was put in.
  function inserted(id) {
    const st = ofId(id);
    if (st.network === EMPTY) select(st);
    else if (st.network === NO_SOURCE && st.pointer > 0 && !st.error) nextSource(st);
  }
  // It is another document's now. What it was loading was the other's: its load starts again, which in a document without
  // a window (it went into a template's contents) is its end. One refused there stays so until its src is set or it is
  // told to load(); one whose sources were tries them again (Chromium 152).
  function adopted(id) {
    const st = states.get(wrap(id));
    if (!st) return;
    if (st.network === IDLE || st.network === LOADING) load(st);
    else if (st.network === NO_SOURCE && !st.error && st.pointer !== -1 && windowed(id)) select(st);
  }
  function removed(id) {
    const st = states.get(wrap(id));
    if (st) microtask(() => { if (!isConnected(id)) { pause(st); hold(st); place(); } });
  }
  function attribute(id, name, value) {
    if (name === 'src') { if (value !== null) load(ofId(id)); return; }
    const st = states.get(wrap(id));
    if (!st) return;
    if (name === 'loop' && st.key) tell('loop', st.key, value === null ? 0 : 1);
    else if (name === 'crossorigin') { if (st.network !== EMPTY) load(st); }
    else if (name === 'preload' || name === 'autoplay') {
      if (st.deferred && preloadOf(st) !== 'none') st.deferred();
      if (name === 'autoplay' && value !== null && st.ready === 4 && st.autoplaying && st.paused && allowed(st)) begin(st);
      feed(st);
    }
  }

  // ---- Media Source Extensions. ----
  const mediaURLs = new Map(); // object URL -> MediaSource
  const sources = new WeakMap(); // MediaSource -> its state
  const buffers = new WeakMap(); // SourceBuffer -> its state
  const lists = new WeakMap();
  let nextBuffer = 0;
  const slot = (map, o) => { const s = map.get(o); if (!s) throw new TypeError('Illegal invocation'); return s; };
  const told = (target, type) => queueTask(() => fireEvent(target, new Event(type)));

  class SourceBufferList extends EventTarget {
    constructor() { if (!making) throw illegal(); super(); }
    get length() { return lists.get(this)().length; }
  }
  tag(SourceBufferList, 'SourceBufferList');
  const listOf = (items) => {
    const target = make(SourceBufferList), proxy = indexed(target, items);
    lists.set(target, items);
    lists.set(proxy, items);
    return proxy;
  };

  class MediaSource extends EventTarget {
    constructor() {
      super();
      const s = { state: 'closed', st: null, duration: Number.NaN, all: [], active: [], live: null };
      s.list = listOf(() => s.all);
      s.activeList = listOf(() => s.active);
      sources.set(this, s);
    }
    get readyState() { return slot(sources, this).state; }
    get sourceBuffers() { return slot(sources, this).list; }
    get activeSourceBuffers() { return slot(sources, this).activeList; }
    get duration() { const s = slot(sources, this); return s.state === 'closed' ? Number.NaN : s.duration; }
    set duration(v) {
      const s = slot(sources, this), what = "Failed to set the 'duration' property on 'MediaSource'";
      v = +v;
      if (Number.isNaN(v) || v < 0) throw new TypeError(`${what}: The value provided (${v}) is not valid.`);
      needOpen(s, what);
      if (s.all.some((b) => buffers.get(b).updating)) throw fail('InvalidStateError', `${what}: The 'updating' attribute is true on one or more of this MediaSource's SourceBuffers.`);
      const end = highest(s);
      if (v < end) throw fail('InvalidStateError', `${what}: Setting duration below highest presentation timestamp of any buffered coded frames is disallowed. Instead, first do asynchronous remove(newDuration, oldDuration) on all sourceBuffers, where newDuration < oldDuration.`);
      changeDuration(s, v);
    }
    addSourceBuffer(type) {
      const s = slot(sources, this), what = "Failed to execute 'addSourceBuffer' on 'MediaSource'";
      if (!arguments.length) throw new TypeError(`${what}: 1 argument required, but only 0 present.`);
      type = String(type);
      if (type === '') throw new TypeError(`${what}: The type provided is empty.`);
      if (!segments(type)) throw fail('NotSupportedError', `${what}: The type provided ('${type}') is unsupported.`);
      needOpen(s, what);
      if (s.all.length >= 16 || s.st.ready > 0) throw fail('QuotaExceededError', `${what}: This MediaSource has reached the limit of SourceBuffer objects it can handle. No additional SourceBuffer objects may be added.`);
      const b = make(SourceBuffer, this, type);
      tell('add', s.st.key, buffers.get(b).id, type);
      s.all.push(b);
      told(s.list, 'addsourcebuffer');
      return b;
    }
    removeSourceBuffer(b) {
      const s = slot(sources, this), what = "Failed to execute 'removeSourceBuffer' on 'MediaSource'";
      const i = s.all.indexOf(b);
      if (i < 0) throw fail('NotFoundError', `${what}: The SourceBuffer provided is not contained in this MediaSource.`);
      const o = buffers.get(b);
      if (o.updating) { o.updating = 0; told(b, 'abort'); told(b, 'updateend'); }
      o.media = null;
      s.all.splice(i, 1);
      const a = s.active.indexOf(b);
      if (a >= 0) { s.active.splice(a, 1); told(s.activeList, 'removesourcebuffer'); }
      told(s.list, 'removesourcebuffer');
      if (s.st) tell('drop', s.st.key, o.id);
    }
    endOfStream(error) {
      const s = slot(sources, this), what = "Failed to execute 'endOfStream' on 'MediaSource'";
      if (error !== undefined && error !== 'network' && error !== 'decode') throw new TypeError(`${what}: The provided value '${error}' is not a valid enum value of type EndOfStreamError.`);
      needOpen(s, what);
      if (s.all.some((b) => buffers.get(b).updating)) throw fail('InvalidStateError', `${what}: The 'updating' attribute is true on one or more of this MediaSource's SourceBuffers.`);
      end(this, s, error);
    }
    setLiveSeekableRange(from, to) {
      const s = slot(sources, this), what = "Failed to execute 'setLiveSeekableRange' on 'MediaSource'";
      from = +from;
      to = +to;
      needOpen(s, what);
      if (!(from >= 0) || !(to >= from)) throw new TypeError(`${what}: The range provided is not valid.`);
      s.live = [from, to];
    }
    clearLiveSeekableRange() { const s = slot(sources, this); needOpen(s, "Failed to execute 'clearLiveSeekableRange' on 'MediaSource'"); s.live = null; }
    static isTypeSupported(type) {
      if (!arguments.length) throw new TypeError("Failed to execute 'isTypeSupported' on 'MediaSource': 1 argument required, but only 0 present.");
      return segments(String(type));
    }
    static get canConstructInDedicatedWorker() { return false; }
  }
  tag(MediaSource, 'MediaSource');
  defineHandlers(MediaSource.prototype, ['sourceopen', 'sourceended', 'sourceclose']);
  defineHandlers(SourceBufferList.prototype, ['addsourcebuffer', 'removesourcebuffer']);
  function needOpen(s, what) {
    if (s.state !== 'open') throw fail('InvalidStateError', `${what}: The MediaSource's readyState is not 'open'.`);
  }
  const bufferedBy = (s, b) => (s.st ? parse(tell('ranges', s.st.key, buffers.get(b).id, s.state === 'ended' ? 1 : 0) || '[]') : []);
  function highest(s) {
    let end = 0;
    for (const b of s.all) { const r = bufferedBy(s, b); if (r.length) end = Math.max(end, r[r.length - 1][1]); }
    return end;
  }
  function changeDuration(s, v) {
    if (Object.is(s.duration, v)) return;
    s.duration = v;
    tell('duration', s.st.key, v);
    if (position(s.st) > v && s.st.ready > 0) seek(s.st, v);
  }
  function end(media, s, error) {
    s.state = 'ended';
    told(media, 'sourceended');
    if (error) { broken(s.st, error === 'network' ? 2 : 3, error === 'network' ? 'PIPELINE_ERROR_NETWORK' : 'CHUNK_DEMUXER_ERROR_APPEND_FAILED'); return; }
    tell('ended', s.st.key, 1);
    const last = highest(s);
    if (s.all.length && last !== s.duration) changeDuration(s, last);
  }
  // Data after its end: it is open again.
  function reopen(media, s) {
    if (s.state !== 'ended') return;
    s.state = 'open';
    tell('ended', s.st.key, 0);
    told(media, 'sourceopen');
  }
  function attachSource(st, media) {
    const s = sources.get(media);
    if (s.state !== 'closed') { refused(st, 'MEDIA_ELEMENT_ERROR: Media load rejected by URL safety check'); return; }
    open(st, 'source');
    if (!st.key) return;
    Object.assign(s, { state: 'open', st, duration: Number.NaN, live: null });
    st.source = media;
    told(media, 'sourceopen');
  }
  function detachSource(st) {
    const media = st.source, s = sources.get(media);
    st.source = null;
    for (const b of s.all) {
      const o = buffers.get(b);
      if (o.updating) { o.updating = 0; told(b, 'abort'); told(b, 'updateend'); }
      o.media = null;
    }
    const had = s.all.length, active = s.active.length;
    s.all.length = s.active.length = 0;
    if (active) told(s.activeList, 'removesourcebuffer');
    if (had) told(s.list, 'removesourcebuffer');
    Object.assign(s, { state: 'closed', st: null, duration: Number.NaN });
    told(media, 'sourceclose');
  }

  const APPEND = 1, REMOVE = 2;
  class SourceBuffer extends EventTarget {
    constructor(media, type) {
      if (!making) throw illegal();
      super();
      const generated = /^\s*audio\/(mpeg|aac)\b/i.test(type);
      buffers.set(this, { id: ++nextBuffer, media, updating: 0, ignored: 0, generated, mode: generated ? 'sequence' : 'segments', offset: 0, from: 0, to: Infinity });
    }
    get mode() { return slot(buffers, this).mode; }
    set mode(v) {
      const b = slot(buffers, this), what = "Failed to set the 'mode' property on 'SourceBuffer'";
      v = String(v);
      if (v !== 'segments' && v !== 'sequence') return;
      free(b, what);
      if (b.generated && v === 'segments') throw new TypeError(`${what}: The mode value provided (segments) is invalid for a byte stream format that uses generated timestamps.`);
      reopen(b.media, sources.get(b.media));
      b.mode = v;
    }
    get updating() { return slot(buffers, this).updating !== 0; }
    get buffered() {
      const b = slot(buffers, this);
      if (!b.media) throw fail('InvalidStateError', "Failed to read the 'buffered' property from 'SourceBuffer': This SourceBuffer has been removed from the parent media source.");
      return ranges(bufferedBy(sources.get(b.media), this));
    }
    get timestampOffset() { return slot(buffers, this).offset; }
    set timestampOffset(v) {
      const b = slot(buffers, this);
      v = number(v, 'timestampOffset', 'SourceBuffer');
      free(b, "Failed to set the 'timestampOffset' property on 'SourceBuffer'");
      reopen(b.media, sources.get(b.media));
      b.offset = v;
    }
    get appendWindowStart() { return slot(buffers, this).from; }
    set appendWindowStart(v) {
      const b = slot(buffers, this), what = "Failed to set the 'appendWindowStart' property on 'SourceBuffer'";
      v = number(v, 'appendWindowStart', 'SourceBuffer');
      free(b, what);
      if (v < 0 || v >= b.to) throw new TypeError(`${what}: The value provided (${v}) is outside the range [0, ${b.to}).`);
      b.from = v;
    }
    get appendWindowEnd() { return slot(buffers, this).to; }
    set appendWindowEnd(v) {
      const b = slot(buffers, this), what = "Failed to set the 'appendWindowEnd' property on 'SourceBuffer'";
      v = +v;
      free(b, what);
      if (Number.isNaN(v) || v <= b.from) throw new TypeError(`${what}: The value provided (${v}) must be greater than the append window start (${b.from}).`);
      b.to = v;
    }
    appendBuffer(data) {
      const b = slot(buffers, this), what = "Failed to execute 'appendBuffer' on 'SourceBuffer'";
      if (!arguments.length) throw new TypeError(`${what}: 1 argument required, but only 0 present.`);
      const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : null;
      if (!bytes) throw new TypeError(`${what}: parameter 1 is not of type 'ArrayBuffer'.`);
      free(b, what);
      const s = sources.get(b.media);
      if (s.st.error) throw fail('InvalidStateError', `${what}: The HTMLMediaElement.error attribute is not null.`);
      reopen(b.media, s);
      // (The host copies them: the page may write over them at once.)
      if (hostCallBytes('media.append', `${s.st.key} ${b.id} ${b.offset} ${b.from} ${b.to} ${b.mode === 'sequence' ? 1 : 0}\n`, bytes) !== '1')
        throw fail('QuotaExceededError', `${what}: The SourceBuffer is full, and cannot free space to append additional buffers.`);
      b.updating = APPEND;
      told(this, 'updatestart');
    }
    abort() {
      const b = slot(buffers, this), what = "Failed to execute 'abort' on 'SourceBuffer'";
      if (!b.media) throw fail('InvalidStateError', `${what}: This SourceBuffer has been removed from the parent media source.`);
      const s = sources.get(b.media);
      needOpen(s, what);
      if (b.updating === REMOVE) throw fail('InvalidStateError', `${what}: Aborting asynchronous remove() operation is disallowed.`);
      if (b.updating) {
        b.updating = 0;
        b.ignored++;
        told(this, 'abort');
        told(this, 'updateend');
      }
      tell('abort', s.st.key, b.id);
      b.from = 0;
      b.to = Infinity;
    }
    remove(from, to) {
      const b = slot(buffers, this), what = "Failed to execute 'remove' on 'SourceBuffer'";
      if (arguments.length < 2) throw new TypeError(`${what}: 2 arguments required, but only ${arguments.length} present.`);
      from = number(from, 'start', 'SourceBuffer');
      to = +to;
      free(b, what);
      const s = sources.get(b.media);
      if (Number.isNaN(s.duration) || from < 0 || from > s.duration) throw new TypeError(`${what}: The start provided (${from}) is outside the range (0, ${s.duration}).`);
      if (Number.isNaN(to) || to <= from) throw new TypeError(`${what}: The end value provided (${to}) must be greater than the start value provided (${from}).`);
      reopen(b.media, s);
      b.updating = REMOVE;
      told(this, 'updatestart');
      tell('remove', s.st.key, b.id, from, to);
    }
    changeType(type) {
      const b = slot(buffers, this), what = "Failed to execute 'changeType' on 'SourceBuffer'";
      type = String(type);
      if (!arguments.length || type === '') throw new TypeError(`${what}: The type provided is empty.`);
      free(b, what);
      if (!segments(type)) throw fail('NotSupportedError', `${what}: The type provided ('${type}') is unsupported.`);
      const s = sources.get(b.media);
      reopen(b.media, s);
      tell('change', s.st.key, b.id, type);
      b.generated = /^\s*audio\/(mpeg|aac)\b/i.test(type);
      if (b.generated) b.mode = 'sequence';
    }
  }
  tag(SourceBuffer, 'SourceBuffer');
  defineHandlers(SourceBuffer.prototype, ['updatestart', 'update', 'updateend', 'error', 'abort']);
  function free(b, what) {
    if (!b.media) throw fail('InvalidStateError', `${what}: This SourceBuffer has been removed from the parent media source.`);
    if (b.updating) throw fail('InvalidStateError', `${what}: This SourceBuffer is still processing an 'appendBuffer' or 'remove' operation.`);
  }
  // What became of an append or a removal.
  function answered(st, a) {
    const media = st.source;
    if (!media) return;
    const s = sources.get(media);
    const buffer = s.all.find((x) => buffers.get(x).id === a.source);
    if (!buffer) return;
    const b = buffers.get(buffer);
    if (b.ignored) { b.ignored--; return; }
    if (!b.updating) return;
    const was = b.updating;
    b.updating = 0;
    if (a.error !== undefined) {
      told(buffer, 'error');
      told(buffer, 'updateend');
      if (s.state === 'open') end(media, s, 'decode');
      return;
    }
    if (was === APPEND) {
      if (b.mode === 'sequence') b.offset = a.offset;
      if (a.tracks) {
        if (Number.isNaN(s.duration)) changeDuration(s, a.duration === null ? Infinity : a.duration);
        if (!s.active.includes(buffer)) {
          s.active = s.all.filter((x) => x === buffer || s.active.includes(x));
          told(s.activeList, 'addsourcebuffer');
        }
      }
      // (Media beyond the film's end: it is longer than was said.)
      const r = bufferedBy(s, buffer);
      if (r.length && r[r.length - 1][1] > s.duration) changeDuration(s, r[r.length - 1][1]);
      const now = Date.now();
      if (now - st.told > 350) { st.told = now; event(st, 'progress'); }
    }
    told(buffer, 'update');
    told(buffer, 'updateend');
  }

  // ---- Media Capabilities: what these decoders do. (All of VideoToolbox's that the host names are the chip's own.) ----
  class MediaCapabilities {
    constructor() { if (!making) throw illegal(); }
    async decodingInfo(config) {
      const what = "Failed to execute 'decodingInfo' on 'MediaCapabilities'";
      if (config === null || typeof config !== 'object') throw new TypeError(`${what}: 1 argument required, but only 0 present.`);
      const { type, video, audio } = config;
      if (!['file', 'media-source', 'webrtc'].includes(type)) throw new TypeError(`${what}: The provided value '${type}' is not a valid enum value of type MediaDecodingType.`);
      if (!video && !audio) throw new TypeError(`${what}: The configuration dictionary has neither |video| nor |audio| specified and needs at least one of them.`);
      let supported = type !== 'webrtc' && !config.keySystemConfiguration;
      const ask = type === 'media-source' ? segments : (t) => can(t) !== '';
      for (const [part, kind] of [[video, 'video'], [audio, 'audio']]) {
        if (!part) continue;
        const text = String(part.contentType);
        if (!/^\s*(audio|video|application)\/[\w.+-]+\s*(;.*)?$/is.test(text)) throw new TypeError(`${what}: The ${kind} configuration dictionary is not valid.`);
        let asked = text;
        if (kind === 'video') {
          for (const k of ['width', 'height', 'bitrate', 'framerate']) if (!(Number(part[k]) >= 0) || !Number.isFinite(Number(part[k]))) throw new TypeError(`${what}: Failed to read the '${k}' property from 'VideoConfiguration'.`);
          if (type === 'media-source') asked += `; width=${+part.width}; height=${+part.height}; framerate=${+part.framerate}`;
        }
        supported = supported && ask(asked);
      }
      return { supported, smooth: supported, powerEfficient: supported, keySystemAccess: null, configuration: config };
    }
    async encodingInfo() { return { supported: false, smooth: false, powerEfficient: false }; }
  }
  tag(MediaCapabilities, 'MediaCapabilities');

  // Whether one of them is heard.
  const audible = () => { for (const st of players.values()) if (!st.paused && !st.muted && st.volume > 0) return true; return false; };
  return {
    element, poll, place, audible, inserted, adopted, removed, attribute, picture,
    capabilities: make(MediaCapabilities),
    // URL.createObjectURL of a MediaSource; undefined for anything else.
    objectURL(o) {
      if (!sources.has(o)) return undefined;
      const url = newObjectURL();
      mediaURLs.set(url, o);
      return url;
    },
    revoke(url) { mediaURLs.delete(url); },
    globals: { TimeRanges, MediaError, VideoPlaybackQuality, MediaSource, SourceBuffer, SourceBufferList, MediaCapabilities },
  };
})

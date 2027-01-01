  // ---- The window: the event loop on the host's clock, frames, messaging, location and history, storage, URL,
  // encodings, fetch, custom elements, and the globals. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global allowConstruct:writable, createElementFor:writable, constructCustom:writable, customPrototype:writable */
  /* global formAssociatedCustom:writable, attributeChangedReaction:writable, connectedSteps:writable */
  /* global disconnectedSteps:writable, movedSteps:writable, adoptedSteps:writable, cloningHooked:writable */
  /* global adoptedHooked:writable */
  /* global cloningSteps:writable, followHyperlink:writable, sheetOf:writable, attributeSteps:writable */

  const runMicrotasks = G.__lily_microtasks;
  delete G.__lily_microtasks;
  // The turns of this realm's event loop (each pump): a worker tells its Worker of so many of its errors a turn
  // (0865-workers.js).
  let pumpTurns = 0;
  let clock = 0;
  const PAGE_TIME_OFFSET = 1;
  // The page's clock as script reads it: the host's, but at least 5 µs later at each read (a busy wait on it ends,
  // two events made one after the other have different timestamps), deterministic still and never going back.
  let lastNow = 0;
  // On a screen (frameStep said), time goes on while a script runs, as in a browser: the host's clock when it was last
  // given, and the time since. A script that works in slices by performance.now() (React's scheduler yields after 5 ms)
  // never saw its slice end before, and did all of its work before the next frame. Unsaid (a capture's virtual clock,
  // an audit): the host's clock alone.
  const realNow = Date.now;
  let clockAt = 0;
  // Said without a screen's step. A worker's realm, on a thread of its own: always the real time (workers.rs's `now`). Its
  // performance.now() stood still while its script ran, 5 µs a read aside: a proof of work given 20 ms (a captcha's) went
  // on for the 4,000 reads that make them, whatever each of its slices cost. And a page from its load on (`liveClock`),
  // for the step comes with its first pump: until then the clock of its first scripts stood still, `load` included, and a
  // timer of 400 ms set after 2.8 s of them came 16 ms later (Chromium 152: 402).
  let clockLive = false;
  function setClock(now) {
    if (now > clock) clock = now;
    clockAt = realNow();
  }
  const runClock = () => { clockLive = true; setClock(clock); };
  function liveNow() {
    if (!(frameStep || clockLive) || !clockAt) return clock;
    const since = realNow() - clockAt;
    return since > 0 ? clock + since : clock;
  }
  const pageNow = () => {
    const t = liveNow() + PAGE_TIME_OFFSET;
    if (t > lastNow) lastNow = t;
    // (The real time comes in whole milliseconds: many reads in one of them stay in it, or a script that reads the clock
    // without a pause would put it ahead of the time.)
    else if (!(frameStep || clockLive) || lastNow < t + 0.99) lastNow = Math.round((lastNow + 0.005) * 1e6) / 1e6;
    return lastNow;
  };
  let viewport = [300, 150, 1];
  const timers = new Map();
  // The timers a pump has due, the soonest first, those of one time in the order they were set (`listDue`): looked for once,
  // not all gone through again before each. Null once one may be missing.
  let dueTimers = null;
  let nextTimer = 1;
  const tasks = [];
  let frameDue = null;
  // The time between two frames of the screen the page is shown on, once the host has said it (__lily_frame_step): the
  // frames are then on its beats, a step apart from the clock's start on, so that one that came late does not put off those
  // after it. The host counts them so (scripts.rs, `on_a_beat`): counted from the last one, those of a page whose first
  // came before the step was said were on none, and the host took them for a timer's: a page slower than the screen had its
  // animation run twice for each picture. Unsaid (a capture's virtual clock, an audit): a frame comes 16 ms after it is asked for.
  let frameStep = 0;
  let lastFrame = 0;
  function nextFrame() {
    if (!frameStep) return clock + 16;
    const beat = (Math.floor(clock / frameStep) + 1) * frameStep;
    // (The clock comes in thousandths: a frame run a hair before its beat asks for the next one, not for the same again.)
    return beat > lastFrame + frameStep / 2 ? beat : beat + frameStep;
  }
  function setFrameStep(ms) {
    if (ms >= 1 && ms <= 100) frameStep = ms;
  }
  // A page nobody can see (another tab chosen, its window covered): it has no frames, and its timers wake it once a second
  // at most, on the clock's whole seconds, as Chromium has it; those of one that is heard keep their time. `timerWake`:
  // when they may run next, null for any time.
  let timerWake = null;
  function restTimers() {
    timerWake = pageHidden && !(mediaApi && mediaApi.audible()) ? (Math.floor(clock / 1000) + 1) * 1000 : null;
  }
  // (The engine's own, numbered below zero, are not held back.)
  const timerDue = (id, t) => (timerWake !== null && id > 0 && t.due < timerWake ? timerWake : t.due);
  const frameCallbacks = new Map();
  let nextFrameCallback = 1;
  let renderingWanted = false;

  // A microtask checkpoint (after each task, as HTML's event loop does).
  function checkpoint() {
    if (!runMicrotasks) return;
    for (let guard = 0; guard < 1000; guard++) {
      const r = runMicrotasks();
      if (r === undefined) {
        // HTML's "cleanup Indexed Database transactions" (0866-indexeddb.js)
        idbCleanup();
        // selectionchange, when a change of the tree moved the selection (0897-editing.js).
        selectionSteps();
        return;
      }
      // (true: another realm's job threw, and that realm was given its exception: nothing of it is this realm's.)
      if (r !== true) reportException(r.error);
    }
  }
  // (A definition, not push: a page's setter on Array.prototype[0] would take the task of an empty queue.)
  const defineTask = Object.defineProperty;
  function queueTask(fn) { defineTask(tasks, tasks.length, { __proto__: null, value: fn, writable: true, enumerable: true, configurable: true }); }
  function runTask(fn) {
    try { fn(); } catch (e) { reportException(e); }
    checkpoint();
  }
  function addTimer(handler, delay, args, repeat) {
    if (typeof handler !== 'function') {
      const code = String(handler);
      handler = () => evalScript(code, 'timer');
    }
    const ms = timerDelay(delay);
    const id = nextTimer++;
    timers.set(id, { handler, args, due: liveNow() + ms, interval: repeat ? Math.max(ms, 1) : 0, nesting: 0 });
    return id;
  }
  // A timer's delay as HTML takes it (setTimeout's and setInterval's `long timeout`): WebIDL's long, so NaN and the
  // infinities are 0 and the rest is wrapped modulo 2^32 into -2^31..2^31-1 (ToInt32), then a negative delay is 0. As in
  // Edge, a delay of 2^31 ms or more is no longer one: 1e300, Number.MAX_VALUE, 2^53 and 2^31 are due at once, 2^32 + 5
  // in 5 ms. (A BigInt or a Symbol throws, as WebIDL's conversion does.) The security audit of 2026-11-25, H1: a delay
  // of 1e300 was kept as it was, and the host it was handed to could not make a time of it.
  function timerDelay(delay) {
    const ms = +delay | 0;
    return ms > 0 ? ms : 0;
  }
  // The longest the engine's own delayed work waits (an XMLHttpRequest's timeout, AbortSignal.timeout): what the host
  // wakes for at most, 2^31-1 ms ahead, however long the page asked.
  const MAX_INTERNAL_DELAY = 2147483647;
  // The engine's own delayed work (an iframe's page arriving): timers numbered below zero, so that the page's timer ids
  // stay as a browser gives them and the page cannot clear these.
  let nextInternalTimer = 0;
  function addInternalTimer(handler, ms) {
    const id = --nextInternalTimer;
    dueTimers = null;
    ms = +ms;
    ms = ms > 0 ? Math.min(ms, MAX_INTERNAL_DELAY) : 0;
    timers.set(id, { handler, args: [], due: liveNow() + ms, interval: 0, nesting: 0 });
    return id;
  }
  const clearTimer = (id) => { id = Number(id); if (id > 0) timers.delete(id); };
  function queueRenderingStep() {
    renderingWanted = true;
    if (frameDue === null) frameDue = nextFrame();
  }
  // The scroll events of the next frame (HTML's "run the scroll steps"): each target whose scroll position changed
  // (the user's scrolling the host reports, or a script's), once however many times it moved; the document's event
  // bubbles (to the window: window.onscroll, body onscroll), an element's does not. Before the animation frame
  // callbacks, as Chromium dispatches them; the observers (IntersectionObserver) look again after.
  // Then scrollend (CSSOM View), bubbling as scroll does, once the target is at rest, as Edge 158 sends it: a script's
  // scroll (always instant here) ends at the same frame, right after its scroll event; what the host scrolled (the
  // user's wheel, keys, bar, which the host may ease over several frames) ends at the first frame it has not moved since.
  const pendingScrolls = new Set();
  const scriptScrolls = new Set();
  const hostScrolling = new Set();
  function scrolled(target, byScript = false) {
    pendingScrolls.add(target);
    if (byScript) scriptScrolls.add(target);
    else scriptScrolls.delete(target);
    queueRenderingStep();
  }
  function runScrollSteps() {
    if (!pendingScrolls.size && !hostScrolling.size) return;
    const targets = [...pendingScrolls];
    pendingScrolls.clear();
    const ended = [];
    for (const t of hostScrolling) if (!targets.includes(t)) { hostScrolling.delete(t); ended.push(t); }
    for (const t of targets) {
      runTask(() => fireEvent(t, new Event('scroll', { bubbles: t === documentObject })));
      if (scriptScrolls.delete(t)) { hostScrolling.delete(t); ended.push(t); }
      else hostScrolling.add(t);
    }
    for (const t of ended) runTask(() => fireEvent(t, new Event('scrollend', { bubbles: t === documentObject })));
    // A frame more, to see whether what the host moves has come to rest.
    if (hostScrolling.size) queueRenderingStep();
  }
  // Iframes' realms and workers' scopes (their host entries): their event loops run on this one's clock, after its own
  // tasks. (A worker's are called with strings and their answers read as strings: nothing of this realm passes to it.)
  // Their entries are kept where no page code reaches them, through functions taken now: a page may replace a
  // collection's methods or its iterators, and would be handed what they are called with.
  const childRealms = (() => {
    const apply = Reflect.apply, mapSet = Map.prototype.set, mapGet = Map.prototype.get, mapDelete = Map.prototype.delete, mapForEach = Map.prototype.forEach;
    const all = new Map(); // a realm's key (an iframe's global, a worker's state) -> { entries, worker }
    return Object.freeze({
      add: (key, entries, worker) => { apply(mapSet, all, [key, { __proto__: null, entries, worker: !!worker }]); },
      delete: (key) => { apply(mapDelete, all, [key]); },
      get: (key) => { const r = apply(mapGet, all, [key]); return r ? r.entries : undefined; },
      // Each realm's entries (one made during the walk included); `workers`: the workers' only.
      each: (fn, workers) => { apply(mapForEach, all, [(r) => { if (!workers || r.worker) fn(r.entries); }]); },
    });
  })();
  // What another realm's entry threw, as text for the console, the value itself never touched (the audit of 2026-11-26
  // on microtask-realms, S: the pump's catch gave a worker's object to String, which the page may have replaced, and
  // the page the worker's global; workers have since become worlds of their own, an iframe's realm is still pumped
  // here): a primitive converted by the String the DOM took at start, an object not at all.
  const foreignText = (v) => (v === null || (typeof v !== 'object' && typeof v !== 'function') ? hostStringOf(v) : 'an object of that realm');
  // The messages of the native ports between realms that share no object (0865-workers.js): taken at each pump.
  let portPoll = () => {};
  let portsPending = () => false;
  // When the host should come back for its workers' messages, when nothing wakes it (0865-workers.js).
  let workersDue = (_now) => Infinity;
  let sendNative = null, closeNative = null;
  function nextDue() {
    if (ownHooks.dead) return '';
    let due = tasks.length || portsPending() || rejectionsPending() ? clock : Infinity;
    childRealms.each((r) => {
      let d = Infinity;
      // (A string only: nothing of another realm is handed to this one's globals.)
      try { const t = r.__lily_next(); if (typeof t === 'string' && t !== '') d = +t; } catch { /* a worker gone wrong */ }
      if (d < due) due = d;
    });
    for (const [id, t] of timers.entries()) { const at = timerDue(id, t); if (at < due) due = at; }
    if (frameDue !== null && !pageHidden && frameDue < due) due = frameDue;
    const workers = workersDue(clock);
    if (workers < due) due = workers;
    // The network under way (076-net.js): the host comes back soon to bring its events in.
    if (netActive() && clock + NET_POLL_MS < due) due = clock + NET_POLL_MS;
    // Requests answered later (hostFetchLater): an answer wakes the host itself; this is only in case a wake is lost.
    if ((laterFetches.size || comingScripts.length || loadAwaits()) && clock + LATER_POLL_MS < due) due = clock + LATER_POLL_MS;
    if (due === Infinity) return '';
    // Never further than the longest delay (a realm's answer included): a time the host can make a wake of.
    return String(due > clock + MAX_INTERNAL_DELAY ? clock + MAX_INTERNAL_DELAY : due);
  }
  // The host's turn: once a pump has run the page's tasks for this many milliseconds of real time, it stops and says it
  // is due again at once, so that the host draws a frame and takes input between them, as a browser renders between
  // tasks (VS Code's start-up yields to the browser through window.postMessage: run in one pump, 1.3 s of its tasks came
  // with no frame). LFJS_PUMP_SLICE_MS sets it (0: no limit); LFJS_TRACE_PUMP sums each pump of 50 ms or more up on the
  // console (the host's lfjs_new gives both, before this runs).
  let pumpSlice = 50, tracePump = false;
  if (G.__lily_pump_options) {
    const o = G.__lily_pump_options;
    if (o.slice >= 0) pumpSlice = o.slice;
    tracePump = !!o.trace;
    delete G.__lily_pump_options;
  }
  // `dueTimers`: those set before `last`, a page's timer set by one that runs waiting for the next pump. A chain, for the page
  // may have its own Array.prototype; most are set in the order they are due, and go at its end.
  function listDue(last) {
    let first = null, end = null;
    for (const [id, t] of timers) {
      if (id >= last || timerDue(id, t) > clock) continue;
      const one = { id, t, due: t.due, next: null };
      if (end === null) first = end = one;
      else if (end.due <= one.due) end = end.next = one;
      else if (one.due < first.due) { one.next = first; first = one; }
      else {
        let at = first;
        while (at.next.due <= one.due) at = at.next;
        one.next = at.next;
        at.next = one;
      }
    }
    dueTimers = { first, last, clock, wake: timerWake };
  }
  // Runs what is due by the host's clock: tasks in order, timers by due time, a frame when one is due; up to the host's
  // turn (pumpSlice), at least one of them.
  function pump(now) {
    if (ownHooks.dead) return '';
    pumpTurns++;
    setClock(now);
    netPoll();
    laterFetchPoll();
    if (comingScripts.length) comingScriptsPoll();
    if (loadAwaits()) loadPoll();
    portPoll();
    if (mediaApi) mediaApi.poll();
    const last = nextTimer;
    dueTimers = null;
    const started = Date.now();
    const stats = tracePump ? { tasks: 0, messages: 0, timers: 0, idle: 0, frames: 0, longest: 0, what: '' } : null;
    const run = (what, fn) => {
      if (!stats) return runTask(fn);
      const t = Date.now();
      runTask(fn);
      const ms = Date.now() - t;
      stats[what]++;
      if (ms > stats.longest) { stats.longest = ms; stats.what = what; }
    };
    let ran = 0, yielded = false, turn = false, framed = false, ranTimers = false;
    for (;;) {
      if (++ran > 100000) break;
      const spent = pumpSlice > 0 && ran > 1 ? Date.now() - started : 0;
      // The host's turn. The frame that is due is not left behind the tasks that remain: a download or messages without
      // end would stop the page's animations.
      if (spent > 0 && spent >= pumpSlice) {
        yielded = true;
        if (!framed && frameDue !== null && !pageHidden && frameDue <= clock) {
          if (stats) stats.frames++;
          runFrame();
        }
        break;
      }
      // (Nor its timers: past half the host's turn, one task, then one timer or frame.)
      turn = !turn && spent > pumpSlice / 2;
      // The promises the last task left rejected with nothing to handle them.
      if (rejectionsPending()) {
        run('tasks', tellRejections);
        continue;
      }
      if (tasks.length && !turn) {
        const fn = tasks.shift();
        run(fn.lilyMessage ? 'messages' : 'tasks', fn);
        continue;
      }
      if (dueTimers === null || dueTimers.clock !== clock || dueTimers.wake !== timerWake || dueTimers.last !== last) listDue(last);
      // (Those cleared meanwhile, and the intervals that ran, are passed.)
      let first = dueTimers.first;
      while (first !== null && (timers.get(first.id) !== first.t || first.t.due !== first.due)) first = first.next;
      dueTimers.first = first;
      const id = first === null ? 0 : first.id, due = first === null ? Infinity : first.due;
      if (frameDue !== null && !pageHidden && frameDue <= clock && frameDue <= due) {
        if (stats) stats.frames++;
        framed = true;
        runFrame();
        continue;
      }
      if (!id && tasks.length) continue;
      if (!id) {
        childRealms.each((r) => {
          try {
            if (frameStep && r.__lily_frame_step) r.__lily_frame_step(hostStringOf(frameStep));
            r.__lily_pump(hostStringOf(clock));
          } catch (e) { hostCall('console', ['error', 'A realm\'s pump failed: ' + foreignText(e)]); }
        });
        // What they sent this realm meanwhile.
        portPoll();
        if (tasks.length) continue;
        break;
      }
      if (id > 0) ranTimers = true;
      const t = timers.get(id);
      if (t.interval) t.due = Math.max(clock, t.due) + t.interval;
      else timers.delete(id);
      run(t.idle ? 'idle' : 'timers', () => t.handler(...t.args));
      if (t.interval && timers.has(id) && t.due <= clock) t.due = clock + 1;
    }
    dueTimers = null;
    // (The second's timers all ran: the next ones at the next.)
    if (ranTimers && !yielded || timerWake !== null && timerWake <= clock - 1000) restTimers();
    const next = nextDue();
    if (stats) {
      const ms = Date.now() - started;
      if (ms >= 50) {
        hostCall('console', ['debug', `lily pump ${ms} ms at ${clock}: ${stats.tasks} tasks, ${stats.messages} messages, ${stats.timers} timers, `
          + `${stats.idle} idle callbacks, ${stats.frames} frames; longest ${stats.longest} ms (${stats.what})${yielded ? '; the host\'s turn' : ''}`]);
      }
    }
    return next;
  }
  // A film's frame waits for the promise its page gave, and the clock stands still meanwhile (the host's `--give-frames`): what the
  // page would wait for comes now, at the time that it is. Its next frame, then its next timer that runs once, in turn: an
  // animation that asks for each frame in the last would otherwise keep a timer waiting for good. Whether there was one.
  let hastenedFrame = false;
  function hasten() {
    if (tasks.length || portsPending()) return '';
    let timer = null;
    for (const [id, t] of timers.entries()) if (id > 0 && !t.interval && (!timer || t.due < timer.due)) timer = t;
    const frame = frameDue !== null && !pageHidden;
    if (!frame && !timer) return '';
    hastenedFrame = frame && !(timer && hastenedFrame);
    if (hastenedFrame) { if (frameDue > clock) frameDue = clock; }
    else if (timer.due > clock) timer.due = clock;
    return '1';
  }
  // A film's next frame, its clock led to `now`: the page's own comes with it, at its time, be it asked for a moment ago or the film of
  // another rate.
  function led(now) {
    setClock(now);
    if (frameDue !== null) frameDue = clock;
  }
  // A frame: the animation frame callbacks (all of those requested before it, with its time), then the observers.
  function runFrame() {
    const time = frameDue;
    lastFrame = time;
    frameDue = null;
    if (fragmentOwed) runTask(() => goToFragment(false));
    if (focusOwed && focusOwed === focused) runTask(() => showFocused(focused, false));
    if (autofocused && autofocused.size) runTask(flushAutofocus);
    const scrolls = pendingScrolls.size > 0;
    runScrollSteps();
    if (scrolls) driveAnimations(false);
    // HTML's "update animations and send events" (0867-animations.js).
    updateAnimations(time + PAGE_TIME_OFFSET);
    if (!revealed) {
      revealed = true;
      revealPage();
    }
    // (Those asked for wait while a view transition shows the page as it was.)
    let held = false;
    if (activeTransition) runTask(() => { held = stepViewTransition(); });
    const callbacks = held ? [] : [...frameCallbacks];
    if (!held) frameCallbacks.clear();
    else if (frameCallbacks.size) wantFrame();
    for (const [, cb] of callbacks) runTask(() => cb(time + PAGE_TIME_OFFSET));
    if (renderingWanted) {
      renderingWanted = false;
      runTask(() => updateLayoutObservers(time + PAGE_TIME_OFFSET));
    }
    // The animations played or paused before it ready with its time, as Blink's PendingAnimations::Update.
    commitPendingAnimations();
  }
  function wantFrame() {
    if (frameDue === null) frameDue = nextFrame();
  }
  function requestAnimationFrame(callback) {
    if (typeof callback !== 'function') throw new TypeError("Failed to execute 'requestAnimationFrame': parameter 1 is not of type 'FrameRequestCallback'.");
    const id = nextFrameCallback++;
    frameCallbacks.set(id, callback);
    if (frameDue === null) frameDue = nextFrame();
    return id;
  }
  function cancelAnimationFrame(id) {
    frameCallbacks.delete(Number(id));
    if (!frameCallbacks.size && !renderingWanted) frameDue = null;
  }

  // ---- atob and btoa (HTML's forgiving base64), the same on every engine (V8 and Bellard's QuickJS have none). ----

  const BASE64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const BASE64_VALUES = new Int16Array(128).fill(-1);
  for (let i = 0; i < 64; i++) BASE64_VALUES[BASE64.charCodeAt(i)] = i;
  function btoaImpl(data) {
    const s = String(data);
    let out = '';
    for (let i = 0; i < s.length; i += 3) {
      const a = s.charCodeAt(i), b = s.charCodeAt(i + 1), c = s.charCodeAt(i + 2);
      if (a > 255 || b > 255 || c > 255) throw fail('InvalidCharacterError', 'The string to be encoded contains characters outside of the Latin1 range.');
      const n = (a << 16) | ((b || 0) << 8) | (c || 0);
      out += BASE64[n >> 18] + BASE64[(n >> 12) & 63] + (i + 1 < s.length ? BASE64[(n >> 6) & 63] : '=') + (i + 2 < s.length ? BASE64[n & 63] : '=');
    }
    return out;
  }
  function atobImpl(data) {
    let s = String(data).replace(/[\t\n\f\r ]/g, '');
    if (s.length % 4 === 0) s = s.replace(/==?$/, '');
    if (s.length % 4 === 1 || /[^A-Za-z0-9+/]/.test(s)) throw fail('InvalidCharacterError', 'The string to be decoded is not correctly encoded.');
    const parts = [];
    let acc = 0, bits = 0, chunk = '';
    for (let i = 0; i < s.length; i++) {
      acc = (acc << 6) | BASE64_VALUES[s.charCodeAt(i)];
      bits += 6;
      if (bits >= 8) {
        bits -= 8;
        chunk += String.fromCharCode((acc >> bits) & 255);
        if (chunk.length >= 8192) { parts.push(chunk); chunk = ''; }
      }
    }
    parts.push(chunk);
    return parts.join('');
  }

  // ---- structuredClone (the serializable types). ----

  function structuredCloneValue(value, memory = new Map()) {
    if (value === null || (typeof value !== 'object' && typeof value !== 'function')) {
      if (typeof value === 'symbol') throw fail('DataCloneError', 'A symbol could not be cloned.');
      return value;
    }
    if (memory.has(value)) return memory.get(value);
    if (typeof value === 'function') throw fail('DataCloneError', `${value.name || 'A function'} could not be cloned.`);
    let out;
    const tag = Object.prototype.toString.call(value);
    if (idOf(value) !== undefined || value === G) throw fail('DataCloneError', 'A DOM node could not be cloned.');
    switch (tag) {
      case '[object Boolean]': out = Object(Boolean.prototype.valueOf.call(value)); break;
      case '[object Number]': out = Object(Number.prototype.valueOf.call(value)); break;
      case '[object String]': out = Object(String.prototype.valueOf.call(value)); break;
      case '[object BigInt]': out = Object(BigInt.prototype.valueOf.call(value)); break;
      case '[object Date]': out = new Date(value.getTime()); break;
      case '[object RegExp]': out = new RegExp(value.source, value.flags); break;
      case '[object ArrayBuffer]': out = value.slice(0); break;
      case '[object Map]': out = new Map(); memory.set(value, out); for (const [k, v] of value) out.set(structuredCloneValue(k, memory), structuredCloneValue(v, memory)); return out;
      case '[object Set]': out = new Set(); memory.set(value, out); for (const v of value) out.add(structuredCloneValue(v, memory)); return out;
      case '[object Error]': {
        // (the emulated DOMException, where the engine has none, says Error: it stays a DOMException)
        if (value instanceof DOMException) { out = new DOMException(value.message, value.name); break; }
        const C = { EvalError, RangeError, ReferenceError, SyntaxError, TypeError, URIError }[value.name] || Error;
        out = new C(value.message);
        if (value.stack) out.stack = value.stack;
        break;
      }
      case '[object Array]': {
        out = new Array(value.length);
        memory.set(value, out);
        for (const k of Object.keys(value)) out[k] = structuredCloneValue(value[k], memory);
        return out;
      }
      default:
        if (ArrayBuffer.isView(value)) {
          const buffer = structuredCloneValue(value.buffer, memory);
          out = value instanceof DataView ? new DataView(buffer, value.byteOffset, value.byteLength) : new value.constructor(buffer, value.byteOffset, value.length);
          break;
        }
        if (value instanceof Blob) { out = value.slice(0, value.size, value.type); if (value instanceof File) out = new File([out], value.name, { type: value.type, lastModified: value.lastModified }); break; }
        if (value instanceof DOMException) { out = new DOMException(value.message, value.name); break; }
        if (isCryptoKey(value)) { out = cloneCryptoKey(value); break; }
        if (imageDataSlots.has(value)) { const d = imageDataSlots.get(value); out = newImageData(d.width, d.height, 'structuredClone', d.data.slice()); break; }
        if (bitmapSlots.has(value)) { out = cloneBitmap(value, false); break; }
        if (offscreenSlots.has(value)) throw fail('DataCloneError', 'An OffscreenCanvas could not be cloned because it was not transferred.');
        // A WebAssembly.Module (V8's bridge): the same compiled code as a new Module, recognised by its internal slots.
        if (tag === '[object WebAssembly.Module]' && wasmClone) {
          const token = wasmClone.park(value);
          if (token === null) throw fail('DataCloneError', 'A WebAssembly.Module could not be cloned: too many wait to be received, or the world has no room left for it.');
          if (token !== undefined) {
            out = wasmClone.claim(token);
            if (out === undefined) throw fail('DataCloneError', 'A WebAssembly.Module could not be cloned.');
            break;
          }
        }
        if (Object.getPrototypeOf(value) !== Object.prototype && Object.getPrototypeOf(value) !== null && !(tag === '[object Object]')) throw fail('DataCloneError', `${tag} could not be cloned.`);
        if (tag !== '[object Object]') throw fail('DataCloneError', `${tag} could not be cloned.`);
        out = {};
        memory.set(value, out);
        for (const k of Object.keys(value)) out[k] = structuredCloneValue(value[k], memory);
        return out;
    }
    memory.set(value, out);
    return out;
  }
  function structuredClone(value, options) {
    if (arguments.length === 0) throw new TypeError("Failed to execute 'structuredClone': 1 argument required, but only 0 present.");
    void options;
    return structuredCloneValue(value);
  }

  // ---- MessageChannel, MessagePort, BroadcastChannel, window.postMessage. ----

  const portState = new WeakMap();
  // A message for a port of this realm: a clone, the ports its transfer list names passed as themselves.
  const messageInto = (message, transfer) => {
    const list = transfer && typeof transfer === 'object' && !Array.isArray(transfer) && 'transfer' in transfer ? transfer.transfer : transfer;
    const memory = new Map();
    const ports = [];
    for (const t of list || []) {
      if (t instanceof MessagePort) { memory.set(t, t); ports.push(t); }
      // An ImageBitmap or an OffscreenCanvas moves (0864-canvas.js: the canvas element an OffscreenCanvas shows in goes
      // on showing it).
      else if (bitmapSlots.has(t)) memory.set(t, cloneBitmap(t, true));
      else if (offscreenSlots.has(t)) memory.set(t, transferOffscreen(t));
    }
    return { data: structuredCloneValue(message, memory), ports };
  };
  // A port is entangled with another of this realm (`other`), or is a native port (`native`: its id, ports.rs) whose
  // peer is in another realm (a worker's): what it posts is serialized and carried natively (0865-workers.js).
  class MessagePort extends EventTarget {
    constructor() {
      if (!allowConstruct) throw new TypeError('Illegal constructor');
      super();
      portState.set(this, { other: null, native: null, started: false, queue: [], closed: false, detached: false });
    }
    postMessage(message, transfer) {
      postMessageArity(arguments.length, 'MessagePort');
      const s = portState.get(this);
      if (s.closed) return;
      if (s.native) { sendNative(s.native, message, transfer); return; }
      if (!s.other) return;
      const target = s.other;
      const { data, ports } = messageInto(message, transfer);
      queueTask(() => deliverPort(target, data, ports));
    }
    start() {
      const s = portState.get(this);
      if (s.started) return;
      s.started = true;
      for (const [data, ports] of s.queue.splice(0)) queueTask(() => deliverPort(this, data, ports));
    }
    close() {
      const s = portState.get(this);
      s.closed = true;
      if (s.native) { closeNative(s.native); s.native = null; }
      if (s.other) portState.get(s.other).other = null;
      s.other = null;
    }
    get onmessage() { return handlerOf(this, 'message'); }
    set onmessage(v) { setHandler(this, 'message', v); this.start(); }
    get onmessageerror() { return handlerOf(this, 'messageerror'); }
    set onmessageerror(v) { setHandler(this, 'messageerror', v); }
  }
  function deliverPort(port, data, ports = []) {
    const s = portState.get(port);
    if (s.closed) return;
    if (!s.started) { s.queue.push([data, ports]); return; }
    fireEvent(port, postedMessage('message', { data, ports }));
  }
  const channelPorts = new WeakMap();
  class MessageChannel {
    constructor() {
      allowConstruct++;
      let a, b;
      try { a = new MessagePort(); b = new MessagePort(); } finally { allowConstruct--; }
      portState.get(a).other = b;
      portState.get(b).other = a;
      channelPorts.set(this, [a, b]);
    }
    get port1() { return channelPorts.get(this)[0]; }
    get port2() { return channelPorts.get(this)[1]; }
  }
  const broadcastChannels = new Set();
  class BroadcastChannel extends EventTarget {
    constructor(name) {
      super();
      this._name = String(name);
      this._closed = false;
      broadcastChannels.add(this);
    }
    get name() { return this._name; }
    postMessage(message) {
      postMessageArity(arguments.length, 'BroadcastChannel');
      if (this._closed) throw fail('InvalidStateError', 'The channel is closed.');
      const data = structuredCloneValue(message);
      for (const c of broadcastChannels) if (c !== this && c._name === this._name && !c._closed) queueTask(() => fireEvent(c, postedMessage('message', { data, origin: ownOrigin() })));
    }
    close() { this._closed = true; broadcastChannels.delete(this); }
    get onmessage() { return handlerOf(this, 'message'); }
    set onmessage(v) { setHandler(this, 'message', v); }
  }
  // Every postMessage (Window's, MessagePort's, Worker's, a worker's scope's, BroadcastChannel's) has its message as a
  // required argument: called with none, it throws before anything is posted, as Blink's generated bindings do
  // (v8_window.cc and the others, from window.idl's `postMessage(any message, …)`). A page that probes `postMessage()`
  // gets this TypeError, never a message event of its own.
  function postMessageArity(count, iface) {
    if (count === 0) throw new TypeError(`Failed to execute 'postMessage' on '${iface}': 1 argument required, but only 0 present.`);
  }
  // (`postMessage(message, targetOrigin, transfer)` or `postMessage(message, { targetOrigin, transfer })`: the ports the
  // transfer list names arrive as the event's `ports`, as an Electron preload hands a page its MessagePorts.)
  function postMessage(message, targetOrigin, transfer) {
    postMessageArity(arguments.length, 'Window');
    const from = callerPage();
    if (from !== null) { postedByPage(from, message, targetOrigin, transfer); return; }
    const options = typeof targetOrigin === 'object' && targetOrigin !== null ? targetOrigin : { targetOrigin, transfer };
    const origin = options.targetOrigin === undefined ? '/' : String(options.targetOrigin);
    if (origin !== '*' && origin !== '/' && origin !== ownOrigin()) {
      try { if (new URL(origin).origin !== ownOrigin()) return; } catch { throw fail('SyntaxError', `'${origin}' is not a valid origin.`); }
    }
    const { data, ports } = messageInto(message, options.transfer);
    const task = () => fireEvent(G, postedMessage('message', { data, origin: ownOrigin(), source: G, ports }));
    task.lilyMessage = true;
    queueTask(task);
    hostCall('post', JSON.stringify(typeof data === 'string' ? data : (() => { try { return JSON.stringify(data); } catch { return String(data); } })()));
  }

  // ---- URL and URLSearchParams (the URL Standard's parser, for the schemes pages use). ----

  // `s` without the characters `re` matches (a one-character class, /[\t\n\f\r ]/ for the specs' ASCII whitespace) at
  // its start and end: one scan from each end, where s.replace(/^[…]+|[…]+$/g, '') tries the trailing run again from
  // every character of a long run inside (quadratic). Declarations: the files before this one call them too, and so does
  // the node runtime's script, which takes this part (src/node/mod.rs).
  function stripEnds(s, re) {
    let start = 0;
    while (start < s.length && re.test(s[start])) start++;
    return stripEnd(s.slice(start), re);
  }
  // `s` without the characters `re` matches at its end.
  function stripEnd(s, re) {
    let end = s.length;
    while (end > 0 && re.test(s[end - 1])) end--;
    return s.slice(0, end);
  }

  const SPECIAL = { 'ftp:': 21, 'file:': null, 'http:': 80, 'https:': 443, 'ws:': 80, 'wss:': 443 };
  // The schemes the host's app registered as standard (an Electron app's `protocol.registerSchemesAsPrivileged`, given by
  // the host's first __lily_load), each with its colon: an address of one with a host has a tuple origin (`app://host`),
  // as Chromium gives a standard scheme's, rather than an opaque one. A page of one changes its path through the history
  // API as an http page does (Fluxer's router replaces fluxer-app://app/channels/@me by /login).
  const standardSchemes = new Set();
  const C0 = (c) => c <= 0x1f || c > 0x7e;
  const FRAGMENT_SET = (c) => C0(c) || c === 0x20 || c === 0x22 || c === 0x3c || c === 0x3e || c === 0x60;
  const QUERY_SET = (c) => C0(c) || c === 0x20 || c === 0x22 || c === 0x23 || c === 0x3c || c === 0x3e;
  const SPECIAL_QUERY_SET = (c) => QUERY_SET(c) || c === 0x27;
  const PATH_SET = (c) => QUERY_SET(c) || c === 0x3f || c === 0x5e || c === 0x60 || c === 0x7b || c === 0x7d;
  const USERINFO_SET = (c) => PATH_SET(c) || c === 0x2f || c === 0x3a || c === 0x3b || c === 0x3d || c === 0x40 || (c >= 0x5b && c <= 0x5d) || c === 0x7c;
  const FORM_SET = (c) => !((c >= 0x30 && c <= 0x39) || (c >= 0x41 && c <= 0x5a) || (c >= 0x61 && c <= 0x7a) || c === 0x2a || c === 0x2d || c === 0x2e || c === 0x5f);
  const utf8 = (s) => new TextEncoderImpl().encode(s);
  // Each set's ASCII as a table: most of a URL needs no encoding and is given back as it is (a module graph's
  // resolution parses thousands of URLs).
  const encodeTables = new Map();
  function encodeTable(set) {
    let table = encodeTables.get(set);
    if (table === undefined) {
      table = new Uint8Array(128);
      for (let c = 0; c < 128; c++) table[c] = set(c) ? 1 : 0;
      encodeTables.set(set, table);
    }
    return table;
  }
  function percentEncode(s, set, spaceAsPlus) {
    const table = encodeTable(set);
    const n = s.length;
    let i = 0;
    while (i < n) {
      const c = s.charCodeAt(i);
      if (c >= 0x80 || table[c] === 1 || (spaceAsPlus && c === 0x20)) break;
      i++;
    }
    if (i === n) return s;
    let out = s.slice(0, i);
    for (const ch of s.slice(i)) {
      const cp = ch.codePointAt(0);
      if (spaceAsPlus && cp === 0x20) { out += '+'; continue; }
      if (cp < 0x80 && !set(cp)) { out += ch; continue; }
      for (const b of utf8(ch)) out += '%' + b.toString(16).toUpperCase().padStart(2, '0');
    }
    return out;
  }
  function percentDecodeBytes(s) {
    const bytes = utf8(s);
    const out = [];
    for (let i = 0; i < bytes.length; i++) {
      if (bytes[i] === 0x25 && i + 2 < bytes.length && /^[0-9a-fA-F]{2}$/.test(String.fromCharCode(bytes[i + 1], bytes[i + 2]))) {
        out.push(Number.parseInt(String.fromCharCode(bytes[i + 1], bytes[i + 2]), 16));
        i += 2;
      } else out.push(bytes[i]);
    }
    return new Uint8Array(out);
  }
  const percentDecode = (s) => new TextDecoderImpl().decode(percentDecodeBytes(s));
  function parseIPv4(host) {
    const parts = host.split('.');
    if (parts[parts.length - 1] === '' && parts.length > 1) parts.pop();
    if (parts.length > 4 || parts.some((p) => p === '')) return null;
    const nums = [];
    for (const p of parts) {
      let n;
      if (/^0[xX][0-9a-fA-F]*$/.test(p)) n = p.length === 2 ? 0 : Number.parseInt(p.slice(2), 16);
      else if (/^0[0-7]+$/.test(p)) n = Number.parseInt(p.slice(1), 8);
      else if (/^\d+$/.test(p)) n = Number.parseInt(p, 10);
      else return undefined;
      nums.push(n);
    }
    for (let i = 0; i < nums.length - 1; i++) if (nums[i] > 255) return null;
    if (nums[nums.length - 1] >= 256 ** (5 - nums.length)) return null;
    let ipv4 = nums[nums.length - 1];
    for (let i = 0; i < nums.length - 1; i++) ipv4 += nums[i] * 256 ** (3 - i);
    return [ipv4 >>> 24, (ipv4 >>> 16) & 255, (ipv4 >>> 8) & 255, ipv4 & 255].join('.');
  }
  function parseHost(input, special) {
    if (input.startsWith('[')) {
      if (!input.endsWith(']')) return null;
      const inner = input.slice(1, -1).toLowerCase();
      if (!/^[0-9a-f:.]+$/.test(inner) || !inner.includes(':')) return null;
      return '[' + compressIPv6(inner) + ']';
    }
    if (!special) {
      if (/[\0\t\n\r #/:<>?@[\\\]^|]/.test(input)) return null;
      return percentEncode(input, C0);
    }
    let domain = percentDecode(input).toLowerCase();
    if (domain === '' || /[\0\t\n\r #%/:<>?@[\\\]^|\u007f]/.test(domain) || /[\u0000-\u001f]/.test(domain)) return null;
    const last = domain.split('.').filter((x, i, a) => i < a.length - 1 || x !== '').pop() || '';
    if (/^(\d+|0[xX][0-9a-fA-F]*)$/.test(last)) {
      const v4 = parseIPv4(domain);
      return v4 || null;
    }
    return domain;
  }
  function compressIPv6(text) {
    // Parse into 8 pieces, then the shortest form (the longest run of zeros as ::).
    let pieces = [];
    const halves = text.split('::');
    if (halves.length > 2) return text;
    const toPieces = (s) => {
      if (!s) return [];
      const out = [];
      for (const part of s.split(':')) {
        if (part.includes('.')) {
          const v4 = parseIPv4(part);
          if (!v4) return null;
          const b = v4.split('.').map(Number);
          out.push((b[0] << 8) | b[1], (b[2] << 8) | b[3]);
        } else out.push(Number.parseInt(part || '0', 16));
      }
      return out;
    };
    const head = toPieces(halves[0]);
    const tail = halves.length === 2 ? toPieces(halves[1]) : [];
    if (!head || !tail) return text;
    pieces = halves.length === 2 ? [...head, ...new Array(8 - head.length - tail.length).fill(0), ...tail] : head;
    if (pieces.length !== 8) return text;
    let best = -1, bestLen = 1;
    for (let i = 0; i < 8; i++) {
      let j = i;
      while (j < 8 && pieces[j] === 0) j++;
      if (j - i > bestLen) { best = i; bestLen = j - i; }
      if (j > i) i = j;
    }
    let out = '';
    for (let i = 0; i < 8; i++) {
      if (i === best) { out += i === 0 ? '::' : ':'; i += bestLen - 1; continue; }
      out += pieces[i].toString(16) + (i < 7 ? ':' : '');
    }
    return out.replace(/:$/, best + bestLen === 8 ? ':' : '');
  }
  const SINGLE_DOT = new Set(['.', '%2e', '%2E']);
  const DOUBLE_DOT = new Set(['..', '.%2e', '.%2E', '%2e.', '%2E.', '%2e%2e', '%2E%2E', '%2e%2E', '%2E%2e']);
  // Parses input against base (a parsed record or null): { scheme, username, password, host, port, path (array or
  // opaque string), query, fragment } or null when it fails.
  function parseURL(input, base) {
    input = stripEnds(String(input), /[\u0000- ]/).replace(/[\t\n\r]/g, '');
    const url = { scheme: '', username: '', password: '', host: null, port: null, path: [], query: null, fragment: null };
    let rest = input;
    const m = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(rest);
    if (m) {
      url.scheme = m[1].toLowerCase() + ':';
      rest = rest.slice(m[0].length);
    } else {
      if (!base) return null;
      if (typeof base.path === 'string') {
        if (!rest.startsWith('#')) return null;
        return { ...base, fragment: percentEncode(rest.slice(1), FRAGMENT_SET) };
      }
      url.scheme = base.scheme;
      return relative(url, rest, base);
    }
    const special = url.scheme in SPECIAL;
    if (url.scheme === 'file:') {
      url.host = '';
      if (/^[/\\]{2}/.test(rest)) {
        rest = rest.slice(2);
        const end = rest.search(/[/\\?#]/);
        const hostText = end < 0 ? rest : rest.slice(0, end);
        rest = end < 0 ? '' : rest.slice(end);
        if (/^[a-zA-Z][:|]$/.test(hostText)) rest = '/' + hostText + rest;
        else if (hostText !== '') {
          const h = parseHost(hostText, true);
          if (h === null) return null;
          url.host = h === 'localhost' ? '' : h;
        }
      } else if (base && base.scheme === 'file:' && !/^[/\\]/.test(rest)) {
        return relative(url, rest, base);
      }
      return pathQueryFragment(url, rest, true);
    }
    if (special) {
      if (base && base.scheme === url.scheme && !/^[/\\]/.test(rest)) return relative(url, rest, base);
      rest = rest.replace(/^[/\\]*/, '');
      return authority(url, rest, true);
    }
    if (rest.startsWith('//')) return authority(url, rest.slice(2), false);
    if (rest.startsWith('/')) return pathQueryFragment(url, rest, false);
    // An opaque path.
    const q = rest.search(/[?#]/);
    url.path = percentEncode(q < 0 ? rest : rest.slice(0, q), C0);
    return queryFragment(url, q < 0 ? '' : rest.slice(q), false);
  }
  function relative(url, rest, base) {
    const special = url.scheme in SPECIAL;
    const slash = special ? /^[/\\]/ : /^\//;
    if ((special ? /^[/\\]{2}/ : /^\/\//).test(rest) && url.scheme !== 'file:') return authority(url, rest.slice(2), special);
    if (url.scheme === 'file:' && /^[/\\]{2}/.test(rest)) return parseURL(url.scheme + rest, null);
    url.username = base.username;
    url.password = base.password;
    url.host = base.host;
    url.port = base.port;
    if (slash.test(rest)) {
      if (url.scheme === 'file:' && base.path.length && /^[a-zA-Z]:$/.test(base.path[0]) && !/^[/\\][a-zA-Z][:|]/.test(rest)) {
        return pathQueryFragment(url, rest, true, [base.path[0]]);
      }
      return pathQueryFragment(url, rest, special);
    }
    if (rest === '' || rest[0] === '?' || rest[0] === '#') {
      url.path = base.path.slice();
      url.query = base.query;
      if (rest === '') { url.fragment = null; return url; }
      if (rest[0] === '#') return { ...url, fragment: percentEncode(rest.slice(1), FRAGMENT_SET) };
      return queryFragment(url, rest, special);
    }
    const dir = base.path.slice(0, -1);
    return pathQueryFragment(url, rest, special, dir, true);
  }
  function authority(url, rest, special) {
    const end = rest.search(special ? /[/\\?#]/ : /[/?#]/);
    let auth = end < 0 ? rest : rest.slice(0, end);
    rest = end < 0 ? '' : rest.slice(end);
    const at = auth.lastIndexOf('@');
    if (at >= 0) {
      const info = auth.slice(0, at);
      auth = auth.slice(at + 1);
      const colon = info.indexOf(':');
      url.username = percentEncode(colon < 0 ? info : info.slice(0, colon), USERINFO_SET);
      url.password = colon < 0 ? '' : percentEncode(info.slice(colon + 1), USERINFO_SET);
    }
    const pm = /:(\d*)$/.exec(auth.startsWith('[') ? auth.slice(auth.indexOf(']') + 1) : auth);
    let hostText = auth;
    if (pm) {
      hostText = auth.slice(0, auth.length - pm[0].length);
      if (pm[1] !== '') {
        const port = Number.parseInt(pm[1], 10);
        if (port > 65535) return null;
        url.port = SPECIAL[url.scheme] === port ? null : port;
      }
    } else if (/:[^\]]*[^\d\]]/.test(auth.startsWith('[') ? auth.slice(auth.indexOf(']') + 1) : auth)) return null;
    if (special && hostText === '') return null;
    const h = parseHost(hostText, special);
    if (h === null) return null;
    url.host = h;
    return pathQueryFragment(url, rest, special);
  }
  function pathQueryFragment(url, rest, special, prefix, relativePath) {
    const q = rest.search(/[?#]/);
    let pathText = q < 0 ? rest : rest.slice(0, q);
    const after = q < 0 ? '' : rest.slice(q);
    const segments = prefix ? prefix.slice() : [];
    if (special) pathText = pathText.replace(/\\/g, '/');
    const parts = pathText.split('/');
    if (!relativePath && parts[0] === '') parts.shift();
    parts.forEach((seg, i) => {
      const lastOne = i === parts.length - 1;
      if (DOUBLE_DOT.has(seg)) {
        if (!(url.scheme === 'file:' && segments.length === 1 && /^[a-zA-Z]:$/.test(segments[0]))) segments.pop();
        if (lastOne) segments.push('');
      } else if (SINGLE_DOT.has(seg)) {
        if (lastOne) segments.push('');
      } else {
        let s = percentEncode(seg, PATH_SET);
        if (url.scheme === 'file:' && segments.length === 0 && /^[a-zA-Z][:|]$/.test(s)) s = s[0] + ':';
        segments.push(s);
      }
    });
    if (special && segments.length === 0) segments.push('');
    url.path = segments;
    return queryFragment(url, after, special);
  }
  function queryFragment(url, rest, special) {
    const hash = rest.indexOf('#');
    const queryText = hash < 0 ? rest : rest.slice(0, hash);
    if (queryText.startsWith('?')) url.query = percentEncode(queryText.slice(1), special ? SPECIAL_QUERY_SET : QUERY_SET);
    else url.query = null;
    url.fragment = hash < 0 ? null : percentEncode(rest.slice(hash + 1), FRAGMENT_SET);
    return url;
  }
  function serializeURL(u, excludeFragment) {
    let out = u.scheme;
    if (u.host !== null) {
      out += '//';
      if (u.username || u.password) out += u.username + (u.password ? ':' + u.password : '') + '@';
      out += u.host;
      if (u.port !== null) out += ':' + u.port;
    } else if (typeof u.path !== 'string' && u.path.length > 1 && u.path[0] === '') out += '/.';
    out += typeof u.path === 'string' ? u.path : (u.path.length || u.host !== null ? '/' : '') + u.path.join('/');
    if (u.query !== null) out += '?' + u.query;
    if (!excludeFragment && u.fragment !== null) out += '#' + u.fragment;
    return out;
  }
  // `text` as an absolute address, read against the document's base URL, null when it is none: what `new URL(text, base)`
  // gives as its href, without that object, and the base parsed again only once it changed (14,900 instructions less an
  // image).
  let lastBase = { text: null, record: null };
  function addressIn(doc, text) {
    const base = documentBaseURL(doc);
    if (lastBase.text !== base) lastBase = { text: base, record: parseURL(base, null) };
    const record = lastBase.record && parseURL(text, lastBase.record);
    return record ? serializeURL(record) : null;
  }
  // An address's origin, 'null' when it has none of its own.
  function recordOrigin(u) {
    // A blob: URL's is the origin of the URL it wraps, parsed once: a blob: inside a blob: has none (nothing unwound, as
    // trustworthyURL in 076-crypto.js: a million nested blob: once exhausted the stack here).
    if (u.scheme === 'blob:') {
      u = parseURL(typeof u.path === 'string' ? u.path : u.path.join('/'), null);
      if (u === null || u.scheme === 'blob:') return 'null';
    }
    if (['http:', 'https:', 'ws:', 'wss:', 'ftp:'].includes(u.scheme) || (standardSchemes.has(u.scheme) && u.host !== null && u.host !== '')) {
      return u.scheme + '//' + u.host + (u.port !== null ? ':' + u.port : '');
    }
    return 'null';
  }
  // The same of an address as text, null when it is none: with no URL object, whose getters a page may replace.
  function originOfAddress(url) {
    const record = parseURL(url, null);
    return record === null ? null : recordOrigin(record);
  }
  const urlRecords = new WeakMap();
  const blobURLs = new Map();
  class URL {
    constructor(url, base) {
      let baseRecord = null;
      if (base !== undefined) {
        baseRecord = parseURL(String(base), null);
        if (!baseRecord) throw invalidURL(url, base, 'base');
      }
      const record = parseURL(String(url), baseRecord);
      if (!record) throw invalidURL(url, base);
      urlRecords.set(this, record);
    }
    static canParse(url, base) { try { new URL(url, base); return true; } catch { return false; } }
    static parse(url, base) { try { return new URL(url, base); } catch { return null; } }
    static createObjectURL(blob) {
      const media = mediaApi ? mediaApi.objectURL(blob) : undefined;
      if (media) return media;
      const id = 'blob:' + ownOrigin() + '/' + systemUUID();
      blobURLs.set(id, blob);
      // (An image's bytes go to the host at once, for a style that names the URL: 03-html.js's putBlobImage.)
      putBlobImage(id, blobData.get(blob));
      return id;
    }
    static revokeObjectURL(url) { url = String(url); blobURLs.delete(url); blobImageLeft(url); if (mediaApi) mediaApi.revoke(url); }
    get href() { return serializeURL(urlRecords.get(this)); }
    set href(v) {
      const r = parseURL(String(v), null);
      if (!r) throw invalidURL(v, undefined, 'href');
      urlRecords.set(this, r);
      const p = searchParamsOf.get(this);
      if (p) paramsList.set(p, parseQuery(r.query ?? ''));
    }
    get origin() { return recordOrigin(urlRecords.get(this)); }
    get protocol() { return urlRecords.get(this).scheme; }
    set protocol(v) {
      const u = urlRecords.get(this);
      const m = /^([a-zA-Z][a-zA-Z0-9+.-]*)/.exec(String(v));
      if (!m) return;
      const scheme = m[1].toLowerCase() + ':';
      if ((scheme in SPECIAL) !== (u.scheme in SPECIAL)) return;
      if (scheme === 'file:' && (u.username || u.password || u.port !== null)) return;
      u.scheme = scheme;
      if (u.port === SPECIAL[scheme]) u.port = null;
    }
    get username() { return urlRecords.get(this).username; }
    set username(v) { const u = urlRecords.get(this); if (u.host === null || u.host === '' || u.scheme === 'file:') return; u.username = percentEncode(String(v), USERINFO_SET); }
    get password() { return urlRecords.get(this).password; }
    set password(v) { const u = urlRecords.get(this); if (u.host === null || u.host === '' || u.scheme === 'file:') return; u.password = percentEncode(String(v), USERINFO_SET); }
    get host() { const u = urlRecords.get(this); return u.host === null ? '' : u.host + (u.port !== null ? ':' + u.port : ''); }
    set host(v) {
      const u = urlRecords.get(this);
      if (typeof u.path === 'string') return;
      const r = parseURL(u.scheme + '//' + String(v), null);
      if (r && r.host !== null && (r.host !== '' || !(u.scheme in SPECIAL))) { u.host = r.host; if (/:\d/.test(String(v))) u.port = r.port; }
    }
    get hostname() { const u = urlRecords.get(this); return u.host ?? ''; }
    set hostname(v) {
      const u = urlRecords.get(this);
      if (typeof u.path === 'string') return;
      const r = parseURL(u.scheme + '//' + String(v).split(':')[0], null);
      if (r && r.host !== null) u.host = r.host;
    }
    get port() { const p = urlRecords.get(this).port; return p === null ? '' : String(p); }
    set port(v) {
      const u = urlRecords.get(this);
      if (u.host === null || u.host === '' || u.scheme === 'file:') return;
      v = String(v);
      if (v === '') { u.port = null; return; }
      const m = /^\d+/.exec(v);
      if (!m) return;
      const n = Number.parseInt(m[0], 10);
      if (n > 65535) return;
      u.port = SPECIAL[u.scheme] === n ? null : n;
    }
    get pathname() { const u = urlRecords.get(this); return typeof u.path === 'string' ? u.path : (u.path.length || u.host !== null ? '/' : '') + u.path.join('/'); }
    set pathname(v) {
      const u = urlRecords.get(this);
      if (typeof u.path === 'string') return;
      const special = u.scheme in SPECIAL;
      v = String(v);
      pathQueryFragment(u, (v.startsWith('/') || (special && v.startsWith('\\')) ? '' : '/') + v.replace(/[?#]/g, (c) => (c === '?' ? '%3F' : '%23')), special);
    }
    get search() { const q = urlRecords.get(this).query; return q === null || q === '' ? '' : '?' + q; }
    set search(v) {
      const u = urlRecords.get(this);
      v = String(v);
      if (v === '') u.query = null;
      else u.query = percentEncode(v.replace(/^\?/, ''), u.scheme in SPECIAL ? SPECIAL_QUERY_SET : QUERY_SET);
      const p = searchParamsOf.get(this);
      if (p) paramsList.set(p, parseQuery(u.query ?? ''));
    }
    get searchParams() {
      let p = searchParamsOf.get(this);
      if (!p) {
        p = new URLSearchParams(urlRecords.get(this).query ?? '');
        paramsOwner.set(p, this);
        searchParamsOf.set(this, p);
      }
      return p;
    }
    get hash() { const f = urlRecords.get(this).fragment; return f === null || f === '' ? '' : '#' + f; }
    set hash(v) {
      const u = urlRecords.get(this);
      v = String(v);
      u.fragment = v === '' ? null : percentEncode(v.replace(/^#/, ''), FRAGMENT_SET);
    }
    toString() { return this.href; }
    toJSON() { return this.href; }
  }
  const searchParamsOf = new WeakMap();
  const paramsOwner = new WeakMap();
  const paramsList = new WeakMap();
  function parseQuery(q) {
    const out = [];
    for (const part of q.split('&')) {
      if (!part) continue;
      const eq = part.indexOf('=');
      const name = eq < 0 ? part : part.slice(0, eq);
      const value = eq < 0 ? '' : part.slice(eq + 1);
      out.push([percentDecode(name.replace(/\+/g, ' ')), percentDecode(value.replace(/\+/g, ' '))]);
    }
    return out;
  }
  const toUSV = (s) => String(s).replace(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g, '�');
  class URLSearchParams {
    constructor(init = '') {
      let list = [];
      if (init && typeof init === 'object') {
        if (typeof init[Symbol.iterator] === 'function') {
          for (const pair of init) {
            const p = [...pair];
            if (p.length !== 2) throw new TypeError("Failed to construct 'URLSearchParams': a pair must have two items.");
            list.push([toUSV(p[0]), toUSV(p[1])]);
          }
        } else for (const k of Object.keys(init)) list.push([toUSV(k), toUSV(init[k])]);
      } else list = parseQuery(String(init).replace(/^\?/, ''));
      paramsList.set(this, list);
    }
    get size() { return paramsList.get(this).length; }
    append(name, value) { paramsList.get(this).push([toUSV(name), toUSV(value)]); updateParams(this); }
    delete(name, value) {
      name = toUSV(name);
      const list = paramsList.get(this);
      paramsList.set(this, list.filter(([k, v]) => !(k === name && (value === undefined || v === toUSV(value)))));
      updateParams(this);
    }
    get(name) { const e = paramsList.get(this).find(([k]) => k === toUSV(name)); return e ? e[1] : null; }
    getAll(name) { return paramsList.get(this).filter(([k]) => k === toUSV(name)).map(([, v]) => v); }
    has(name, value) { name = toUSV(name); return paramsList.get(this).some(([k, v]) => k === name && (value === undefined || v === toUSV(value))); }
    set(name, value) {
      name = toUSV(name);
      value = toUSV(value);
      const list = paramsList.get(this);
      const i = list.findIndex(([k]) => k === name);
      if (i < 0) list.push([name, value]);
      else {
        list[i][1] = value;
        paramsList.set(this, list.filter(([k], j) => j <= i || k !== name));
      }
      updateParams(this);
    }
    sort() {
      const list = paramsList.get(this);
      const keyed = list.map((e, i) => [e, i]);
      keyed.sort(([a, i], [b, j]) => {
        return a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : i - j;
      });
      paramsList.set(this, keyed.map(([e]) => e));
      updateParams(this);
    }
    forEach(callback, thisArg) { for (const [k, v] of paramsList.get(this).slice()) callback.call(thisArg, v, k, this); }
    *entries() { for (const [k, v] of paramsList.get(this)) yield [k, v]; }
    *keys() { for (const [k] of paramsList.get(this)) yield k; }
    *values() { for (const [, v] of paramsList.get(this)) yield v; }
    [Symbol.iterator]() { return this.entries(); }
    toString() { return paramsList.get(this).map(([k, v]) => percentEncode(k, FORM_SET, true) + '=' + percentEncode(v, FORM_SET, true)).join('&'); }
  }
  function updateParams(params) {
    const url = paramsOwner.get(params);
    if (!url) return;
    const text = params.toString();
    urlRecords.get(url).query = text === '' ? null : text;
  }

  // ---- TextEncoder and TextDecoder (UTF-8, UTF-16LE, windows-1252). ----

  class TextEncoderImpl {
    get encoding() { return 'utf-8'; }
    encode(input = '') {
      const s = String(input);
      if (nativeUtf8) return new Uint8Array(nativeUtf8(s));
      const out = [];
      for (let i = 0; i < s.length; i++) {
        let c = s.charCodeAt(i);
        if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length && (s.charCodeAt(i + 1) & 0xfc00) === 0xdc00) {
          c = 0x10000 + ((c - 0xd800) << 10) + (s.charCodeAt(++i) - 0xdc00);
        } else if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd;
        if (c < 0x80) out.push(c);
        else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
        else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
      }
      return new Uint8Array(out);
    }
    encodeInto(source, destination) {
      const bytes = this.encode(source);
      let read = 0, written = 0;
      const s = String(source);
      let i = 0;
      while (i < s.length) {
        const cp = s.codePointAt(i);
        const n = cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
        if (written + n > destination.length) break;
        for (let k = 0; k < n; k++) destination[written + k] = bytes[written + k];
        written += n;
        const units = cp >= 0x10000 ? 2 : 1;
        i += units;
        read += units;
      }
      return { read, written };
    }
  }
  const W1252 = [0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0x8d, 0x17d, 0x8f, 0x90,
    0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178];
  class TextDecoderImpl {
    constructor(label = 'utf-8', options = {}) {
      const l = String(label).trim().toLowerCase();
      const enc = ['utf-8', 'utf8', 'unicode-1-1-utf-8'].includes(l) ? 'utf-8' : ['utf-16le', 'utf-16'].includes(l) ? 'utf-16le' : l === 'utf-16be' ? 'utf-16be'
        : ['latin1', 'iso-8859-1', 'windows-1252', 'ascii', 'us-ascii', 'cp1252'].includes(l) ? 'windows-1252' : null;
      if (!enc) throw new RangeError(`The encoding '${label}' is not supported.`);
      this._encoding = enc;
      this._fatal = !!options.fatal;
      this._ignoreBOM = !!options.ignoreBOM;
      this._pending = [];
    }
    get encoding() { return this._encoding; }
    get fatal() { return this._fatal; }
    get ignoreBOM() { return this._ignoreBOM; }
    decode(input, options = {}) {
      let bytes = input === undefined ? new Uint8Array(0) : input instanceof ArrayBuffer ? new Uint8Array(input) : ArrayBuffer.isView(input) ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength) : (() => { throw new TypeError('The input is not a buffer.'); })();
      if (this._pending.length) bytes = Uint8Array.from([...this._pending, ...bytes]);
      this._pending = [];
      const stream = !!options.stream;
      // Native when the engine has it, neither fatal nor streaming (the loop below holds back an incomplete sequence).
      if (this._encoding === 'utf-8' && nativeFromUtf8 && !this._fatal && !stream) {
        const s = nativeFromUtf8(bytes);
        return !this._ignoreBOM && s.charCodeAt(0) === 0xfeff ? s.slice(1) : s;
      }
      let out = '';
      let i = 0;
      if (this._encoding === 'windows-1252') {
        for (const b of bytes) out += String.fromCharCode(b >= 0x80 && b < 0xa0 ? W1252[b - 0x80] : b);
        return out;
      }
      if (this._encoding !== 'utf-8') {
        const be = this._encoding === 'utf-16be';
        if (!this._ignoreBOM && bytes.length >= 2 && ((be && bytes[0] === 0xfe && bytes[1] === 0xff) || (!be && bytes[0] === 0xff && bytes[1] === 0xfe))) i = 2;
        for (; i + 1 < bytes.length; i += 2) out += String.fromCharCode(be ? (bytes[i] << 8) | bytes[i + 1] : bytes[i] | (bytes[i + 1] << 8));
        if (i < bytes.length && stream) this._pending = [bytes[i]];
        return out;
      }
      if (!this._ignoreBOM && bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf) i = 3;
      const bad = () => { if (this._fatal) throw new TypeError('The encoded data is not valid.'); out += '�'; };
      while (i < bytes.length) {
        const b = bytes[i];
        if (b < 0x80) { out += String.fromCharCode(b); i++; continue; }
        let need = 0, cp = 0, lower = 0x80, upper = 0xbf;
        if (b >= 0xc2 && b <= 0xdf) { need = 1; cp = b & 0x1f; }
        else if (b >= 0xe0 && b <= 0xef) { need = 2; cp = b & 0xf; if (b === 0xe0) lower = 0xa0; if (b === 0xed) upper = 0x9f; }
        else if (b >= 0xf0 && b <= 0xf4) { need = 3; cp = b & 0x7; if (b === 0xf0) lower = 0x90; if (b === 0xf4) upper = 0x8f; }
        else { bad(); i++; continue; }
        if (i + need >= bytes.length && i + need > bytes.length - 1 && stream && bytes.length - i <= need) {
          let ok = true;
          for (let k = 1; i + k < bytes.length; k++) { const c = bytes[i + k]; if (c < (k === 1 ? lower : 0x80) || c > (k === 1 ? upper : 0xbf)) ok = false; }
          if (ok && i + need >= bytes.length) { this._pending = [...bytes.slice(i)]; return out; }
        }
        let k = 1;
        for (; k <= need; k++) {
          const c = bytes[i + k];
          if (c === undefined || c < (k === 1 ? lower : 0x80) || c > (k === 1 ? upper : 0xbf)) break;
          cp = (cp << 6) | (c & 0x3f);
        }
        if (k <= need) { bad(); i += k; continue; }
        out += String.fromCodePoint(cp);
        i += need + 1;
      }
      return out;
    }
  }

  // ---- Blob, File, FileReader, FormData. ----

  const blobData = new WeakMap();
  // What a blob holds: the pieces it was made of, in order, which nobody writes any more. A large part is a piece of its
  // own, kept once however many times it was given (a page that measures its upload makes bodies of tens of megabytes of
  // one part, several at once), the small ones between two are joined; `bytes`, all of them as one array, is made for
  // whoever asks and kept instead of them.
  const BLOB_PIECE = 65536;
  function joinPieces(pieces, length) {
    const out = new Uint8Array(length);
    let at = 0;
    for (const p of pieces) { out.set(p, at); at += p.length; }
    return out;
  }
  class BlobRecord {
    constructor(pieces, length, type) { this.pieces = pieces; this.length = length; this.type = type; }
    get bytes() {
      if (this.pieces.length !== 1) this.pieces = [joinPieces(this.pieces, this.length)];
      return this.pieces[0];
    }
    // A copy of its own for whoever may write it.
    copy() { return joinPieces(this.pieces, this.length); }
    // From `start` to `end`, its bytes the same memory.
    cut(start, end) {
      const out = [];
      let at = 0;
      for (const p of this.pieces) {
        if (at < end && at + p.length > start) out.push(p.subarray(Math.max(start - at, 0), Math.min(end - at, p.length)));
        at += p.length;
      }
      return out;
    }
    part(start, length, type) { return new BlobRecord(this.cut(start, start + length), length, type); }
  }
  class Blob {
    constructor(parts = [], options = {}) {
      // (The parts read where they are first, then copied once each: turning one to text may run the page's code. A
      // blob's pieces and a text's bytes are nobody else's: `from` null, taken as they are.)
      const chunks = [], from = [];
      let size = 0;
      const take = (chunk, source) => { chunks.push(chunk); from.push(source); size += chunk.length; };
      for (const p of parts) {
        if (p instanceof Blob) for (const piece of blobData.get(p).pieces) take(piece, null);
        else if (p instanceof ArrayBuffer) take(new Uint8Array(p), p);
        else if (ArrayBuffer.isView(p)) take(new Uint8Array(p.buffer, p.byteOffset, p.byteLength), p);
        else take(new TextEncoderImpl().encode(String(p)), null);
      }
      const pieces = [], copies = new Map();
      let small = [], length = 0;
      const join = () => { if (length) pieces.push(joinPieces(small, length)); small = []; length = 0; };
      for (let i = 0; i < chunks.length; i++) {
        const chunk = chunks[i];
        if (chunk.length < BLOB_PIECE) { small.push(chunk); length += chunk.length; continue; }
        join();
        let kept = from[i] === null ? chunk : copies.get(from[i]);
        if (!kept) copies.set(from[i], kept = joinPieces([chunk], chunk.length));
        pieces.push(kept);
      }
      join();
      const type = options.type === undefined ? '' : String(options.type);
      blobData.set(this, new BlobRecord(pieces, size, /[^ -~]/.test(type) ? '' : type.toLowerCase()));
    }
    get size() { return blobData.get(this).length; }
    get type() { return blobData.get(this).type; }
    slice(start = 0, end, type = '') {
      const record = blobData.get(this);
      const len = record.length;
      const s = start < 0 ? Math.max(len + start, 0) : Math.min(start, len);
      const e = end === undefined ? len : end < 0 ? Math.max(len + end, 0) : Math.min(end, len);
      const part = new Blob([], { type });
      blobData.set(part, record.part(s, Math.max(e - s, 0), part.type));
      return part;
    }
    async text() { return new TextDecoderImpl().decode(blobData.get(this).bytes); }
    async arrayBuffer() { return blobData.get(this).copy().buffer; }
    async bytes() { return blobData.get(this).copy(); }
    stream() { return bytesReadable(blobData.get(this).copy()); }
  }
  class File extends Blob {
    constructor(parts, name, options = {}) {
      if (arguments.length < 2) throw new TypeError("Failed to construct 'File': 2 arguments required.");
      super(parts, options);
      this._name = String(name);
      this._lastModified = options.lastModified === undefined ? Date.now() : Number(options.lastModified);
    }
    get name() { return this._name; }
    get lastModified() { return this._lastModified; }
    get webkitRelativePath() { return this._path ?? ''; }
  }
  class FileReader extends EventTarget {
    constructor() { super(); this.readyState = 0; this.result = null; this.error = null; }
    _read(blob, how) {
      this.readyState = 1;
      queueTask(() => {
        let bytes;
        try { bytes = blobData.get(blob).bytes; } catch (e) {
          [this.error, this.readyState] = [e, 2];
          for (const type of ['error', 'loadend']) fireEvent(this, new ProgressEvent(type));
          return;
        }
        this.result = how === 'text' ? new TextDecoderImpl().decode(bytes) : how === 'buffer' ? bytes.slice().buffer
          : how === 'url' ? `data:${blob.type || 'application/octet-stream'};base64,` + encodeImageBase64(bytes) : bytesToBinary(bytes);
        this.readyState = 2;
        fireEvent(this, new ProgressEvent('load', { lengthComputable: true, loaded: bytes.length, total: bytes.length }));
        fireEvent(this, new ProgressEvent('loadend', { lengthComputable: true, loaded: bytes.length, total: bytes.length }));
      });
    }
    readAsText(blob) { this._read(blob, 'text'); }
    readAsArrayBuffer(blob) { this._read(blob, 'buffer'); }
    readAsDataURL(blob) { this._read(blob, 'url'); }
    readAsBinaryString(blob) { this._read(blob, 'binary'); }
    abort() {}
    get onload() { return handlerOf(this, 'load'); }
    set onload(v) { setHandler(this, 'load', v); }
    get onloadend() { return handlerOf(this, 'loadend'); }
    set onloadend(v) { setHandler(this, 'loadend', v); }
    get onerror() { return handlerOf(this, 'error'); }
    set onerror(v) { setHandler(this, 'error', v); }
  }
  constants(FileReader, { EMPTY: 0, LOADING: 1, DONE: 2 });

  // ---- ClipboardItem (the Async Clipboard API): its text goes through the host's clipboard. ----
  const clipboardItems = new WeakMap();
  class ClipboardItem {
    constructor(items, options = {}) {
      if (items === null || typeof items !== 'object')
        throw new TypeError("Failed to construct 'ClipboardItem': The provided value is not of type 'record<DOMString, (Blob or DOMString or Promise)>'.");
      const entries = Object.entries(items);
      if (entries.length === 0) throw new TypeError("Failed to construct 'ClipboardItem': Empty dictionary argument");
      const style = options && options.presentationStyle !== undefined ? String(options.presentationStyle) : 'unspecified';
      clipboardItems.set(this, { items: new Map(entries), presentationStyle: style });
    }
    get types() { return Object.freeze([...clipboardItems.get(this).items.keys()]); }
    get presentationStyle() { return clipboardItems.get(this).presentationStyle; }
    getType(type) {
      const items = clipboardItems.get(this).items;
      if (!items.has(type)) return Promise.reject(new DOMException(`The type '${type}' was not found`, 'NotFoundError'));
      return Promise.resolve(items.get(type)).then((v) => (v instanceof Blob ? v : new Blob([String(v)], { type })));
    }
    static supports(type) { return ['text/plain', 'text/html', 'image/png'].includes(type) || String(type).startsWith('web '); }
  }
  Object.defineProperty(ClipboardItem.prototype, Symbol.toStringTag, { value: 'ClipboardItem', configurable: true });
  // write: the first item's text/plain to the host's clipboard (the host keeps text); read: that text as one item.
  const clipboardWrite = async (items) => {
    // (Asked now, while the user's gesture or their own copy is in progress, not once the data has come.)
    if (!clipboardWriteAllowed()) throw clipboardDenied('clipboard-write', 'Writing the clipboard');
    for (const item of items || []) {
      if (item instanceof ClipboardItem && item.types.includes('text/plain')) {
        // A data promise rejected (VS Code cancels the one it makes on each key press): NotAllowedError, as browsers say.
        let text;
        try { text = await (await item.getType('text/plain')).text(); } catch { throw new DOMException('Write permission denied.', 'NotAllowedError'); }
        hostCall('clipboard.write', typeof text === 'string' ? text : hostText(text));
        return;
      }
    }
  };
  // Reading the clipboard (E2, audit 2026-11-25): the user's own paste, or with the `clipboard-read` capability during
  // the user's gesture; never on its own (the bridge checks natively too, trust.rs). Writing it: the user's own copy, or
  // `clipboard-write` during a gesture.
  const clipboardDenied = (name, what) => hasCapability(name)
    ? new DOMException(`${what}: only during the user's gesture.`, 'NotAllowedError')
    : capabilityError(name, what);
  const clipboardRead = async () => {
    if (!clipboardReadAllowed()) throw clipboardDenied('clipboard-read', 'Reading the clipboard');
    return [new ClipboardItem({ 'text/plain': new Blob([hostCall('clipboard.read') ?? ''], { type: 'text/plain' }) })];
  };

  const formEntries = new WeakMap();
  class FormData {
    constructor(form, submitter) {
      const list = [];
      if (form !== undefined) {
        const id = idOf(form);
        if (id === undefined || !isHtml(id, 'form')) throw new TypeError("Failed to construct 'FormData': parameter 1 is not of type 'HTMLFormElement'.");
        for (const e of formElements(id)) {
          if (isDisabledControl(e)) continue;
          const name = N.getAttr(e, 'name');
          if (!name) continue;
          const w = wrap(e);
          if (isHtml(e, 'input')) {
            const t = inputType(e);
            if ((t === 'checkbox' || t === 'radio') && !checkedness(e)) continue;
            if (['submit', 'button', 'reset', 'image'].includes(t) && (!submitter || idOf(submitter) !== e)) continue;
            if (t === 'file') {
              const files = [...filesOf(e)];
              for (const f of files.length ? files : [new File([], '', { type: 'application/octet-stream' })]) list.push([name, f]);
              continue;
            }
            list.push([name, w.value]);
          } else if (isHtml(e, 'select')) for (const o of optionsOf(e)) { if (optionSelected(o)) list.push([name, wrap(o).value]); }
          else if (isHtml(e, 'button')) { if (submitter && idOf(submitter) === e) list.push([name, w.value]); }
          else if (isHtml(e, 'textarea')) list.push([name, w.value]);
        }
      }
      formEntries.set(this, list);
    }
    append(name, value, filename) { formEntries.get(this).push([String(name), entryValue(value, filename)]); }
    delete(name) { formEntries.set(this, formEntries.get(this).filter(([k]) => k !== String(name))); }
    get(name) { const e = formEntries.get(this).find(([k]) => k === String(name)); return e ? e[1] : null; }
    getAll(name) { return formEntries.get(this).filter(([k]) => k === String(name)).map(([, v]) => v); }
    has(name) { return formEntries.get(this).some(([k]) => k === String(name)); }
    set(name, value, filename) {
      name = String(name);
      const list = formEntries.get(this);
      const i = list.findIndex(([k]) => k === name);
      const entry = [name, entryValue(value, filename)];
      if (i < 0) list.push(entry);
      else { list[i] = entry; formEntries.set(this, list.filter(([k], j) => j <= i || k !== name)); }
    }
    forEach(callback, thisArg) { for (const [k, v] of formEntries.get(this)) callback.call(thisArg, v, k, this); }
    *entries() { yield* formEntries.get(this).map(([k, v]) => [k, v]); }
    *keys() { for (const [k] of formEntries.get(this)) yield k; }
    *values() { for (const [, v] of formEntries.get(this)) yield v; }
    [Symbol.iterator]() { return this.entries(); }
  }
  function entryValue(value, filename) {
    if (value instanceof Blob) {
      if (!(value instanceof File) || filename !== undefined) return new File([value], filename === undefined ? 'blob' : String(filename), { type: value.type });
      return value;
    }
    return String(value);
  }

  // ---- fetch and XMLHttpRequest (the host loads: its fetch operation). ----

  const headerLists = new WeakMap();
  class Headers {
    constructor(init) {
      headerLists.set(this, []);
      if (init === undefined || init === null) return;
      if (init instanceof Headers) for (const [k, v] of init) this.append(k, v);
      else if (typeof init[Symbol.iterator] === 'function') for (const pair of init) { const p = [...pair]; if (p.length !== 2) throw new TypeError('A header pair must have two items.'); this.append(p[0], p[1]); }
      else for (const k of Object.keys(init)) this.append(k, init[k]);
    }
    append(name, value) {
      name = String(name);
      if (!/^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/.test(name)) throw new TypeError(`'${name}' is not a valid header name.`);
      value = stripEnds(String(value), /[\t\n\r ]/);
      // A byte string without NUL, CR or LF, as Fetch's Headers require (the bridge's network refuses the rest too).
      if (/[\0\r\n]|[^\0-\xff]/.test(value)) throw new TypeError(`The value of the header '${name}' is not a valid header value.`);
      headerLists.get(this).push([name.toLowerCase(), value]);
    }
    delete(name) { const n = String(name).toLowerCase(); headerLists.set(this, headerLists.get(this).filter(([k]) => k !== n)); }
    get(name) {
      const n = String(name).toLowerCase();
      const values = headerLists.get(this).filter(([k]) => k === n).map(([, v]) => v);
      return values.length ? values.join(', ') : null;
    }
    getSetCookie() { return headerLists.get(this).filter(([k]) => k === 'set-cookie').map(([, v]) => v); }
    has(name) { const n = String(name).toLowerCase(); return headerLists.get(this).some(([k]) => k === n); }
    set(name, value) { this.delete(name); this.append(name, value); }
    forEach(callback, thisArg) { for (const [k, v] of this) callback.call(thisArg, v, k, this); }
    *entries() {
      const names = [...new Set(headerLists.get(this).map(([k]) => k))].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
      for (const k of names) {
        if (k === 'set-cookie') for (const v of this.getSetCookie()) yield [k, v];
        else yield [k, this.get(k)];
      }
    }
    *keys() { for (const [k] of this.entries()) yield k; }
    *values() { for (const [, v] of this.entries()) yield v; }
    [Symbol.iterator]() { return this.entries(); }
  }
  const bodies = new WeakMap(); // Request/Response -> { bytes: Uint8Array|null, used, stream: ReadableStream|undefined }
  function extractBody(body) {
    if (body === undefined || body === null) return { bytes: null, type: null };
    const rs = readableRecordOf(body);
    if (rs) {
      if (rs.disturbed || rs.reader !== undefined) throw new TypeError('The body stream is locked or disturbed.');
      return { bytes: null, stream: body, type: null };
    }
    if (typeof body === 'string') return { bytes: new TextEncoderImpl().encode(body), type: 'text/plain;charset=UTF-8' };
    if (body instanceof URLSearchParams) return { bytes: new TextEncoderImpl().encode(body.toString()), type: 'application/x-www-form-urlencoded;charset=UTF-8' };
    if (body instanceof Blob) { const record = blobData.get(body); return { get bytes() { return record.bytes; }, record, type: body.type || null }; }
    if (body instanceof ArrayBuffer) return { bytes: new Uint8Array(body.slice(0)), type: null };
    if (ArrayBuffer.isView(body)) return { bytes: new Uint8Array(body.buffer.slice(body.byteOffset, body.byteOffset + body.byteLength)), type: null };
    if (body instanceof FormData) {
      const boundary = '----LilyFrameFormBoundary' + systemUUID();
      // (HTML's multipart/form-data encoding algorithm: a file's bytes as they are, a name's quotes and line ends
      // escaped, a value's line ends CRLF. Its files went through text before: a picture sent was another one.)
      const encoder = new TextEncoderImpl(), parts = [];
      const escaped = (s) => String(s).replace(/\r\n?|\n/g, '%0D%0A').replace(/"/g, '%22');
      for (const [k, v] of body) {
        const head = `--${boundary}\r\nContent-Disposition: form-data; name="${escaped(k)}"`;
        if (typeof v === 'string') parts.push(encoder.encode(`${head}\r\n\r\n${v.replace(/\r\n?|\n/g, '\r\n')}\r\n`));
        else {
          parts.push(encoder.encode(`${head}; filename="${escaped(v.name)}"\r\nContent-Type: ${v.type || 'application/octet-stream'}\r\n\r\n`));
          parts.push(blobData.get(v).bytes, encoder.encode('\r\n'));
        }
      }
      parts.push(encoder.encode(`--${boundary}--\r\n`));
      const bytes = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
      let at = 0;
      for (const p of parts) { bytes.set(p, at); at += p.length; }
      return { bytes, type: 'multipart/form-data; boundary=' + boundary };
    }
    return { bytes: new TextEncoderImpl().encode(String(body)), type: 'text/plain;charset=UTF-8' };
  }
  // A body is a byte stream, made when first asked for (a body read whole before that is a closed, disturbed one).
  function bodyStream(b) {
    if (b.stream === undefined && b.bytes !== null) {
      b.stream = bytesReadable(b.used ? new Uint8Array(0) : b.bytes);
      if (b.used) {
        const rs = readableRecordOf(b.stream);
        rs.disturbed = true;
        controllerClose(rs.controller);
      }
    }
    return b.stream === undefined ? null : b.stream;
  }
  const bodyUsed = (b) => (b.stream !== undefined ? readableRecordOf(b.stream).disturbed : b.used);
  const bodyMixin = {
    get bodyUsed() { return bodyUsed(bodies.get(this)); },
    get body() { return bodyStream(bodies.get(this)); },
    // `mine`: in a buffer nobody else has, for a caller that gives it to the page.
    _consume(mine = false) {
      const b = bodies.get(this);
      if (b.stream !== undefined) {
        const rs = readableRecordOf(b.stream);
        if (rs.disturbed || rs.reader !== undefined) return Promise.reject(new TypeError('The body was already read.'));
        b.used = true;
        return readAllBytes(b.stream);
      }
      if (b.used) return Promise.reject(new TypeError('The body was already read.'));
      b.used = true;
      const bytes = b.bytes || new Uint8Array(0);
      if (!b.own) return Promise.resolve(mine ? bytes.slice() : bytes);
      // (The host's answer's, this body's alone: given as they are, and let go of here.)
      Object.assign(b, { bytes: new Uint8Array(0), own: false });
      return Promise.resolve(bytes);
    },
    text() { return this._consume().then((bytes) => new TextDecoderImpl().decode(bytes)); },
    json() { return this.text().then((t) => JSON.parse(t)); },
    arrayBuffer() { return this._consume(true).then((bytes) => bytes.buffer); },
    bytes() { return this._consume(true); },
    blob() { return this._consume().then((bytes) => new Blob([bytes], { type: this.headers.get('content-type') || '' })); },
    formData() {
      return this.text().then((t) => {
        const f = new FormData();
        for (const [k, v] of new URLSearchParams(t)) f.append(k, v);
        return f;
      });
    },
  };
  const requestState = new WeakMap();
  // Who a request says it comes from, `given` by a script: nobody (''), an address of the page's own origin, or the page
  // (about:client, and any address that is not its to give).
  function referrerGiven(given) {
    if (given === '') return '';
    let url;
    try { url = new URL(given, documentBaseURL(N.main())); } catch { throw new TypeError(`Failed to construct 'Request': Referrer '${given}' is not a valid URL.`); }
    return url.protocol === 'about:' || originOfAddress(url.href) !== ownOrigin() ? 'about:client' : url.href;
  }
  // What the host is told of a request's referrer: by the policy its script gives it, else by the page's as the script asks
  // (`pageSays`): it goes out a little later, when another `<meta name=referrer>` may have been read.
  const referrerSaid = (s) => {
    const policy = s.referrerPolicy === '' ? pageSays : s.referrerPolicy;
    return { ...(policy === null ? {} : { policy }), ...(s.referrer === 'about:client' ? {} : { referrer: s.referrer }) };
  };
  class Request {
    constructor(input, init = {}) {
      let url, method = 'GET', headers, body = null, signal = null, credentials = 'same-origin', mode = 'cors', cache = 'default', redirect = 'follow', keepalive = false, integrity = '';
      let referrer = 'about:client', referrerPolicy = '';
      let inputStream;
      if (input instanceof Request) {
        const s = requestState.get(input);
        ({ url, method, credentials, mode, cache, redirect, keepalive, integrity } = s);
        // (Made again with anything else, it comes from this page again, by its policy.)
        if (Object.keys(init).length === 0) ({ referrer, referrerPolicy } = s);
        headers = new Headers(s.headers);
        body = bodies.get(input).bytes;
        inputStream = bodies.get(input).stream;
        signal = s.signal;
      } else {
        url = new URL(String(input), documentBaseURL(N.main())).href;
        headers = new Headers();
      }
      if (init.method !== undefined) {
        method = String(init.method);
        if (/^(delete|get|head|options|post|put|patch)$/i.test(method)) method = method.toUpperCase();
      }
      if (init.headers !== undefined) headers = new Headers(init.headers);
      if (init.signal !== undefined) signal = init.signal;
      if (init.credentials !== undefined) credentials = init.credentials;
      if (init.mode !== undefined) mode = init.mode;
      if (init.cache !== undefined) cache = init.cache;
      if (init.redirect !== undefined) {
        redirect = String(init.redirect);
        if (!/^(?:follow|error|manual)$/.test(redirect)) throw new TypeError(`Failed to construct 'Request': Failed to read the 'redirect' property from 'RequestInit': The provided value '${redirect}' is not a valid enum value of type RequestRedirect.`);
      }
      if (init.integrity !== undefined) integrity = String(init.integrity);
      if (init.keepalive !== undefined) keepalive = !!init.keepalive;
      if (init.referrer !== undefined) referrer = referrerGiven(String(init.referrer));
      if (init.referrerPolicy !== undefined) {
        referrerPolicy = String(init.referrerPolicy);
        if (referrerPolicy !== '' && !POLICIES.has(referrerPolicy)) {
          throw new TypeError(`Failed to construct 'Request': Failed to read the 'referrerPolicy' property from 'RequestInit': The provided value '${referrerPolicy}' is not a valid enum value of type ReferrerPolicy.`);
        }
      }
      let b = { bytes: body, stream: inputStream, type: null };
      if (init.body !== undefined && init.body !== null) {
        if (method === 'GET' || method === 'HEAD') throw new TypeError('A GET or HEAD request cannot have a body.');
        // (It outlives its page: it cannot wait for what a script writes in it.)
        if (keepalive && readableRecordOf(init.body)) throw new TypeError("Failed to construct 'Request': a keepalive request cannot have a ReadableStream body.");
        b = extractBody(init.body);
        if (b.type && !headers.has('content-type')) headers.set('content-type', b.type);
      }
      requestState.set(this, { url, method, headers, signal: signal || new AbortController().signal, credentials, mode, cache, redirect, keepalive, integrity, referrer, referrerPolicy });
      bodies.set(this, { bytes: b.bytes, used: false, stream: b.stream });
    }
    get url() { return requestState.get(this).url; }
    get method() { return requestState.get(this).method; }
    get headers() { return requestState.get(this).headers; }
    get signal() { return requestState.get(this).signal; }
    get credentials() { return requestState.get(this).credentials; }
    get mode() { return requestState.get(this).mode; }
    get cache() { return requestState.get(this).cache; }
    get redirect() { return requestState.get(this).redirect; }
    get keepalive() { return requestState.get(this).keepalive; }
    get integrity() { return requestState.get(this).integrity; }
    get referrer() { return requestState.get(this).referrer; }
    get referrerPolicy() { return requestState.get(this).referrerPolicy; }
    get destination() { return ''; }
    clone() {
      const b = bodies.get(this);
      if (bodyUsed(b) || (b.stream !== undefined && readableRecordOf(b.stream).reader !== undefined)) throw new TypeError('The body was already read.');
      const r = new Request(this);
      if (b.stream !== undefined) [b.stream, bodies.get(r).stream] = readableTee(readableRecordOf(b.stream));
      return r;
    }
  }
  for (const k of Object.getOwnPropertyNames(bodyMixin)) Object.defineProperty(Request.prototype, k, Object.getOwnPropertyDescriptor(bodyMixin, k));
  const responseState = new WeakMap();
  class Response {
    constructor(body = null, init = {}) {
      const status = init.status === undefined ? 200 : Number(init.status);
      if (status < 200 || status > 599) throw new RangeError(`The status ${status} is out of range.`);
      const headers = new Headers(init.headers);
      const b = extractBody(body);
      if (b.type && !headers.has('content-type')) headers.set('content-type', b.type);
      responseState.set(this, { status, statusText: init.statusText === undefined ? '' : String(init.statusText), headers, url: '', type: 'default', redirected: false });
      bodies.set(this, { bytes: b.bytes, used: false, stream: b.stream });
    }
    static error() { const r = new Response(null, { status: 200 }); Object.assign(responseState.get(r), { status: 0, type: 'error' }); return r; }
    static json(data, init = {}) {
      const headers = new Headers(init.headers);
      if (!headers.has('content-type')) headers.set('content-type', 'application/json');
      return new Response(JSON.stringify(data), { ...init, headers });
    }
    static redirect(url, status = 302) {
      const r = new Response(null, { status });
      r.headers.set('location', new URL(url, documentBaseURL(N.main())).href);
      return r;
    }
    get status() { return responseState.get(this).status; }
    get ok() { const s = responseState.get(this).status; return s >= 200 && s < 300; }
    get statusText() { return responseState.get(this).statusText; }
    get headers() { return responseState.get(this).headers; }
    get url() { return responseState.get(this).url; }
    get type() { return responseState.get(this).type; }
    get redirected() { return responseState.get(this).redirected; }
    clone() {
      const b = bodies.get(this);
      if (bodyUsed(b) || (b.stream !== undefined && readableRecordOf(b.stream).reader !== undefined)) throw new TypeError('The body was already read.');
      const r = new Response(null);
      responseState.set(r, { ...responseState.get(this), headers: new Headers(this.headers) });
      const copy = { bytes: b.bytes, used: false, stream: undefined };
      b.own = false;
      if (b.stream !== undefined) [b.stream, copy.stream] = readableTee(readableRecordOf(b.stream));
      bodies.set(r, copy);
      return r;
    }
  }
  for (const k of Object.getOwnPropertyNames(bodyMixin)) Object.defineProperty(Response.prototype, k, Object.getOwnPropertyDescriptor(bodyMixin, k));
  // The host's fetch: { url, method, headers, body, credentials, mode } -> { status, statusText, headers, body } (body
  // text, or base64 in body64; `url` when it was redirected there, `redirected`, the response's `type`). `extra`: the
  // request's credentials and mode, which a page from the web's network (an Electron app's main process) applies.
  function hostFetch(url, method, headers, bytes, extra) {
    if (url.startsWith('blob:')) {
      const blob = blobURLs.get(url);
      return blob ? { status: 200, statusText: 'OK', headers: { 'content-type': blob.type }, bytes: blobData.get(blob).bytes } : null;
    }
    if (url.startsWith('data:')) {
      const m = /^data:([^,]*?)(;base64)?,([^#]*)/s.exec(url); // (without its fragment)
      if (!m) return null;
      const data = m[2] ? Uint8Array.from(atobImpl(m[3]), (c) => c.charCodeAt(0)) : percentDecodeBytes(m[3]);
      return { status: 200, statusText: 'OK', headers: { 'content-type': m[1] || 'text/plain;charset=US-ASCII' }, bytes: data };
    }
    return hostAnswer(hostJson('fetch', hostRequest(url, method, headers, bytes, extra)));
  }
  function hostRequest(url, method, headers, bytes, extra) {
    const h = {};
    for (const [k, v] of headers) h[k] = v;
    const request = { url, method, headers: h, body: null };
    // A body of ASCII goes as text, any other as base64 (`body64`), byte for byte: decoded as UTF-8, a binary one
    // (reCAPTCHA's protocol buffers, a picture's upload) reached the server with U+FFFD for what is no UTF-8.
    if (bytes !== null) {
      if (isAscii(bytes)) request.body = new TextDecoderImpl().decode(bytes);
      else request.body64 = base64Of(bytes);
    }
    if (extra) Object.assign(request, extra);
    return request;
  }
  function isAscii(bytes) {
    for (let i = 0; i < bytes.length; i++) if (bytes[i] > 127) return false;
    return true;
  }
  // (The engine's own where it has one: the other calls a function for each byte.)
  const fromBase64 = Uint8Array.fromBase64;
  const base64ToBytes = (text) => typeof fromBase64 === 'function' ? fromBase64.call(Uint8Array, text) : Uint8Array.from(atobImpl(text), (c) => c.charCodeAt(0));
  const base64Of = (bytes) => nativeBase64 ? nativeBase64(bytes) : btoaImpl(bytesToBinary(bytes));
  // `given`: its body's bytes, when they came beside it (laterFetchPoll).
  function hostAnswer(r, given) {
    if (!r) return null;
    const body = given || (r.body64 !== undefined ? base64ToBytes(r.body64) : new TextEncoderImpl().encode(r.body ?? ''));
    return { status: r.status ?? 200, statusText: r.statusText ?? '', headers: r.headers || {}, bytes: body, own: !!given, url: r.url, redirected: !!r.redirected, type: r.type };
  }
  // A request the host answers later (its fetch.later: a page from the web's request of the web, which an Electron
  // app's main process answers): sent at once, `done` given the host's answer (as its fetch gives it) in a task of its
  // own once it came, this thread running meanwhile, as a browser's renderer does while its network answers: fetch, an
  // asynchronous XMLHttpRequest, an img of another origin (03-html.js). Before, each waited for its answer, and the
  // window with it. Each turn of the event loop takes the answers come (laterFetchPoll), and an answer wakes the host.
  // Its ticket, or 0: the host answers such a request at once (its fetch), a blob: or data: address, a worker's realm,
  // a host without the operation.
  const laterFetches = new Map(); // ticket -> (answer) => void
  const LATER_POLL_MS = 100;
  // The inserted scripts whose files are on their way (09-host.js, runInsertedScript).
  let comingScripts = [], comingScriptsPoll = () => {};
  // Whether what the window's `load`, or an iframe's, waits for is to be asked of the host (086-frames.js), and that asked.
  let loadAwaits = () => false, loadPoll = () => {}, afterFrameLoad = (element, fire) => fire();
  function hostRequestLater(request, done) {
    if (request.url.startsWith('blob:') || request.url.startsWith('data:')) return 0;
    const r = hostJson('fetch.later', request);
    const ticket = r && r.ticket;
    if (!(ticket > 0)) return 0;
    laterFetches.set(ticket, done);
    return ticket;
  }
  // hostFetch's, answered later.
  function hostFetchLater(url, method, headers, bytes, extra, done) {
    // (`raw`: its body taken as bytes, not in base64 in the answer's text.)
    return hostRequestLater({ ...hostRequest(url, method, headers, bytes, extra), raw: true }, (r, body) => done(hostAnswer(r, body)));
  }
  // The same, its body given as it comes, as the bridge's own network's (076-net.js): `on.whole` the answer when all of it is there at once, else
  // `on.head`, `on.data` for each piece, then `on.end` or `on.error`.
  const laterPieces = new Map(); // ticket -> on
  function hostFetchPieces(url, method, headers, bytes, extra, on) {
    const ticket = hostRequestLater({ ...hostRequest(url, method, headers, bytes, extra), raw: true, pieces: true }, (r, body) => on.whole(hostAnswer(r, body)));
    if (ticket) laterPieces.set(ticket, on);
    return ticket;
  }
  // Its answer no longer wanted (aborted, opened again, timed out): dropped as it comes.
  function forgetLater(ticket) {
    laterPieces.delete(ticket);
    if (ticket && laterFetches.delete(ticket)) hostCall('fetch.forget', String(ticket));
  }
  function laterFetchPoll() {
    if (!laterFetches.size) return;
    const answers = hostJson('fetch.answers', [...laterFetches.keys()]);
    if (!Array.isArray(answers)) return;
    for (const [ticket, r, length, kept, state] of answers) {
      const done = laterFetches.get(ticket), on = laterPieces.get(ticket);
      if (!done) continue;
      // (`state`: an answer that comes in pieces, its first with the answer itself. 1 more to come, 0 its end, -1 it failed.)
      if (state !== undefined) {
        const body = length === null ? null : hostCall('fetch.body', String(ticket));
        if (state !== 1) { laterFetches.delete(ticket); laterPieces.delete(ticket); }
        if (!on) continue;
        queueTask(() => {
          if (r) on.head({ status: r.status ?? 200, statusText: r.statusText ?? '', headers: Object.entries(r.headers || {}), url: r.url, redirected: !!r.redirected, type: r.type });
          if (body) on.data(null, new Uint8Array(body));
          if (state === 0) on.end();
          else if (state === -1) on.error({ message: 'network error' });
        });
        continue;
      }
      laterFetches.delete(ticket);
      laterPieces.delete(ticket);
      // (A body that came as bytes, taken now; one the host no longer has is a request that failed.)
      // (`kept`: an image the host kept, its size: 03-html.js, otherOriginImageLater.)
      if (length === undefined || length === null) queueTask(() => done(r, undefined, kept));
      else {
        const body = hostCall('fetch.body', String(ticket));
        if (body === undefined) queueTask(() => done(null));
        else { const bytes = new Uint8Array(body); queueTask(() => done(r, bytes)); }
      }
    }
  }
  // What a page asks and does not wait for (`keepalive`, a beacon) outlives it: asked as it goes, it is sent all the same,
  // in its name (unbound-electron's windows.cjs). 64 KiB of bodies under way for each document (Fetch §4.5; in Chromium
  // 152 a page and its iframe had 64 KiB each, measured). What gives a request's room back; null when there is none.
  const KEPT_ALIVE = 65536;
  let keptAlive = 0;
  function keepAliveRoom(size) {
    if (keptAlive + size > KEPT_ALIVE) return null;
    keptAlive += size;
    return () => { keptAlive -= size; size = 0; };
  }
  // The hashes that count of what a request says its answer is (`integrity`), the strongest kind's: lilyframe-compiler's integrity.rs; null for none.
  function integrityKinds(said) {
    let kind = null, all = [];
    for (const word of said.split(/[ \t\n\f\r]+/)) {
      const m = /^(sha256|sha384|sha512)-([A-Za-z0-9+/_-]+)={0,2}(?:\?.*)?$/.exec(word);
      if (!m || (kind !== null && m[1] < kind)) continue;
      if (m[1] !== kind) { kind = m[1]; all = []; }
      all.push(m[2].replace(/-/g, '+').replace(/_/g, '/'));
    }
    return kind === null ? null : { kind, all };
  }
  async function heldResponse(response, { kind, all }) {
    const state = responseState.get(response), body = bodies.get(response);
    if (state.type === 'opaque' || state.type === 'opaqueredirect') throw new TypeError('Failed to fetch');
    const bytes = (body.stream !== undefined ? await readAllBytes(body.stream) : body.bytes) ?? new Uint8Array(0);
    const is = base64Of(new Uint8Array(digestOf(kind, bytes)));
    if (!all.includes(is.replace(/=+$/, ''))) {
      hostCall('console', ['error', `Failed to find a valid digest in the 'integrity' attribute for resource '${state.url}' with computed ${kind.replace('sha', 'SHA-')} integrity '${is}'. The resource has been blocked.`]);
      throw new TypeError('Failed to fetch');
    }
    bodies.set(response, { bytes, used: false, stream: undefined });
    return response;
  }
  function fetch(input, init) {
    let request;
    try { request = new Request(input, init); } catch (e) { return Promise.reject(e); }
    const s = requestState.get(request);
    if (s.signal.aborted) return Promise.reject(s.signal.reason);
    // (Held to a hash (`integrity`): given once it is whole and has it. What nobody may look at has none.)
    const kinds = integrityKinds(s.integrity);
    if (kinds !== null) {
      if (s.mode === 'no-cors' && !/^(?:blob|data):/i.test(s.url) && originOfAddress(s.url) !== ownOrigin()) return Promise.reject(new TypeError('Failed to fetch'));
      const plain = new Request(request);
      requestState.get(plain).integrity = '';
      return fetch(plain).then((response) => heldResponse(response, kinds));
    }
    // Another origin over the network, when the host granted it (076-net.js): from the page as it is now, not once its body is read.
    const overNet = netRoute(s.url, s), from = overNet ? asksFrom(s) : null;
    return new Promise((resolve, reject) => {
      let done = false;
      abortAlgorithms(s.signal).push(() => { if (!done) { done = true; reject(s.signal.reason); } });
      const requestBody = bodies.get(request);
      const bytesReady = requestBody.stream !== undefined ? readAllBytes(requestBody.stream) : Promise.resolve(requestBody.bytes);
      bytesReady.then((bytes) => {
        // (One that outlives its page has its room among those of its document, or fails.)
        if (!done && s.keepalive) {
          const over = keepAliveRoom(bytes ? bytes.length : 0);
          if (!over) { done = true; reject(new TypeError('Failed to fetch')); return; }
          const then = (settled) => (v) => { over(); settled(v); };
          resolve = then(resolve);
          reject = then(reject);
        }
        if (!done && overNet) {
          done = true;
          netFetch(s, bytes, from).then(resolve, reject);
          return;
        }
        if (done) return;
        // Answered later (a page from the web's request), this thread free meanwhile; aborted, its answer is dropped.
        // (Its body given as it comes, so that what is written to the page is read as it is written.)
        let ticket = 0, body = null;
        ticket = hostFetchPieces(s.url, s.method, s.headers, bytes, extra, {
          whole: (r) => { if (!done) { done = true; settle(r); } },
          head(ev) {
            if (done) return;
            done = true;
            body = bodyComing(() => forgetLater(ticket));
            resolve(responseComing({ ...ev, url: ev.url || s.url }, body.stream));
          },
          data(ev, chunk) { if (body) body.data(chunk); },
          end() { if (body) body.end(); },
          error() { if (body) body.fail(new TypeError('network error')); },
        });
        if (ticket) {
          abortAlgorithms(s.signal).push(() => { forgetLater(ticket); if (body) body.fail(s.signal.reason); });
          return;
        }
        queueTask(() => fetchFromHost(bytes));
      }, (e) => { if (!done) { done = true; reject(e); } });
      const extra = { credentials: s.credentials, mode: s.mode, ...(s.cache === 'default' ? {} : { cache: s.cache }), ...(s.redirect === 'follow' ? {} : { redirect: s.redirect }), ...(s.keepalive ? { keepalive: true } : {}), ...referrerSaid(s) };
      const fetchFromHost = (bytes) => {
        if (done) return;
        done = true;
        settle(hostFetch(s.url, s.method, s.headers, bytes, extra));
      };
      const settle = (r) => {
        if (!r) { reject(new TypeError(netRefusal(s.url) || 'Failed to fetch')); return; }
        const response = new Response(null, { status: r.status < 200 || r.status > 599 ? 200 : r.status, statusText: r.statusText, headers: r.headers });
        const rs = responseState.get(response);
        rs.status = r.status;
        rs.type = r.type === 'cors' || r.type === 'opaque' || r.type === 'opaqueredirect' ? r.type : 'basic';
        rs.url = rs.type === 'opaque' ? '' : r.url || s.url;
        if (r.redirected) rs.redirected = true;
        if (rs.type === 'opaqueredirect') { resolve(response); return; }
        Object.assign(bodies.get(response), { bytes: r.bytes, own: r.own });
        resolve(response);
      };
    });
  }
  // An XMLHttpRequest's bytes so far: the host's answer whole, or what the network brought (076-net.js's chunks), joined
  // here and kept joined.
  function xhrBytes(s) {
    const parts = s.parts;
    if (!parts) return s.response;
    if (parts.length !== 1) {
      let length = 0;
      for (const c of parts) length += c.length;
      const out = new Uint8Array(length);
      let at = 0;
      // (Each let go once copied: a large answer is not held twice until the last.)
      for (let i = 0; i < parts.length; i++) { out.set(parts[i], at); at += parts[i].length; parts[i] = null; }
      parts.length = 0;
      parts.push(out);
    }
    return parts[0];
  }
  // Their text, kept while no more came (a page reads responseText several times over).
  function xhrText(s) {
    const bytes = xhrBytes(s);
    if (!bytes) return '';
    if (s.textOf !== bytes) { s.text = new TextDecoderImpl().decode(bytes); s.textOf = bytes; }
    return s.text;
  }
  // navigator.sendBeacon (Beacon §3.1): a POST with the page's credentials whose answer nobody reads, sent before the
  // call returns (a page being left may say one), true when it was. False beyond the room of what outlives its document,
  // and when the host gives the page no network.
  const SAFE_BEACON = /^(?:application\/x-www-form-urlencoded|multipart\/form-data|text\/plain)\s*(?:;|$)/i;
  function sendBeacon(url, data = null) {
    const refuse = (why) => new TypeError(`Failed to execute 'sendBeacon' on 'Navigator': ${why}`);
    if (!arguments.length) throw refuse('1 argument required, but only 0 present.');
    let target;
    try { target = new URL(String(url), documentBaseURL(N.main())).href; } catch { throw refuse('The URL argument is ill-formed or unsupported.'); }
    if (!/^https?:/i.test(target)) throw refuse('Beacons are only supported over HTTP(S).');
    if (readableRecordOf(data)) throw refuse('sendBeacon cannot have a ReadableStream body.');
    const { bytes, type } = extractBody(data);
    const size = bytes === null ? 0 : bytes.length;
    const done = keepAliveRoom(size);
    if (!done) return false;
    // (Another origin is asked first (a preflight) only for a body no form could send.)
    const request = new Request(target, { method: 'POST', credentials: 'include', keepalive: true, mode: type && !SAFE_BEACON.test(type) ? 'cors' : 'no-cors' });
    const s = requestState.get(request);
    if (type) s.headers.set('content-type', type);
    if (netRoute(target, s)) { netFetch(s, bytes).then((r) => { done(); if (r.body) r.body.cancel(); }).catch(done); return true; }
    if (hostRequestLater(hostRequest(target, 'POST', s.headers, bytes, { credentials: s.credentials, mode: s.mode, keepalive: true, unread: true }), done)) return true;
    done();
    return false;
  }
  class XMLHttpRequestEventTarget extends EventTarget {}
  class XMLHttpRequest extends XMLHttpRequestEventTarget {
    constructor() {
      super();
      this._state = { readyState: 0, method: 'GET', url: '', headers: new Headers(), response: null, status: 0, statusText: '', responseHeaders: {}, async: true, sent: false, aborted: false };
      this.responseType = '';
      this.timeout = 0;
      this.withCredentials = false;
      this.upload = new XMLHttpRequestEventTarget();
    }
    get readyState() { return this._state.readyState; }
    get status() { return this._state.status; }
    get statusText() { return this._state.statusText; }
    get responseURL() { return this._state.readyState === 4 ? this._state.url : ''; }
    get responseText() {
      if (this.responseType !== '' && this.responseType !== 'text') throw fail('InvalidStateError', 'responseText is for text responses.');
      return xhrText(this._state);
    }
    get responseXML() { return null; }
    get response() {
      const s = this._state, type = this.responseType;
      if (type === '' || type === 'text') return s.readyState >= 3 ? xhrText(s) : '';
      const bytes = s.readyState === 4 ? xhrBytes(s) : null;
      if (!bytes) return null;
      // One object, the same at each read.
      if (s.givenOf === bytes && s.givenType === type) return s.given;
      let given = null;
      switch (type) {
        case 'json': try { given = JSON.parse(new TextDecoderImpl().decode(bytes)); } catch { /* null */ } break;
        // (What came of the network, given as it is: nothing else has that memory. A blob: address's bytes are its blob's.)
        case 'arraybuffer': given = s.parts && bytes.length === bytes.buffer.byteLength ? bytes.buffer : bytes.slice().buffer; break;
        case 'blob': {
          given = new Blob([], { type: this.getResponseHeader('content-type') || '' });
          const record = blobData.get(given);
          if (bytes.length) { record.pieces = [bytes]; record.length = bytes.length; }
          break;
        }
      }
      Object.assign(s, { given, givenOf: bytes, givenType: type });
      return given;
    }
    open(method, url, async = true) {
      // A request under way over the network ends (076-net.js).
      if (this._state.netId) { netAbort(this._state.netId); this._state.netId = 0; }
      if (this._state.netTimer) { timers.delete(this._state.netTimer); this._state.netTimer = 0; }
      laterXhrStop(this._state);
      Object.assign(this._state, { method: String(method).toUpperCase(), url: new URL(String(url), documentBaseURL(N.main())).href, async: !!async, readyState: 1, headers: new Headers(), response: null, parts: null, text: '', textOf: null, given: null, givenOf: null, status: 0, sent: false, aborted: false });
      fireEvent(this, new Event('readystatechange'));
    }
    setRequestHeader(name, value) {
      if (this._state.readyState !== 1 || this._state.sent) throw fail('InvalidStateError', 'The request is not opened.');
      this._state.headers.append(name, value);
    }
    getResponseHeader(name) {
      if (this._state.readyState < 2) return null;
      const n = String(name).toLowerCase();
      for (const [k, v] of Object.entries(this._state.responseHeaders)) if (k.toLowerCase() === n) return v;
      return null;
    }
    getAllResponseHeaders() {
      if (this._state.readyState < 2) return '';
      return Object.entries(this._state.responseHeaders).map(([k, v]) => `${k.toLowerCase()}: ${v}\r\n`).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)).join('');
    }
    overrideMimeType() {}
    send(body = null) {
      const s = this._state;
      if (s.readyState !== 1 || s.sent) throw fail('InvalidStateError', 'The request is not opened.');
      s.sent = true;
      const b = s.method === 'GET' || s.method === 'HEAD' ? { bytes: null } : extractBody(body);
      if (b.type && !s.headers.has('content-type')) s.headers.set('content-type', b.type);
      // Another origin over the network, when the host granted it (076-net.js).
      const extra = { credentials: this.withCredentials ? 'include' : 'same-origin', mode: 'cors' };
      if (netRoute(s.url, extra) && (s.async || !corsPage)) {
        netXhrSend(this, s, b.record || b.bytes);
        return;
      }
      const fault = (type) => {
        s.readyState = 4;
        fireEvent(this, new Event('readystatechange'));
        fireEvent(this, new ProgressEvent(type));
        fireEvent(this, new ProgressEvent('loadend'));
      };
      const run = () => {
        if (s.aborted) return;
        finish(hostFetch(s.url, s.method, s.headers, b.bytes, extra));
      };
      const finish = (r) => {
        if (!r) { fault('error'); return; }
        Object.assign(s, { status: r.status, statusText: r.statusText, responseHeaders: r.headers, response: r.bytes, parts: r.own ? [r.bytes] : null, readyState: 2, url: r.url || s.url });
        fireEvent(this, new Event('readystatechange'));
        s.readyState = 3;
        fireEvent(this, new Event('readystatechange'));
        s.readyState = 4;
        fireEvent(this, new Event('readystatechange'));
        fireEvent(this, new ProgressEvent('load', { lengthComputable: true, loaded: r.bytes.length, total: r.bytes.length }));
        fireEvent(this, new ProgressEvent('loadend', { lengthComputable: true, loaded: r.bytes.length, total: r.bytes.length }));
      };
      if (s.async) {
        fireEvent(this, new ProgressEvent('loadstart'));
        if (s.aborted) return;
        // Answered later (a page from the web's request), this thread free meanwhile; aborted, opened again or timed
        // out, its answer is dropped.
        let ticket = 0;
        const on = xhrComing(this, s, 0);
        const still = (f) => (ev, chunk) => { if (s.later === ticket && !s.aborted) f(ev, chunk); };
        ticket = hostFetchPieces(s.url, s.method, s.headers, b.bytes, extra, {
          whole(r) {
            if (s.later !== ticket) return;
            laterXhrStop(s);
            if (!s.aborted) finish(r);
          },
          head: still((ev) => on.head({ ...ev, url: ev.url || s.url })),
          data: still(on.data),
          end: still(() => { laterXhrStop(s); on.end(); }),
          error: still(() => { laterXhrStop(s); on.error(); }),
        });
        if (ticket) {
          s.later = ticket;
          if (this.timeout > 0) {
            s.laterTimer = addInternalTimer(() => {
              s.laterTimer = 0;
              if (s.later !== ticket || s.aborted) return;
              laterXhrStop(s);
              fault('timeout');
            }, this.timeout);
          }
          return;
        }
        queueTask(run);
      } else run();
    }
    abort() {
      const s = this._state;
      s.aborted = true;
      laterXhrStop(s);
      if (s.netId) { netAbort(s.netId); s.netId = 0; }
      if (s.netTimer) { timers.delete(s.netTimer); s.netTimer = 0; }
      // (Its response is a network error from here on, XHR §3.5.5: what came is let go. A page that measures its download
      // aborts requests that brought tens of megabytes each, and keeps them.)
      Object.assign(s, { response: null, parts: null, text: '', textOf: null, given: null, givenOf: null, status: 0, statusText: '', responseHeaders: {} });
      if (s.readyState === 1 && s.sent || s.readyState === 2 || s.readyState === 3) {
        s.readyState = 4;
        fireEvent(this, new Event('readystatechange'));
        fireEvent(this, new ProgressEvent('abort'));
        fireEvent(this, new ProgressEvent('loadend'));
      }
      s.readyState = 0;
    }
  }
  // An XMLHttpRequest's request answered later, ended (its answer dropped if it has not come) with its timeout.
  function laterXhrStop(s) {
    if (s.later) { forgetLater(s.later); s.later = 0; }
    if (s.laterTimer) { timers.delete(s.laterTimer); s.laterTimer = 0; }
  }
  constants(XMLHttpRequest, { UNSENT: 0, OPENED: 1, HEADERS_RECEIVED: 2, LOADING: 3, DONE: 4 });
  defineHandlers(XMLHttpRequestEventTarget.prototype, ['loadstart', 'progress', 'abort', 'error', 'load', 'timeout', 'loadend']);
  defineHandlers(XMLHttpRequest.prototype, ['readystatechange']);

  // ---- Custom elements. ----

  const definitions = new Map(); // name -> definition
  let adoptedCallbacks = false; // one of them has an adoptedCallback
  const definitionsByConstructor = new Map();
  const ceStates = new Map(); // element id -> { state, definition }
  const defined = new Set(); // The ids of those defined, or put in the page, since the host was told (`:defined`).
  const whenDefinedPromises = new Map();
  let constructingDocument = 0;
  const ALREADY_CONSTRUCTED = -1;
  class CustomElementRegistry {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); }
    define(name, constructor, options = {}) {
      name = String(name);
      if (typeof constructor !== 'function' || !isConstructor(constructor)) throw new TypeError("Failed to execute 'define': the constructor is not a constructor.");
      if (!validCustomElementName(name)) throw fail('SyntaxError', `'${name}' is not a valid custom element name.`);
      if (definitions.has(name)) throw fail('NotSupportedError', `'${name}' has already been defined as a custom element.`);
      if (definitionsByConstructor.has(constructor)) throw fail('NotSupportedError', 'This constructor has already been used with this registry.');
      let localName = name;
      const extendsName = options && options.extends !== undefined ? String(options.extends) : null;
      if (extendsName !== null) {
        if (validCustomElementName(extendsName)) throw fail('NotSupportedError', 'A custom element cannot extend another one.');
        if (!HTML_INTERFACES[extendsName] || HTML_INTERFACES[extendsName] === HTMLUnknownElement) throw fail('NotSupportedError', `'${extendsName}' is not an HTML element.`);
        localName = extendsName;
      }
      if (this._defining) throw fail('NotSupportedError', 'A definition is already running.');
      this._defining = true;
      let def;
      try {
        const prototype = constructor.prototype;
        if (prototype === null || (typeof prototype !== 'object' && typeof prototype !== 'function')) throw new TypeError('The prototype is not an object.');
        const callback = (n) => {
          const f = prototype[n];
          if (f !== undefined && typeof f !== 'function') throw new TypeError(`${n} is not a function.`);
          return f;
        };
        const callbacks = {
          connectedCallback: callback('connectedCallback'), disconnectedCallback: callback('disconnectedCallback'),
          adoptedCallback: callback('adoptedCallback'), attributeChangedCallback: callback('attributeChangedCallback'),
          connectedMoveCallback: callback('connectedMoveCallback'),
        };
        if (callbacks.adoptedCallback) adoptedCallbacks = true;
        let observed = [];
        if (callbacks.attributeChangedCallback) {
          const o = constructor.observedAttributes;
          if (o !== undefined) observed = Array.from(o, String);
        }
        const disabled = constructor.disabledFeatures !== undefined ? Array.from(constructor.disabledFeatures, String) : [];
        const formAssociated = !!constructor.formAssociated;
        if (formAssociated) for (const n of ['formAssociatedCallback', 'formResetCallback', 'formDisabledCallback', 'formStateRestoreCallback']) callbacks[n] = callback(n);
        def = { name, localName, constructor, prototype, callbacks, observed: new Set(observed), disableInternals: disabled.includes('internals'),
          disableShadow: disabled.includes('shadow'), formAssociated, stack: [] };
      } finally {
        this._defining = false;
      }
      definitions.set(name, def);
      definitionsByConstructor.set(constructor, def);
      // Upgrade the document's candidates, in shadow-including tree order.
      const candidates = [];
      const walk = (n) => {
        for (let c = N.first(n); c; c = N.next(c)) {
          if (N.kind(c) === 1) {
            if (N.ns(c) === 1 && localNameOf(c) === localName && (extendsName === null || N.getAttr(c, 'is') === name || isValueOf(c) === name)) candidates.push(c);
            const sr = shadowOf.get(c);
            if (sr) walk(sr);
          }
          walk(c);
        }
      };
      walk(N.main());
      for (const c of candidates) tryUpgrade(c);
      const p = whenDefinedPromises.get(name);
      if (p) { p.resolve(constructor); whenDefinedPromises.delete(name); }
    }
    get(name) { const d = definitions.get(String(name)); return d ? d.constructor : undefined; }
    getName(constructor) { const d = definitionsByConstructor.get(constructor); return d ? d.name : null; }
    whenDefined(name) {
      name = String(name);
      if (!validCustomElementName(name)) return Promise.reject(fail('SyntaxError', `'${name}' is not a valid custom element name.`));
      const d = definitions.get(name);
      if (d) return Promise.resolve(d.constructor);
      let p = whenDefinedPromises.get(name);
      if (!p) {
        let resolve;
        const promise = new Promise((r) => { resolve = r; });
        whenDefinedPromises.set(name, (p = { promise, resolve }));
      }
      return p.promise;
    }
    upgrade(root) {
      const id = idOf(root);
      if (id === undefined) throw new TypeError("Failed to execute 'upgrade': parameter 1 is not of type 'Node'.");
      for (const e of inclusiveDescendantsShadowIncluding(id)) if (N.kind(e) === 1) tryUpgrade(e, true);
    }
    initialize(root) { this.upgrade(root); }
  }
  const isValues = new Map();
  const isValueOf = (id) => isValues.get(id) || null;
  function isConstructor(f) {
    try { Reflect.construct(String, [], f); return true; } catch { return false; }
  }
  function lookupDefinition(doc, ns, local, is) {
    if (doc !== N.main() || ns !== HTML_NS) return null;
    const d = definitions.get(local);
    if (d && d.name === d.localName) return d;
    if (is) {
      const c = definitions.get(is);
      if (c && c.localName === local) return c;
    }
    return null;
  }
  // document.createElement(NS): a defined custom element is constructed synchronously.
  createElementFor = (doc, ns, qn, is, asLocal = false) => {
    const local = asLocal || !qn.includes(':') ? qn : qn.slice(qn.indexOf(':') + 1);
    const def = ns === HTML_NS && (asLocal || !qn.includes(':')) ? lookupDefinition(doc, ns, local, is) : null;
    if (def && def.name === def.localName) {
      const previous = constructingDocument;
      constructingDocument = doc;
      let result;
      try {
        result = Reflect.construct(def.constructor, []);
        const id = idOf(result);
        if (id === undefined || !(result instanceof HTMLElement)) throw new TypeError('The custom element constructor did not return an HTMLElement.');
        if (N.attrCount(id) || N.first(id) || N.parent(id) || N.owner(id) !== doc || localNameOf(id) !== local) throw fail('NotSupportedError', 'The custom element constructor broke the rules.');
        return id;
      } catch (e) {
        reportException(e);
        const id = N.createElement(doc, HTML_NS, qn, asLocal);
        ceStates.set(id, { state: 'failed', definition: null });
        bind(Object.create(HTMLUnknownElement.prototype), id);
        return id;
      } finally {
        constructingDocument = previous;
      }
    }
    const id = N.createElement(doc, ns, qn, asLocal);
    if (def) {
      isValues.set(id, is);
      ceStates.set(id, { state: 'undefined', definition: null });
      tryUpgrade(id);
    } else if (is && ns === HTML_NS) isValues.set(id, is);
    return id;
  };
  constructCustom = (self, newTarget) => {
    const def = definitionsByConstructor.get(newTarget);
    if (!def) throw new TypeError('Illegal constructor');
    if (def.stack.length === 0) {
      const doc = constructingDocument || N.main();
      const id = N.createElement(doc, HTML_NS, def.localName);
      const element = bind(nodeObject(self, id), id);
      ceStates.set(id, { state: 'custom', definition: def });
      if (def.formAssociated) formAssociations++;
      N.setState(id, STATE_DEFINED, true);
      if (def.name !== def.localName) isValues.set(id, def.name);
      return element;
    }
    const top = def.stack[def.stack.length - 1];
    if (top === ALREADY_CONSTRUCTED) throw new TypeError('This element was already constructed.');
    def.stack[def.stack.length - 1] = ALREADY_CONSTRUCTED;
    const element = liveWrapper(top) || bind(nodeObject(Object.create(newTarget.prototype), top), top);
    Object.setPrototypeOf(element, newTarget.prototype);
    return element;
  };
  customPrototype = (id) => {
    const s = ceStates.get(id);
    return s && s.state === 'custom' ? s.definition.prototype : null;
  };
  formAssociatedCustom = (id) => !!ceStates.get(id)?.definition?.formAssociated;
  const definitionOf = (id) => ceStates.get(id)?.definition || definitions.get(localNameOf(id)) || null;
  function tryUpgrade(id, anyDocument) {
    if (N.ns(id) !== 1) return;
    const s = ceStates.get(id);
    if (s && s.state !== 'undefined' && s.state !== 'uncustomized') return;
    const doc = N.owner(id);
    const def = anyDocument ? definitions.get(localNameOf(id)) || (isValueOf(id) && definitions.get(isValueOf(id))) : lookupDefinition(doc, HTML_NS, localNameOf(id), isValueOf(id));
    if (!def) {
      if (validCustomElementName(localNameOf(id)) && !s) ceStates.set(id, { state: 'undefined', definition: null });
      return;
    }
    upgrade(id, def);
  }
  function upgrade(id, def) {
    ceStates.set(id, { state: 'failed', definition: def });
    def.stack.push(id);
    try {
      const result = Reflect.construct(def.constructor, []);
      if (idOf(result) !== id) throw new TypeError('The custom element constructor did not return the element being upgraded.');
    } catch (e) {
      def.stack.pop();
      ceStates.set(id, { state: 'failed', definition: null });
      const w = liveWrapper(id);
      if (w) Object.setPrototypeOf(w, HTMLElement.prototype);
      reportException(e);
      return;
    }
    def.stack.pop();
    ceStates.set(id, { state: 'custom', definition: def });
    if (def.formAssociated) formAssociations++;
    N.setState(id, STATE_DEFINED, true);
    defined.add(id);
    const element = wrap(id);
    if (def.callbacks.attributeChangedCallback) {
      for (let i = 0, n = N.attrCount(id); i < n; i++) {
        const local = N.attrAt(id, i, 2);
        if (!def.observed.has(local)) continue;
        callback(def.callbacks.attributeChangedCallback, element, [local, null, N.attrAt(id, i, 3), N.attrAt(id, i, 0) || null]);
      }
    }
    if (isConnected(id) && def.callbacks.connectedCallback) callback(def.callbacks.connectedCallback, element, []);
  }
  function callback(fn, element, args) {
    try { fn.apply(element, args); } catch (e) { reportException(e); }
  }
  attributeChangedReaction = (e, local, ns, old, value) => {
    const s = ceStates.get(e);
    if (!s || s.state !== 'custom') return;
    const cb = s.definition.callbacks.attributeChangedCallback;
    if (cb && s.definition.observed.has(local)) callback(cb, wrap(e), [local, old, value, ns]);
  };
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (N.kind(id) !== 1 || N.ns(id) !== 1) return;
      const s = ceStates.get(id);
      if (s && s.state === 'custom') {
        defined.add(id);
        const cb = s.definition.callbacks.connectedCallback;
        if (cb) callback(cb, wrap(id), []);
      } else if (definitions.size && (!s || s.state === 'undefined')) tryUpgrade(id);
    };
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => {
      previousDisconnected(id);
      const s = ceStates.get(id);
      if (s && s.state === 'custom' && s.definition.callbacks.disconnectedCallback) callback(s.definition.callbacks.disconnectedCallback, wrap(id), []);
    };
    movedSteps = (id) => {
      const s = ceStates.get(id);
      if (!s || s.state !== 'custom') return;
      const c = s.definition.callbacks;
      if (c.connectedMoveCallback) callback(c.connectedMoveCallback, wrap(id), []);
      else {
        if (c.disconnectedCallback) callback(c.disconnectedCallback, wrap(id), []);
        if (c.connectedCallback) callback(c.connectedCallback, wrap(id), []);
      }
    };
    const previousAdopted = adoptedSteps;
    const previousAdoptedHooked = adoptedHooked;
    adoptedHooked = () => previousAdoptedHooked() || adoptedCallbacks;
    adoptedSteps = (id, oldDoc, newDoc) => {
      previousAdopted(id, oldDoc, newDoc);
      const s = ceStates.get(id);
      if (s && s.state === 'custom' && s.definition.callbacks.adoptedCallback) callback(s.definition.callbacks.adoptedCallback, wrap(id), [wrap(oldDoc), wrap(newDoc)]);
    };
    const previousHooked = cloningHooked;
    cloningHooked = () => previousHooked() || definitions.size > 0;
    const previousCloning = cloningSteps;
    cloningSteps = (from, to) => {
      previousCloning(from, to);
      if (isValues.has(from)) isValues.set(to, isValues.get(from));
      if (definitions.size && N.ns(to) === 1 && N.owner(to) === N.main()) tryUpgrade(to);
    };
  }

  // ---- Location and history (same-document navigation here; another document is the host's business). ----

  const mainState = () => documents.get(N.main());
  const currentURL = () => mainState().url;
  // What the host says of where the page came from and what is around it (09-host.js, `__lily_load`).
  // (`pageStatus`: the HTTP status of the answer it came in; 0, not told.)
  let pageReferrer = '', pageAncestors = [], ancestorList = null, pageStatus = 0;
  // What a document at `url` made in the page of the window `around` is told of it: its address (about:blank's), or its
  // origin alone (a srcdoc's), as Chromium says them.
  function referrerWithin(around, url) {
    const { href, origin } = around.location;
    if (!/^https?:/i.test(href)) return '';
    return url === 'about:srcdoc' ? origin + '/' : href.split('#')[0];
  }
  function setURL(url) { mainState().url = url; }
  // Whether the host carries iframes' pages elsewhere and keeps the one history of the window's pages (`goes` in the first
  // __lily_load; 0863-goes.js).
  let hostGoes = false;
  // Only hosts that carry the window's forms over the navigation channel opt in on their first load.
  let hostForms = false;
  // Whether this page's `load` event is over: what it goes to before that takes its place in the history.
  let loadOver = false;
  const sessionHistory = [{ url: 'about:blank', state: null }];
  let historyIndex = 0;
  // ---- A page that is left. ----
  // Its last events: `beforeunload` as it is asked to go, `pagehide`, `visibilitychange` when it was seen and `unload` once
  // it goes, each document's before those of its iframes, in Chromium's order (measured, chrome-headless-shell
  // 152.0.7977.30; HTML's own has the innermost first). None of them was fired before: a page that says on its way out what
  // its user did, or keeps what they wrote, did neither.
  const LAST_EVENTS = { __proto__: null, beforeunload: true, pageswap: true, pagehide: true, visibilitychange: true, unload: true };
  // (The host is told of the first listener of one, in this realm or an iframe's: it ends a page without any at once.)
  let hearsLeaving = false;
  // (And of the first of `animationiteration`, on anything: what an animation that draws nothing is woken for.)
  let hearsIterations = false;
  listenersChanged = (target, type) => {
    if (type === 'pagereveal' && target === G) wantFrame();
    if (!hearsIterations && (type === 'animationiteration' || type === 'webkitAnimationIteration')) { hearsIterations = true; hostCall('page.iterations', ''); }
    if (hearsLeaving || LAST_EVENTS[type] !== true || (target !== G && target !== documentObject)) return;
    hearsLeaving = true;
    hostCall('page.last-events', '');
  };
  let beingAsked = false, gone = false;
  // (What a listener answers is not obeyed: nothing can show the user the question yet, and a page that was obeyed
  // without it would hold them.)
  function askedToGo() {
    if (beingAsked || gone) return;
    beingAsked = true;
    try {
      if (hearsLeaving) {
        hostCall('page.leaving', '1');
        try { fireEvent(G, new BeforeUnloadEvent('beforeunload', { cancelable: true }), true); } finally { hostCall('page.leaving', '0'); }
      }
      childRealms.each((r) => { if (r.__lily_leave) r.__lily_leave('asked'); });
    } finally { beingAsked = false; }
  }
  // Once: the document is gone after them. The promises they settle run on, each event's before the next; no timer, frame
  // or message does, the host gives this world no other turn.
  function lastEvents() {
    if (gone) return;
    gone = true;
    if (hearsLeaving) {
      if (hears('pageswap')) runTask(() => fireEvent(G, new PageSwapEvent('pageswap', { viewTransition: leavingTransition() }), true));
      runTask(() => fireEvent(G, new PageTransitionEvent('pagehide', { persisted: false, bubbles: true, cancelable: true }), true));
      if (!pageHidden) {
        pageHidden = true;
        runTask(() => fireEvent(documentObject, new Event('visibilitychange', { bubbles: true })));
      }
      runTask(() => fireEvent(G, new Event('unload'), true));
    }
    childRealms.each((r) => { if (r.__lily_leave) r.__lily_leave(''); });
  }
  // A javascript: address of this page's, or given to it by one that may: its text, percent-decoded, a script of the page.
  // What it gives, when that is a string, is the page's new document.
  function runScriptAddress(href) {
    if (gone || scriptless(N.main())) return;
    let code = href.trim().slice(11), text;
    try { code = decodeURIComponent(code); } catch { /* as it is written */ }
    if (textRefused('address', code)) return;
    try { text = evalScript(code, 'javascript: URL'); } catch (e) { reportException(e); return; }
    if (typeof text !== 'string') return;
    const { open, write, close } = Document.prototype;
    open.call(documentObject);
    write.call(documentObject, text);
    close.call(documentObject);
  }
  // The document on its way elsewhere is read no further (09-host.js): once the host answered that it `goes`. One it
  // keeps is read to its end, as if nothing had been asked.
  let stopReading = () => {}, beingRead = () => false;
  // `how`: a link's or a form's own (0863-goes.js); `how.policy`: what it says of this page to where it goes.
  function navigate(url, replace, how = {}, windowForm = false) {
    // (As a USVString is made: a Symbol is a TypeError.)
    url = `${url}`;
    // (A document that goes goes nowhere else.)
    if (gone) return;
    let target;
    try { target = new URL(url, documentBaseURL(N.main())); } catch { throw fail('SyntaxError', `'${url}' is not a valid URL.`); }
    // (HTML's "navigate to a javascript: URL": run in this page, in a task of its own.)
    if (isScriptAddress(target.href)) { queueTask(() => runScriptAddress(target.href)); return; }
    const current = new URL(currentURL());
    // (`#` alone too: the top of this page.)
    if (!windowForm && !how.post && target.href.includes('#') && target.href.split('#')[0] === current.href.split('#')[0]) {
      const oldURL = current.href;
      keepPlace();
      // (Its own address again is no step of the history.)
      replace ||= oldURL === target.href;
      if (replace) sessionHistory[historyIndex] = { url: target.href, state: null };
      else {
        sessionHistory.splice(historyIndex + 1);
        sessionHistory.push({ url: target.href, state: null });
        historyIndex++;
      }
      setURL(target.href);
      updateTarget();
      if (hostGoes) hostCall('history', '{"url":' + hostString(target.href) + ',"replace":' + !!replace + '}');
      goToFragment();
      if (oldURL !== target.href) queueTask(() => fireEvent(G, new HashChangeEvent('hashchange', { oldURL, newURL: target.href })));
      return;
    }
    // An iframe's page: the host's to carry on. Before its `load` is over it leaves no step in the history (but on the
    // user's gesture), nor does its own address again.
    if (shownInFrame(target.href) && (frameWorld && hostGoes || unshown() && shared.sendDocument)) {
      askedToGo();
      if (gone) return;
      const asked = { ...how, replace: replace || target.href === current.href && !how.post || (!loadOver && !transientActivation()) };
      if (unshown()) shared.sendDocument(mainDocument, target.href, asked);
      else if (askToGo(OWN_PAGE, target.href, asked) === 'goes') stopReading();
      return;
    }
    // A web or mail address leaves the app (the system's browser or mail client): on the user's gesture or with the
    // host's `open-external` only (F1, audit 2026-11-25: a page sent what it read to a site of its choice, unasked). Not
    // an error for the page: the navigation does not happen, as a blocked popup.
    // (A page from the web in an Electron app's window going to another page of the web: its main process's to load or
    // refuse, as Electron's will-navigate, on no gesture.)
    const ownNetwork = networkPage && /^https?:/i.test(target.href);
    if (/^(https?|mailto):/i.test(target.href) && !ownNetwork && !transientActivation() && !hasCapability('open-external')) {
      hostCall('console', ['warn', `Navigation to ${target.href.split(/[?#]/)[0]} blocked: it needs the user's gesture (or the host's 'open-external' capability).`]);
      return;
    }
    // (An address of the web opened from an app's own page is another program's to show: this page stays.)
    if (!/^mailto:/i.test(target.href) && (!/^https?:/i.test(target.href) || /^https?:/i.test(currentURL()))) askedToGo();
    try {
      let request = '{"url":' + hostString(target.href) + ',"replace":' + !!replace;
      if (how.policy) request += ',"policy":' + hostString(how.policy);
      if (windowForm) request += ',"form":true' + postFields(how.post);
      if (hostCall('navigate', request + '}') === 'goes') stopReading();
    } catch (e) { hostCall('console', ['warn', String(e && e.message || e)]); }
  }
  followHyperlink = (id) => {
    const href = N.getAttr(id, 'href');
    if (href !== null) followAddress(id, href, N.getAttr(id, 'target'));
  };
  // Where a link leads, or a form, in the window its own `target` names.
  function followAddress(id, href, own) {
    const target = hostGoes ? targetOf(id, own) : own;
    const way = hostGoes && target ? pageNamed(target) : null;
    if (way !== null && !isScriptAddress(href.trim())) { followTo(way, href, { policy: policyToGo(id) }); return; }
    // Another window (the system's browser): on a gesture only (a script's click() without one is blocked, as popups are).
    if (target && target !== '_self' && way === null) {
      if (hasCapability('open-external') || consumeActivation()) {
        try { hostCall('open', '{"url":' + hostString(new URL(href, documentBaseURL(N.owner(id))).href) + ',"target":' + hostString(target) + '}'); } catch (e) { hostCall('console', ['warn', String(e && e.message || e)]); }
      }
      return;
    }
    if (/^javascript:/i.test(href.trim())) {
      // (a link of a document shown without scripts runs nothing)
      if (!scriptless(N.owner(id))) runScriptAddress(href);
      return;
    }
    navigate(href, false, { policy: policyToGo(id) });
  }
  // :target follows the URL's fragment: the element of that id, else the `<a>` of that name, by the fragment as it is
  // written, then percent-decoded. `#` and `#top` lead to the top of the page, when nothing has that name.
  let targetElement = 0, targetIsTop = false;
  function updateTarget() {
    if (targetElement) { N.setState(targetElement, STATE_TARGET, false); setStated(targetElement, 'target', false); }
    targetElement = 0;
    const url = currentURL(), at = url.indexOf('#');
    targetIsTop = at >= 0 && at === url.length - 1;
    if (at < 0 || targetIsTop) return;
    const named = (id) => N.elements(N.main(), 3, id)[0] || N.elements(N.main(), 0, '').find((x) => isHtml(x, 'a') && N.getAttr(x, 'name') === id);
    const raw = url.slice(at + 1);
    let id = raw, e = named(raw);
    if (!e) {
      try { id = decodeURIComponent(raw); } catch { /* as it is written */ }
      if (id !== raw) e = named(id);
    }
    targetIsTop = !e && asciiLower(id) === 'top';
    if (e) {
      targetElement = e;
      N.setState(e, STATE_TARGET, true);
      setStated(e, 'target', true);
      revealAncestors(e);
    }
  }
  // The page scrolled to what its fragment leads to, at once, as that element's scrollIntoView() does it (HTML's "scroll to
  // the fragment"); nowhere for one that leads to nothing. A page not laid out yet (an iframe's scripts, as it is read) goes
  // there at its next frame.
  let fragmentOwed = false;
  function goToFragment(again = true) {
    fragmentOwed = false;
    if (again && targetElement && layoutCacheOn && layoutOf(documentElementOf(N.main()))?.none) { fragmentOwed = true; queueRenderingStep(); }
    else if (targetElement) scrollIntoViewOf(targetElement, 'start', 'nearest');
    else if (targetIsTop) scrollWindow(0, 0, false);
  }
  // Where the window is scrolled, kept with the step of the history it leaves: it comes back there with it.
  function keepPlace() { sessionHistory[historyIndex].place = [windowScroll.x, windowScroll.y]; }
  // What hides the element a fragment leads to is opened (HTML's ancestor revealing algorithm): what is hidden until found,
  // itself or around it, told first by a beforematch, and the closed details it is in.
  function revealAncestors(e) {
    const untilFound = (n) => asciiLower(N.getAttr(n, 'hidden') || '') === 'until-found';
    const closed = (n) => isHtml(n, 'details') && N.getAttr(n, 'open') === null;
    const found = [];
    for (let n = e, inner = 0; n; inner = n, n = flatParent(n)) {
      if (untilFound(n)) found.push([n, untilFound]);
      // (Its first summary is shown while it is closed.)
      if (inner && closed(n) && N.elements(n, 1, 'summary').find((s) => N.parent(s) === n) !== inner) found.push([n, closed]);
    }
    for (const [n, hides] of found) {
      if (!isConnected(n) || !hides(n)) return;
      if (hides === closed) { setA(n, 'open', ''); continue; }
      fireEvent(wrap(n), new Event('beforematch', { bubbles: true }));
      if (!isConnected(n)) return;
      removeA(n, 'hidden');
    }
  }
  class Location {
    constructor() { throw new TypeError('Illegal constructor'); }
    get href() { return currentURL(); }
    set href(v) { navigate(v, false); }
    get origin() { return new URL(currentURL()).origin; }
    get protocol() { return new URL(currentURL()).protocol; }
    set protocol(v) { const u = new URL(currentURL()); u.protocol = v; navigate(u.href, false); }
    get host() { return new URL(currentURL()).host; }
    set host(v) { const u = new URL(currentURL()); u.host = v; navigate(u.href, false); }
    get hostname() { return new URL(currentURL()).hostname; }
    set hostname(v) { const u = new URL(currentURL()); u.hostname = v; navigate(u.href, false); }
    get port() { return new URL(currentURL()).port; }
    set port(v) { const u = new URL(currentURL()); u.port = v; navigate(u.href, false); }
    get pathname() { return new URL(currentURL()).pathname; }
    set pathname(v) { const u = new URL(currentURL()); u.pathname = v; navigate(u.href, false); }
    get search() { return new URL(currentURL()).search; }
    set search(v) { const u = new URL(currentURL()); u.search = v; navigate(u.href, false); }
    get hash() { return new URL(currentURL()).hash; }
    set hash(v) {
      const u = new URL(currentURL()), was = u.hash;
      v = `${v}`.replace(/^#/, '');
      u.hash = v;
      // (The one it has: nothing, not even a scroll. None: `#`, the top of the page.)
      if (u.hash !== was) navigate(u.hash ? u.href : u.href.split('#')[0] + '#', false);
    }
    // (The origins of the pages around this one, the nearest first: a game or a player asks them whose page shows it.)
    get ancestorOrigins() {
      if (!ancestorList) ancestorList = stringListOf(realmParent ? [realmParent.origin, ...realmParent.location.ancestorOrigins] : pageAncestors);
      return ancestorList;
    }
    assign(url) { navigate(url, false); }
    replace(url) { navigate(url, true); }
    reload() {
      if (gone) return;
      if (unshown() && shared.sendDocument && shared.sendDocument(mainDocument, currentURL(), { reload: true })) return;
      askedToGo();
      const goes = frameWorld && hostGoes ? askToGo(OWN_PAGE, currentURL(), { reload: true }) === 'goes' : hostCall('navigate', '{"url":' + hostString(currentURL()) + ',"reload":true}') === 'goes';
      if (goes) stopReading();
    }
    toString() { return currentURL(); }
    valueOf() { return this; }
  }
  const location = Object.create(Location.prototype);
  class History {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return hostGoes && +hostCall('history.length', '') || sessionHistory.length; }
    get state() { return sessionHistory[historyIndex].state; }
    get scrollRestoration() { return mainState().scrollRestoration || 'auto'; }
    set scrollRestoration(v) { if (v === 'auto' || v === 'manual') mainState().scrollRestoration = v; }
    pushState(data, unused, url) { changeHistory(data, url, false); }
    replaceState(data, unused, url) { changeHistory(data, url, true); }
    go(delta = 0) {
      delta = Number(delta) | 0;
      if (delta === 0) { location.reload(); return; }
      // (Its iframes' steps are among them: the host goes through them, and gives this page its own, __lily_history.)
      if (hostGoes) { hostCall('history.go', '' + delta); return; }
      const index = historyIndex + delta;
      if (index < 0 || index >= sessionHistory.length) return;
      queueTask(() => traverse(index));
    }
    back() { this.go(-1); }
    forward() { this.go(1); }
  }
  function changeHistory(data, url, replace) {
    const state = structuredCloneValue(data);
    let newURL = currentURL();
    if (url !== undefined && url !== null) {
      const u = new URL(String(url), documentBaseURL(N.main()));
      const cur = new URL(currentURL());
      if (u.origin !== cur.origin || (u.origin === 'null' && u.href.split(/[?#]/)[0] !== cur.href.split(/[?#]/)[0] && cur.protocol !== 'file:'))
        throw fail('SecurityError', `A history state with the URL '${u.href}' cannot be created in a document with the URL '${cur.href}'.`);
      newURL = u.href;
    }
    keepPlace();
    if (replace) sessionHistory[historyIndex] = { url: newURL, state };
    else {
      sessionHistory.splice(historyIndex + 1);
      sessionHistory.push({ url: newURL, state });
      historyIndex++;
    }
    setURL(newURL);
    hostCall('history', JSON.stringify({ url: newURL, replace }));
  }
  function traverse(index) {
    const oldURL = currentURL();
    keepPlace();
    historyIndex = index;
    const entry = sessionHistory[index];
    setURL(entry.url);
    updateTarget();
    fireEvent(G, new PopStateEvent('popstate', { state: entry.state }));
    // (The window where it was at that step, wherever its popstate scrolled it; a page that sees to it itself is left alone.)
    // (Nor does one whose popstate went to another step.)
    if (mainState().scrollRestoration !== 'manual' && historyIndex === index) { if (entry.place) scrollWindow(...entry.place, false); else goToFragment(); }
    if (oldURL.split('#')[0] === entry.url.split('#')[0] && oldURL !== entry.url) fireEvent(G, new HashChangeEvent('hashchange', { oldURL, newURL: entry.url }));
    hostCall('history', JSON.stringify({ url: entry.url, replace: true }));
  }
  const history = Object.create(History.prototype);

  // ---- An opaque origin's document: no storage, no cookies. ----
  // The host says the page's origin is opaque (`__lily_load`'s opaque: an iframe's page in a sandbox without
  // allow-same-origin, a data: page), whatever its address. As Chromium has such a document (Blink's
  // LocalDOMWindow::localStorage and sessionStorage, Document::cookie, GlobalCacheStorage::caches), reading its
  // localStorage, sessionStorage or caches, or reading or setting document.cookie, is a SecurityError (09-host.js);
  // its indexedDB.open is one too, said natively (src/idb: the world pinned with no origin). Set once, by the host's
  // first load.
  let opaqueOrigin = false;
  const OPAQUE_SANDBOXED = "The document is sandboxed and lacks the 'allow-same-origin' flag.";
  function refuseOpaque(verb, property, owner, sandboxed, data) {
    const why = /^data:/i.test(currentURL()) ? data : sandboxed;
    throw new DOMException(`Failed to ${verb} the '${property}' property ${verb === 'read' ? 'from' : 'on'} '${owner}': ${why}`, 'SecurityError');
  }

  // ---- Storage (kept by the host when it can, as an Electron app's main process keeps both: `storage.load` when the page
  // first reads or writes one, then each change of its, `storage.set`; else for the page's life). ----

  const storageData = new WeakMap();
  class Storage {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return storageMap(this).size; }
    key(n) { return [...storageMap(this).keys()][n >>> 0] ?? null; }
    getItem(key) { const m = storageMap(this); key = String(key); return m.has(key) ? m.get(key) : null; }
    setItem(key, value) { storageSet(this, String(key), String(value)); }
    removeItem(key) { storageSet(this, String(key), null); }
    clear() { const s = storageData.get(this); if (!storageMap(this).size) return; s.map.clear(); s.size = 0; keepChange(s, null, null); }
  }
  // What an origin may keep in one, in UTF-16 units (Chromium's 10 MiB).
  const STORAGE_QUOTA = 5 * 1024 * 1024;
  const hostStorages = Object.create(null); // kind -> its state
  function storageMap(storage) {
    const s = storageData.get(storage);
    if (!s.loaded) {
      s.loaded = true;
      const data = hostJson('storage.load', `${s.kind}\n${currentURL()}`);
      s.kept = Array.isArray(data);
      if (s.kept) for (const [k, v] of data) { s.map.set(k, v); s.size += k.length + v.length; }
    }
    return s.map;
  }
  function storageSet(storage, key, value) {
    const s = storageData.get(storage);
    const m = storageMap(storage);
    const old = m.has(key) ? m.get(key) : null;
    if (old === value) return;
    const size = s.size - (old === null ? 0 : key.length + old.length) + (value === null ? 0 : key.length + value.length);
    if (value !== null && size > STORAGE_QUOTA && size > s.size) {
      throw new DOMException(`Failed to execute 'setItem' on 'Storage': Setting the value of '${key}' exceeded the quota.`, 'QuotaExceededError');
    }
    if (value === null) m.delete(key); else m.set(key, value);
    s.size = size;
    keepChange(s, key, value);
  }
  function keepChange(s, key, value) {
    if (s.kept) hostCall('storage.set', JSON.stringify({ kind: s.kind, url: currentURL(), key, value }));
  }
  // Another page of this origin changed its storage (HTML's broadcast: the one that did hears nothing).
  function storageChanged(change) {
    const { kind, key, old, value, url } = change;
    const s = hostStorages[kind];
    if (opaqueOrigin || !s) return;
    if (s.loaded) {
      const had = key === null ? undefined : s.map.get(key);
      if (key === null) { s.map.clear(); s.size = 0; }
      else {
        if (had !== undefined) { s.map.delete(key); s.size -= key.length + had.length; }
        if (value !== null) { s.map.set(key, value); s.size += key.length + value.length; }
      }
    }
    fireEvent(G, new StorageEvent('storage', { key, oldValue: old, newValue: value, url, storageArea: s.storage }));
  }
  function makeStorage(kind) {
    const target = Object.create(Storage.prototype);
    storageData.set(target, hostStorages[kind] = { kind, map: new Map(), size: 0, loaded: false, kept: false, storage: null });
    const proxy = new Proxy(target, {
      get(t, key, receiver) {
        if (typeof key === 'string' && !(key in t)) { const m = storageMap(t); return m.has(key) ? m.get(key) : undefined; }
        return Reflect.get(t, key, receiver === proxy ? t : receiver);
      },
      set(t, key, value) {
        if (typeof key === 'string' && !(key in Storage.prototype)) { storageSet(t, key, String(value)); return true; }
        return Reflect.set(t, key, value);
      },
      deleteProperty(t, key) { if (typeof key === 'string') storageSet(t, key, null); return true; },
      has(t, key) { return (typeof key === 'string' && storageMap(t).has(key)) || key in t; },
      ownKeys(t) { return [...storageMap(t).keys()]; },
      getOwnPropertyDescriptor(t, key) {
        const m = storageMap(t);
        return typeof key === 'string' && m.has(key) ? { value: m.get(key), writable: true, enumerable: true, configurable: true } : undefined;
      },
    });
    storageData.set(proxy, storageData.get(target));
    return hostStorages[kind].storage = proxy;
  }

  // Cookies, for the page's life (the host may give them at load).
  const cookies = new Map();
  const cookieString = () => [...cookies].map(([k, v]) => (k ? k + '=' + v : v)).join('; ');
  // A page from the web in an Electron app's window (the host's `network`): its cookies are its session's, which the
  // servers it is loaded from set and its fetches carry (the host asks the main process: `cookie.get`, `cookie.set`);
  // anywhere else, or when the host does not answer, the page's own.
  let networkPage = false;
  // Its requests of another origin are under CORS, checked natively (src/net/cors.rs): a page from the web, or one of an application's own scheme.
  let corsPage = false;
  function documentCookie() {
    if (opaqueOrigin) refuseOpaque('read', 'cookie', 'Document', OPAQUE_SANDBOXED, "Cookies are disabled inside 'data:' URLs.");
    if (networkPage) {
      const c = hostCall('cookie.get', currentURL());
      if (typeof c === 'string') return c;
    }
    return cookieString();
  }
  function setDocumentCookie(text) {
    if (opaqueOrigin) refuseOpaque('set', 'cookie', 'Document', OPAQUE_SANDBOXED, "Cookies are disabled inside 'data:' URLs.");
    if (networkPage && hostCall('cookie.set', currentURL() + '\n' + text) !== undefined) return;
    setCookie(text);
  }
  function setCookie(text) {
    const [pair, ...attributes] = text.split(';');
    const eq = pair.indexOf('=');
    const name = (eq < 0 ? '' : pair.slice(0, eq)).trim();
    const value = (eq < 0 ? pair : pair.slice(eq + 1)).trim();
    const expired = attributes.some((a) => {
      const [k, v] = a.split('=').map((x) => x && x.trim());
      if (/^max-age$/i.test(k)) return Number(v) <= 0;
      if (/^expires$/i.test(k)) return Date.parse(v) <= Date.now();
      return false;
    });
    if (expired) cookies.delete(name);
    else cookies.set(name, value);
  }

  // ---- matchMedia, getComputedStyle, getSelection, CSS, CSSStyleSheet. ----

  const mediaLists = new Set();
  // A list a change listener was added to lives on as Chromium keeps it (its listeners would hear nothing otherwise):
  // `matchMedia(q).addEventListener('change', f)`, kept by nobody, is how pages follow the system's theme.
  const heardMedia = new Set();
  class MediaQueryList extends EventTarget {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); super(); }
    get media() { return this._media; }
    get matches() { return evaluateMedia(this._media); }
    addEventListener(type, ...rest) { if (String(type) === 'change') heardMedia.add(this); return super.addEventListener(type, ...rest); }
    addListener(cb) { this.addEventListener('change', cb); }
    removeListener(cb) { this.removeEventListener('change', cb); }
    get onchange() { return handlerOf(this, 'change'); }
    set onchange(v) { heardMedia.add(this); setHandler(this, 'change', v); }
  }
  function matchMedia(query) {
    allowConstruct++;
    let m;
    try { m = new MediaQueryList(); } finally { allowConstruct--; }
    m._media = String(query).trim().replace(/\s+/g, ' ');
    m._last = evaluateMedia(m._media);
    mediaLists.add(new WeakRef(m));
    return m;
  }
  let colorScheme = 'light';

  // ---- The window the page is shown in, as the host says it (__lily_load's `window`, then __lily_window): its display
  // mode (an installed web app's: standalone, window-controls-overlay), the system's colour scheme and forced colours,
  // and the Window Controls Overlay (the title bar area the page draws in, beside the window's own buttons). ----
  let displayMode = 'browser';
  let forcedColors = false;
  // The user asked the system for less motion (the host's `reducedMotion`): `prefers-reduced-motion: reduce`.
  let reducedMotion = false;
  // A touch screen's finger as the primary pointer (the host's `touch`): `pointer: coarse`, `hover: none`.
  let touchPointer = false;
  let wcoVisible = false;
  let wcoRect = [0, 0, 0, 0];
  // The screen the window is on (width, height, availLeft, availTop, availWidth, availHeight in CSS pixels), as the host
  // says it: FrogLight says it for every window, an app's or not, shown or hidden. null: the viewport stands for it (a
  // host that says nothing of its screen, or cannot: no monitor).
  let screenInfo = null;
  class WindowControlsOverlay extends EventTarget {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); super(); }
    get visible() { return wcoVisible; }
    getTitlebarAreaRect() { return new DOMRect(...(wcoVisible ? wcoRect : [0, 0, 0, 0])); }
    get ongeometrychange() { return handlerOf(this, 'geometrychange'); }
    set ongeometrychange(v) { setHandler(this, 'geometrychange', v); }
  }
  Object.defineProperty(WindowControlsOverlay.prototype, Symbol.toStringTag, { value: 'WindowControlsOverlay', configurable: true });
  const windowControlsOverlay = (() => { allowConstruct++; try { return new WindowControlsOverlay(); } finally { allowConstruct--; } })();
  // What the host says of the window; at the load (initial) nothing fires, as the page has nothing to hear it yet.
  // Later, a change of the overlay fires geometrychange on it (a task, as Chromium's), and a change of what a media
  // query reads fires the lists' change events.
  function applyWindowState(w, initial) {
    if (!w || typeof w !== 'object') return;
    let media = false;
    if (typeof w.displayMode === 'string' && w.displayMode !== displayMode) { displayMode = w.displayMode; media = true; }
    if ((w.colorScheme === 'dark' || w.colorScheme === 'light') && w.colorScheme !== colorScheme) { colorScheme = w.colorScheme; media = true; }
    if (typeof w.forcedColors === 'boolean' && w.forcedColors !== forcedColors) { forcedColors = w.forcedColors; media = true; }
    if (typeof w.reducedMotion === 'boolean' && w.reducedMotion !== reducedMotion) { reducedMotion = w.reducedMotion; media = true; }
    if (typeof w.touch === 'boolean' && w.touch !== touchPointer) { touchPointer = w.touch; touchHandlers(touchPointer); media = true; }
    if (Array.isArray(w.screen) && w.screen.length >= 6) screenInfo = w.screen.slice(0, 6).map((v) => Number(v) || 0);
    // (Reading the clipboard is the `clipboard-read` capability, declared by the host with the world: no field of the
    // window's grants it.)
    if (w.wco !== undefined) {
      const visible = !!(w.wco && w.wco.visible);
      const rect = visible && Array.isArray(w.wco.rect) ? [0, 1, 2, 3].map((i) => Number(w.wco.rect[i]) || 0) : [0, 0, 0, 0];
      if (visible !== wcoVisible || rect.some((v, i) => v !== wcoRect[i])) {
        wcoVisible = visible;
        wcoRect = rect;
        if (!initial) {
          queueTask(() => fireEvent(windowControlsOverlay, new WindowControlsOverlayGeometryChangeEvent('geometrychange',
            { titlebarAreaRect: windowControlsOverlay.getTitlebarAreaRect(), visible })));
        }
      }
    }
    if (media && !initial) mediaChanged();
  }
  // ---- User activation (HTML §6.4.3): a keydown other than Escape, a mousedown or a pointerdown the user made gives the
  // window transient activation for 5 s (Chromium's span) on the host's clock. What only a gesture may do waits for it:
  // reading and writing the clipboard (with their capabilities), opening a window or the system's browser (unless the
  // host granted open-external). Only the host's own input gives it (__lily_event, an entry a page cannot call). ----
  const ACTIVATION_SPAN_MS = 5000;
  let activationAt = -Infinity;
  let hasBeenActive = false;
  // 'paste' or 'copy' while the host gives the user's own Ctrl+V or Ctrl+C (and their other keys: 09-host.js): what the
  // user does with their clipboard needs no capability.
  let userClipboardKey = null;
  function noteActivation() {
    activationAt = clock;
    hasBeenActive = true;
    noteCloseActivation();
  }
  function transientActivation() {
    return clock - activationAt <= ACTIVATION_SPAN_MS;
  }
  // A popup takes the activation it was opened with (Chromium's consumption): one gesture, one window.
  function consumeActivation() {
    const had = transientActivation();
    activationAt = -Infinity;
    return had;
  }
  function clipboardReadAllowed() {
    return userClipboardKey === 'paste' || (hasCapability('clipboard-read') && transientActivation());
  }
  function clipboardWriteAllowed() {
    return userClipboardKey === 'copy' || (hasCapability('clipboard-write') && transientActivation());
  }
  // The page's one object of the interface `name`: `members` are its prototype's (a method, or an attribute read of a
  // getter or a value), as WebIDL writes them, and the object an ordinary one with none of its own: a page may add to it
  // (OneTrust's cookie dialog keeps `navigator.sayswho`) or replace a method (a library's stand-in for the clipboard's).
  function platformObject(name, members, Parent) {
    const C = Parent
      ? { [name]: class extends Parent { constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); super(); } } }[name]
      : { [name]: class { constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); } } }[name];
    allowConstruct++;
    let object;
    try { object = new C(); } finally { allowConstruct--; }
    const its = Object.getOwnPropertyDescriptors(members);
    for (const key of Reflect.ownKeys(its)) {
      const { value, get, set } = its[key];
      if (typeof value === 'function') {
        Object.defineProperty(C.prototype, key, { value, writable: true, enumerable: typeof key === 'string', configurable: true });
        continue;
      }
      const read = get || (() => value);
      Object.defineProperty(C.prototype, key, {
        ...Object.getOwnPropertyDescriptor({ get [key]() { if (this !== object) throw new TypeError('Illegal invocation'); return read.call(object); } }, key),
        ...(set ? { set(v) { if (this !== object) throw new TypeError('Illegal invocation'); set.call(object, v); } } : {}),
        enumerable: true, configurable: true,
      });
    }
    Object.defineProperty(C.prototype, Symbol.toStringTag, { value: name, configurable: true });
    Object.defineProperty(G, name, { value: C, writable: true, enumerable: false, configurable: true });
    return object;
  }
  const userActivation = platformObject('UserActivation', {
    get isActive() { return transientActivation(); },
    get hasBeenActive() { return hasBeenActive; },
  });
  // The main document's title, said to the host when it changes (the window's title): at the load, and when a script
  // sets document.title.
  let reportedTitle = null;
  function reportTitle() {
    // The window's title is the top realm's document's: an iframe's realm (a frame's scripts in a realm of their own)
    // says nothing, whatever its document's title (the audit's N4).
    if (realmMain) return;
    const t = titleOf(mainDocument);
    if (t === reportedTitle) return;
    reportedTitle = t;
    hostCall('title', windowTitle(t));
  }
  // The top document's icons, said to the host when they change (Electron's `page-favicon-updated`): the addresses of its
  // `<link rel=icon>`s in the document's order, or its site's /favicon.ico when it names none (HTML's "icon" link type).
  let reportedIcons = null;
  function reportIcons() {
    if (realmMain) return;
    const doc = N.main();
    const icons = [];
    for (const e of N.elements(doc, 1, 'link')) {
      if (icons.length === 16) break;
      const href = N.getAttr(e, 'href');
      if (!isHtml(e, 'link') || !href || !(N.getAttr(e, 'rel') || '').toLowerCase().split(/[\t\n\f\r ]+/).includes('icon')) continue;
      try {
        const url = new URL(href.trim(), documentBaseURL(doc)).href;
        if (/^(https?|data):/.test(url) && url.length <= 262144 && !icons.includes(url)) icons.push(url);
      } catch { /* no address */ }
    }
    if (!icons.length && /^https?:/i.test(currentURL())) icons.push(new URL('/favicon.ico', currentURL()).href);
    const said = JSON.stringify(icons);
    if (said === (reportedIcons || '[]')) return;
    reportedIcons = said;
    hostCall('icons', said);
  }
  // The title as a window's title bar may show it (both hosts set it as given; lilyframe-host's app_window::window_title
  // is the same): control characters as spaces, the bidirectional controls taken out (an override cannot show
  // "photo" U+202E "gpj.exe" as "photoexe.jpg"), spaces collapsed, at most 4096 characters (Chromium's kMaxTitleChars).
  function windowTitle(text) {
    let out = '';
    let space = false;
    let count = 0;
    for (const c of String(text)) {
      let cp = c.codePointAt(0);
      if (titleIgnorable(cp)) continue;
      // A lone surrogate (half of a pair a script cut) is no character: the replacement character stands for it.
      const lone = cp >= 0xD800 && cp <= 0xDFFF;
      if (lone) cp = 0xFFFD;
      if (cp < 0x20 || (cp >= 0x7F && cp <= 0x9F) || c.trim() === '') {
        space = count > 0;
        continue;
      }
      if (space) {
        out += ' ';
        count++;
        space = false;
      }
      out += lone ? String.fromCharCode(0xFFFD) : c;
      if (++count >= 4096) break;
    }
    return out;
  }
  // What a title loses, as lilyframe-host's app_window::title_ignorable: all of Default_Ignorable_Code_Point (the
  // bidirectional controls among them), the other format characters (Cf) and the blank Braille pattern U+2800; the
  // joiners U+200C and U+200D stay (Persian words, emoji sequences).
  function titleIgnorable(cp) {
    if (cp === 0x200C || cp === 0x200D) return false;
    const ranges = [
      // Default_Ignorable_Code_Point (Unicode 15.1, DerivedCoreProperties.txt).
      [0x00AD, 0x00AD], [0x034F, 0x034F], [0x061C, 0x061C], [0x115F, 0x1160], [0x17B4, 0x17B5], [0x180B, 0x180F],
      [0x200B, 0x200F], [0x202A, 0x202E], [0x2060, 0x206F], [0x3164, 0x3164], [0xFE00, 0xFE0F], [0xFEFF, 0xFEFF],
      [0xFFA0, 0xFFA0], [0xFFF0, 0xFFF8], [0x1BCA0, 0x1BCA3], [0x1D173, 0x1D17A], [0xE0000, 0xE0FFF],
      // Format characters (Cf) not in it.
      [0x0600, 0x0605], [0x06DD, 0x06DD], [0x070F, 0x070F], [0x0890, 0x0891], [0x08E2, 0x08E2], [0x110BD, 0x110BD],
      [0x110CD, 0x110CD], [0x13430, 0x1343F], [0xFFF9, 0xFFFB],
      // The blank Braille pattern.
      [0x2800, 0x2800],
    ];
    return ranges.some(([a, b]) => cp >= a && cp <= b);
  }
  // A length of a media query in pixels, as the compiler reads one (cascade.rs media_length, the C# MediaLength): px, em
  // and rem the initial font's 16 px, vw and vh the viewport's, the absolute units; math (calc(), min(), max(), clamp(),
  // parentheses) reduced, 99 levels deep at most as the compiler's (Blink's kMaxExpressionDepth); a percentage, or a bare
  // number but 0, is none. null for none. matchMedia read no calc() (the audit's counter-check of 2026-11-25).
  function mediaLength(text, w, h) {
    const units = { px: 1, em: 16, rem: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, pt: 96 / 72, pc: 16, vw: w / 100, vh: h / 100, q: 96 / 101.6, vmin: Math.min(w, h) / 100, vmax: Math.max(w, h) / 100 };
    for (const u of ['s', 'l', 'd']) { units[u + 'vw'] = units.vw; units[u + 'vh'] = units.vh; }
    const s = String(text).trim().toLowerCase();
    if (s === '0') return 0;
    let i = 0;
    const none = {};
    const fail = () => { throw none; };
    const ws = () => { while (i < s.length && ' \t\n\r\f'.includes(s[i])) i++; };
    // Each value as [amount, whether it is a length].
    const same = (a, b) => { if (a[1] !== b[1]) fail(); };
    function term(depth) {
      ws();
      const f = /^(calc|min|max|clamp)\(/.exec(s.slice(i));
      if (f || s[i] === '(') {
        if (depth + 1 >= 100) fail();
        i += f ? f[0].length : 1;
        const args = [sum(depth + 1)];
        ws();
        while (s[i] === ',') { i++; args.push(sum(depth + 1)); ws(); }
        if (s[i++] !== ')') fail();
        const name = f ? f[1] : 'calc';
        args.forEach((a) => same(a, args[0]));
        const amounts = args.map((a) => a[0]);
        if (name === 'calc') { if (args.length !== 1) fail(); return args[0]; }
        if (name === 'min') return [Math.min(...amounts), args[0][1]];
        if (name === 'max') return [Math.max(...amounts), args[0][1]];
        if (args.length !== 3) fail();
        return [Math.max(amounts[0], Math.min(amounts[1], amounts[2])), args[0][1]];
      }
      const m = /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?/.exec(s.slice(i));
      if (!m) fail();
      i += m[0].length;
      const unit = /^[a-z]+/.exec(s.slice(i));
      if (s[i] === '%') fail();
      if (!unit) return [Number.parseFloat(m[0]), false];
      i += unit[0].length;
      if (!(unit[0] in units)) fail();
      return [Number.parseFloat(m[0]) * units[unit[0]], true];
    }
    function product(depth) {
      let v = term(depth);
      ws();
      while (s[i] === '*' || s[i] === '/') {
        const op = s[i++];
        const b = term(depth);
        if (op === '*') { if (v[1] && b[1]) fail(); v = [v[0] * b[0], v[1] || b[1]]; } else { if (b[1] || b[0] === 0) fail(); v = [v[0] / b[0], v[1]]; }
        ws();
      }
      return v;
    }
    function sum(depth) {
      let v = product(depth);
      ws();
      while (s[i] === '+' || s[i] === '-') {
        const op = s[i++];
        const b = product(depth);
        same(v, b);
        v = [op === '+' ? v[0] + b[0] : v[0] - b[0], v[1]];
        ws();
      }
      return v;
    }
    try {
      const v = sum(0);
      ws();
      return i === s.length && v[1] && Number.isFinite(v[0]) ? v[0] : null;
    } catch (e) {
      if (e === none) return null;
      throw e;
    }
  }
  function evaluateMedia(text) {
    if (text === '' || text === 'all') return true;
    // The queries of the list: split at its commas outside parentheses (min(10px, 2em) is one value).
    const queries = [];
    let depth = 0, from = 0;
    for (let k = 0; k < text.length; k++) {
      if (text[k] === '(') depth++;
      else if (text[k] === ')') depth = Math.max(0, depth - 1);
      else if (text[k] === ',' && depth === 0) { queries.push(text.slice(from, k)); from = k + 1; }
    }
    queries.push(text.slice(from));
    return queries.some((q) => {
      q = q.trim().toLowerCase();
      let negate = false;
      if (q.startsWith('not ')) { negate = true; q = q.slice(4); }
      q = q.replace(/^only /, '');
      // (A run of spaces is tried from its first one only: from the others the same split fails again.)
      const parts = q.split(/(?<!\s)\s+and\s+/);
      // A feature whose length is none: the query matches nothing, `not` or not (Media Queries 4 §3.2).
      let invalid = false;
      const result = parts.every((p) => {
        p = p.trim();
        if (p === 'all' || p === 'screen') return true;
        if (p === 'print' || p === 'speech') return false;
        const m = /^\(\s*([a-z-]+)\s*(?::\s*(.+))?\)$/.exec(p);
        if (!m) return false;
        const [, feature, raw] = m;
        const value = raw && raw.trim();
        const [w, h, dpr] = viewport;
        const px = (v) => { const n = mediaLength(v, w, h); if (n === null) invalid = true; return n === null ? Number.NaN : n; };
        // A <resolution> in dppx: dppx and x as they are, dpi over 96, dpcm over 96 / 2.54 (CSS Values 4 §7.4).
        const dppx = (v) => {
          const r = /^((?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)(dppx|x|dpi|dpcm)$/i.exec(v || '');
          if (!r) { invalid = true; return Number.NaN; }
          const unit = r[2].toLowerCase();
          return +r[1] / (unit === 'dpi' ? 96 : unit === 'dpcm' ? 96 / 2.54 : 1);
        };
        const sameRatio = (a, b) => Math.abs(a - b) < 1e-6;
        switch (feature) {
          case 'min-width': return w >= px(value);
          case 'max-width': return w <= px(value);
          case 'width': return value === undefined ? w > 0 : w === px(value);
          case 'min-height': return h >= px(value);
          case 'max-height': return h <= px(value);
          case 'height': return value === undefined ? h > 0 : h === px(value);
          case 'orientation': return value === (h >= w ? 'portrait' : 'landscape');
          case 'prefers-color-scheme': return value === colorScheme;
          case 'prefers-reduced-motion': return value === undefined ? reducedMotion : value === (reducedMotion ? 'reduce' : 'no-preference');
          case 'prefers-contrast': return value === 'no-preference';
          case 'prefers-reduced-transparency': return value === 'no-preference';
          case 'forced-colors': return value === undefined ? forcedColors : value === (forcedColors ? 'active' : 'none');
          case 'hover': case 'any-hover': return touchPointer ? value === 'none' : value === undefined || value === 'hover';
          case 'pointer': case 'any-pointer': return value === undefined || value === (touchPointer ? 'coarse' : 'fine');
          // (VS Code follows its devicePixelRatio by `(resolution: <ratio>dppx)`'s change event.)
          case 'resolution': return value === undefined ? dpr > 0 : sameRatio(dpr, dppx(value));
          case 'min-resolution': return dpr >= dppx(value);
          case 'max-resolution': return dpr <= dppx(value);
          case '-webkit-device-pixel-ratio': case 'device-pixel-ratio': return value === undefined ? dpr > 0 : sameRatio(dpr, Number.parseFloat(value));
          case '-webkit-min-device-pixel-ratio': case 'min-device-pixel-ratio': return dpr >= Number.parseFloat(value);
          case '-webkit-max-device-pixel-ratio': case 'max-device-pixel-ratio': return dpr <= Number.parseFloat(value);
          case 'display-mode': return value === displayMode;
          case 'color': return true;
          case 'scripting': return value === undefined || value === 'enabled';
        }
        return false;
      });
      if (invalid) return false;
      return negate ? !result : result;
    });
  }
  function mediaChanged() {
    for (const ref of mediaLists) {
      const m = ref.deref();
      if (!m) { mediaLists.delete(ref); continue; }
      const now = evaluateMedia(m._media);
      if (now !== m._last) {
        m._last = now;
        fireEvent(m, new MediaQueryListEvent('change', { media: m._media, matches: now }));
      }
    }
  }
  const MediaQueryListEvent = G.MediaQueryListEvent;
  function getComputedStyle(element, pseudo) {
    const id = idOf(element);
    if (id === undefined || N.kind(id) !== 1) throw new TypeError("Failed to execute 'getComputedStyle': parameter 1 is not of type 'Element'.");
    // (A second argument that does not start with a colon is ignored: the element's own, CSSOM §7.2. What is between its
    // parentheses is a name of the page's: `::view-transition-old(Hero)`.)
    pseudo = pseudo === undefined || pseudo === null ? '' : String(pseudo).trim();
    return computedStyle(id, pseudo[0] === ':' ? pseudo.replace(/^::?/, '').replace(/^[^(]*/, (name) => name.toLowerCase()) || ':' : '');
  }
  const CSS = {
    escape(value) {
      const s = String(value);
      let out = '';
      for (let i = 0; i < s.length; i++) {
        const c = s.charCodeAt(i);
        if (c === 0) { out += '�'; continue; }
        if ((c >= 1 && c <= 0x1f) || c === 0x7f || (i === 0 && c >= 0x30 && c <= 0x39) || (i === 1 && c >= 0x30 && c <= 0x39 && s.charCodeAt(0) === 0x2d)) { out += '\\' + c.toString(16) + ' '; continue; }
        if (i === 0 && c === 0x2d && s.length === 1) { out += '\\' + s[i]; continue; }
        if (c >= 0x80 || c === 0x2d || c === 0x5f || (c >= 0x30 && c <= 0x39) || (c >= 0x41 && c <= 0x5a) || (c >= 0x61 && c <= 0x7a)) { out += s[i]; continue; }
        out += '\\' + s[i];
      }
      return out;
    },
    // The host's answer (css.supports): the compiler's, which answers the page's `@supports`, so a script and a style
    // sheet asking the same hear the same; a condition, or one value of one property (CSS.supports(property, value),
    // with two arguments whatever the second is). The bridge alone knew property names, not values: `top: anchor(top)`
    // was true, and a page then counted on the anchor positioning the engine has not. A host that does not answer:
    // the property's name alone, as before.
    supports(property, value) {
      const pair = arguments.length >= 2;
      const asked = hostJson('css.supports', pair ? hostStringify({ property: hostText(property), value: hostText(value) }) : hostStringify(hostText(property)));
      if (typeof asked === 'boolean') return asked;
      if (!pair) {
        const m = /^\(?\s*([a-z-]+)\s*:\s*(.+?)\s*\)?$/i.exec(String(property));
        return !!m && (CSS_DRAWN.has(m[1].toLowerCase()) || m[1].startsWith('--'));
      }
      return CSS_DRAWN.has(String(property).toLowerCase()) || String(property).startsWith('--');
    },
    registerProperty() {},
  };
  // Style sheets: a style element's sheet edits its text (the host sees the rules); constructed ones are kept.
  class CSSRule {
    constructor() { throw new TypeError('Illegal constructor'); }
  }
  constants(CSSRule, { STYLE_RULE: 1, CHARSET_RULE: 2, IMPORT_RULE: 3, MEDIA_RULE: 4, FONT_FACE_RULE: 5, PAGE_RULE: 6, KEYFRAMES_RULE: 7,
    KEYFRAME_RULE: 8, NAMESPACE_RULE: 10, COUNTER_STYLE_RULE: 11, SUPPORTS_RULE: 12, FONT_FEATURE_VALUES_RULE: 14 });
  function splitRules(text) {
    const rules = [];
    let depth = 0, start = 0, quote = '';
    for (let i = 0; i < text.length; i++) {
      const c = text[i];
      if (quote) { if (c === '\\') i++; else if (c === quote) quote = ''; continue; }
      if (c === '"' || c === "'") quote = c;
      else if (c === '/' && text[i + 1] === '*') { const e = text.indexOf('*/', i + 2); i = e < 0 ? text.length : e + 1; }
      else if (c === '{') depth++;
      else if (c === '}') { depth--; if (depth === 0) { rules.push(text.slice(start, i + 1).trim()); start = i + 1; } }
      else if (c === ';' && depth === 0) { rules.push(text.slice(start, i + 1).trim()); start = i + 1; }
    }
    return rules.filter(Boolean).map((r) => r.replace(/^\/\*[\s\S]*?\*\/\s*/, ''));
  }
  // CSSOM's rule classes (CSSOM 1 §6.4, CSS Conditional 3, CSS Cascade 5...): a rule is of its own class, which scripts
  // ask for (`rule instanceof CSSStyleRule`, `CSSMediaRule.prototype`); before, CSSRule alone was there and the others'
  // names threw. A rule is read from its text as it is asked: a snapshot, as before.
  const ruleState = new WeakMap(); // rule -> { text, prelude, body, sheet, parent, style, rules }
  const ruleBody = (rule) => ruleState.get(rule).body ?? '';
  const rulePrelude = (rule) => ruleState.get(rule).prelude;
  const ruleStyle = (rule) => { const s = ruleState.get(rule); return s.style ??= makeDeclaration({ element: 0, text: null, decls: parseDeclarations(s.body ?? '') }); };
  const unquoteCss = (text) => text.replace(/^(['"])([\s\S]*)\1$/, '$2');
  const ruleClass = (name, base, members) => {
    const cls = { [name]: class extends base {} }[name];
    const own = Object.getOwnPropertyDescriptors(members || {});
    for (const key of Object.keys(own)) own[key].enumerable = true;
    Object.defineProperties(cls.prototype, own);
    Object.defineProperty(cls.prototype, Symbol.toStringTag, { value: name, configurable: true });
    return cls;
  };
  Object.defineProperties(CSSRule.prototype, {
    cssText: { get() { return ruleState.get(this).text; }, set() {}, enumerable: true, configurable: true },
    type: { get() { return RULE_TYPES.get(ruleState.get(this).name) || 0; }, enumerable: true, configurable: true },
    parentRule: { get() { return ruleState.get(this).parent; }, enumerable: true, configurable: true },
    parentStyleSheet: { get() { return ruleState.get(this).sheet; }, enumerable: true, configurable: true },
    [Symbol.toStringTag]: { value: 'CSSRule', configurable: true },
  });
  const RULE_TYPES = new Map([['', 1], ['charset', 2], ['import', 3], ['media', 4], ['font-face', 5], ['page', 6], ['keyframes', 7], ['-webkit-keyframes', 7],
    [':keyframe', 8], ['namespace', 10], ['counter-style', 11], ['supports', 12], ['font-feature-values', 14]]);
  class CSSRuleList {
    constructor() { throw new TypeError('Illegal constructor'); }
    item(index) { return this[Number(index) >>> 0] ?? null; }
  }
  Object.defineProperties(CSSRuleList.prototype, {
    [Symbol.iterator]: { value: Array.prototype.values, writable: true, configurable: true },
    [Symbol.toStringTag]: { value: 'CSSRuleList', configurable: true },
  });
  // (Each rule made as it is asked for: a library that inserts a rule at `cssRules.length` reads no other.)
  function ruleList(texts, sheet, parent = null, name) {
    const list = Object.create(CSSRuleList.prototype, { length: { value: texts.length } });
    texts.forEach((text, i) => {
      let rule = null;
      Object.defineProperty(list, i, { get() { return rule ??= makeRule(text, sheet, parent, name); }, enumerable: true, configurable: true });
    });
    return list;
  }
  const mediaListOf = (text) => {
    const queries = text.split(',').map((q) => q.trim()).filter(Boolean);
    return { mediaText: text, length: queries.length, item: (i) => queries[i] ?? null, toString: () => text };
  };
  const CSSGroupingRule = ruleClass('CSSGroupingRule', CSSRule, {
    get cssRules() { const s = ruleState.get(this); return s.rules ??= ruleList(splitRules(s.body ?? ''), s.sheet, this); },
  });
  const CSSConditionRule = ruleClass('CSSConditionRule', CSSGroupingRule, { get conditionText() { return rulePrelude(this); } });
  const CSSStyleRule = ruleClass('CSSStyleRule', CSSGroupingRule, {
    get selectorText() { return rulePrelude(this); },
    get style() { return ruleStyle(this); },
    get cssText() {
      const body = ruleBody(this);
      if (body.includes('{')) return ruleState.get(this).text;
      const said = ruleStyle(this).cssText;
      return `${rulePrelude(this)} { ${said}${said && ' '}}`;
    },
    // (Nested rules: what the body holds in braces of its own, after the last declaration before it.)
    get cssRules() {
      const s = ruleState.get(this);
      return s.rules ??= ruleList((s.body ?? '').includes('{') ? splitRules(s.body).filter((r) => r.endsWith('}')) : [], s.sheet, this);
    },
  });
  const CSSMediaRule = ruleClass('CSSMediaRule', CSSConditionRule, { get media() { return mediaListOf(rulePrelude(this)); } });
  const CSSSupportsRule = ruleClass('CSSSupportsRule', CSSConditionRule);
  const CSSContainerRule = ruleClass('CSSContainerRule', CSSConditionRule, {
    get containerName() { return /^(?!not\b)[-\w]+(?=\s|$)/i.exec(rulePrelude(this))?.[0] ?? ''; },
    get containerQuery() { return rulePrelude(this).slice(this.containerName.length).trim(); },
  });
  const CSSLayerBlockRule = ruleClass('CSSLayerBlockRule', CSSGroupingRule, { get name() { return rulePrelude(this); } });
  const CSSLayerStatementRule = ruleClass('CSSLayerStatementRule', CSSRule, { get nameList() { return Object.freeze(rulePrelude(this).split(',').map((n) => n.trim())); } });
  const CSSScopeRule = ruleClass('CSSScopeRule', CSSGroupingRule, {
    get start() { return /^\(([^)]*)\)/.exec(rulePrelude(this))?.[1].trim() ?? null; },
    get end() { return /\bto\s*\(([^)]*)\)\s*$/i.exec(rulePrelude(this))?.[1].trim() ?? null; },
  });
  const CSSStartingStyleRule = ruleClass('CSSStartingStyleRule', CSSGroupingRule);
  const CSSKeyframeRule = ruleClass('CSSKeyframeRule', CSSRule, { get keyText() { return rulePrelude(this); }, get style() { return ruleStyle(this); } });
  const CSSKeyframesRule = ruleClass('CSSKeyframesRule', CSSRule, {
    get name() { return unquoteCss(rulePrelude(this)); },
    get cssRules() { const s = ruleState.get(this); return s.rules ??= ruleList(splitRules(s.body ?? ''), s.sheet, this, ':keyframe'); },
    get length() { return this.cssRules.length; },
    findRule(select) {
      const key = (t) => String(t).split(',').map((k) => k.trim().toLowerCase().replace(/^from$/, '0%').replace(/^to$/, '100%')).join();
      return [...this.cssRules].reverse().find((r) => key(r.keyText) === key(select)) ?? null;
    },
  });
  const CSSFontFaceRule = ruleClass('CSSFontFaceRule', CSSRule, { get style() { return ruleStyle(this); } });
  const CSSPageRule = ruleClass('CSSPageRule', CSSGroupingRule, { get selectorText() { return rulePrelude(this); }, get style() { return ruleStyle(this); } });
  const importParts = (rule) => /^(?:url\(\s*("[^"]*"|'[^']*'|[^)]*?)\s*\)|("[^"]*"|'[^']*'))\s*([\s\S]*)$/i.exec(rulePrelude(rule)) || ['', '', '', ''];
  const CSSImportRule = ruleClass('CSSImportRule', CSSRule, {
    get href() { const m = importParts(this); return unquoteCss(m[1] || m[2] || ''); },
    get media() { return mediaListOf(importParts(this)[3].replace(/^layer(?:\([^)]*\))?\s*/i, '').replace(/^supports\((?:[^()]|\([^)]*\))*\)\s*/i, '')); },
    get layerName() { const m = /^layer(?:\(([^)]*)\))?(?=\s|$)/i.exec(importParts(this)[3]); return m ? (m[1] || '').trim() : null; },
    get supportsText() { return /\bsupports\(((?:[^()]|\([^)]*\))*)\)/i.exec(importParts(this)[3])?.[1].trim() ?? null; },
    get styleSheet() { return null; },
  });
  const CSSNamespaceRule = ruleClass('CSSNamespaceRule', CSSRule, {
    get prefix() { return /^([-\w]+)\s+(?:url\(|['"])/i.exec(rulePrelude(this))?.[1] ?? ''; },
    get namespaceURI() { const m = /(?:url\(\s*("[^"]*"|'[^']*'|[^)]*?)\s*\)|("[^"]*"|'[^']*'))\s*$/i.exec(rulePrelude(this)); return m ? unquoteCss(m[1] || m[2]) : ''; },
  });
  const CSSCounterStyleRule = ruleClass('CSSCounterStyleRule', CSSRule, { get name() { return rulePrelude(this); } });
  const CSSPropertyRule = ruleClass('CSSPropertyRule', CSSRule, {
    get name() { return rulePrelude(this); },
    get syntax() { return unquoteCss(ruleStyle(this).getPropertyValue('syntax') || propertyDescriptor(this, 'syntax') || ''); },
    get inherits() { return propertyDescriptor(this, 'inherits') === 'true'; },
    get initialValue() { return propertyDescriptor(this, 'initial-value'); },
  });
  // (An @property's descriptors are no properties: a declaration block may not keep them.)
  function propertyDescriptor(rule, name) {
    for (const part of splitRules(ruleBody(rule) + ';')) {
      const m = /^([-\w]+)\s*:\s*([\s\S]*?)\s*;?$/.exec(part);
      if (m && m[1].toLowerCase() === name) return m[2];
    }
    return null;
  }
  const RULE_CLASSES = { '': CSSStyleRule, ':keyframe': CSSKeyframeRule, media: CSSMediaRule, supports: CSSSupportsRule, container: CSSContainerRule,
    layer: CSSLayerBlockRule, scope: CSSScopeRule, 'starting-style': CSSStartingStyleRule, keyframes: CSSKeyframesRule, '-webkit-keyframes': CSSKeyframesRule,
    'font-face': CSSFontFaceRule, page: CSSPageRule, import: CSSImportRule, namespace: CSSNamespaceRule, 'counter-style': CSSCounterStyleRule, property: CSSPropertyRule };
  const RULE_INTERFACES = { CSSRuleList, CSSGroupingRule, CSSConditionRule, CSSStyleRule, CSSMediaRule, CSSSupportsRule, CSSContainerRule, CSSLayerBlockRule,
    CSSLayerStatementRule, CSSScopeRule, CSSStartingStyleRule, CSSKeyframeRule, CSSKeyframesRule, CSSFontFaceRule, CSSPageRule, CSSImportRule, CSSNamespaceRule,
    CSSCounterStyleRule, CSSPropertyRule };
  function makeRule(text, sheet = null, parent = null, name = undefined) {
    const at = name === undefined ? /^@([-a-z]+)\s*/i.exec(text) : null;
    name ??= at ? at[1].toLowerCase() : '';
    const brace = text.indexOf('{');
    const statement = brace < 0;
    const cls = name === 'layer' && statement ? CSSLayerStatementRule : Object.hasOwn(RULE_CLASSES, name) ? RULE_CLASSES[name] : CSSRule;
    const rule = Object.create(cls.prototype);
    ruleState.set(rule, {
      text, name, sheet, parent, style: null, rules: null,
      prelude: (statement ? text.replace(/;$/, '') : text.slice(0, brace)).slice(at ? at[0].length : 0).trim(),
      body: statement ? null : text.slice(brace + 1, text.endsWith('}') ? -1 : undefined),
    });
    return rule;
  }
  const sheetState = new WeakMap();
  class StyleSheet {
    constructor() { throw new TypeError('Illegal constructor'); }
  }
  class CSSStyleSheet extends StyleSheet {
    constructor(options = {}) {
      const self = Object.create(new.target.prototype);
      sheetState.set(self, { element: 0, rules: [], made: [], media: options.media ? String(options.media) : '', disabled: !!options.disabled, constructed: true });
      return self;
    }
    get cssRules() { sheetRules(this); return sheetState.get(this).list ??= sheetRuleList(this); }
    get rules() { return this.cssRules; }
    get ownerNode() { return wrap(sheetState.get(this).element || 0); }
    get ownerRule() { return null; }
    get href() {
      const e = sheetState.get(this).element, href = e && isHtml(e, 'link') ? N.getAttr(e, 'href') : null;
      if (href === null) return null;
      try { return new URL(href, documentBaseURL(mainDocument)).href; } catch { return null; }
    }
    get title() { const e = sheetState.get(this).element; return (e && N.getAttr(e, 'title')) || null; }
    get type() { return 'text/css'; }
    get media() { const s = sheetState.get(this), m = s.element ? N.getAttr(s.element, 'media') || '' : s.media; return { mediaText: m, length: m ? 1 : 0, item: (i) => (i === 0 && m ? m : null), toString: () => m }; }
    get disabled() { return sheetState.get(this).disabled; }
    set disabled(v) { const s = sheetState.get(this); s.disabled = !!v; tellSheet(s); }
    get parentStyleSheet() { return null; }
    insertRule(rule, index = 0) {
      const rules = sheetRules(this);
      index = Number(index) >>> 0;
      if (index > rules.length) throw fail('IndexSizeError', 'The index is out of range.');
      const parsed = splitRules(String(rule));
      if (parsed.length !== 1) throw fail('SyntaxError', `'${rule}' is not a valid rule.`);
      const s = sheetState.get(this);
      const last = index === rules.length;
      s.made.length = rules.length;
      s.made.splice(index, 0, undefined);
      rules.splice(index, 0, parsed[0]);
      // (A rule at the end, as libraries insert theirs, one at each step of an animation: the text before it is as it was.)
      writeSheet(this, rules, s.element && last && s.joined && s.text ? `${s.text}\n${parsed[0]}` : undefined);
      return index;
    }
    deleteRule(index) {
      const rules = sheetRules(this);
      index = Number(index) >>> 0;
      if (index >= rules.length) throw fail('IndexSizeError', 'The index is out of range.');
      sheetState.get(this).made.splice(index, 1);
      rules.splice(index, 1);
      writeSheet(this, rules);
    }
    addRule(selector = 'undefined', style = 'undefined', index) { this.insertRule(`${selector} { ${style} }`, index === undefined ? sheetRules(this).length : index); return -1; }
    removeRule(index = 0) { this.deleteRule(index); }
    replace(text) { try { this.replaceSync(text); return Promise.resolve(this); } catch (e) { return Promise.reject(e); } }
    replaceSync(text) {
      const s = sheetState.get(this);
      if (!s.constructed) throw fail('NotAllowedError', 'Only constructed style sheets can be replaced.');
      s.made = [];
      writeSheet(this, splitRules(String(text)).filter((r) => !/^@import/i.test(r)));
    }
  }
  // The texts of a sheet's rules: a style element's as last read, while its text is the same (a library's `<style>` of a
  // thousand rules was split again at each `insertRule` and each `cssRules.length`).
  function sheetRules(sheet) {
    const s = sheetState.get(sheet);
    if (s.element) {
      const text = N.string(s.element, 4);
      if (text !== s.text) { s.text = text; s.rules = splitRules(text); s.made = []; s.joined = false; }
    }
    return s.rules;
  }
  function writeSheet(sheet, rules, text = undefined) {
    const s = sheetState.get(sheet);
    s.rules = rules;
    if (s.element) { s.text = text ?? rules.join('\n'); s.joined = true; wrap(s.element).textContent = s.text; }
    else tellSheet(s);
  }
  // A sheet's `cssRules`: one list, live (CSSOM §6.2), each rule made when first asked for. (Asking for it reads the
  // element's text; the list itself does not, at each step of a script's loop over a thousand rules.)
  function sheetRuleList(sheet) {
    const s = sheetState.get(sheet);
    const place = (k) => (typeof k === 'string' && /^(?:0|[1-9]\d*)$/.test(k) && Number(k) < s.rules.length ? Number(k) : -1);
    const ruleAt = (i) => (s.made[i] ??= makeRule(s.rules[i], sheet));
    return new Proxy(Object.create(CSSRuleList.prototype), {
      get(t, k, list) { const i = place(k); return k === 'length' ? s.rules.length : i < 0 ? Reflect.get(t, k, list) : ruleAt(i); },
      has: (t, k) => k === 'length' || place(k) >= 0 || Reflect.has(t, k),
      ownKeys: (t) => [...Object.keys(s.rules), ...Reflect.ownKeys(t)],
      getOwnPropertyDescriptor(t, k) {
        const i = place(k);
        return i < 0 ? Reflect.getOwnPropertyDescriptor(t, k) : { value: ruleAt(i), writable: false, enumerable: true, configurable: true };
      },
      set: () => true,
    });
  }
  const elementSheets = new WeakMap(); // style or link element's wrapper -> its sheet (holding the wrapper: `pins`)
  sheetOf = (id) => {
    if (!isConnected(id)) return null;
    return perNode(elementSheets, id, () => {
      const sheet = Object.create(CSSStyleSheet.prototype);
      sheetState.set(sheet, { element: id, rules: [], made: [], text: '', joined: true, media: N.getAttr(id, 'media') || '', disabled: false, constructed: false });
      return sheet;
    });
  };
  function styleSheetsOf(doc) {
    const sheets = () => N.elements(doc, 0, '').filter((e) => isHtml(e, 'style') || (isHtml(e, 'link') && /(^|\s)stylesheet(\s|$)/i.test(N.getAttr(e, 'rel') || ''))).map((e) => sheetOf(e)).filter(Boolean);
    return new Proxy({ get length() { return sheets().length; }, item(i) { return sheets()[i] ?? null; }, [Symbol.iterator]() { return sheets()[Symbol.iterator](); } }, {
      get(t, k) { if (typeof k === 'string' && /^\d+$/.test(k)) return sheets()[+k]; return t[k]; },
    });
  }
  // Adopted style sheets (CSSOM §6.2.4): the host is told each tree's list by the sheets' numbers, and the text of each
  // sheet once, then as it changes.
  let sheetCount = 0;
  function tellSheet(s) {
    if (!s.number) return;
    const text = s.disabled ? '' : s.rules.join('\n');
    N.sheetText(s.number, text && s.media ? `@media ${s.media} {${text}}` : text);
  }
  function sheetNumber(sheet) {
    const s = sheetState.get(sheet);
    if (!s.number) { s.number = ++sheetCount; tellSheet(s); }
    return s.number;
  }
  function adoptable(sheet) {
    const s = sheetState.get(sheet);
    if (!s) throw new TypeError("Failed to convert value to 'CSSStyleSheet'.");
    if (!s.constructed) throw fail('NotAllowedError', "Can't adopt non-constructed stylesheets.");
    return sheet;
  }
  const adoptedTells = new Map(); // the main document -> its list told again
  const isPlace = (k) => typeof k === 'string' && /^(0|[1-9]\d*)$/.test(k);
  function adoptedList(root, sheets) {
    // (Last, the faces its scripts gave it: 0899-fonts.js.)
    const tell = () => N.adoptSheets(root, ...sheets.filter((s) => sheetState.has(s)).map(sheetNumber), ...fontSheetNumbers(root));
    if (root === N.main()) adoptedTells.set(root, tell);
    const list = new Proxy(sheets, {
      set(t, k, v) { t[k] = isPlace(k) ? adoptable(v) : v; tell(); return true; },
      defineProperty(t, k, d) { if (isPlace(k) && 'value' in d) adoptable(d.value); const done = Reflect.defineProperty(t, k, d); tell(); return done; },
      deleteProperty(t, k) { const done = delete t[k]; tell(); return done; },
    });
    tell();
    return list;
  }
  adoptedSheetsOf = (root, tree) => (tree.adopted ??= adoptedList(root, []));
  adoptSheets = (root, tree, list) => {
    const sheets = Array.from(list, adoptable);
    tree.adopted = adoptedList(root, sheets);
  };

  // ---- console (the host's), and the rest of the window. ----
  //
  // The console as V8's (v8/src/inspector/v8-console.cc), with the text V8ConsoleMessage::createForConsoleAPI makes for
  // Blink to give the console's client (Chromium's log, Electron's 'console-message'): each argument as
  // V8ValueStringBuilder writes it (consoleText, 01-core.js), joined with a space; nothing without arguments, or the
  // method's own text ("console.trace", "console.group"...); no %-formats (DevTools' frontend reads them, V8 does not)
  // and no group indentation (the frontend's too); each call at the level V8 gives its type. Nothing the page passes is
  // asked anything (no getter, toString, trap or `stack`), as nothing is in Chromium without DevTools attached.
  // LFJS_CONSOLE_DETAIL (set, and not "0") keeps the developer's text this console printed before: errors' stacks,
  // objects as JSON, elements' HTML, %-formats, group indentation, which read what the page passes.

  function formatValue(a, depth = 0) {
    if (typeof a === 'string') return depth ? JSON.stringify(a) : a;
    if (a instanceof Error) return a.stack ? `${a.name}: ${a.message}\n${a.stack}` : String(a);
    if (idOf(a) !== undefined) {
      const id = idOf(a);
      return N.kind(id) === 1 ? N.string(id, 6).slice(0, 200) : N.kind(id) === 9 ? '#document' : JSON.stringify(N.string(id, 4) ?? '');
    }
    if (typeof a === 'function') return `[Function ${a.name || '(anonymous)'}]`;
    if (typeof a === 'symbol' || typeof a === 'bigint') return a.toString() + (typeof a === 'bigint' ? 'n' : '');
    if (a === undefined) return 'undefined';
    if (a instanceof Map) return `Map(${a.size}) {${[...a].map(([k, v]) => formatValue(k, 1) + ' => ' + formatValue(v, 1)).join(', ')}}`;
    if (a instanceof Set) return `Set(${a.size}) {${[...a].map((v) => formatValue(v, 1)).join(', ')}}`;
    try {
      const seen = new WeakSet();
      return JSON.stringify(a, (k, v) => {
        if (typeof v === 'object' && v !== null) { if (seen.has(v)) return '[Circular]'; seen.add(v); }
        if (typeof v === 'function') return `[Function ${v.name || '(anonymous)'}]`;
        if (typeof v === 'bigint') return v.toString() + 'n';
        if (v === undefined) return 'undefined';
        return v;
      }) ?? String(a);
    } catch {
      return String(a);
    }
  }
  function formatArgs(args) {
    if (typeof args[0] === 'string' && /%[sdifoOc%]/.test(args[0])) {
      let i = 1;
      const head = args[0].replace(/%([sdifoOc%])/g, (m, c) => {
        if (c === '%') return '%';
        if (i >= args.length) return m;
        const v = args[i++];
        switch (c) {
          case 's': return typeof v === 'string' ? v : formatValue(v);
          case 'd': case 'i': return String(Number.parseInt(v, 10));
          case 'f': return String(Number.parseFloat(v));
          case 'c': return '';
        }
        return formatValue(v, 1);
      });
      return [head, ...args.slice(i).map((a) => formatValue(a))].join(' ');
    }
    return args.map((a) => formatValue(a)).join(' ');
  }
  const consoleObject = {};
  const counts = new Map();
  const timersByLabel = new Map();
  let groupDepth = 0;
  const log = (level) => (...args) => hostCall('console', [level, '  '.repeat(groupDepth) + formatArgs(args)]);
  if (consoleDetail) for (const level of ['log', 'info', 'warn', 'error', 'debug']) consoleObject[level] = log(level);
  if (consoleDetail) Object.assign(consoleObject, {
    trace: (...args) => hostCall('console', ['debug', formatArgs(args) + '\n' + (new Error().stack || '')]),
    assert: (ok, ...args) => { if (!ok) consoleObject.error('Assertion failed:', ...args); },
    table: (data) => consoleObject.log(data),
    dir: (v) => consoleObject.log(v),
    dirxml: (v) => consoleObject.log(v),
    group: (...args) => { if (args.length) consoleObject.log(...args); groupDepth++; },
    groupCollapsed: (...args) => { if (args.length) consoleObject.log(...args); groupDepth++; },
    groupEnd: () => { if (groupDepth > 0) groupDepth--; },
    count: (label = 'default') => { const n = (counts.get(label) || 0) + 1; counts.set(label, n); consoleObject.info(`${label}: ${n}`); },
    countReset: (label = 'default') => counts.delete(label),
    time: (label = 'default') => timersByLabel.set(label, liveNow()),
    timeLog: (label = 'default', ...args) => consoleObject.info(`${label}: ${liveNow() - (timersByLabel.get(label) ?? liveNow())} ms`, ...args),
    timeEnd: (label = 'default') => { consoleObject.info(`${label}: ${liveNow() - (timersByLabel.get(label) ?? liveNow())} ms`); timersByLabel.delete(label); },
    clear: () => {},
    profile: () => {}, profileEnd: () => {}, timeStamp: () => {},
  });
  else {
    const apply = Reflect.apply, mapGet = Map.prototype.get, mapSet = Map.prototype.set, mapHas = Map.prototype.has, mapDelete = Map.prototype.delete;
    // One message to the console's client: `args` from `from` on, each as V8 writes it, joined with a space.
    const report = (level, args, from) => {
      let text = '';
      for (let i = from; i < args.length; i++) text += (i > from ? ' ' : '') + consoleText(args[i]);
      hostCall('console', '[' + hostString(level) + ',' + hostString(text) + ']');
    };
    const say = (level, text) => hostCall('console', '[' + hostString(level) + ',' + hostString(text) + ']');
    // A label (count, time...): V8's firstArgToString, a string as it is, undefined as "default", anything else through
    // ToString (WebIDL's DOMString, which Chromium converts too: a throwing toString throws from the call).
    const labelOf = (args) => (args.length < 1 || args[0] === undefined ? 'default' : typeof args[0] === 'string' ? args[0] : `${args[0]}`);
    // The level V8 gives each type (createForConsoleAPI: debug, count and timeEnd are debug; error and assert, error;
    // warn, warning; log, log; the others, info).
    Object.assign(consoleObject, {
      debug(...args) { if (args.length) report('debug', args, 0); },
      error(...args) { if (args.length) report('error', args, 0); },
      info(...args) { if (args.length) report('info', args, 0); },
      log(...args) { if (args.length) report('log', args, 0); },
      warn(...args) { if (args.length) report('warn', args, 0); },
      dir(...args) { if (args.length) report('info', args, 0); },
      dirxml(...args) { if (args.length) report('info', args, 0); },
      table(...args) { if (args.length) report('info', args, 0); },
      trace(...args) { if (args.length) report('info', args, 0); else say('info', 'console.trace'); },
      group(...args) { if (args.length) report('info', args, 0); else say('info', 'console.group'); },
      groupCollapsed(...args) { if (args.length) report('info', args, 0); else say('info', 'console.groupCollapsed'); },
      groupEnd(...args) { if (args.length) report('info', args, 0); else say('info', 'console.groupEnd'); },
      clear() {},
      assert(...args) {
        if (args.length > 0 && args[0]) return;
        if (args.length < 2) say('error', 'console.assert');
        else report('error', args, 1);
      },
      count(...args) {
        const label = labelOf(args);
        const n = (apply(mapGet, counts, [label]) || 0) + 1;
        apply(mapSet, counts, [label, n]);
        say('debug', label + ': ' + n);
      },
      countReset(...args) {
        const label = labelOf(args);
        if (apply(mapHas, counts, [label])) apply(mapSet, counts, [label, 0]);
        else say('warn', "Count for '" + label + "' does not exist");
      },
      time(...args) {
        const label = labelOf(args);
        if (apply(mapHas, timersByLabel, [label])) say('warn', "Timer '" + label + "' already exists");
        else apply(mapSet, timersByLabel, [label, liveNow()]);
      },
      timeLog(...args) {
        const label = labelOf(args);
        if (!apply(mapHas, timersByLabel, [label])) { say('warn', "Timer '" + label + "' does not exist"); return; }
        let text = label + ': ' + (liveNow() - apply(mapGet, timersByLabel, [label])) + ' ms';
        for (let i = 1; i < args.length; i++) text += ' ' + consoleText(args[i]);
        say('log', text);
      },
      timeEnd(...args) {
        const label = labelOf(args);
        if (!apply(mapHas, timersByLabel, [label])) { say('warn', "Timer '" + label + "' does not exist"); return; }
        const elapsed = liveNow() - apply(mapGet, timersByLabel, [label]);
        apply(mapDelete, timersByLabel, [label]);
        say('debug', label + ': ' + elapsed + ' ms');
      },
      profile() {}, profileEnd() {}, timeStamp() {},
    });
  }

  const performanceEntries = [];
  // When the document was read, its scripts told of it and it loaded (epoch milliseconds; 0: not yet).
  const pageTiming = { domInteractive: 0, domContentLoadedEventStart: 0, domContentLoadedEventEnd: 0, domComplete: 0, loadEventStart: 0, loadEventEnd: 0 };
  function timePage(...moments) {
    const now = Math.round(timeOrigin + liveNow());
    for (const moment of moments) pageTiming[moment] = now;
  }
  // The navigation that brought the page (performance.getEntriesByType('navigation')[0], which pages read without
  // asking whether it is there). What the host alone knows (the network's moments) is the navigation's start.
  function navigationEntry() {
    const since = (moment) => pageTiming[moment] ? pageTiming[moment] - timeOrigin : 0;
    const entry = {
      name: currentURL(), entryType: 'navigation', startTime: 0, duration: since('loadEventEnd'), initiatorType: 'navigation', nextHopProtocol: '',
      workerStart: 0, redirectStart: 0, redirectEnd: 0, fetchStart: 0, domainLookupStart: 0, domainLookupEnd: 0, connectStart: 0, secureConnectionStart: 0,
      connectEnd: 0, requestStart: 0, responseStart: 0, responseEnd: 0, transferSize: 0, encodedBodySize: 0, decodedBodySize: 0, serverTiming: [],
      unloadEventStart: 0, unloadEventEnd: 0, responseStatus: pageStatus,
    };
    for (const moment of Object.keys(pageTiming)) entry[moment] = since(moment);
    return Object.assign(entry, { type: 'navigate', redirectCount: 0, activationStart: 0, toJSON() { const { toJSON, ...kept } = this; return kept; } });
  }
  const performanceTiming = platformObject('PerformanceTiming', Object.assign(
    Object.defineProperties({}, Object.fromEntries(['navigationStart', 'redirectStart', 'redirectEnd', 'unloadEventStart', 'unloadEventEnd', 'fetchStart', 'domainLookupStart', 'domainLookupEnd',
      'connectStart', 'connectEnd', 'secureConnectionStart', 'requestStart', 'responseStart', 'responseEnd', 'domLoading', ...Object.keys(pageTiming)].map((moment) => [moment, {
      get: () => moment in pageTiming ? pageTiming[moment] : /^(redirect|unload|secure)/.test(moment) ? 0 : timeOrigin, enumerable: true, configurable: true,
    }]))),
    { toJSON() { const out = {}; for (const k in performanceTiming) if (typeof performanceTiming[k] === 'number') out[k] = performanceTiming[k]; return out; } },
  ));
  const performanceNavigation = platformObject('PerformanceNavigation', { type: 0, redirectCount: 0, toJSON: () => ({ type: 0, redirectCount: 0 }) });
  const performanceObject = platformObject('Performance', {
    // The page's time starts a millisecond after its origin (a browser's first script never sees 0).
    now: () => pageNow(),
    get timeOrigin() { return timeOrigin; },
    mark: (name, options = {}) => { const e = { name: String(name), entryType: 'mark', startTime: options.startTime ?? liveNow(), duration: 0, detail: options.detail ?? null }; performanceEntries.push(e); return e; },
    measure: (name, start, end) => {
      const at = (x, d) => (typeof x === 'string' ? performanceEntries.find((e) => e.name === x)?.startTime ?? d : typeof x === 'number' ? x : d);
      const s = typeof start === 'object' && start ? at(start.start, 0) : at(start, 0);
      const f = typeof start === 'object' && start ? at(start.end, clock) : at(end, clock);
      const e = { name: String(name), entryType: 'measure', startTime: s, duration: f - s, detail: null };
      performanceEntries.push(e);
      return e;
    },
    getEntries: () => [navigationEntry(), ...performanceEntries],
    getEntriesByName: (n, t) => [navigationEntry(), ...performanceEntries].filter((e) => e.name === n && (!t || e.entryType === t)),
    getEntriesByType: (t) => t === 'navigation' ? [navigationEntry()] : performanceEntries.filter((e) => e.entryType === t),
    clearMarks: (n) => { for (let i = performanceEntries.length - 1; i >= 0; i--) if (performanceEntries[i].entryType === 'mark' && (n === undefined || performanceEntries[i].name === n)) performanceEntries.splice(i, 1); },
    clearMeasures: (n) => { for (let i = performanceEntries.length - 1; i >= 0; i--) if (performanceEntries[i].entryType === 'measure' && (n === undefined || performanceEntries[i].name === n)) performanceEntries.splice(i, 1); },
    toJSON: () => ({ timeOrigin, timing: performanceTiming.toJSON(), navigation: performanceNavigation.toJSON() }),
    clearResourceTimings() {}, setResourceTimingBufferSize() {},
    get timing() { return performanceTiming; },
    get navigation() { return performanceNavigation; },
    get memory() { return { usedJSHeapSize: 0, totalJSHeapSize: 0, jsHeapSizeLimit: 0 }; },
  }, EventTarget);

  // ---- What Chromium's renderer always has and pages use without asking whether it is there (an Electron app's React
  // renderer calls navigator.mediaSession.setActionHandler at its start: Lunar Client's music player): the Media Session
  // (kept, never said to the system), gamepads (none), media devices (none) and notifications (denied). ----
  const MEDIA_SESSION_ACTIONS = new Set(['play', 'pause', 'seekbackward', 'seekforward', 'previoustrack', 'nexttrack',
    'skipad', 'stop', 'seekto', 'togglemicrophone', 'togglecamera', 'hangup', 'previousslide', 'nextslide',
    'enterpictureinpicture', 'voiceactivity']);
  const mediaMetadataState = new WeakMap();
  class MediaMetadata {
    constructor(init = {}) {
      const o = init === null || init === undefined ? {} : init;
      const artwork = o.artwork === undefined ? [] : Array.from(o.artwork, (a) => {
        if (!a || a.src === undefined) throw new TypeError("Failed to construct 'MediaMetadata': an artwork has no src.");
        return Object.freeze({ src: new URL(String(a.src), documentBaseURL(mainDocument)).href, sizes: a.sizes === undefined ? '' : String(a.sizes), type: a.type === undefined ? '' : String(a.type) });
      });
      mediaMetadataState.set(this, {
        title: o.title === undefined ? '' : String(o.title), artist: o.artist === undefined ? '' : String(o.artist),
        album: o.album === undefined ? '' : String(o.album), artwork: Object.freeze(artwork),
      });
    }
  }
  for (const k of ['title', 'artist', 'album']) {
    Object.defineProperty(MediaMetadata.prototype, k, {
      get() { return mediaMetadataState.get(this)[k]; },
      set(v) { mediaMetadataState.get(this)[k] = String(v); }, enumerable: true, configurable: true,
    });
  }
  Object.defineProperty(MediaMetadata.prototype, 'artwork', {
    get() { return mediaMetadataState.get(this).artwork; },
    set(v) { mediaMetadataState.get(this).artwork = new MediaMetadata({ artwork: v }).artwork; }, enumerable: true, configurable: true,
  });
  Object.defineProperty(MediaMetadata.prototype, Symbol.toStringTag, { value: 'MediaMetadata', configurable: true });
  let mediaSessionMetadata = null;
  let mediaSessionPlayback = 'none';
  const mediaSessionHandlers = new Map();
  class MediaSession {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); }
    get metadata() { return mediaSessionMetadata; }
    set metadata(v) {
      if (v !== null && v !== undefined && !mediaMetadataState.has(v)) throw new TypeError("Failed to set the 'metadata' property on 'MediaSession': The provided value is not of type 'MediaMetadata'.");
      mediaSessionMetadata = v ?? null;
    }
    get playbackState() { return mediaSessionPlayback; }
    set playbackState(v) { const s = String(v); if (s === 'none' || s === 'paused' || s === 'playing') mediaSessionPlayback = s; }
    setActionHandler(action, handler) {
      const a = String(action);
      if (!MEDIA_SESSION_ACTIONS.has(a)) throw new TypeError(`Failed to execute 'setActionHandler' on 'MediaSession': The provided value '${a}' is not a valid enum value of type MediaSessionAction.`);
      if (handler === null || handler === undefined) mediaSessionHandlers.delete(a);
      else if (typeof handler === 'function') mediaSessionHandlers.set(a, handler);
      else throw new TypeError("Failed to execute 'setActionHandler' on 'MediaSession': The callback provided as parameter 2 is not a function.");
    }
    setPositionState(state) {
      if (state === undefined || state === null) return;
      const duration = Number(state.duration), rate = state.playbackRate === undefined ? 1 : Number(state.playbackRate);
      const position = state.position === undefined ? 0 : Number(state.position);
      if (!(duration >= 0) || !(position >= 0) || position > duration || rate === 0 || Number.isNaN(rate))
        throw new TypeError("Failed to execute 'setPositionState' on 'MediaSession': The provided position state is invalid.");
    }
    setMicrophoneActive() {}
    setCameraActive() {}
  }
  Object.defineProperty(MediaSession.prototype, Symbol.toStringTag, { value: 'MediaSession', configurable: true });
  const mediaSession = (() => { allowConstruct++; try { return new MediaSession(); } finally { allowConstruct--; } })();
  class MediaDevices extends EventTarget {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); super(); }
    enumerateDevices() { return Promise.resolve([]); }
    getSupportedConstraints() { return {}; }
    getUserMedia() { return Promise.reject(new DOMException('Requested device not found', 'NotFoundError')); }
    getDisplayMedia() { return Promise.reject(new DOMException('Permission denied', 'NotAllowedError')); }
    get ondevicechange() { return handlerOf(this, 'devicechange'); }
    set ondevicechange(v) { setHandler(this, 'devicechange', v); }
  }
  Object.defineProperty(MediaDevices.prototype, Symbol.toStringTag, { value: 'MediaDevices', configurable: true });
  const mediaDevices = (() => { allowConstruct++; try { return new MediaDevices(); } finally { allowConstruct--; } })();
  // Notifications: none is shown (the permission is denied, as a page's that was never granted it).
  class Notification extends EventTarget {
    constructor(title) {
      if (!new.target) throw new TypeError("Failed to construct 'Notification': Please use the 'new' operator.");
      if (arguments.length < 1) throw new TypeError("Failed to construct 'Notification': 1 argument required, but only 0 present.");
      super();
      this.title = String(title);
      Promise.resolve().then(() => this.dispatchEvent(new Event('error')));
    }
    static get permission() { return 'denied'; }
    static requestPermission(callback) {
      if (typeof callback === 'function') Promise.resolve().then(() => callback('denied'));
      return Promise.resolve('denied');
    }
    static get maxActions() { return 0; }
    close() {}
  }
  for (const t of ['click', 'show', 'error', 'close']) {
    Object.defineProperty(Notification.prototype, 'on' + t, {
      get() { return handlerOf(this, t); }, set(v) { setHandler(this, t, v); }, enumerable: true, configurable: true,
    });
  }
  Object.defineProperty(Notification.prototype, Symbol.toStringTag, { value: 'Notification', configurable: true });

  // crypto (cryptoObject): 076-crypto.js.

  // The user agent: the host's for this page when it gives one (`userAgent` in its first __lily_load: an Electron app's
  // webContents' user agent, as Chromium's renderer takes its frame's at commit), else the user's own for the process
  // (LILYFRAME_USER_AGENT, which FrogLight's --user-agent sets, as Chromium's --user-agent switch), else the bridge's
  // own, as Chromium says it on the machine (macOS keeps "Intel Mac OS X 10_15_7" on every Mac, Apple silicon included).
  const defaultUserAgent = (typeof N.userAgent === 'function' && N.userAgent()) || `Mozilla/5.0 (${lilyMacintosh ? 'Macintosh; Intel Mac OS X 10_15_7' : 'Windows NT 10.0; Win64; x64'}) AppleWebKit/537.36 (KHTML, like Gecko) LilyFrame/1.0 Safari/537.36`;
  let pageUserAgent = null;
  // The user's language, the host's for this page (`language` in its first __lily_load: an Electron app's locale, else the
  // system's), and the languages as Chromium's Accept-Language lists them (fr-FR, fr). Without one: en-US, Chromium's.
  let pageLanguages = Object.freeze(['en-US', 'en']);
  const languagesOf = (tag) => { const base = tag.split('-')[0]; return Object.freeze(base === tag ? [tag] : [tag, base]); };
  // A list of the browser's that is empty here (no plugin, no type of one), read by index and by name.
  const noneOf = (name, members) => platformObject(name, { length: 0, item: () => null, namedItem: () => null, *[Symbol.iterator]() {}, ...members });
  let positionWatches = 0;
  function denyPosition(failed) {
    if (typeof failed !== 'function') return;
    queueTask(() => failed({ code: 1, message: 'User denied Geolocation', PERMISSION_DENIED: 1, POSITION_UNAVAILABLE: 2, TIMEOUT: 3 }));
  }
  const navigatorObject = platformObject('Navigator', {
    get userAgent() { return pageUserAgent || defaultUserAgent; },
    // Everything in the user agent past its first "/", as Blink's NavigatorID::appVersion (navigator_id.cc).
    get appVersion() { const agent = pageUserAgent || defaultUserAgent; return agent.slice(agent.indexOf('/') + 1); },
    appName: 'Netscape', appCodeName: 'Mozilla', product: 'Gecko', productSub: '20030107',
    vendor: '', vendorSub: '', platform: lilyMacintosh ? 'MacIntel' : 'Win32', get language() { return pageLanguages[0]; }, get languages() { return pageLanguages; }, onLine: true,
    cookieEnabled: true, hardwareConcurrency: 4, get maxTouchPoints() { return touchPointer ? 2 : 0; }, doNotTrack: null, webdriver: false, pdfViewerEnabled: false,
    deviceMemory: 8,
    clipboard: platformObject('Clipboard', {
      writeText: (t) => {
        if (!clipboardWriteAllowed()) return Promise.reject(clipboardDenied('clipboard-write', 'Writing the clipboard'));
        try { hostCall('clipboard.write', typeof t === 'string' ? t : hostText(t)); } catch (e) { return Promise.reject(e); }
        return Promise.resolve();
      },
      readText: () => {
        if (!clipboardReadAllowed()) return Promise.reject(clipboardDenied('clipboard-read', 'Reading the clipboard'));
        try { return Promise.resolve(hostCall('clipboard.read') ?? ''); } catch (e) { return Promise.reject(e); }
      },
      write: clipboardWrite, read: clipboardRead,
    }, EventTarget),
    permissions: platformObject('Permissions', { query: (d) => Promise.resolve({ name: d && d.name, state: 'prompt', onchange: null, addEventListener() {}, removeEventListener() {} }) }),
    storage: platformObject('StorageManager', { estimate: () => idbEstimate(), persist: () => Promise.resolve(false), persisted: () => Promise.resolve(false) }),
    sendBeacon,
    javaEnabled: () => false,
    vibrate: () => false,
    registerProtocolHandler() {},
    windowControlsOverlay,
    userActivation,
    mediaSession,
    mediaDevices,
    get mediaCapabilities() { return media().capabilities; },
    // (No content decryption module: none is ever found.)
    requestMediaKeySystemAccess: () => Promise.reject(new DOMException('Unsupported keySystem or supportedConfigurations.', 'NotSupportedError')),
    // (No gamepad is connected: four empty slots, as Chromium's.)
    getGamepads: () => [null, null, null, null],
    plugins: noneOf('PluginArray', { refresh() {} }),
    mimeTypes: noneOf('MimeTypeArray', {}),
    // Where the user is: never said (the permission is denied, as one they refused).
    geolocation: platformObject('Geolocation', {
      getCurrentPosition(found, failed) { denyPosition(failed); },
      watchPosition(found, failed) { denyPosition(failed); return ++positionWatches; },
      clearWatch() {},
    }),
  });
  const screenObject = platformObject('Screen', {
    // The host's screen (pages tell a full screen window by innerHeight === screen.height: VS Code does), in the page's
    // CSS pixels as its viewport is; else the viewport's size.
    get width() { return screenInfo ? screenInfo[0] : viewport[0]; },
    get height() { return screenInfo ? screenInfo[1] : viewport[1]; },
    get availWidth() { return screenInfo ? screenInfo[4] : viewport[0]; },
    get availHeight() { return screenInfo ? screenInfo[5] : viewport[1]; },
    get availLeft() { return screenInfo ? screenInfo[2] : 0; },
    get availTop() { return screenInfo ? screenInfo[3] : 0; },
    colorDepth: 24, pixelDepth: 24,
    orientation: platformObject('ScreenOrientation', {
      type: 'landscape-primary', angle: 0, lock: () => Promise.reject(new DOMException('screen.orientation.lock() is not available on this device.', 'NotSupportedError')), unlock() {},
      get onchange() { return handlerOf(this, 'change'); }, set onchange(v) { setHandler(this, 'change', v); },
    }, EventTarget),
    isExtended: false,
    get onchange() { return handlerOf(this, 'change'); }, set onchange(v) { setHandler(this, 'change', v); },
  }, EventTarget);

  // What the window shows of the page: all of it, as the user cannot pinch it larger (09-host.js tells its resizes).
  // (The element whose client box is the window's without its scrollbars, CSSOM View's: the body in quirks mode.)
  const shownBox = () => wrap((N.quirks(mainDocument) === 1 ? bodyOf : documentElementOf)(mainDocument));
  const visualViewportObject = platformObject('VisualViewport', {
    offsetLeft: 0, offsetTop: 0, scale: 1,
    get pageLeft() { return windowScroll.x; }, get pageTop() { return windowScroll.y; },
    get width() { return shownBox()?.clientWidth || viewport[0]; },
    get height() { return shownBox()?.clientHeight || viewport[1]; },
    get onresize() { return handlerOf(this, 'resize'); }, set onresize(v) { setHandler(this, 'resize', v); },
    get onscroll() { return handlerOf(this, 'scroll'); }, set onscroll(v) { setHandler(this, 'scroll', v); },
  }, EventTarget);

  function Image(width, height) {
    if (!new.target) throw new TypeError("Constructor Image requires 'new'");
    const img = N.createElement(currentDocumentId(), HTML_NS, 'img');
    if (width !== undefined) N.setAttr(img, 'width', String(Number(width) >>> 0));
    if (height !== undefined) N.setAttr(img, 'height', String(Number(height) >>> 0));
    return wrap(img);
  }
  Image.prototype = G.HTMLImageElement.prototype;
  function Audio(src) {
    if (!new.target) throw new TypeError("Constructor Audio requires 'new'");
    const a = N.createElement(currentDocumentId(), HTML_NS, 'audio');
    N.setAttr(a, 'preload', 'auto');
    if (src !== undefined) { N.setAttr(a, 'src', String(src)); mediaAttribute(a, 'src', String(src)); }
    return wrap(a);
  }
  Audio.prototype = G.HTMLAudioElement.prototype;

  let frameName = '';
  class Window extends EventTarget {
    constructor() { throw new TypeError('Illegal constructor'); }
  }
  defineHandlers(Window.prototype, GLOBAL_HANDLERS.concat(WINDOW_HANDLERS, ['devicemotion', 'deviceorientation', 'deviceorientationabsolute', 'appinstalled', 'beforeinstallprompt']));
  // The window's named properties (WebIDL's WindowProperties, between Window.prototype and EventTarget.prototype):
  // the document's elements by id, and embed, form, img and object by name; an iframe's window by its name, before any
  // element (HTML's named access on the Window object: by its id alone, an iframe is an element as the others).
  const NAMED_BY_NAME = new Set(['embed', 'form', 'iframe', 'img', 'object']);
  function namedProperty(name) {
    const doc = N.main();
    const found = [];
    for (const e of N.elements(doc, 0, '')) {
      const named = N.ns(e) === 1 && NAMED_BY_NAME.has(localNameOf(e)) && N.getAttrNS(e, '', 'name') === name;
      if (named && isHtml(e, 'iframe')) {
        if (frames.has(e)) return windowOf(e);
        if (N.getAttrNS(e, '', 'id') !== name) continue;
      }
      if (named || N.getAttrNS(e, '', 'id') === name) found.push(e);
    }
    if (!found.length) return undefined;
    return found.length === 1 ? wrap(found[0]) : staticList(found);
  }
  // Not a Proxy (QuickJS reads an unknown global through a proxy's get without a ReferenceError): an accessor per name
  // the page's elements give, kept as they come, go and change their id or name.
  const windowProperties = Object.create(EventTarget.prototype);
  const namedCounts = new Map(); // name -> how many of the page's elements give it
  const namedElements = new Map(); // element id -> the names it gives
  function namesOf(e) {
    const out = [];
    const id = N.getAttrNS(e, '', 'id');
    if (id) out.push(id);
    if (N.ns(e) === 1 && NAMED_BY_NAME.has(localNameOf(e))) {
      const name = N.getAttrNS(e, '', 'name');
      if (name && name !== id) out.push(name);
    }
    return out;
  }
  function addName(name) {
    const n = (namedCounts.get(name) || 0) + 1;
    namedCounts.set(name, n);
    if (n === 1 && !Object.prototype.hasOwnProperty.call(windowProperties, name)) {
      Object.defineProperty(windowProperties, name, {
        get() { return namedProperty(name); },
        // As for a data property of the prototype: an assignment makes the window's own.
        set(v) { Object.defineProperty(this, name, { value: v, writable: true, enumerable: true, configurable: true }); },
        enumerable: false, configurable: true,
      });
    }
  }
  function dropName(name) {
    const n = (namedCounts.get(name) || 0) - 1;
    if (n > 0) {
      namedCounts.set(name, n);
      return;
    }
    namedCounts.delete(name);
    delete windowProperties[name];
  }
  // The document's own (`document.login`), which hide its members: its forms, images, iframes, embeds and objects by name, an
  // object by its id, an image too when it has a name. As Blink's (HTMLDocument::AddNamedItem), an accessor of the document's for each.
  const documentNamed = new Map(); // name -> { ids, get }
  function documentNamesOf(e) {
    if (N.ns(e) !== 1 || !NAMED_BY_NAME.has(localNameOf(e))) return [];
    const name = N.getAttrNS(e, '', 'name'), id = N.getAttrNS(e, '', 'id');
    const out = id && (isHtml(e, 'object') || (name && isHtml(e, 'img'))) ? [id] : [];
    if (name && name !== out[0]) out.push(name);
    return out;
  }
  function nameDocument(e, names, had) {
    for (const name of had) {
      const kept = documentNamed.get(name);
      if (!kept || !kept.ids.delete(e) || kept.ids.size) continue;
      documentNamed.delete(name);
      if (Object.getOwnPropertyDescriptor(documentObject, name)?.get === kept.get) delete documentObject[name];
    }
    for (const name of names) {
      const kept = documentNamed.get(name);
      if (kept) { kept.ids.add(e); continue; }
      const ids = new Set([e]), listed = () => Array.from(ids).sort((a, b) => (N.compare(a, b) & 2 ? 1 : -1));
      const get = () => {
        if (ids.size > 1) return cachedCollection(mainDocument, '\u0007' + name, () => liveList(HTMLCollection.prototype, () => documentNamed.get(name)?.listed() ?? []));
        const [only] = ids;
        return isHtml(only, 'iframe') && N.getAttrNS(only, '', 'name') === name ? windowOf(only) : wrap(only);
      };
      documentNamed.set(name, { ids, listed, get });
      // (What the page gives it is lost, and one the page takes out is out: Chromium 152.)
      Object.defineProperty(documentObject, name, { get, set() {}, enumerable: true, configurable: true });
    }
  }
  const documentNames = new Map(); // element id -> the names it gives the document
  function trackNamed(e) {
    const old = namedElements.get(e);
    const inPage = N.kind(e) === 1 && inDocument(e) === N.main(), now = inPage ? namesOf(e) : [];
    if (old) for (const name of old) dropName(name);
    for (const name of now) addName(name);
    if (now.length) namedElements.set(e, now);
    else namedElements.delete(e);
    const had = documentNames.get(e) ?? [], names = inPage ? documentNamesOf(e) : [];
    if (!had.length && !names.length) return;
    nameDocument(e, names.filter((name) => !had.includes(name)), had.filter((name) => !names.includes(name)));
    if (names.length) documentNames.set(e, names);
    else documentNames.delete(e);
  }
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (N.kind(id) === 1) trackNamed(id);
    };
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => {
      previousDisconnected(id);
      if (namedElements.has(id)) trackNamed(id);
    };
    const previousAttribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previousAttribute(e, local, ns, old, value);
      if (ns === null && (local === 'id' || local === 'name') && (namedElements.has(e) || isConnected(e))) trackNamed(e);
    };
  }
  Object.setPrototypeOf(Window.prototype, windowProperties);
  Object.setPrototypeOf(G, Window.prototype);

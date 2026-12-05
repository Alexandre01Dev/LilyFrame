
  // ---- Streams (the WHATWG Streams Standard): ReadableStream and its readers and controllers, WritableStream,
  // TransformStream, the queuing strategies, TextEncoderStream and TextDecoderStream. The algorithms follow the
  // standard's; a byte stream is a default stream of Uint8Array chunks with a BYOB reader that copies out of them. ----
  const slots = new WeakMap(); // public object -> its internal record ({ kind, ... })
  function slotOf(o, kind) {
    const s = o !== null && (typeof o === 'object' || typeof o === 'function') ? slots.get(o) : undefined;
    return s !== undefined && s.kind === kind ? s : undefined;
  }
  function need(o, kind, what) {
    const s = slotOf(o, kind);
    if (!s) throw new TypeError(`Illegal invocation: not a ${what}.`);
    return s;
  }
  function capability() {
    let resolve, reject;
    const promise = new Promise((a, b) => { resolve = a; reject = b; });
    return { promise, resolve, reject, settled: false };
  }
  function settle(c, ok, v) {
    if (c.settled) return;
    c.settled = true;
    if (ok) c.resolve(v);
    else c.reject(v);
  }
  const handled = (p) => { p.then(undefined, () => {}); return p; };
  const microtask = (fn) => { Promise.resolve().then(fn); }; // NOSONAR: also the node runtime's (src/node/mod.rs), which has no reportException: a step's exception is left to each host's unhandled-rejection report
  const rejectedHandled = (e) => handled(Promise.reject(e));
  function promiseCall(fn, thisArg, ...args) {
    try {
      return Promise.resolve(fn.call(thisArg, ...args));
    } catch (e) {
      return Promise.reject(e);
    }
  }
  function member(dict, name, callable) {
    const v = dict[name];
    if (callable && v !== undefined && typeof v !== 'function') throw new TypeError(`The ${name} member is not a function.`);
    return v;
  }
  function asDictionary(v, what) {
    if (v === undefined || v === null) return {};
    if (typeof v !== 'object' && typeof v !== 'function') throw new TypeError(`The ${what} is not an object.`);
    return v;
  }
  function highWaterMarkOf(strategy, fallback) {
    const h = strategy.highWaterMark;
    if (h === undefined) return fallback;
    const n = Number(h);
    if (Number.isNaN(n) || n < 0) throw new RangeError('The high water mark is not a non-negative number.');
    return n;
  }
  function sizeOf(strategy) {
    const size = member(strategy, 'size', true);
    return size === undefined ? () => 1 : (chunk) => size(chunk);
  }
  // Queues with sizes (the standard's "queue-with-sizes").
  function enqueueWithSize(q, value, size) {
    size = Number(size);
    if (!(size >= 0) || size === Infinity) throw new RangeError('The chunk size is not a finite non-negative number.');
    q.queue.push({ value, size });
    q.queueTotalSize += size;
  }
  function dequeue(q) {
    const pair = q.queue.shift();
    q.queueTotalSize -= pair.size;
    if (q.queueTotalSize < 0) q.queueTotalSize = 0;
    return pair.value;
  }
  function resetQueue(q) {
    q.queue = [];
    q.queueTotalSize = 0;
  }

  // ---- ReadableStream. ----
  function newReadableRecord(object) {
    const rs = { kind: 'ReadableStream', object, state: 'readable', reader: undefined, storedError: undefined, disturbed: false, controller: undefined };
    slots.set(object, rs);
    return rs;
  }
  const isLocked = (rs) => rs.reader !== undefined;
  function readableClose(rs) {
    rs.state = 'closed';
    const reader = rs.reader;
    if (!reader) return;
    settle(reader.closed, true, undefined);
    if (reader.mode === 'default') {
      const requests = reader.readRequests;
      reader.readRequests = [];
      for (const r of requests) r.close();
    } else {
      const requests = reader.readIntoRequests;
      reader.readIntoRequests = [];
      for (const r of requests) r.close(new r.view.constructor(r.view.buffer, r.view.byteOffset, 0));
    }
  }
  function readableError(rs, e) {
    rs.state = 'errored';
    rs.storedError = e;
    const reader = rs.reader;
    if (!reader) return;
    settle(reader.closed, false, e);
    handled(reader.closed.promise);
    const requests = reader.mode === 'default' ? reader.readRequests : reader.readIntoRequests;
    if (reader.mode === 'default') reader.readRequests = [];
    else reader.readIntoRequests = [];
    for (const r of requests) r.error(e);
  }
  function readableCancel(rs, reason) {
    rs.disturbed = true;
    if (rs.state === 'closed') return Promise.resolve(undefined);
    if (rs.state === 'errored') return Promise.reject(rs.storedError);
    readableClose(rs);
    return rs.controller.cancelSteps(reason).then(() => undefined);
  }
  function readRequestCount(rs) {
    const r = rs.reader;
    return !r ? 0 : r.mode === 'default' ? r.readRequests.length : r.readIntoRequests.length;
  }
  function fulfillReadRequest(rs, chunk, done) {
    const request = rs.reader.readRequests.shift();
    if (done) request.close();
    else request.chunk(chunk);
  }

  // The default controller (a byte stream's controller shares it, its chunks Uint8Arrays).
  function controllerCanCloseOrEnqueue(c) {
    return !c.closeRequested && c.stream.state === 'readable';
  }
  function controllerDesiredSize(c) {
    const state = c.stream.state;
    if (state === 'errored') return null;
    if (state === 'closed') return 0;
    return c.highWaterMark - c.queueTotalSize;
  }
  function controllerShouldCallPull(c) {
    if (!controllerCanCloseOrEnqueue(c) || !c.started) return false;
    if (isLocked(c.stream) && readRequestCount(c.stream) > 0) return true;
    return controllerDesiredSize(c) > 0;
  }
  function controllerCallPullIfNeeded(c) {
    if (!controllerShouldCallPull(c)) return;
    if (c.pulling) {
      c.pullAgain = true;
      return;
    }
    c.pulling = true;
    c.pullAlgorithm().then(() => {
      c.pulling = false;
      if (c.pullAgain) {
        c.pullAgain = false;
        controllerCallPullIfNeeded(c);
      }
    }, (e) => controllerError(c, e));
  }
  function controllerClearAlgorithms(c) {
    c.pullAlgorithm = undefined;
    c.cancelAlgorithm = undefined;
    c.strategySize = undefined;
  }
  function controllerClose(c) {
    if (!controllerCanCloseOrEnqueue(c)) return;
    c.closeRequested = true;
    if (c.queue.length > 0) byobFill(c);
    if (c.queue.length === 0 && c.stream.state === 'readable') {
      controllerClearAlgorithms(c);
      readableClose(c.stream);
    }
  }
  function controllerEnqueue(c, chunk) {
    if (!controllerCanCloseOrEnqueue(c)) return;
    const rs = c.stream;
    if (isLocked(rs) && rs.reader.mode === 'byob' && rs.reader.readIntoRequests.length > 0) {
      enqueueWithSize(c, chunk, chunk.byteLength);
      byobFill(c);
    } else if (isLocked(rs) && rs.reader.mode === 'default' && rs.reader.readRequests.length > 0) {
      fulfillReadRequest(rs, chunk, false);
    } else {
      let size;
      try {
        size = c.strategySize(chunk);
      } catch (e) {
        controllerError(c, e);
        throw e;
      }
      try {
        enqueueWithSize(c, chunk, size);
      } catch (e) {
        controllerError(c, e);
        throw e;
      }
    }
    controllerCallPullIfNeeded(c);
  }
  function controllerError(c, e) {
    if (c.stream.state !== 'readable') return;
    resetQueue(c);
    controllerClearAlgorithms(c);
    readableError(c.stream, e);
  }
  function controllerPullSteps(c, request) {
    const rs = c.stream;
    if (c.queue.length > 0) {
      const chunk = dequeue(c);
      if (c.closeRequested && c.queue.length === 0) {
        controllerClearAlgorithms(c);
        readableClose(rs);
      } else controllerCallPullIfNeeded(c);
      request.chunk(chunk);
    } else {
      rs.reader.readRequests.push(request);
      controllerCallPullIfNeeded(c);
    }
  }
  function setUpController(rs, c, start, pull, cancel, highWaterMark, size) {
    Object.assign(c, { stream: rs, queue: [], queueTotalSize: 0, started: false, closeRequested: false, pullAgain: false, pulling: false,
      strategySize: size, highWaterMark, pullAlgorithm: pull, cancelAlgorithm: cancel });
    c.cancelSteps = (reason) => {
      resetQueue(c);
      const result = c.cancelAlgorithm(reason);
      controllerClearAlgorithms(c);
      return result;
    };
    c.pullSteps = (request) => controllerPullSteps(c, request);
    rs.controller = c;
    const started = Promise.resolve(start());
    started.then(() => {
      c.started = true;
      controllerCallPullIfNeeded(c);
    }, (e) => controllerError(c, e));
  }
  // A BYOB read: bytes copied out of the queued chunks into the view (its buffer transferred, as the standard's).
  function byobFill(c) {
    const reader = c.stream.reader;
    while (reader && reader.mode === 'byob' && reader.readIntoRequests.length > 0 && c.queue.length > 0) {
      const request = reader.readIntoRequests[0];
      const view = request.view;
      const unit = view.BYTES_PER_ELEMENT || 1;
      const capacity = view.byteLength - (view.byteLength % unit);
      const available = c.queueTotalSize - (c.queueTotalSize % unit);
      if (available < Math.min(request.min * unit, capacity) && !c.closeRequested) return;
      const take = Math.min(capacity, available);
      if (take === 0) return;
      reader.readIntoRequests.shift();
      const target = new Uint8Array(view.buffer, view.byteOffset, take);
      let filled = 0;
      while (filled < take) {
        const head = c.queue[0];
        const bytes = head.value;
        const n = Math.min(bytes.length, take - filled);
        target.set(bytes.subarray(0, n), filled);
        filled += n;
        if (n === bytes.length) dequeue(c);
        else {
          head.value = bytes.subarray(n);
          head.size -= n;
          c.queueTotalSize -= n;
        }
      }
      const out = new view.constructor(view.buffer, view.byteOffset, take / unit);
      if (c.closeRequested && c.queue.length === 0) {
        controllerClearAlgorithms(c);
        readableClose(c.stream);
      }
      request.chunk(out);
    }
  }
  function controllerReadInto(c, request) {
    const rs = c.stream;
    if (rs.state === 'closed') {
      request.close(new request.view.constructor(request.view.buffer, request.view.byteOffset, 0));
      return;
    }
    rs.reader.readIntoRequests.push(request);
    if (c.queue.length > 0) byobFill(c);
    controllerCallPullIfNeeded(c);
  }

  class ReadableStreamDefaultController {
    constructor() { throw new TypeError('Illegal constructor.'); }
    get desiredSize() { return controllerDesiredSize(need(this, 'ReadableStreamDefaultController', 'ReadableStreamDefaultController')); }
    close() {
      const c = need(this, 'ReadableStreamDefaultController', 'ReadableStreamDefaultController');
      if (!controllerCanCloseOrEnqueue(c)) throw new TypeError('The stream cannot be closed.');
      controllerClose(c);
    }
    enqueue(chunk) {
      const c = need(this, 'ReadableStreamDefaultController', 'ReadableStreamDefaultController');
      if (!controllerCanCloseOrEnqueue(c)) throw new TypeError('The stream cannot be enqueued to.');
      controllerEnqueue(c, chunk);
    }
    error(e) { controllerError(need(this, 'ReadableStreamDefaultController', 'ReadableStreamDefaultController'), e); }
  }
  class ReadableByteStreamController {
    constructor() { throw new TypeError('Illegal constructor.'); }
    get byobRequest() { need(this, 'ReadableByteStreamController', 'ReadableByteStreamController'); return null; }
    get desiredSize() { return controllerDesiredSize(need(this, 'ReadableByteStreamController', 'ReadableByteStreamController')); }
    close() {
      const c = need(this, 'ReadableByteStreamController', 'ReadableByteStreamController');
      if (!controllerCanCloseOrEnqueue(c)) throw new TypeError('The stream cannot be closed.');
      controllerClose(c);
    }
    enqueue(chunk) {
      const c = need(this, 'ReadableByteStreamController', 'ReadableByteStreamController');
      if (!ArrayBuffer.isView(chunk)) throw new TypeError('The chunk is not an ArrayBufferView.');
      if (chunk.byteLength === 0) throw new TypeError('The chunk is empty.');
      if (!controllerCanCloseOrEnqueue(c)) throw new TypeError('The stream cannot be enqueued to.');
      controllerEnqueue(c, new Uint8Array(chunk.buffer.slice(chunk.byteOffset, chunk.byteOffset + chunk.byteLength)));
    }
    error(e) { controllerError(need(this, 'ReadableByteStreamController', 'ReadableByteStreamController'), e); }
  }
  class ReadableStreamBYOBRequest {
    constructor() { throw new TypeError('Illegal constructor.'); }
    get view() { return null; }
    respond() { throw new TypeError('There is no BYOB request.'); }
    respondWithNewView() { throw new TypeError('There is no BYOB request.'); }
  }
  function newController(cls, kind) {
    const object = Object.create(cls.prototype);
    const c = { kind };
    slots.set(object, c);
    c.object = object;
    return c;
  }
  // CreateReadableStream: a stream over algorithms (tee, from, TransformStream, bodies).
  function createReadable(start, pull, cancel, highWaterMark = 1, size = () => 1, bytes = false) {
    const object = Object.create(ReadableStream.prototype);
    const rs = newReadableRecord(object);
    const c = bytes ? newController(ReadableByteStreamController, 'ReadableByteStreamController')
      : newController(ReadableStreamDefaultController, 'ReadableStreamDefaultController');
    setUpController(rs, c, start, pull, cancel, highWaterMark, size);
    return object;
  }

  // Readers.
  function readerInitialize(reader, rs) {
    reader.stream = rs;
    rs.reader = reader;
    reader.closed = capability();
    if (rs.state === 'closed') settle(reader.closed, true, undefined);
    else if (rs.state === 'errored') {
      settle(reader.closed, false, rs.storedError);
      handled(reader.closed.promise);
    }
  }
  function readerRelease(reader) {
    const rs = reader.stream;
    const error = new TypeError('The reader was released.');
    if (rs.state === 'readable' && !reader.closed.settled) settle(reader.closed, false, error);
    else {
      reader.closed = capability();
      settle(reader.closed, false, error);
    }
    handled(reader.closed.promise);
    rs.reader = undefined;
    reader.stream = undefined;
    const requests = reader.mode === 'default' ? reader.readRequests : reader.readIntoRequests;
    if (reader.mode === 'default') reader.readRequests = [];
    else reader.readIntoRequests = [];
    for (const r of requests) r.error(error);
  }
  function readerRead(reader, request) {
    const rs = reader.stream;
    rs.disturbed = true;
    if (rs.state === 'closed') request.close();
    else if (rs.state === 'errored') request.error(rs.storedError);
    else rs.controller.pullSteps(request);
  }
  function acquireDefaultReader(rs) {
    const object = Object.create(ReadableStreamDefaultReader.prototype);
    const reader = { kind: 'ReadableStreamDefaultReader', mode: 'default', readRequests: [], object };
    slots.set(object, reader);
    if (isLocked(rs)) throw new TypeError('The stream is locked to a reader.');
    readerInitialize(reader, rs);
    return reader;
  }
  class ReadableStreamDefaultReader {
    constructor(stream) {
      if (arguments.length === 0) throw new TypeError("Failed to construct 'ReadableStreamDefaultReader': 1 argument required.");
      const rs = need(stream, 'ReadableStream', 'ReadableStream');
      if (isLocked(rs)) throw new TypeError('The stream is locked to a reader.');
      const reader = { kind: 'ReadableStreamDefaultReader', mode: 'default', readRequests: [], object: this };
      slots.set(this, reader);
      readerInitialize(reader, rs);
    }
    get closed() {
      const r = slotOf(this, 'ReadableStreamDefaultReader');
      return r ? r.closed.promise : Promise.reject(new TypeError('Illegal invocation.'));
    }
    read() {
      const r = slotOf(this, 'ReadableStreamDefaultReader');
      if (!r) return Promise.reject(new TypeError('Illegal invocation.'));
      if (!r.stream) return Promise.reject(new TypeError('The reader has no stream.'));
      const p = capability();
      readerRead(r, {
        chunk: (value) => settle(p, true, { done: false, value }),
        close: () => settle(p, true, { done: true, value: undefined }),
        error: (e) => settle(p, false, e),
      });
      return p.promise;
    }
    releaseLock() {
      const r = need(this, 'ReadableStreamDefaultReader', 'ReadableStreamDefaultReader');
      if (r.stream) readerRelease(r);
    }
    cancel(reason) {
      const r = slotOf(this, 'ReadableStreamDefaultReader');
      if (!r) return Promise.reject(new TypeError('Illegal invocation.'));
      if (!r.stream) return Promise.reject(new TypeError('The reader has no stream.'));
      return readableCancel(r.stream, reason);
    }
  }
  class ReadableStreamBYOBReader {
    constructor(stream) {
      if (arguments.length === 0) throw new TypeError("Failed to construct 'ReadableStreamBYOBReader': 1 argument required.");
      const rs = need(stream, 'ReadableStream', 'ReadableStream');
      if (isLocked(rs)) throw new TypeError('The stream is locked to a reader.');
      if (rs.controller.kind !== 'ReadableByteStreamController') throw new TypeError('The stream is not a byte stream.');
      const reader = { kind: 'ReadableStreamBYOBReader', mode: 'byob', readIntoRequests: [], object: this };
      slots.set(this, reader);
      readerInitialize(reader, rs);
    }
    get closed() {
      const r = slotOf(this, 'ReadableStreamBYOBReader');
      return r ? r.closed.promise : Promise.reject(new TypeError('Illegal invocation.'));
    }
    read(view, options = {}) {
      const r = slotOf(this, 'ReadableStreamBYOBReader');
      if (!r) return Promise.reject(new TypeError('Illegal invocation.'));
      if (!ArrayBuffer.isView(view)) return Promise.reject(new TypeError('The view is not an ArrayBufferView.'));
      if (view.byteLength === 0) return Promise.reject(new TypeError('The view is empty.'));
      const min = options && options.min !== undefined ? Number(options.min) : 1;
      if (!(min > 0)) return Promise.reject(new TypeError('The min is not positive.'));
      if (!r.stream) return Promise.reject(new TypeError('The reader has no stream.'));
      const p = capability();
      const rs = r.stream;
      rs.disturbed = true;
      const request = {
        view, min,
        chunk: (value) => settle(p, true, { done: false, value }),
        close: (value) => settle(p, true, { done: true, value }),
        error: (e) => settle(p, false, e),
      };
      if (rs.state === 'errored') request.error(rs.storedError);
      else controllerReadInto(rs.controller, request);
      return p.promise;
    }
    releaseLock() {
      const r = need(this, 'ReadableStreamBYOBReader', 'ReadableStreamBYOBReader');
      if (r.stream) readerRelease(r);
    }
    cancel(reason) {
      const r = slotOf(this, 'ReadableStreamBYOBReader');
      if (!r) return Promise.reject(new TypeError('Illegal invocation.'));
      if (!r.stream) return Promise.reject(new TypeError('The reader has no stream.'));
      return readableCancel(r.stream, reason);
    }
  }

  // Tee (ReadableStreamDefaultTee).
  function readableTee(rs) {
    const reader = acquireDefaultReader(rs);
    let reading = false, readAgain = false, canceled1 = false, canceled2 = false, reason1, reason2;
    let branch1, branch2;
    const cancelPromise = capability();
    const pull = () => {
      if (reading) {
        readAgain = true;
        return Promise.resolve(undefined);
      }
      reading = true;
      readerRead(reader, {
        chunk: (chunk) => {
          microtask(() => {
            readAgain = false;
            if (!canceled1) controllerEnqueue(slots.get(branch1).controller, chunk);
            if (!canceled2) controllerEnqueue(slots.get(branch2).controller, chunk);
            reading = false;
            if (readAgain) void pull(); // (Its promise is always fulfilled: the standard drops it too.)
          });
        },
        close: () => {
          reading = false;
          if (!canceled1) controllerClose(slots.get(branch1).controller);
          if (!canceled2) controllerClose(slots.get(branch2).controller);
          if (!canceled1 || !canceled2) settle(cancelPromise, true, undefined);
        },
        error: () => { reading = false; },
      });
      return Promise.resolve(undefined);
    };
    const cancel1 = (reason) => {
      canceled1 = true;
      reason1 = reason;
      if (canceled2) readableCancel(rs, [reason1, reason2]).then((v) => settle(cancelPromise, true, v), (e) => settle(cancelPromise, false, e));
      return cancelPromise.promise;
    };
    const cancel2 = (reason) => {
      canceled2 = true;
      reason2 = reason;
      if (canceled1) readableCancel(rs, [reason1, reason2]).then((v) => settle(cancelPromise, true, v), (e) => settle(cancelPromise, false, e));
      return cancelPromise.promise;
    };
    branch1 = createReadable(() => undefined, pull, cancel1);
    branch2 = createReadable(() => undefined, pull, cancel2);
    reader.closed.promise.then(undefined, (e) => {
      controllerError(slots.get(branch1).controller, e);
      controllerError(slots.get(branch2).controller, e);
      if (!canceled1 || !canceled2) settle(cancelPromise, true, undefined);
    });
    return [branch1, branch2];
  }

  // pipeTo (ReadableStreamPipeTo).
  function readablePipeTo(source, dest, preventClose, preventAbort, preventCancel, signal) {
    const reader = acquireDefaultReader(source);
    const writer = acquireWriter(dest);
    source.disturbed = true;
    let shuttingDown = false;
    const done = capability();
    let currentWrite = Promise.resolve(undefined);
    let abortListener = null;
    const finalize = (isError, error) => {
      writerRelease(writer);
      readerRelease(reader);
      if (signal && abortListener) signal.removeEventListener('abort', abortListener);
      settle(done, !isError, isError ? error : undefined);
    };
    const waitForWrites = () => {
      const old = currentWrite;
      return old.then(() => (old !== currentWrite ? waitForWrites() : undefined), () => (old !== currentWrite ? waitForWrites() : undefined));
    };
    const shutdownWithAction = (action, originalIsError, originalError) => {
      if (shuttingDown) return;
      shuttingDown = true;
      const doTheRest = () => {
        let p;
        try { p = Promise.resolve(action()); } catch (e) { p = Promise.reject(e); }
        p.then(() => finalize(originalIsError, originalError), (e) => finalize(true, e));
      };
      if (dest.state === 'writable' && !closeQueuedOrInFlight(dest)) waitForWrites().then(doTheRest);
      else doTheRest();
    };
    const shutdown = (isError, error) => {
      if (shuttingDown) return;
      shuttingDown = true;
      if (dest.state === 'writable' && !closeQueuedOrInFlight(dest)) waitForWrites().then(() => finalize(isError, error));
      else finalize(isError, error);
    };
    if (signal) {
      abortListener = () => {
        const error = signal.reason;
        const actions = [];
        if (!preventAbort) actions.push(() => (dest.state === 'writable' ? writableAbort(dest, error) : Promise.resolve(undefined)));
        if (!preventCancel) actions.push(() => (source.state === 'readable' ? readableCancel(source, error) : Promise.resolve(undefined)));
        shutdownWithAction(() => Promise.all(actions.map((a) => a())), true, error);
      };
      if (signal.aborted) {
        abortListener();
        return done.promise;
      }
      signal.addEventListener('abort', abortListener);
    }
    const sourceErrored = (e) => {
      if (!preventAbort) shutdownWithAction(() => writableAbort(dest, e), true, e);
      else shutdown(true, e);
    };
    const destErrored = (e) => {
      if (!preventCancel) shutdownWithAction(() => readableCancel(source, e), true, e);
      else shutdown(true, e);
    };
    const sourceClosed = () => {
      if (!preventClose) shutdownWithAction(() => writerCloseWithErrorPropagation(writer));
      else shutdown();
    };
    const destClosed = () => {
      const e = new TypeError('The destination stream is closing or closed.');
      if (!preventCancel) shutdownWithAction(() => readableCancel(source, e), true, e);
      else shutdown(true, e);
    };
    // The states as they are now, then as they change.
    if (source.state === 'errored') sourceErrored(source.storedError);
    else if (dest.state === 'errored' || dest.state === 'erroring') destErrored(dest.storedError);
    else if (source.state === 'closed') sourceClosed();
    else if (closeQueuedOrInFlight(dest) || dest.state === 'closed') destClosed();
    if (shuttingDown) return done.promise;
    reader.closed.promise.then(() => { if (!shuttingDown) sourceClosed(); }, (e) => { if (!shuttingDown) sourceErrored(e); });
    writer.closed.promise.then(undefined, (e) => { if (!shuttingDown) destErrored(e); });
    const step = () => {
      if (shuttingDown) return;
      writer.ready.promise.then(() => {
        if (shuttingDown) return;
        readerRead(reader, {
          chunk: (chunk) => {
            currentWrite = handled(writerWrite(writer, chunk));
            microtask(step);
          },
          close: () => {},
          error: () => {},
        });
      }, () => {});
    };
    step();
    return done.promise;
  }

  // The async iterator (values(), for await).
  const AsyncIteratorPrototype = Object.getPrototypeOf(Object.getPrototypeOf((async function* () {}).prototype));
  const readableIteratorPrototype = Object.create(AsyncIteratorPrototype, {
    next: { value() {
      const it = slotOf(this, 'ReadableStreamAsyncIterator');
      if (!it) return Promise.reject(new TypeError('Illegal invocation.'));
      const run = () => {
        if (it.finished) return Promise.resolve({ value: undefined, done: true });
        const reader = it.reader;
        const p = capability();
        readerRead(reader, {
          chunk: (value) => settle(p, true, { value, done: false }),
          close: () => { it.finished = true; readerRelease(reader); settle(p, true, { value: undefined, done: true }); },
          error: (e) => { it.finished = true; readerRelease(reader); settle(p, false, e); },
        });
        return p.promise;
      };
      it.ongoing = it.ongoing ? it.ongoing.then(run, run) : run();
      return it.ongoing;
    }, writable: true, configurable: true },
    return: { value(value) {
      const it = slotOf(this, 'ReadableStreamAsyncIterator');
      if (!it) return Promise.reject(new TypeError('Illegal invocation.'));
      const run = () => {
        if (it.finished) return Promise.resolve({ value, done: true });
        it.finished = true;
        const reader = it.reader;
        if (!it.preventCancel) {
          const result = readableCancel(reader.stream, value);
          readerRelease(reader);
          return result.then(() => ({ value, done: true }));
        }
        readerRelease(reader);
        return Promise.resolve({ value, done: true });
      };
      it.ongoing = it.ongoing ? it.ongoing.then(run, run) : run();
      return it.ongoing;
    }, writable: true, configurable: true },
    [Symbol.toStringTag]: { value: 'ReadableStream AsyncIterator', configurable: true },
  });

  class ReadableStream {
    constructor(underlyingSource = undefined, strategy = undefined) {
      const source = underlyingSource;
      const dict = asDictionary(source, 'underlying source');
      const strat = asDictionary(strategy, 'strategy');
      const autoAllocateChunkSize = dict.autoAllocateChunkSize;
      const cancel = member(dict, 'cancel', true);
      const pull = member(dict, 'pull', true);
      const start = member(dict, 'start', true);
      let type = dict.type;
      if (type !== undefined) {
        type = String(type);
        if (type !== 'bytes') throw new TypeError(`'${type}' is not a valid stream type.`);
      }
      const highWaterMarkRaw = strat.highWaterMark;
      const size = member(strat, 'size', true);
      const rs = newReadableRecord(this);
      if (type === 'bytes') {
        if (size !== undefined) throw new RangeError('A byte stream cannot have a size function.');
        if (autoAllocateChunkSize !== undefined && !(Number(autoAllocateChunkSize) > 0)) throw new TypeError('autoAllocateChunkSize is not positive.');
        const highWaterMark = highWaterMarkOf({ highWaterMark: highWaterMarkRaw }, 0);
        const c = newController(ReadableByteStreamController, 'ReadableByteStreamController');
        setUpController(rs, c, () => (start ? start.call(source, c.object) : undefined),
          () => (pull ? promiseCall(pull, source, c.object) : Promise.resolve(undefined)),
          (reason) => (cancel ? promiseCall(cancel, source, reason) : Promise.resolve(undefined)), highWaterMark, (chunk) => chunk.byteLength);
      } else {
        const highWaterMark = highWaterMarkOf({ highWaterMark: highWaterMarkRaw }, 1);
        const sizeAlgorithm = size === undefined ? () => 1 : (chunk) => size(chunk);
        const c = newController(ReadableStreamDefaultController, 'ReadableStreamDefaultController');
        setUpController(rs, c, () => (start ? start.call(source, c.object) : undefined),
          () => (pull ? promiseCall(pull, source, c.object) : Promise.resolve(undefined)),
          (reason) => (cancel ? promiseCall(cancel, source, reason) : Promise.resolve(undefined)), highWaterMark, sizeAlgorithm);
      }
    }
    static from(asyncIterable) {
      let method = asyncIterable == null ? undefined : asyncIterable[Symbol.asyncIterator];
      let iterator;
      if (method == null) {
        const sync = asyncIterable == null ? undefined : asyncIterable[Symbol.iterator];
        if (typeof sync !== 'function') throw new TypeError('The value is not iterable.');
        const it = sync.call(asyncIterable);
        if (it === null || typeof it !== 'object') throw new TypeError('The iterator is not an object.');
        const next = it.next;
        iterator = {
          next: () => { const r = next.call(it); return Promise.resolve(r.value).then((value) => ({ value, done: r.done })); },
          return: (v) => { const ret = it.return; return ret === undefined ? Promise.resolve(undefined) : Promise.resolve(ret.call(it, v)); },
          hasReturn: () => true,
        };
      } else {
        if (typeof method !== 'function') throw new TypeError('The async iterator is not a function.');
        const it = method.call(asyncIterable);
        if (it === null || typeof it !== 'object') throw new TypeError('The iterator is not an object.');
        const next = it.next;
        iterator = {
          next: () => next.call(it),
          return: (v) => {
            const ret = it.return;
            if (ret === undefined || ret === null) return Promise.resolve(undefined);
            return Promise.resolve(ret.call(it, v)).then((r) => {
              if (r === null || typeof r !== 'object') throw new TypeError('The iterator result is not an object.');
              return undefined;
            });
          },
        };
      }
      let stream;
      const pull = () => {
        let result;
        try { result = Promise.resolve(iterator.next()); } catch (e) { return Promise.reject(e); }
        return result.then((r) => {
          if (r === null || typeof r !== 'object') throw new TypeError('The iterator result is not an object.');
          const c = slots.get(stream).controller;
          if (r.done) controllerClose(c);
          else controllerEnqueue(c, r.value);
        });
      };
      const cancel = (reason) => {
        let result;
        try { result = iterator.return(reason); } catch (e) { return Promise.reject(e); }
        return result;
      };
      stream = createReadable(() => undefined, pull, cancel, 0);
      return stream;
    }
    get locked() { return isLocked(need(this, 'ReadableStream', 'ReadableStream')); }
    cancel(reason) {
      const rs = slotOf(this, 'ReadableStream');
      if (!rs) return Promise.reject(new TypeError('Illegal invocation.'));
      if (isLocked(rs)) return Promise.reject(new TypeError('The stream is locked to a reader.'));
      return readableCancel(rs, reason);
    }
    getReader(options = undefined) {
      need(this, 'ReadableStream', 'ReadableStream');
      const o = asDictionary(options, 'options');
      const mode = o.mode;
      if (mode === undefined) return new ReadableStreamDefaultReader(this);
      if (String(mode) !== 'byob') throw new TypeError(`'${mode}' is not a valid reader mode.`);
      return new ReadableStreamBYOBReader(this);
    }
    pipeThrough(transform, options = undefined) {
      const rs = need(this, 'ReadableStream', 'ReadableStream');
      const pair = asDictionary(transform, 'transform');
      const readable = pair.readable;
      const readableRecord = slotOf(readable, 'ReadableStream');
      if (!readableRecord) throw new TypeError('The transform has no readable stream.');
      const writable = pair.writable;
      const ws = slotOf(writable, 'WritableStream');
      if (!ws) throw new TypeError('The transform has no writable stream.');
      const o = asDictionary(options, 'options');
      const preventAbort = !!o.preventAbort, preventCancel = !!o.preventCancel, preventClose = !!o.preventClose, signal = o.signal;
      if (signal !== undefined && !(signal instanceof AbortSignal)) throw new TypeError('The signal is not an AbortSignal.');
      if (isLocked(rs)) throw new TypeError('The stream is locked to a reader.');
      if (ws.writer !== undefined) throw new TypeError('The writable stream is locked to a writer.');
      handled(readablePipeTo(rs, ws, preventClose, preventAbort, preventCancel, signal));
      return readable;
    }
    pipeTo(destination, options = undefined) {
      const rs = slotOf(this, 'ReadableStream');
      if (!rs) return Promise.reject(new TypeError('Illegal invocation.'));
      const ws = slotOf(destination, 'WritableStream');
      if (!ws) return Promise.reject(new TypeError('The destination is not a WritableStream.'));
      let o;
      try { o = asDictionary(options, 'options'); } catch (e) { return Promise.reject(e); }
      const preventAbort = !!o.preventAbort, preventCancel = !!o.preventCancel, preventClose = !!o.preventClose, signal = o.signal;
      if (signal !== undefined && !(signal instanceof AbortSignal)) return Promise.reject(new TypeError('The signal is not an AbortSignal.'));
      if (isLocked(rs)) return Promise.reject(new TypeError('The stream is locked to a reader.'));
      if (ws.writer !== undefined) return Promise.reject(new TypeError('The destination is locked to a writer.'));
      return readablePipeTo(rs, ws, preventClose, preventAbort, preventCancel, signal);
    }
    tee() { return readableTee(need(this, 'ReadableStream', 'ReadableStream')); }
    values(options = undefined) {
      const rs = need(this, 'ReadableStream', 'ReadableStream');
      const o = asDictionary(options, 'options');
      const reader = acquireDefaultReader(rs);
      const object = Object.create(readableIteratorPrototype);
      slots.set(object, { kind: 'ReadableStreamAsyncIterator', reader, preventCancel: !!o.preventCancel, finished: false, ongoing: null });
      return object;
    }
  }
  Object.defineProperty(ReadableStream.prototype, Symbol.asyncIterator, { value: ReadableStream.prototype.values, writable: true, configurable: true });

  // ---- WritableStream. ----
  const CLOSE_SENTINEL = {};
  function newWritableRecord(object) {
    const ws = { kind: 'WritableStream', object, state: 'writable', storedError: undefined, writer: undefined, controller: undefined,
      inFlightWriteRequest: undefined, closeRequest: undefined, inFlightCloseRequest: undefined, pendingAbortRequest: undefined,
      writeRequests: [], backpressure: false };
    slots.set(object, ws);
    return ws;
  }
  const closeQueuedOrInFlight = (ws) => ws.closeRequest !== undefined || ws.inFlightCloseRequest !== undefined;
  const operationInFlight = (ws) => ws.inFlightWriteRequest !== undefined || ws.inFlightCloseRequest !== undefined;
  function writableAbort(ws, reason) {
    if (ws.state === 'closed' || ws.state === 'errored') return Promise.resolve(undefined);
    ws.controller.abortController.abort(reason);
    const state = ws.state;
    if (state === 'closed' || state === 'errored') return Promise.resolve(undefined);
    if (ws.pendingAbortRequest !== undefined) return ws.pendingAbortRequest.promise.promise;
    let wasAlreadyErroring = false;
    if (state === 'erroring') {
      wasAlreadyErroring = true;
      reason = undefined;
    }
    const promise = capability();
    ws.pendingAbortRequest = { promise, reason, wasAlreadyErroring };
    if (!wasAlreadyErroring) writableStartErroring(ws, reason);
    return promise.promise;
  }
  function writableClose(ws) {
    if (ws.state === 'closed' || ws.state === 'errored') return Promise.reject(new TypeError('The stream is closed or errored.'));
    const promise = capability();
    ws.closeRequest = promise;
    const writer = ws.writer;
    if (writer !== undefined && ws.backpressure && ws.state === 'writable') settle(writer.ready, true, undefined);
    const c = ws.controller;
    enqueueWithSize(c, CLOSE_SENTINEL, 0);
    writableAdvanceQueueIfNeeded(c);
    return promise.promise;
  }
  function writableDealWithRejection(ws, error) {
    if (ws.state === 'writable') {
      writableStartErroring(ws, error);
      return;
    }
    writableFinishErroring(ws);
  }
  function writableStartErroring(ws, reason) {
    const c = ws.controller;
    ws.state = 'erroring';
    ws.storedError = reason;
    const writer = ws.writer;
    if (writer !== undefined) writerEnsureReadyRejected(writer, reason);
    if (!operationInFlight(ws) && c.started) writableFinishErroring(ws);
  }
  function writableFinishErroring(ws) {
    ws.state = 'errored';
    resetQueue(ws.controller);
    const storedError = ws.storedError;
    const requests = ws.writeRequests;
    ws.writeRequests = [];
    for (const r of requests) settle(r, false, storedError);
    if (ws.pendingAbortRequest === undefined) {
      writableRejectCloseAndClosed(ws);
      return;
    }
    const abortRequest = ws.pendingAbortRequest;
    ws.pendingAbortRequest = undefined;
    if (abortRequest.wasAlreadyErroring) {
      settle(abortRequest.promise, false, storedError);
      writableRejectCloseAndClosed(ws);
      return;
    }
    const c = ws.controller;
    const result = c.abortAlgorithm(abortRequest.reason);
    writableClearAlgorithms(c);
    result.then(() => {
      settle(abortRequest.promise, true, undefined);
      writableRejectCloseAndClosed(ws);
    }, (reason) => {
      settle(abortRequest.promise, false, reason);
      writableRejectCloseAndClosed(ws);
    });
  }
  function writableFinishInFlightWrite(ws) {
    settle(ws.inFlightWriteRequest, true, undefined);
    ws.inFlightWriteRequest = undefined;
  }
  function writableFinishInFlightWriteWithError(ws, error) {
    settle(ws.inFlightWriteRequest, false, error);
    ws.inFlightWriteRequest = undefined;
    writableDealWithRejection(ws, error);
  }
  function writableFinishInFlightClose(ws) {
    settle(ws.inFlightCloseRequest, true, undefined);
    ws.inFlightCloseRequest = undefined;
    if (ws.state === 'erroring') {
      ws.storedError = undefined;
      if (ws.pendingAbortRequest !== undefined) {
        settle(ws.pendingAbortRequest.promise, true, undefined);
        ws.pendingAbortRequest = undefined;
      }
    }
    ws.state = 'closed';
    const writer = ws.writer;
    if (writer !== undefined) settle(writer.closed, true, undefined);
  }
  function writableFinishInFlightCloseWithError(ws, error) {
    settle(ws.inFlightCloseRequest, false, error);
    ws.inFlightCloseRequest = undefined;
    if (ws.pendingAbortRequest !== undefined) {
      settle(ws.pendingAbortRequest.promise, false, error);
      ws.pendingAbortRequest = undefined;
    }
    writableDealWithRejection(ws, error);
  }
  function writableRejectCloseAndClosed(ws) {
    if (ws.closeRequest !== undefined) {
      settle(ws.closeRequest, false, ws.storedError);
      ws.closeRequest = undefined;
    }
    const writer = ws.writer;
    if (writer !== undefined) {
      settle(writer.closed, false, ws.storedError);
      handled(writer.closed.promise);
    }
  }
  function writableUpdateBackpressure(ws, backpressure) {
    const writer = ws.writer;
    if (writer !== undefined && backpressure !== ws.backpressure) {
      if (backpressure) writer.ready = capability();
      else settle(writer.ready, true, undefined);
    }
    ws.backpressure = backpressure;
  }

  // The writer.
  function newWriter(object, ws) {
    if (ws.writer !== undefined) throw new TypeError('The stream is locked to a writer.');
    const writer = { kind: 'WritableStreamDefaultWriter', object, stream: ws, ready: capability(), closed: capability() };
    slots.set(object, writer);
    ws.writer = writer;
    const state = ws.state;
    if (state === 'writable') {
      if (closeQueuedOrInFlight(ws) || !ws.backpressure) settle(writer.ready, true, undefined);
    } else if (state === 'erroring') {
      settle(writer.ready, false, ws.storedError);
      handled(writer.ready.promise);
    } else if (state === 'closed') {
      settle(writer.ready, true, undefined);
      settle(writer.closed, true, undefined);
    } else {
      settle(writer.ready, false, ws.storedError);
      handled(writer.ready.promise);
      settle(writer.closed, false, ws.storedError);
      handled(writer.closed.promise);
    }
    return writer;
  }
  const acquireWriter = (ws) => newWriter(Object.create(WritableStreamDefaultWriter.prototype), ws);
  function writerEnsureReadyRejected(writer, error) {
    if (!writer.ready.settled) settle(writer.ready, false, error);
    else {
      writer.ready = capability();
      settle(writer.ready, false, error);
    }
    handled(writer.ready.promise);
  }
  function writerEnsureClosedRejected(writer, error) {
    if (!writer.closed.settled) settle(writer.closed, false, error);
    else {
      writer.closed = capability();
      settle(writer.closed, false, error);
    }
    handled(writer.closed.promise);
  }
  function writerRelease(writer) {
    const ws = writer.stream;
    const error = new TypeError('The writer was released.');
    writerEnsureReadyRejected(writer, error);
    writerEnsureClosedRejected(writer, error);
    ws.writer = undefined;
    writer.stream = undefined;
  }
  function writerDesiredSize(writer) {
    const ws = writer.stream;
    if (ws.state === 'errored' || ws.state === 'erroring') return null;
    if (ws.state === 'closed') return 0;
    return ws.controller.highWaterMark - ws.controller.queueTotalSize;
  }
  function writerWrite(writer, chunk) {
    const ws = writer.stream;
    const c = ws.controller;
    const chunkSize = writableChunkSize(c, chunk);
    if (ws !== writer.stream) return Promise.reject(new TypeError('The writer was released.'));
    const state = ws.state;
    if (state === 'errored') return Promise.reject(ws.storedError);
    if (closeQueuedOrInFlight(ws) || state === 'closed') return Promise.reject(new TypeError('The stream is closing or closed.'));
    if (state === 'erroring') return Promise.reject(ws.storedError);
    const promise = capability();
    ws.writeRequests.push(promise);
    writableControllerWrite(c, chunk, chunkSize);
    return promise.promise;
  }
  function writerCloseWithErrorPropagation(writer) {
    const ws = writer.stream;
    const state = ws.state;
    if (closeQueuedOrInFlight(ws) || state === 'closed') return Promise.resolve(undefined);
    if (state === 'errored') return Promise.reject(ws.storedError);
    return writableClose(ws);
  }

  // The controller.
  function writableClearAlgorithms(c) {
    c.writeAlgorithm = undefined;
    c.closeAlgorithm = undefined;
    c.abortAlgorithm = undefined;
    c.strategySize = undefined;
  }
  function writableChunkSize(c, chunk) {
    if (c.strategySize === undefined) return 1;
    try {
      return c.strategySize(chunk);
    } catch (e) {
      writableErrorIfNeeded(c, e);
      return 1;
    }
  }
  const writableBackpressure = (c) => c.highWaterMark - c.queueTotalSize <= 0;
  function writableControllerWrite(c, chunk, chunkSize) {
    try {
      enqueueWithSize(c, chunk, chunkSize);
    } catch (e) {
      writableErrorIfNeeded(c, e);
      return;
    }
    const ws = c.stream;
    if (!closeQueuedOrInFlight(ws) && ws.state === 'writable') writableUpdateBackpressure(ws, writableBackpressure(c));
    writableAdvanceQueueIfNeeded(c);
  }
  function writableAdvanceQueueIfNeeded(c) {
    const ws = c.stream;
    if (!c.started || ws.inFlightWriteRequest !== undefined) return;
    if (ws.state === 'erroring') {
      writableFinishErroring(ws);
      return;
    }
    if (c.queue.length === 0) return;
    const value = c.queue[0].value;
    if (value === CLOSE_SENTINEL) {
      ws.inFlightCloseRequest = ws.closeRequest;
      ws.closeRequest = undefined;
      dequeue(c);
      const sinkClose = c.closeAlgorithm();
      writableClearAlgorithms(c);
      sinkClose.then(() => writableFinishInFlightClose(ws), (r) => writableFinishInFlightCloseWithError(ws, r));
    } else {
      ws.inFlightWriteRequest = ws.writeRequests.shift();
      c.writeAlgorithm(value).then(() => {
        writableFinishInFlightWrite(ws);
        const state = ws.state;
        dequeue(c);
        if (!closeQueuedOrInFlight(ws) && state === 'writable') writableUpdateBackpressure(ws, writableBackpressure(c));
        writableAdvanceQueueIfNeeded(c);
      }, (reason) => {
        if (ws.state === 'writable') writableClearAlgorithms(c);
        writableFinishInFlightWriteWithError(ws, reason);
      });
    }
  }
  function writableErrorIfNeeded(c, error) {
    if (c.stream.state === 'writable') writableControllerError(c, error);
  }
  function writableControllerError(c, error) {
    writableClearAlgorithms(c);
    writableStartErroring(c.stream, error);
  }
  function setUpWritableController(ws, c, start, write, close, abort, highWaterMark, size) {
    Object.assign(c, { stream: ws, queue: [], queueTotalSize: 0, abortController: new AbortController(), started: false,
      strategySize: size, highWaterMark, writeAlgorithm: write, closeAlgorithm: close, abortAlgorithm: abort });
    ws.controller = c;
    writableUpdateBackpressure(ws, writableBackpressure(c));
    const started = Promise.resolve(start());
    started.then(() => {
      c.started = true;
      writableAdvanceQueueIfNeeded(c);
    }, (r) => {
      c.started = true;
      writableDealWithRejection(ws, r);
    });
  }
  function createWritable(start, write, close, abort, highWaterMark = 1, size = () => 1) {
    const object = Object.create(WritableStream.prototype);
    const ws = newWritableRecord(object);
    const c = newController(WritableStreamDefaultController, 'WritableStreamDefaultController');
    setUpWritableController(ws, c, start, write, close, abort, highWaterMark, size);
    return object;
  }

  class WritableStreamDefaultController {
    constructor() { throw new TypeError('Illegal constructor.'); }
    get signal() { return need(this, 'WritableStreamDefaultController', 'WritableStreamDefaultController').abortController.signal; }
    error(e) {
      const c = need(this, 'WritableStreamDefaultController', 'WritableStreamDefaultController');
      if (c.stream.state !== 'writable') return;
      writableControllerError(c, e);
    }
  }
  class WritableStreamDefaultWriter {
    constructor(stream) {
      if (arguments.length === 0) throw new TypeError("Failed to construct 'WritableStreamDefaultWriter': 1 argument required.");
      newWriter(this, need(stream, 'WritableStream', 'WritableStream'));
    }
    get closed() {
      const w = slotOf(this, 'WritableStreamDefaultWriter');
      return w ? w.closed.promise : Promise.reject(new TypeError('Illegal invocation.'));
    }
    get ready() {
      const w = slotOf(this, 'WritableStreamDefaultWriter');
      return w ? w.ready.promise : Promise.reject(new TypeError('Illegal invocation.'));
    }
    get desiredSize() {
      const w = need(this, 'WritableStreamDefaultWriter', 'WritableStreamDefaultWriter');
      if (w.stream === undefined) throw new TypeError('The writer was released.');
      return writerDesiredSize(w);
    }
    abort(reason) {
      const w = slotOf(this, 'WritableStreamDefaultWriter');
      if (!w) return Promise.reject(new TypeError('Illegal invocation.'));
      if (w.stream === undefined) return Promise.reject(new TypeError('The writer was released.'));
      return writableAbort(w.stream, reason);
    }
    close() {
      const w = slotOf(this, 'WritableStreamDefaultWriter');
      if (!w) return Promise.reject(new TypeError('Illegal invocation.'));
      if (w.stream === undefined) return Promise.reject(new TypeError('The writer was released.'));
      if (closeQueuedOrInFlight(w.stream)) return Promise.reject(new TypeError('The stream is already closing.'));
      return writableClose(w.stream);
    }
    releaseLock() {
      const w = need(this, 'WritableStreamDefaultWriter', 'WritableStreamDefaultWriter');
      if (w.stream !== undefined) writerRelease(w);
    }
    write(chunk) {
      const w = slotOf(this, 'WritableStreamDefaultWriter');
      if (!w) return Promise.reject(new TypeError('Illegal invocation.'));
      if (w.stream === undefined) return Promise.reject(new TypeError('The writer was released.'));
      return writerWrite(w, chunk);
    }
  }
  class WritableStream {
    constructor(underlyingSink = undefined, strategy = undefined) {
      const sink = underlyingSink;
      const dict = asDictionary(sink, 'underlying sink');
      const strat = asDictionary(strategy, 'strategy');
      const abort = member(dict, 'abort', true);
      const close = member(dict, 'close', true);
      const start = member(dict, 'start', true);
      const type = dict.type;
      const write = member(dict, 'write', true);
      if (type !== undefined) throw new RangeError('A writable stream has no type.');
      const highWaterMark = highWaterMarkOf(strat, 1);
      const size = sizeOf(strat);
      const ws = newWritableRecord(this);
      const c = newController(WritableStreamDefaultController, 'WritableStreamDefaultController');
      setUpWritableController(ws, c, () => (start ? start.call(sink, c.object) : undefined),
        (chunk) => (write ? promiseCall(write, sink, chunk, c.object) : Promise.resolve(undefined)),
        () => (close ? promiseCall(close, sink) : Promise.resolve(undefined)),
        (reason) => (abort ? promiseCall(abort, sink, reason) : Promise.resolve(undefined)), highWaterMark, size);
    }
    get locked() { return need(this, 'WritableStream', 'WritableStream').writer !== undefined; }
    abort(reason) {
      const ws = slotOf(this, 'WritableStream');
      if (!ws) return Promise.reject(new TypeError('Illegal invocation.'));
      if (ws.writer !== undefined) return Promise.reject(new TypeError('The stream is locked to a writer.'));
      return writableAbort(ws, reason);
    }
    close() {
      const ws = slotOf(this, 'WritableStream');
      if (!ws) return Promise.reject(new TypeError('Illegal invocation.'));
      if (ws.writer !== undefined) return Promise.reject(new TypeError('The stream is locked to a writer.'));
      if (closeQueuedOrInFlight(ws)) return Promise.reject(new TypeError('The stream is already closing.'));
      return writableClose(ws);
    }
    getWriter() { return new WritableStreamDefaultWriter(this); }
  }

  // ---- TransformStream. ----
  function transformSetBackpressure(ts, backpressure) {
    if (ts.backpressureChangePromise !== undefined) settle(ts.backpressureChangePromise, true, undefined);
    ts.backpressureChangePromise = capability();
    ts.backpressure = backpressure;
  }
  function transformError(ts, e) {
    controllerError(slots.get(ts.readable).controller, e);
    transformErrorWritableAndUnblockWrite(ts, e);
  }
  function transformErrorWritableAndUnblockWrite(ts, e) {
    transformClearAlgorithms(ts.controller);
    writableErrorIfNeeded(slots.get(ts.writable).controller, e);
    if (ts.backpressure) transformSetBackpressure(ts, false);
  }
  function transformClearAlgorithms(tc) {
    tc.transformAlgorithm = undefined;
    tc.flushAlgorithm = undefined;
    tc.cancelAlgorithm = undefined;
  }
  function transformEnqueue(tc, chunk) {
    const ts = tc.stream;
    const rc = slots.get(ts.readable).controller;
    if (!controllerCanCloseOrEnqueue(rc)) throw new TypeError('The readable side cannot be enqueued to.');
    try {
      controllerEnqueue(rc, chunk);
    } catch (e) {
      transformErrorWritableAndUnblockWrite(ts, e);
      throw slots.get(ts.readable).storedError;
    }
    const backpressure = !controllerShouldCallPull(rc);
    if (backpressure !== ts.backpressure) transformSetBackpressure(ts, true);
  }
  function transformPerform(tc, chunk) {
    return tc.transformAlgorithm(chunk).then(undefined, (r) => {
      transformError(tc.stream, r);
      throw r;
    });
  }
  function transformTerminate(tc) {
    const ts = tc.stream;
    controllerClose(slots.get(ts.readable).controller);
    transformErrorWritableAndUnblockWrite(ts, new TypeError('The transform stream was terminated.'));
  }
  class TransformStreamDefaultController {
    constructor() { throw new TypeError('Illegal constructor.'); }
    get desiredSize() {
      const tc = need(this, 'TransformStreamDefaultController', 'TransformStreamDefaultController');
      return controllerDesiredSize(slots.get(tc.stream.readable).controller);
    }
    enqueue(chunk) { transformEnqueue(need(this, 'TransformStreamDefaultController', 'TransformStreamDefaultController'), chunk); }
    error(reason) { transformError(need(this, 'TransformStreamDefaultController', 'TransformStreamDefaultController').stream, reason); }
    terminate() { transformTerminate(need(this, 'TransformStreamDefaultController', 'TransformStreamDefaultController')); }
  }
  function initializeTransform(ts, startPromise, writableHWM, writableSize, readableHWM, readableSize) {
    const start = () => startPromise.promise;
    ts.writable = createWritable(start, (chunk) => {
      const tc = ts.controller;
      if (ts.backpressure) {
        return ts.backpressureChangePromise.promise.then(() => {
          const w = slots.get(ts.writable);
          if (w.state === 'erroring') throw w.storedError;
          return transformPerform(tc, chunk);
        });
      }
      return transformPerform(tc, chunk);
    }, () => {
      const tc = ts.controller;
      if (tc.finishPromise !== undefined) return tc.finishPromise.promise;
      const readable = slots.get(ts.readable);
      tc.finishPromise = capability();
      const flush = tc.flushAlgorithm();
      transformClearAlgorithms(tc);
      flush.then(() => {
        if (readable.state === 'errored') settle(tc.finishPromise, false, readable.storedError);
        else {
          controllerClose(readable.controller);
          settle(tc.finishPromise, true, undefined);
        }
      }, (r) => {
        controllerError(readable.controller, r);
        settle(tc.finishPromise, false, r);
      });
      return tc.finishPromise.promise;
    }, (reason) => {
      const tc = ts.controller;
      if (tc.finishPromise !== undefined) return tc.finishPromise.promise;
      const readable = slots.get(ts.readable);
      tc.finishPromise = capability();
      const cancel = tc.cancelAlgorithm(reason);
      transformClearAlgorithms(tc);
      cancel.then(() => {
        if (readable.state === 'errored') settle(tc.finishPromise, false, readable.storedError);
        else {
          controllerError(readable.controller, reason);
          settle(tc.finishPromise, true, undefined);
        }
      }, (r) => {
        controllerError(readable.controller, r);
        settle(tc.finishPromise, false, r);
      });
      return tc.finishPromise.promise;
    }, writableHWM, writableSize);
    ts.readable = createReadable(start, () => {
      transformSetBackpressure(ts, false);
      return ts.backpressureChangePromise.promise;
    }, (reason) => {
      const tc = ts.controller;
      if (tc.finishPromise !== undefined) return tc.finishPromise.promise;
      const writable = slots.get(ts.writable);
      tc.finishPromise = capability();
      const cancel = tc.cancelAlgorithm(reason);
      transformClearAlgorithms(tc);
      cancel.then(() => {
        if (writable.state === 'errored') settle(tc.finishPromise, false, writable.storedError);
        else {
          writableErrorIfNeeded(writable.controller, reason);
          if (ts.backpressure) transformSetBackpressure(ts, false);
          settle(tc.finishPromise, true, undefined);
        }
      }, (r) => {
        writableErrorIfNeeded(writable.controller, r);
        if (ts.backpressure) transformSetBackpressure(ts, false);
        settle(tc.finishPromise, false, r);
      });
      return tc.finishPromise.promise;
    }, readableHWM, readableSize);
    ts.backpressure = undefined;
    ts.backpressureChangePromise = undefined;
    transformSetBackpressure(ts, true);
    ts.controller = undefined;
  }
  function setUpTransformController(ts, transform, flush, cancel) {
    const tc = newController(TransformStreamDefaultController, 'TransformStreamDefaultController');
    tc.stream = ts;
    ts.controller = tc;
    tc.transformAlgorithm = transform || ((chunk) => {
      try {
        transformEnqueue(tc, chunk);
        return Promise.resolve(undefined);
      } catch (e) {
        return Promise.reject(e);
      }
    });
    tc.flushAlgorithm = flush || (() => Promise.resolve(undefined));
    tc.cancelAlgorithm = cancel || (() => Promise.resolve(undefined));
    tc.finishPromise = undefined;
    return tc;
  }
  class TransformStream {
    constructor(transformer = undefined, writableStrategy = undefined, readableStrategy = undefined) {
      const dict = asDictionary(transformer, 'transformer');
      const ws = asDictionary(writableStrategy, 'writable strategy');
      const rsStrategy = asDictionary(readableStrategy, 'readable strategy');
      const cancel = member(dict, 'cancel', true);
      const flush = member(dict, 'flush', true);
      const readableType = dict.readableType;
      const start = member(dict, 'start', true);
      const transform = member(dict, 'transform', true);
      const writableType = dict.writableType;
      if (readableType !== undefined) throw new RangeError('A transform stream has no readable type.');
      if (writableType !== undefined) throw new RangeError('A transform stream has no writable type.');
      const readableHWM = highWaterMarkOf(rsStrategy, 0);
      const readableSize = sizeOf(rsStrategy);
      const writableHWM = highWaterMarkOf(ws, 1);
      const writableSize = sizeOf(ws);
      const ts = { kind: 'TransformStream', object: this };
      slots.set(this, ts);
      const startPromise = capability();
      initializeTransform(ts, startPromise, writableHWM, writableSize, readableHWM, readableSize);
      const tc = setUpTransformController(ts,
        transform ? (chunk) => promiseCall(transform, transformer, chunk, ts.controller.object) : undefined,
        flush ? () => promiseCall(flush, transformer, ts.controller.object) : undefined,
        cancel ? (reason) => promiseCall(cancel, transformer, reason) : undefined);
      if (start) settle(startPromise, true, start.call(transformer, tc.object));
      else settle(startPromise, true, undefined);
    }
    get readable() { return need(this, 'TransformStream', 'TransformStream').readable; }
    get writable() { return need(this, 'TransformStream', 'TransformStream').writable; }
  }
  // A transform stream over algorithms (TextEncoderStream, TextDecoderStream).
  function createTransform(transform, flush) {
    const object = Object.create(TransformStream.prototype);
    const ts = { kind: 'TransformStream', object };
    slots.set(object, ts);
    const startPromise = capability();
    initializeTransform(ts, startPromise, 1, () => 1, 0, () => 1);
    const tc = setUpTransformController(ts, (chunk) => {
      try {
        transform(chunk, (v) => transformEnqueue(tc, v));
        return Promise.resolve(undefined);
      } catch (e) {
        return Promise.reject(e);
      }
    }, () => {
      try {
        flush((v) => transformEnqueue(tc, v));
        return Promise.resolve(undefined);
      } catch (e) {
        return Promise.reject(e);
      }
    });
    settle(startPromise, true, undefined);
    return ts;
  }

  // ---- Queuing strategies. ----
  const countSize = { size() { return 1; } }.size;
  const byteLengthSize = { size(chunk) { return chunk.byteLength; } }.size;
  class CountQueuingStrategy {
    constructor(init) {
      if (init === null || typeof init !== 'object') throw new TypeError('The init is not an object.');
      if (init.highWaterMark === undefined) throw new TypeError('highWaterMark is required.');
      slots.set(this, { kind: 'CountQueuingStrategy', highWaterMark: Number(init.highWaterMark) });
    }
    get highWaterMark() { return need(this, 'CountQueuingStrategy', 'CountQueuingStrategy').highWaterMark; }
    get size() { need(this, 'CountQueuingStrategy', 'CountQueuingStrategy'); return countSize; }
  }
  class ByteLengthQueuingStrategy {
    constructor(init) {
      if (init === null || typeof init !== 'object') throw new TypeError('The init is not an object.');
      if (init.highWaterMark === undefined) throw new TypeError('highWaterMark is required.');
      slots.set(this, { kind: 'ByteLengthQueuingStrategy', highWaterMark: Number(init.highWaterMark) });
    }
    get highWaterMark() { return need(this, 'ByteLengthQueuingStrategy', 'ByteLengthQueuingStrategy').highWaterMark; }
    get size() { need(this, 'ByteLengthQueuingStrategy', 'ByteLengthQueuingStrategy'); return byteLengthSize; }
  }

  // ---- TextEncoderStream and TextDecoderStream. ----
  class TextEncoderStream {
    constructor() {
      let pendingHigh = null;
      const encoder = new TextEncoderImpl();
      const ts = createTransform((chunk, enqueue) => {
        let s = String(chunk);
        if (pendingHigh !== null) {
          s = pendingHigh + s;
          pendingHigh = null;
        }
        const last = s.charCodeAt(s.length - 1);
        if (last >= 0xd800 && last <= 0xdbff) {
          pendingHigh = s[s.length - 1];
          s = s.slice(0, -1);
        }
        if (s !== '') enqueue(encoder.encode(s));
      }, (enqueue) => {
        if (pendingHigh !== null) enqueue(new Uint8Array([0xef, 0xbf, 0xbd]));
      });
      slots.set(this, { kind: 'TextEncoderStream', ts });
    }
    get encoding() { need(this, 'TextEncoderStream', 'TextEncoderStream'); return 'utf-8'; }
    get readable() { return need(this, 'TextEncoderStream', 'TextEncoderStream').ts.readable; }
    get writable() { return need(this, 'TextEncoderStream', 'TextEncoderStream').ts.writable; }
  }
  class TextDecoderStream {
    constructor(label = 'utf-8', options = undefined) {
      const decoder = new TextDecoderImpl(label, options);
      const ts = createTransform((chunk, enqueue) => {
        if (!(chunk instanceof ArrayBuffer) && !ArrayBuffer.isView(chunk) && !(typeof SharedArrayBuffer === 'function' && chunk instanceof SharedArrayBuffer))
          throw new TypeError('The chunk is not a BufferSource.');
        const s = decoder.decode(chunk, { stream: true });
        if (s !== '') enqueue(s);
      }, (enqueue) => {
        const s = decoder.decode();
        if (s !== '') enqueue(s);
      });
      slots.set(this, { kind: 'TextDecoderStream', ts, decoder });
    }
    get encoding() { return need(this, 'TextDecoderStream', 'TextDecoderStream').decoder.encoding; }
    get fatal() { return need(this, 'TextDecoderStream', 'TextDecoderStream').decoder.fatal; }
    get ignoreBOM() { return need(this, 'TextDecoderStream', 'TextDecoderStream').decoder.ignoreBOM; }
    get readable() { return need(this, 'TextDecoderStream', 'TextDecoderStream').ts.readable; }
    get writable() { return need(this, 'TextDecoderStream', 'TextDecoderStream').ts.writable; }
  }

  // Helpers for bodies (fetch) and the streaming HTML methods.
  // A readable stream of one chunk of bytes (a body that is all here).
  function bytesReadable(bytes) {
    let sent = false;
    let stream;
    stream = createReadable(() => undefined, () => {
      const c = slots.get(stream).controller;
      if (!sent) {
        sent = true;
        if (bytes.length) controllerEnqueue(c, bytes);
      }
      controllerClose(c);
      return Promise.resolve(undefined);
    }, () => Promise.resolve(undefined), 0, (chunk) => chunk.byteLength, true);
    return stream;
  }
  const readableRecordOf = (s) => slotOf(s, 'ReadableStream');
  // All of a readable stream's bytes (consuming a body).
  function readAllBytes(stream) {
    const rs = slotOf(stream, 'ReadableStream');
    let reader;
    try { reader = acquireDefaultReader(rs); } catch (e) { return Promise.reject(e); }
    const parts = [];
    let total = 0;
    return new Promise((resolve, reject) => {
      const next = () => {
        readerRead(reader, {
          chunk: (chunk) => {
            if (!(chunk instanceof Uint8Array)) {
              readerRelease(reader);
              reject(new TypeError('A body chunk is not a Uint8Array.'));
              return;
            }
            parts.push(chunk);
            total += chunk.length;
            next();
          },
          close: () => {
            readerRelease(reader);
            const out = new Uint8Array(total);
            let at = 0;
            for (const p of parts) { out.set(p, at); at += p.length; }
            resolve(out);
          },
          error: (e) => reject(e),
        });
      };
      next();
    });
  }

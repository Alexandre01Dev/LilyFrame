  // ---- Observable (WICG's, in Chromium since 135): Subscriber, Observable and its operators, EventTarget.when. ----

  const subscriberState = new WeakMap();
  class Subscriber {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); }
    next(value) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'next' on 'Subscriber': 1 argument required, but only 0 present.");
      const s = subscriberState.get(this);
      if (!s.active) return;
      s.observer.next(value);
    }
    error(error) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'error' on 'Subscriber': 1 argument required, but only 0 present.");
      const s = subscriberState.get(this);
      if (!s.active) { reportException(error); return; }
      closeSubscription(this, error);
      s.observer.error(error);
    }
    complete() {
      const s = subscriberState.get(this);
      if (!s.active) return;
      closeSubscription(this, undefined);
      s.observer.complete();
    }
    addTeardown(teardown) {
      if (typeof teardown !== 'function') throw new TypeError("Failed to execute 'addTeardown': parameter 1 is not a function.");
      const s = subscriberState.get(this);
      if (s.active) s.teardowns.push(teardown);
      else { try { teardown(); } catch (e) { reportException(e); } }
    }
    get active() { return subscriberState.get(this).active; }
    get signal() { return subscriberState.get(this).controller.signal; }
  }
  function closeSubscription(subscriber, reason) {
    const s = subscriberState.get(subscriber);
    if (!s.active) return;
    s.active = false;
    s.controller.abort(reason);
    for (const t of s.teardowns.splice(0).reverse()) {
      try { t(); } catch (e) { reportException(e); }
    }
  }
  // The internal observer of what subscribe() was given: a function (next), an object (its members), nothing.
  function internalObserver(observer) {
    if (typeof observer === 'function') return { next: (v) => observer(v), error: (e) => reportException(e), complete: () => {} };
    if (observer === undefined || observer === null) return { next: () => {}, error: (e) => reportException(e), complete: () => {} };
    if (typeof observer !== 'object') throw new TypeError('The observer is not a function or an object.');
    const next = observer.next, error = observer.error, complete = observer.complete;
    const call = (f, args) => { try { f.apply(observer, args); } catch (e) { reportException(e); } };
    return {
      next: typeof next === 'function' ? (v) => call(next, [v]) : () => {},
      error: typeof error === 'function' ? (e) => call(error, [e]) : (e) => reportException(e),
      complete: typeof complete === 'function' ? () => call(complete, []) : () => {},
    };
  }
  const observableCallback = new WeakMap();
  class Observable {
    constructor(callback) {
      if (typeof callback !== 'function') throw new TypeError("Failed to construct 'Observable': parameter 1 is not of type 'Function'.");
      observableCallback.set(this, callback);
    }
    subscribe(observer = {}, options = {}) {
      subscribeTo(this, internalObserver(observer), options);
    }
    static from(value) {
      if (value instanceof Observable) return value;
      if (value !== null && (typeof value === 'object' || typeof value === 'function')) {
        const asyncIterator = value[Symbol.asyncIterator];
        if (asyncIterator !== undefined && asyncIterator !== null) {
          if (typeof asyncIterator !== 'function') throw new TypeError('Symbol.asyncIterator is not a function.');
          return new Observable((subscriber) => {
            const method = value[Symbol.asyncIterator];
            if (typeof method !== 'function') { subscriber.error(new TypeError('Symbol.asyncIterator is not a function.')); return; }
            iterateAsync(value, method, subscriber);
          });
        }
        const iterator = value[Symbol.iterator];
        if (iterator !== undefined && iterator !== null) {
          if (typeof iterator !== 'function') throw new TypeError('Symbol.iterator is not a function.');
          return new Observable((subscriber) => {
            const method = value[Symbol.iterator];
            if (typeof method !== 'function') { subscriber.error(new TypeError('Symbol.iterator is not a function.')); return; }
            iterateSync(value, method, subscriber);
          });
        }
        if (value instanceof Promise) {
          return new Observable((subscriber) => {
            value.then((v) => { subscriber.next(v); subscriber.complete(); }, (e) => subscriber.error(e));
          });
        }
      }
      throw new TypeError('Observable.from: the value is not an Observable, an iterable, an async iterable or a Promise.');
    }
    takeUntil(value) {
      const notifier = Observable.from(value);
      const source = this;
      return new Observable((subscriber) => {
        subscribeTo(notifier, { next: () => subscriber.complete(), error: (e) => subscriber.error(e), complete: () => {} }, { signal: subscriber.signal });
        if (!subscriber.active) return;
        subscribeTo(source, passThrough(subscriber), { signal: subscriber.signal });
      });
    }
    map(mapper) {
      callable(mapper, 'map');
      const source = this;
      return new Observable((subscriber) => {
        let index = 0;
        subscribeTo(source, {
          next(v) {
            let r;
            try { r = mapper(v, index++); } catch (e) { subscriber.error(e); return; }
            subscriber.next(r);
          },
          error: (e) => subscriber.error(e),
          complete: () => subscriber.complete(),
        }, { signal: subscriber.signal });
      });
    }
    filter(predicate) {
      callable(predicate, 'filter');
      const source = this;
      return new Observable((subscriber) => {
        let index = 0;
        subscribeTo(source, {
          next(v) {
            let keep;
            try { keep = predicate(v, index++); } catch (e) { subscriber.error(e); return; }
            if (keep) subscriber.next(v);
          },
          error: (e) => subscriber.error(e),
          complete: () => subscriber.complete(),
        }, { signal: subscriber.signal });
      });
    }
    take(amount) {
      let remaining = toUnsignedLongLong(amount);
      const source = this;
      return new Observable((subscriber) => {
        let left = remaining;
        if (left === 0) { subscriber.complete(); return; }
        subscribeTo(source, {
          next(v) {
            subscriber.next(v);
            if (--left === 0) subscriber.complete();
          },
          error: (e) => subscriber.error(e),
          complete: () => subscriber.complete(),
        }, { signal: subscriber.signal });
      });
    }
    drop(amount) {
      const remaining = toUnsignedLongLong(amount);
      const source = this;
      return new Observable((subscriber) => {
        let left = remaining;
        subscribeTo(source, {
          next(v) { if (left > 0) { left--; return; } subscriber.next(v); },
          error: (e) => subscriber.error(e),
          complete: () => subscriber.complete(),
        }, { signal: subscriber.signal });
      });
    }
    flatMap(mapper) {
      callable(mapper, 'flatMap');
      const source = this;
      return new Observable((subscriber) => {
        let index = 0;
        let innerActive = false;
        let outerDone = false;
        const queue = [];
        const runInner = (value) => {
          let inner;
          try { inner = Observable.from(mapper(value, index++)); } catch (e) { subscriber.error(e); return; }
          innerActive = true;
          subscribeTo(inner, {
            next: (v) => subscriber.next(v),
            error: (e) => subscriber.error(e),
            complete() {
              innerActive = false;
              if (queue.length) runInner(queue.shift());
              else if (outerDone) subscriber.complete();
            },
          }, { signal: subscriber.signal });
        };
        subscribeTo(source, {
          next(v) { if (innerActive) queue.push(v); else runInner(v); },
          error: (e) => subscriber.error(e),
          complete() { outerDone = true; if (!innerActive && !queue.length) subscriber.complete(); },
        }, { signal: subscriber.signal });
      });
    }
    switchMap(mapper) {
      callable(mapper, 'switchMap');
      const source = this;
      return new Observable((subscriber) => {
        let index = 0;
        let innerController = null;
        let outerDone = false;
        subscribeTo(source, {
          next(value) {
            if (innerController) innerController.abort();
            let inner;
            try { inner = Observable.from(mapper(value, index++)); } catch (e) { subscriber.error(e); return; }
            const controller = new AbortController();
            innerController = controller;
            subscribeTo(inner, {
              next: (v) => subscriber.next(v),
              error: (e) => subscriber.error(e),
              complete() {
                if (innerController === controller) innerController = null;
                if (outerDone && !innerController) subscriber.complete();
              },
            }, { signal: AbortSignal.any([subscriber.signal, controller.signal]) });
          },
          error: (e) => subscriber.error(e),
          complete() { outerDone = true; if (!innerController) subscriber.complete(); },
        }, { signal: subscriber.signal });
      });
    }
    inspect(inspector = {}) {
      const i = typeof inspector === 'function' ? { next: inspector } : inspector || {};
      const source = this;
      return new Observable((subscriber) => {
        if (typeof i.subscribe === 'function') {
          try { i.subscribe(); } catch (e) { subscriber.error(e); return; }
        }
        if (typeof i.abort === 'function') {
          abortAlgorithms(subscriber.signal).push(() => {
            if (subscriberState.get(subscriber).completedOrErrored) return;
            try { i.abort(subscriber.signal.reason); } catch (e) { reportException(e); }
          });
        }
        subscribeTo(source, {
          next(v) {
            if (typeof i.next === 'function') { try { i.next(v); } catch (e) { subscriber.error(e); return; } }
            subscriber.next(v);
          },
          error(e) {
            subscriberState.get(subscriber).completedOrErrored = true;
            if (typeof i.error === 'function') { try { i.error(e); } catch (x) { subscriber.error(x); return; } }
            subscriber.error(e);
          },
          complete() {
            subscriberState.get(subscriber).completedOrErrored = true;
            if (typeof i.complete === 'function') { try { i.complete(); } catch (e) { subscriber.error(e); return; } }
            subscriber.complete();
          },
        }, { signal: subscriber.signal });
      });
    }
    catch(callback) {
      callable(callback, 'catch');
      const source = this;
      return new Observable((subscriber) => {
        subscribeTo(source, {
          next: (v) => subscriber.next(v),
          error(e) {
            let inner;
            try { inner = Observable.from(callback(e)); } catch (x) { subscriber.error(x); return; }
            subscribeTo(inner, passThrough(subscriber), { signal: subscriber.signal });
          },
          complete: () => subscriber.complete(),
        }, { signal: subscriber.signal });
      });
    }
    finally(callback) {
      callable(callback, 'finally');
      const source = this;
      return new Observable((subscriber) => {
        subscriber.addTeardown(() => callback());
        subscribeTo(source, passThrough(subscriber), { signal: subscriber.signal });
      });
    }
    toArray(options = {}) {
      return promised(this, options, (resolve, reject) => {
        const values = [];
        return { next: (v) => values.push(v), error: reject, complete: () => resolve(values) };
      });
    }
    forEach(callback, options = {}) {
      callable(callback, 'forEach');
      return promised(this, options, (resolve, reject, controller) => {
        let index = 0;
        return {
          next(v) { try { callback(v, index++); } catch (e) { reject(e); controller.abort(e); } },
          error: reject, complete: () => resolve(undefined),
        };
      });
    }
    every(predicate, options = {}) {
      callable(predicate, 'every');
      return promised(this, options, (resolve, reject, controller) => {
        let index = 0;
        return {
          next(v) {
            let ok;
            try { ok = predicate(v, index++); } catch (e) { reject(e); controller.abort(e); return; }
            if (!ok) { resolve(false); controller.abort(); }
          },
          error: reject, complete: () => resolve(true),
        };
      });
    }
    some(predicate, options = {}) {
      callable(predicate, 'some');
      return promised(this, options, (resolve, reject, controller) => {
        let index = 0;
        return {
          next(v) {
            let ok;
            try { ok = predicate(v, index++); } catch (e) { reject(e); controller.abort(e); return; }
            if (ok) { resolve(true); controller.abort(); }
          },
          error: reject, complete: () => resolve(false),
        };
      });
    }
    find(predicate, options = {}) {
      callable(predicate, 'find');
      return promised(this, options, (resolve, reject, controller) => {
        let index = 0;
        return {
          next(v) {
            let ok;
            try { ok = predicate(v, index++); } catch (e) { reject(e); controller.abort(e); return; }
            if (ok) { resolve(v); controller.abort(); }
          },
          error: reject, complete: () => resolve(undefined),
        };
      });
    }
    first(options = {}) {
      return promised(this, options, (resolve, reject, controller) => ({
        next(v) { resolve(v); controller.abort(); },
        error: reject, complete: () => resolve(undefined),
      }));
    }
    last(options = {}) {
      return promised(this, options, (resolve, reject) => {
        let has = false, last;
        return { next(v) { has = true; last = v; }, error: reject, complete: () => resolve(has ? last : undefined) };
      });
    }
    reduce(reducer, ...rest) {
      callable(reducer, 'reduce');
      const hasInitial = rest.length > 0;
      const options = rest.length > 1 ? rest[1] || {} : {};
      return promised(this, options, (resolve, reject, controller) => {
        let index = 0;
        let accumulator = rest[0];
        let has = hasInitial;
        return {
          next(v) {
            if (!has) { accumulator = v; has = true; index++; return; }
            try { accumulator = reducer(accumulator, v, index++); } catch (e) { reject(e); controller.abort(e); }
          },
          error: reject,
          complete() {
            if (!has) reject(new TypeError('reduce of an empty Observable with no initial value'));
            else resolve(accumulator);
          },
        };
      });
    }
  }
  const callable = (f, name) => { if (typeof f !== 'function') throw new TypeError(`Failed to execute '${name}' on 'Observable': the callback is not a function.`); };
  function toUnsignedLongLong(v) {
    const n = Number(v);
    if (!Number.isFinite(n) || n < 0) return n === Infinity ? Infinity : 0;
    return Math.floor(n);
  }
  const passThrough = (subscriber) => ({ next: (v) => subscriber.next(v), error: (e) => subscriber.error(e), complete: () => subscriber.complete() });
  // Subscribing: a Subscriber whose signal follows the options' signal; the callback runs at once.
  function subscribeTo(observable, observer, options) {
    allowConstruct++;
    let subscriber;
    try { subscriber = new Subscriber(); } finally { allowConstruct--; }
    const controller = new AbortController();
    const s = { active: true, observer, controller, teardowns: [] };
    subscriberState.set(subscriber, s);
    const outer = options && options.signal;
    if (outer !== undefined && outer !== null) {
      if (!(outer instanceof AbortSignal)) throw new TypeError("The signal is not an AbortSignal.");
      if (outer.aborted) closeSubscription(subscriber, outer.reason);
      else abortAlgorithms(outer).push(() => closeSubscription(subscriber, outer.reason));
    }
    try { observableCallback.get(observable).call(undefined, subscriber); } catch (e) { subscriber.error(e); }
    return subscriber;
  }
  function iterateSync(value, method, subscriber) {
    let iterator;
    try { iterator = method.call(value); } catch (e) { subscriber.error(e); return; }
    if (iterator === null || typeof iterator !== 'object') { subscriber.error(new TypeError('The iterator is not an object.')); return; }
    subscriber.addTeardown(() => {
      if (subscriberState.get(subscriber).finished) return;
      const r = iterator.return;
      if (typeof r === 'function') { try { r.call(iterator); } catch (e) { reportException(e); } }
    });
    for (;;) {
      let step;
      try { step = iterator.next(); } catch (e) { subscriberState.get(subscriber).finished = true; subscriber.error(e); return; }
      if (step.done) { subscriberState.get(subscriber).finished = true; subscriber.complete(); return; }
      subscriber.next(step.value);
      if (!subscriber.active) return;
    }
  }
  function iterateAsync(value, method, subscriber) {
    let iterator;
    try { iterator = method.call(value); } catch (e) { subscriber.error(e); return; }
    subscriber.addTeardown(() => {
      if (subscriberState.get(subscriber).finished) return;
      const r = iterator.return;
      if (typeof r === 'function') { try { Promise.resolve(r.call(iterator)).catch(() => {}); } catch (e) { reportException(e); } }
    });
    const step = () => {
      if (!subscriber.active) return;
      let p;
      try { p = Promise.resolve(iterator.next()); } catch (e) { subscriberState.get(subscriber).finished = true; subscriber.error(e); return; }
      p.then((r) => {
        if (r.done) { subscriberState.get(subscriber).finished = true; subscriber.complete(); return; }
        subscriber.next(r.value);
        step();
      }, (e) => { subscriberState.get(subscriber).finished = true; subscriber.error(e); });
    };
    step();
  }
  function promised(observable, options, make) {
    return new Promise((resolve, reject) => {
      const outer = options && options.signal;
      if (outer && outer.aborted) { reject(outer.reason); return; }
      const controller = new AbortController();
      if (outer) abortAlgorithms(outer).push(() => { reject(outer.reason); controller.abort(outer.reason); });
      const observer = make(resolve, reject, controller);
      subscribeTo(observable, observer, { signal: controller.signal });
    });
  }
  // EventTarget.when(type, options): the events of that type, as an Observable.
  define(EventTarget.prototype, {
    when(type, options = {}) {
      const target = this ?? G;
      type = String(type);
      const capture = !!(options && options.capture);
      const passive = options && options.passive;
      return new Observable((subscriber) => {
        if (subscriber.signal.aborted) return;
        addListener(target, type, (event) => subscriber.next(event), { capture, passive, signal: subscriber.signal });
      });
    },
  });

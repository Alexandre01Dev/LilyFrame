// Run in the page before its own scripts: `lilyframe.postMessage(value)` and `lilyframe.onmessage`, the page's side of
// LFE_EVENT_MESSAGE and lfe_view_post. The library calls `__lfe_take` and `__lfe_post`; what the page makes of them
// reaches nothing but the page's own messages.
(() => {
  'use strict';
  const G = globalThis, parse = JSON.parse, write = JSON.stringify, define = Object.defineProperty, apply = Reflect.apply;
  const Wrong = TypeError, TooMany = RangeError, soon = Promise.resolve(), log = G.console, error = log.error;

  // To the application: one line of JSON each.
  let out = '', count = 0;
  // From it: kept until the page listens.
  const waiting = { __proto__: null };
  let first = 0, next = 0, listener = null;
  const give = (value) => { try { listener(value); } catch (e) { apply(error, log, ['lilyframe.onmessage:', e]); } };
  const flush = () => {
    while (listener !== null && first < next) {
      const value = waiting[first];
      delete waiting[first++];
      give(value);
    }
  };
  const lilyframe = Object.freeze({
    __proto__: null,
    postMessage(value) {
      const text = write(value);
      if (typeof text !== 'string') throw new Wrong('lilyframe.postMessage: this value has no JSON');
      if (count >= 1024 || out.length + text.length > 8388608) throw new TooMany('lilyframe.postMessage: too many messages at once');
      out += text + '\n';
      count++;
    },
    get onmessage() { return listener; },
    set onmessage(f) {
      listener = typeof f === 'function' ? f : null;
      if (first < next) soon.then(flush);
    },
  });
  // (On the window's prototype: the engine deletes its own `lilyframe` of the window once the page is loaded.)
  define(Object.getPrototypeOf(G), 'lilyframe', { __proto__: null, value: lilyframe, enumerable: true });
  define(G, '__lfe_take', { __proto__: null, value: () => { const text = out; out = ''; count = 0; return text; } });
  define(G, '__lfe_post', {
    __proto__: null,
    value: (text) => {
      const value = parse(text);
      if (listener !== null && first === next) give(value);
      else if (next - first < 1024) waiting[next++] = value;
      return '1';
    },
  });
})();

// WebAssembly as the V8 bridge gives it (src/v8world.rs runs this in every context: a page's, an iframe's realm, a
// worker's): V8's own WebAssembly, with what the world's limits ask of it and what a browser adds around it.
// - A module is compiled from bytes the bridge checked first (src/wasm.rs): its size within the world's bound, each
//   memory it defines given a maximum within the world's memory limit. compile and instantiate compile in the call
//   (the entry's time budget covers it; the promise settles at the next checkpoint), not on V8's threads behind it.
// - Every memory is counted in the world's memory (V8 itself counts none): one a script makes, one a module exports,
//   at its size; one a module keeps to itself (nothing outside sees it grow), at its maximum. Making one (or an
//   instance) or growing one from script is refused (RangeError) when the world has no room left for it; what modules
//   grow themselves the bridge checks while scripts run (over the limit, the script is stopped).
// - compileStreaming and instantiateStreaming take the bridge's Response (fetch's): type application/wasm, status ok.
// - __lily_wasm_adopt(module): the same compiled module as a Module of this realm (postMessage, structuredClone).
// `native` is the bridge's side; it is reachable from nothing but these functions.
(function (native) {
  'use strict';
  const WA = globalThis.WebAssembly;
  if (typeof WA !== 'object' || WA === null) return;
  const NativeModule = WA.Module, NativeInstance = WA.Instance, NativeMemory = WA.Memory;
  const nativeValidate = WA.validate, nativeGrow = NativeMemory.prototype.grow;
  const PAGE = 65536;
  // Each module's weight: { reserve: what an instance must find room for, hidden: what of it the instance keeps to
  // itself, names: its exported memories }.
  const weightOf = new WeakMap();
  const limited = native.limitPages() > 0;
  const tracked = new WeakSet();
  // The bridge counts a memory until it is collected.
  const collected = limited ? new FinalizationRegistry((id) => native.untrack(id)) : null;
  const count = (object, bytes) => {
    const id = native.track(object, bytes);
    if (id !== undefined) collected.register(object, id);
  };
  const exportsOf = Object.getOwnPropertyDescriptor(NativeInstance.prototype, 'exports').get;
  const memoryExports = (module) => (limited ? NativeModule.exports(module).filter((e) => e.kind === 'memory').map((e) => e.name) : []);
  function weigh(module, reserve, hidden) {
    weightOf.set(module, { reserve, hidden, names: memoryExports(module) });
  }
  // A memory counted in the world's memory from now on (once).
  function track(memory) {
    if (!limited || tracked.has(memory)) return;
    tracked.add(memory);
    count(memory, 0);
  }
  // An instance's memories counted: those it exports at their size, those it keeps at their maximum.
  function account(instance, module) {
    const w = limited && weightOf.get(module);
    if (!w) return;
    const exports = exportsOf.call(instance);
    for (const name of w.names) track(exports[name]);
    if (w.hidden > 0) count(instance, w.hidden);
  }
  const reserveOf = (module) => (weightOf.get(module) || { reserve: 0 }).reserve;
  const define = (o, name, value) => Object.defineProperty(o, name, { value, writable: true, enumerable: false, configurable: true });
  const thrown = (r, caller) => {
    const colon = r.indexOf(':');
    const kind = r.slice(0, colon), message = `${caller}: ${r.slice(colon + 1)}`;
    return kind === 'TypeError' ? new TypeError(message) : kind === 'RangeError' ? new RangeError(message) : new WA.CompileError(message);
  };
  // The module's bytes made ready, and its weight: [ArrayBuffer, reserve, hidden]; throws as the bridge says.
  function prepare(bytes, caller) {
    const r = native.prepare(bytes);
    if (typeof r === 'string') throw thrown(r, caller);
    return r;
  }
  // Throws a RangeError when the world has not `bytes` more of memory.
  function room(bytes, caller) {
    if (!(bytes > 0)) return;
    const left = native.room();
    if (left >= 0 && bytes > left) {
      throw new RangeError(`${caller}: Out of memory: ${bytes} bytes of WebAssembly memory would pass the world's memory limit (${left} bytes left).`);
    }
  }
  const isModule = (m) => m !== null && typeof m === 'object' && Object.prototype.toString.call(m) === '[object WebAssembly.Module]';
  const say = (text) => { try { globalThis.console.log('[wasm] ' + text); } catch {} };
  function compileNow(bytes, caller) {
    const t = native.trace ? native.now() : 0;
    const [buffer, reserve, hidden] = prepare(bytes, caller);
    const module = new NativeModule(buffer);
    weigh(module, reserve, hidden);
    if (native.trace) say(`${caller} compiled ${buffer.byteLength} bytes in ${(native.now() - t).toFixed(1)} ms`);
    return module;
  }
  function instantiateNow(module, imports, caller) {
    const t = native.trace ? native.now() : 0;
    room(reserveOf(module), caller);
    const instance = new NativeInstance(module, imports);
    account(instance, module);
    if (native.trace) {
      const exports = exportsOf.call(instance);
      const memories = NativeModule.exports(module).filter((e) => e.kind === 'memory').map((e) => `${e.name} ${exports[e.name].buffer.byteLength} bytes`);
      say(`${caller} instantiated in ${(native.now() - t).toFixed(1)} ms; memories: ${memories.join(', ') || 'none exported'}`);
    }
    return instance;
  }

  function Module(bytes) {
    if (new.target === undefined) throw new TypeError("WebAssembly.Module must be invoked with 'new'");
    const [buffer, reserve, hidden] = prepare(bytes, 'WebAssembly.Module()');
    const module = Reflect.construct(NativeModule, [buffer], new.target);
    weigh(module, reserve, hidden);
    return module;
  }
  function Instance(module, imports) {
    if (new.target === undefined) throw new TypeError("WebAssembly.Instance must be invoked with 'new'");
    if (isModule(module)) room(reserveOf(module), 'WebAssembly.Instance()');
    const instance = Reflect.construct(NativeInstance, [module, imports], new.target);
    if (isModule(module)) account(instance, module);
    return instance;
  }
  function Memory(descriptor) {
    if (new.target === undefined) throw new TypeError("WebAssembly.Memory must be invoked with 'new'");
    if (descriptor === null || (typeof descriptor !== 'object' && typeof descriptor !== 'function')) {
      throw new TypeError('WebAssembly.Memory(): Argument 0 must be a memory descriptor');
    }
    // Its members read once, in the JS API's order, into a descriptor of the bridge's.
    const d = {};
    for (const k of ['address', 'index', 'initial', 'maximum', 'minimum', 'pageSize', 'shared']) {
      const v = descriptor[k];
      if (v !== undefined) d[k] = v;
    }
    const big = typeof (d.initial ?? d.minimum) === 'bigint';
    const initial = Number(d.initial ?? d.minimum ?? 0);
    room(initial * PAGE, 'WebAssembly.Memory()');
    const limit = native.limitPages();
    if (limit > 0 && Number.isFinite(initial) && initial >= 0) {
      // Its maximum within the world's limit (never below its initial size: room has refused that already).
      const cap = Math.max(limit, Math.ceil(initial));
      if (d.maximum === undefined) {
        if (!d.shared) d.maximum = big ? BigInt(cap) : cap;
      } else if (Number(d.maximum) > cap) {
        d.maximum = big ? BigInt(cap) : cap;
      }
    }
    const memory = Reflect.construct(NativeMemory, [d], new.target);
    track(memory);
    return memory;
  }
  for (const [ours, theirs] of [[Module, NativeModule], [Instance, NativeInstance], [Memory, NativeMemory]]) {
    for (const k of Reflect.ownKeys(theirs)) {
      if (k === 'length' || k === 'name' || k === 'prototype') continue;
      Object.defineProperty(ours, k, Object.getOwnPropertyDescriptor(theirs, k));
    }
    Object.defineProperty(ours, 'prototype', { value: theirs.prototype, writable: false, enumerable: false, configurable: false });
    define(theirs.prototype, 'constructor', ours);
    Object.setPrototypeOf(ours, Object.getPrototypeOf(theirs));
    define(WA, theirs.name, ours);
  }
  define(NativeMemory.prototype, 'grow', {
    grow(delta) {
      const pages = Number(delta);
      if (Number.isFinite(pages) && pages > 0) room(pages * PAGE, 'WebAssembly.Memory.grow()');
      return Reflect.apply(nativeGrow, this, arguments);
    },
  }.grow);
  define(WA, 'validate', {
    validate(bytes) {
      const r = native.prepare(bytes);
      if (typeof r === 'string') {
        if (r.startsWith('TypeError:')) throw thrown(r, 'WebAssembly.validate()');
        return false;
      }
      return nativeValidate(r[0]);
    },
  }.validate);
  define(WA, 'compile', {
    compile(bytes) {
      // (the bytes are copied now, as the JS API asks: later changes to the buffer do not count)
      return new Promise((resolve) => resolve(compileNow(bytes, 'WebAssembly.compile()')));
    },
  }.compile);
  define(WA, 'instantiate', {
    instantiate(source, imports) {
      return new Promise((resolve) => {
        if (isModule(source)) {
          resolve(instantiateNow(source, imports, 'WebAssembly.instantiate()'));
          return;
        }
        const module = compileNow(source, 'WebAssembly.instantiate()');
        resolve({ module, instance: instantiateNow(module, imports, 'WebAssembly.instantiate()') });
      });
    },
  }.instantiate);
  // A Response's bytes, if it may be compiled (the JS API's "compile a potential WebAssembly response").
  async function responseBytes(source, caller) {
    const response = await source;
    const R = globalThis.Response;
    if (typeof R !== 'function' || !(response instanceof R)) throw new TypeError(`${caller}: Argument 0 must be provided and must be a Response`);
    const type = response.headers.get('content-type');
    if (type === null || type.replace(/^[\t ]+|[\t ]+$/g, '').toLowerCase() !== 'application/wasm') {
      throw new TypeError(`${caller}: Incorrect response MIME type. Expected 'application/wasm'.`);
    }
    if (response.type !== 'basic' && response.type !== 'cors' && response.type !== 'default') {
      throw new TypeError(`${caller}: Response must be CORS-same-origin`);
    }
    if (!response.ok) throw new TypeError(`${caller}: HTTP status code is not ok`);
    if (response.bodyUsed) throw new TypeError(`${caller}: Response body is already used`);
    return response.arrayBuffer();
  }
  define(WA, 'compileStreaming', {
    compileStreaming(source) {
      return responseBytes(source, 'WebAssembly.compileStreaming()').then((bytes) => compileNow(bytes, 'WebAssembly.compileStreaming()'));
    },
  }.compileStreaming);
  define(WA, 'instantiateStreaming', {
    instantiateStreaming(source, imports) {
      const caller = 'WebAssembly.instantiateStreaming()';
      return responseBytes(source, caller).then((bytes) => {
        const module = compileNow(bytes, caller);
        return { module, instance: instantiateNow(module, imports, caller) };
      });
    },
  }.instantiateStreaming);
  Object.defineProperty(globalThis, '__lily_wasm_adopt', {
    value: function adopt(module) {
      const r = native.adopt(module);
      if (typeof r === 'string') throw thrown(r, 'adopt');
      weigh(r[0], r[1], r[2]);
      return r[0];
    },
    writable: false,
    enumerable: false,
    configurable: true,
  });
});

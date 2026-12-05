// WebAssembly as the V8 bridge gives it (src/v8world.rs runs this in every context, a page's, an iframe's realm, a
// worker's, before any script of the page): V8's own WebAssembly, with what a world's memory limit asks of it.
// - A module is compiled from bytes the bridge checked first (src/wasm.rs): its size within the world's bound, each
//   memory it defines given a maximum within what the world can still reserve. The module counts for three times its
//   bytes while it lives. compile and instantiate compile in the call (the entry's time budget covers it).
// - Every memory is reserved at its maximum (V8 commits its pages only as it grows): what it declares, within half of
//   what is left and its initial size doubled or a sixteenth of the world's limit more (whichever is more); an
//   instance reserves its module's memories (a module that does not fit any more is made again within the room left).
//   What does not fit is a RangeError. Growing never passes a reservation, so WebAssembly never takes the world past
//   its limit. (Each memory takes at most half of the room left: the reservations together never pass the limit, no
//   module without a maximum starves the JS heap, and a module that wants more gets a RangeError, as in a browser out
//   of memory. A world without a limit, as VsCompiled's with LFJS_MEMORY_MB=0, keeps every module's own maximum.)
// - In a world with a limit, the buffers V8 reserves outside the world's allocator are not made: a resizable
//   ArrayBuffer, a growable SharedArrayBuffer. JSPI (WebAssembly.Suspending, promising), whose suspended stacks lie
//   outside every count, is not there at all.
// - compileStreaming and instantiateStreaming take the bridge's Response (fetch's): type application/wasm, status ok.
// - A Module's structured clone (postMessage, structuredClone): park and claim, handed over to the DOM natively.
// Everything here runs on functions taken before the page's first script (Reflect, Object, the error constructors,
// FinalizationRegistry's register): a page that replaces a built-in changes nothing of the accounting, which is native
// (`native` is reachable from nothing but these functions).
(function (native) { // NOSONAR: the script's value is this function, which v8world.rs (install_wasm) calls with the natives
  'use strict';
  const G = globalThis;
  const apply = Reflect.apply, construct = Reflect.construct, ownKeys = Reflect.ownKeys;
  const defineProperty = Object.defineProperty, getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
  const create = Object.create, getPrototypeOf = Object.getPrototypeOf, setPrototypeOf = Object.setPrototypeOf, freeze = Object.freeze;
  const TypeErrorC = TypeError, RangeErrorC = RangeError, PromiseC = Promise, NumberC = Number, BigIntC = BigInt, StringC = String;
  const numberIsFinite = Number.isFinite, numberIsNaN = Number.isNaN, MathMin = Math.min, MathCeil = Math.ceil, MathFloor = Math.floor;
  const then = Promise.prototype.then, toFixed = Number.prototype.toFixed;
  const indexOf = String.prototype.indexOf, slice = String.prototype.slice, startsWith = String.prototype.startsWith;
  const limited = native.limited;
  const define = (o, name, value) => defineProperty(o, name, { value, writable: true, enumerable: false, configurable: true });

  // ---- Buffers V8 reserves outside the world's allocator: not made in a world with a limit. ----
  // A constructor of ours in the intrinsic's place (the global and the prototype's constructor, so that nothing a page
  // holds leads to the intrinsic), the same otherwise: its prototype, its statics.
  function replaceConstructor(owner, name, Native, ours) {
    const keys = ownKeys(Native);
    for (let i = 0; i < keys.length; i++) {
      const k = keys[i];
      if (k === 'length' || k === 'name' || k === 'prototype') continue;
      defineProperty(ours, k, getOwnPropertyDescriptor(Native, k));
    }
    defineProperty(ours, 'name', { value: name, configurable: true });
    defineProperty(ours, 'length', { value: Native.length, configurable: true });
    defineProperty(ours, 'prototype', { value: Native.prototype, writable: false, enumerable: false, configurable: false });
    define(Native.prototype, 'constructor', ours);
    setPrototypeOf(ours, getPrototypeOf(Native));
    define(owner, name, ours);
  }
  if (limited) {
    for (const [name, what] of [['ArrayBuffer', 'resizable'], ['SharedArrayBuffer', 'growable']]) {
      const Native = G[name];
      if (typeof Native !== 'function') continue;
      const ours = function (length, options) {
        if (new.target === undefined) throw new TypeErrorC(`Constructor ${name} requires 'new'`);
        // (maxByteLength read once: a buffer without one is made as the page asked, by V8 alone)
        if (options !== null && (typeof options === 'object' || typeof options === 'function') && options.maxByteLength !== undefined) {
          throw new RangeErrorC(`${name}(): a ${what} buffer reserves memory outside the world's memory limit, so it is not made in a world with a limit (LFJS_MEMORY_MB)`);
        }
        return construct(Native, [length], new.target);
      };
      replaceConstructor(G, name, Native, ours);
    }
  }

  const WA = G.WebAssembly;
  if (typeof WA !== 'object' || WA === null) return;
  // JSPI: each suspended call keeps a stack of its own, outside the heap and every count.
  delete WA.Suspending;
  delete WA.promising;
  delete WA.SuspendError;
  const NativeModule = WA.Module, NativeInstance = WA.Instance, NativeMemory = WA.Memory;
  const CompileErrorC = WA.CompileError;
  const nativeValidate = WA.validate, moduleExports = NativeModule.exports;
  const exportsOf = getOwnPropertyDescriptor(NativeInstance.prototype, 'exports').get;
  const memoryBuffer = getOwnPropertyDescriptor(NativeMemory.prototype, 'buffer').get;
  const byteLength = getOwnPropertyDescriptor(G.ArrayBuffer.prototype, 'byteLength').get;
  const PAGE = 65536;
  // What the world reserved, given back when the object it was for is collected.
  const registry = new FinalizationRegistry(native.uncount);
  const register = FinalizationRegistry.prototype.register;
  const count = (object, bytes) => {
    const id = native.count(bytes);
    if (id !== undefined) apply(register, registry, [object, id]);
  };
  const thrown = (r, caller) => {
    const colon = apply(indexOf, r, [':']);
    const kind = apply(slice, r, [0, colon]), message = `${caller}: ${apply(slice, r, [colon + 1])}`;
    return kind === 'TypeError' ? new TypeErrorC(message) : kind === 'RangeError' ? new RangeErrorC(message) : new CompileErrorC(message);
  };
  // Throws a RangeError when the world has not `bytes` more of memory.
  function room(bytes, caller) {
    if (!(bytes > 0)) return;
    const left = native.room();
    if (left >= 0 && bytes > left) {
      throw new RangeErrorC(`${caller}: Out of memory: ${bytes} bytes of WebAssembly memory would pass the world's memory limit (${left} bytes left).`);
    }
  }
  const say = (text) => { try { G.console.log('[wasm] ' + text); } catch {} };
  const ms = (t) => apply(toFixed, native.now() - t, [1]);
  // A module from bytes, counted while it lives.
  function compileNow(bytes, caller, newTarget) {
    const t = native.trace ? native.now() : 0;
    const r = native.prepare(bytes, false);
    if (typeof r === 'string') throw thrown(r, caller);
    const module = construct(NativeModule, [r[0]], newTarget || NativeModule);
    count(module, r[1]);
    if (native.trace) say(`${caller} compiled ${apply(byteLength, r[0], [])} bytes in ${ms(t)} ms`);
    return module;
  }
  // An instance, its module's memories reserved at their maximum first (read from the module's own slots; a module that
  // does not fit any more made again within the room left: native.fit). What is not a module V8 refuses itself.
  function instantiateNow(module, imports, caller, newTarget) {
    const t = native.trace ? native.now() : 0;
    let reserve = 0;
    if (limited) {
      const r = native.fit(module);
      if (typeof r === 'string') throw thrown(r, caller);
      if (r !== undefined) {
        if (r[2] > 0) count(r[0], r[2]);
        module = r[0];
        reserve = r[1];
      }
    }
    const instance = construct(NativeInstance, [module, imports], newTarget || NativeInstance);
    if (reserve > 0) count(instance, reserve);
    if (native.trace) {
      const exports = apply(exportsOf, instance, []), list = apply(moduleExports, NativeModule, [module]);
      let memories = '';
      for (let i = 0; i < list.length; i++) {
        if (list[i].kind === 'memory') memories += ` ${list[i].name} ${apply(byteLength, apply(memoryBuffer, exports[list[i].name], []), [])} bytes`;
      }
      say(`${caller} instantiated in ${ms(t)} ms; reserved ${reserve} bytes; memories:${memories || ' none exported'}`);
    }
    return instance;
  }

  function Module(bytes) {
    if (new.target === undefined) throw new TypeErrorC("WebAssembly.Module must be invoked with 'new'");
    return compileNow(bytes, 'WebAssembly.Module()', new.target);
  }
  function Instance(module, imports) {
    if (new.target === undefined) throw new TypeErrorC("WebAssembly.Instance must be invoked with 'new'");
    return instantiateNow(module, imports, 'WebAssembly.Instance()', new.target);
  }
  // A descriptor's members read once each, as the JS API reads them, into primitives on an object of ours without a
  // prototype (V8 finds nothing of the page's there, and converts nothing twice).
  const MEMORY_MEMBERS = ['address', 'index', 'initial', 'maximum', 'minimum', 'pageSize', 'shared'];
  function Memory(descriptor) {
    if (new.target === undefined) throw new TypeErrorC("WebAssembly.Memory must be invoked with 'new'");
    if (descriptor === null || (typeof descriptor !== 'object' && typeof descriptor !== 'function')) {
      throw new TypeErrorC('WebAssembly.Memory(): Argument 0 must be a memory descriptor');
    }
    const d = create(null);
    for (let i = 0; i < MEMORY_MEMBERS.length; i++) {
      const k = MEMORY_MEMBERS[i];
      const v = descriptor[k];
      if (v === undefined) continue;
      d[k] = k === 'shared' ? !!v : k === 'address' || k === 'index' ? StringC(v) : typeof v === 'bigint' ? v : NumberC(v);
    }
    let reserve = 0;
    if (limited) {
      const first = d.initial !== undefined ? d.initial : d.minimum;
      const big = typeof first === 'bigint';
      const initial = NumberC(first !== undefined ? first : 0);
      if (numberIsFinite(initial) && initial >= 0) {
        room(initial * PAGE, 'WebAssembly.Memory()');
        // Its maximum within what the world can still reserve (native.clampPages), never below its initial size: reserved.
        const cap = native.clampPages(MathCeil(initial));
        const declared = d.maximum === undefined ? Infinity : NumberC(d.maximum);
        // (a shared memory without a maximum, or a maximum that is no number: V8's own TypeError)
        if (!numberIsNaN(declared) && !(d.shared && d.maximum === undefined)) {
          const max = MathFloor(MathMin(declared, cap));
          if (max !== declared) d.maximum = big ? BigIntC(max) : max;
          reserve = max * PAGE;
          room(reserve, 'WebAssembly.Memory()');
        }
      }
    }
    const memory = construct(NativeMemory, [d], new.target);
    if (reserve > 0) count(memory, reserve);
    return memory;
  }
  replaceConstructor(WA, 'Module', NativeModule, Module);
  replaceConstructor(WA, 'Instance', NativeInstance, Instance);
  replaceConstructor(WA, 'Memory', NativeMemory, Memory);
  define(WA, 'validate', {
    validate(bytes) {
      const r = native.prepare(bytes, true);
      if (typeof r === 'string') {
        if (apply(startsWith, r, ['TypeError:'])) throw thrown(r, 'WebAssembly.validate()');
        return false;
      }
      return apply(nativeValidate, WA, [r[0]]);
    },
  }.validate);
  define(WA, 'compile', {
    compile(bytes) {
      // (the bytes are copied now, as the JS API asks: later changes to the buffer do not count)
      return new PromiseC((resolve) => resolve(compileNow(bytes, 'WebAssembly.compile()')));
    },
  }.compile);
  define(WA, 'instantiate', {
    instantiate(source, imports) {
      return new PromiseC((resolve) => {
        if (native.reserveOf(source) >= 0) {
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
    const R = G.Response;
    if (typeof R !== 'function' || !(response instanceof R)) throw new TypeErrorC(`${caller}: Argument 0 must be provided and must be a Response`);
    const type = response.headers.get('content-type');
    if (type === null || !/^[\t ]*application\/wasm[\t ]*$/i.test(type)) {
      throw new TypeErrorC(`${caller}: Incorrect response MIME type. Expected 'application/wasm'.`);
    }
    if (response.type !== 'basic' && response.type !== 'cors' && response.type !== 'default') {
      throw new TypeErrorC(`${caller}: Response must be CORS-same-origin`);
    }
    if (!response.ok) throw new TypeErrorC(`${caller}: HTTP status code is not ok`);
    if (response.bodyUsed) throw new TypeErrorC(`${caller}: Response body is already used`);
    return response.arrayBuffer();
  }
  define(WA, 'compileStreaming', {
    compileStreaming(source) {
      return apply(then, responseBytes(source, 'WebAssembly.compileStreaming()'), [(bytes) => compileNow(bytes, 'WebAssembly.compileStreaming()')]);
    },
  }.compileStreaming);
  define(WA, 'instantiateStreaming', {
    instantiateStreaming(source, imports) {
      const caller = 'WebAssembly.instantiateStreaming()';
      return apply(then, responseBytes(source, caller), [(bytes) => {
        const module = compileNow(bytes, caller);
        return { module, instance: instantiateNow(module, imports, caller) };
      }]);
    },
  }.instantiateStreaming);
  // A Module's structured clone (postMessage, structuredClone), handed over to this context's DOM natively (its
  // `__dom.wasm()`), never put on a global (the audit of lily/wasm-canvas, E7: a worker replaced the old global and was
  // handed the page's own Module). park(module): the token its compiled code waits under natively for the realm the
  // message goes to (undefined for what is not a module, null when the world refuses); claim(token): a Module of this
  // context of that code, counted while it lives (undefined for a token that names none); release(token): the parked
  // code forgotten, for a message that was not sent or that this realm dropped unread.
  native.handOver(freeze({
    __proto__: null,
    park(module) { return native.park(module); },
    release(token) { native.release(token); },
    claim(token) {
      const r = native.claim(token);
      if (r === undefined) return undefined;
      count(r[0], r[1]);
      return r[0];
    },
  }));
});

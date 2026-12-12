'use strict';
// contextBridge across processes: what a preload that runs in the main process (a non-sandboxed one, node-preload.cjs)
// exposes with `contextBridge.exposeInMainWorld` is given to the page as Electron's contextBridge gives it to the main
// world: plain values copied, functions and promises proxied.
//
// The same function runs in Node (the main process) and in the page (its source text is put in the window's preload,
// as the codec's): it must not use anything but the language itself. Each side makes one, `side` its letter ('m' the
// main process, 'p' the page), so the ids it gives are its own.
//
// On the wire, the codec's values (codec.cjs) and two more tags:
//   {$:'bfn',id}  a function of the side whose letter starts `id`: called on that side
//   {$:'bp',id}   a promise of that side: settled by a `bridge-settle` message {t, id, ok, v}
// A call from the page to a function of the main process is synchronous, as Electron's (the transport's `call`, the
// page's `sendSync` request `bridge-call`), and returns its value or throws its error. A call from the main process to a
// function of the page (a callback the page passed in) is a message (`bridge-callback`) that returns undefined at once.
// Differences from Electron's contextBridge, said in docs/electron-compat.md: an object's getters are read when it is
// sent, a cycle arrives as undefined, and a function's value returned from the page to the main process is lost.

function unboundBridge(codec, side, transport) {
  'use strict';
  const toString = Object.prototype.toString;
  const local = new Map(); // id -> { fn, self }
  const localIds = new WeakMap(); // function -> id
  const remoteFns = new Map(); // id -> proxy function
  const remoteIds = new WeakMap(); // proxy function -> id
  const pending = new Map(); // id of a remote promise -> { resolve, reject }
  let next = 1;

  const fnId = (fn, self) => {
    const back = remoteIds.get(fn);
    if (back) return back;
    let id = localIds.get(fn);
    if (!id) {
      id = `${side}${next++}`;
      localIds.set(fn, id);
      local.set(id, { fn, self });
    }
    return id;
  };
  const safe = (v) => {
    try {
      return encode(v, new Set());
    } catch {
      return codec.encode(String(v));
    }
  };

  function encode(value, seen, self) {
    if (typeof value === 'function') return { $: 'bfn', id: fnId(value, self) };
    if (value === null || typeof value !== 'object') return codec.encode(value);
    if (typeof value.then === 'function' && toString.call(value) === '[object Promise]') {
      const id = `${side}${next++}`;
      value.then(
        (v) => transport.post({ t: 'bridge-settle', id, ok: true, v: safe(v) }),
        (e) => transport.post({ t: 'bridge-settle', id, ok: false, v: safe(e) }),
      );
      return { $: 'bp', id };
    }
    if (seen.has(value)) return { $: 'undef' };
    const tag = toString.call(value).slice(8, -1);
    if (!Array.isArray(value) && tag !== 'Object') return codec.encode(value);
    seen.add(value);
    try {
      if (Array.isArray(value)) {
        const out = new Array(value.length);
        for (let i = 0; i < value.length; i++) out[i] = encode(value[i], seen, value);
        return out;
      }
      const out = {};
      for (const key of Object.keys(value)) {
        let v;
        try {
          v = value[key];
        } catch {
          continue;
        }
        if (typeof v === 'symbol') continue;
        out[key] = encode(v, seen, value);
      }
      return Object.prototype.hasOwnProperty.call(out, '$') ? { $: 'obj', v: out } : out;
    } finally {
      seen.delete(value);
    }
  }

  const members = (o) => {
    const out = {};
    for (const key of Object.keys(o)) out[key] = decode(o[key]);
    return out;
  };
  const remoteFn = (id) => {
    const own = local.get(id);
    if (own) return own.fn;
    let fn = remoteFns.get(id);
    if (!fn) {
      fn = function (...args) {
        const answer = transport.call(id, args.map((a) => encode(a, new Set())));
        if (!answer) return undefined;
        if (answer.e !== undefined) throw decode(answer.e);
        return decode(answer.v);
      };
      remoteFns.set(id, fn);
      remoteIds.set(fn, id);
    }
    return fn;
  };
  const remotePromise = (id) => new Promise((resolve, reject) => pending.set(id, { resolve, reject }));

  function decode(v) {
    if (v === null || typeof v !== 'object') return v;
    if (Array.isArray(v)) return v.map(decode);
    switch (v.$) {
      case undefined:
        return members(v);
      case 'obj':
        return members(v.v);
      case 'bfn':
        return remoteFn(String(v.id));
      case 'bp':
        return remotePromise(String(v.id));
      default:
        return codec.decode(v);
    }
  }

  /** A call of one of this side's functions from the other (`args` encoded): `{ v }` its value, or `{ e }` its error. */
  function call(id, args) {
    const entry = local.get(String(id));
    if (!entry) return { e: codec.encode(new Error(`contextBridge: the function ${id} is gone`)) };
    try {
      const result = entry.fn.apply(entry.self, (Array.isArray(args) ? args : []).map(decode));
      return { v: encode(result, new Set()) };
    } catch (e) {
      return { e: safe(e) };
    }
  }

  /** A message of the bridge from the other side (`bridge-settle`, `bridge-callback`); false if it is none. */
  function handle(msg) {
    switch (msg && msg.t) {
      case 'bridge-settle': {
        const p = pending.get(String(msg.id));
        if (!p) return true;
        pending.delete(String(msg.id));
        if (msg.ok) p.resolve(decode(msg.v));
        else p.reject(decode(msg.v));
        return true;
      }
      case 'bridge-callback': {
        const answer = call(msg.id, msg.a);
        if (answer.e !== undefined) console.error(decode(answer.e));
        return true;
      }
    }
    return false;
  }

  /** Everything dropped: this side's functions are no longer callable, and its promises never settle. */
  function dispose() {
    local.clear();
    remoteFns.clear();
    pending.clear();
  }

  return { encode: (v) => encode(v, new Set()), decode, call, handle, dispose };
}

module.exports = { unboundBridge };

'use strict';
// The values Electron's IPC carries (the structured clone's types: what `ipcRenderer.send`, `invoke`, `webContents.send`
// and a MessagePort's `postMessage` take), written as JSON and read back the same on the other side.
//
// The same function runs in Node (the main process, a utility process) and in the page (the preload runtime receives
// its source text): it must not use anything but the language itself, and is given the base64 functions of its side.
//
// JSON keeps strings, finite numbers, booleans, null, arrays and plain objects. The rest is written as an object
// tagged with a `$` member:
//   {$:'undef'}  {$:'num',v:'NaN'|'Infinity'|'-Infinity'|'-0'}  {$:'big',v:'123'}
//   {$:'u8',d:base64}  {$:'ta',t:'Float32Array',d:base64}  {$:'ab',d:base64}  {$:'dv',d:base64}
//   {$:'date',v:ms}  {$:'re',s:source,f:flags}  {$:'map',v:[[k,v]…]}  {$:'set',v:[…]}
//   {$:'err',n:name,m:message,s:stack,c:code}  {$:'obj',v:{…}} (a plain object that has a `$` member of its own)
// Differences from the structured clone, said in docs/electron-compat.md: a function or a symbol in an object is left
// out (the clone throws), shared references arrive as copies, and a cycle throws.

function unboundCodec(base64) {
  const toString = Object.prototype.toString;
  const TYPED = {
    __proto__: null,
    Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array, Float32Array, Float64Array,
    BigInt64Array: typeof BigInt64Array === 'function' ? BigInt64Array : undefined,
    BigUint64Array: typeof BigUint64Array === 'function' ? BigUint64Array : undefined,
  };
  const bytesOf = (view) => new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
  const tagOf = (value) => toString.call(value).slice(8, -1);

  function encode(value, seen) {
    switch (typeof value) {
      case 'string':
      case 'boolean':
        return value;
      case 'number':
        if (Number.isNaN(value)) return { $: 'num', v: 'NaN' };
        if (value === Infinity) return { $: 'num', v: 'Infinity' };
        if (value === -Infinity) return { $: 'num', v: '-Infinity' };
        if (value === 0 && 1 / value < 0) return { $: 'num', v: '-0' };
        return value;
      case 'undefined':
      case 'function':
      case 'symbol':
        return { $: 'undef' };
      case 'bigint':
        return { $: 'big', v: value.toString() };
    }
    if (value === null) return null;
    if (!seen) seen = new Set();
    if (seen.has(value)) throw new TypeError('unbound-electron: a value that contains itself cannot be sent');
    seen.add(value);
    try {
      if (Array.isArray(value)) {
        const out = new Array(value.length);
        for (let i = 0; i < value.length; i++) out[i] = encode(value[i], seen);
        return out;
      }
      if (ArrayBuffer.isView(value)) {
        const tag = tagOf(value);
        if (tag === 'DataView') return { $: 'dv', d: base64.encode(bytesOf(value)) };
        // (Node's Buffer is a Uint8Array: it arrives as one, as Electron delivers it.)
        if (tag === 'Uint8Array') return { $: 'u8', d: base64.encode(bytesOf(value)) };
        return { $: 'ta', t: tag, d: base64.encode(bytesOf(value)) };
      }
      const tag = tagOf(value);
      switch (tag) {
        case 'ArrayBuffer':
        case 'SharedArrayBuffer':
          return { $: 'ab', d: base64.encode(new Uint8Array(value)) };
        case 'Date': {
          const t = value.getTime();
          return { $: 'date', v: Number.isNaN(t) ? null : t };
        }
        case 'RegExp':
          return { $: 're', s: value.source, f: value.flags };
        case 'Map': {
          const out = [];
          for (const [k, v] of value) out.push([encode(k, seen), encode(v, seen)]);
          return { $: 'map', v: out };
        }
        case 'Set': {
          const out = [];
          for (const v of value) out.push(encode(v, seen));
          return { $: 'set', v: out };
        }
        case 'Error':
          return {
            $: 'err',
            n: String(value.name),
            m: String(value.message),
            s: typeof value.stack === 'string' ? value.stack : undefined,
            c: value.code === undefined ? undefined : encode(value.code, seen),
          };
        case 'Boolean':
        case 'Number':
        case 'String':
          return encode(value.valueOf(), seen);
      }
      const out = {};
      const keys = Object.keys(value);
      for (let i = 0; i < keys.length; i++) {
        const v = value[keys[i]];
        if (typeof v === 'function' || typeof v === 'symbol') continue;
        out[keys[i]] = encode(v, seen);
      }
      return Object.prototype.hasOwnProperty.call(out, '$') ? { $: 'obj', v: out } : out;
    } finally {
      seen.delete(value);
    }
  }

  function decodeObject(o) {
    const out = {};
    const keys = Object.keys(o);
    for (let i = 0; i < keys.length; i++) {
      const v = decode(o[keys[i]]);
      // (A member that was undefined is there, as the structured clone keeps it.)
      out[keys[i]] = v;
    }
    return out;
  }

  function decode(v) {
    if (v === null || typeof v !== 'object') return v;
    if (Array.isArray(v)) {
      const out = new Array(v.length);
      for (let i = 0; i < v.length; i++) out[i] = decode(v[i]);
      return out;
    }
    switch (v.$) {
      case undefined:
        return decodeObject(v);
      case 'undef':
        return undefined;
      case 'num':
        return v.v === 'NaN' ? Number.NaN : v.v === 'Infinity' ? Infinity : v.v === '-Infinity' ? -Infinity : -0;
      case 'big':
        return BigInt(v.v);
      case 'u8':
        return base64.decode(v.d);
      case 'ta': {
        const C = TYPED[v.t] || Uint8Array;
        const bytes = base64.decode(v.d);
        // (Copied to a buffer of its own, aligned for its type.)
        const buffer = new ArrayBuffer(bytes.byteLength);
        new Uint8Array(buffer).set(bytes);
        return new C(buffer, 0, bytes.byteLength / (C.BYTES_PER_ELEMENT || 1));
      }
      case 'ab': {
        const bytes = base64.decode(v.d);
        const buffer = new ArrayBuffer(bytes.byteLength);
        new Uint8Array(buffer).set(bytes);
        return buffer;
      }
      case 'dv': {
        const bytes = base64.decode(v.d);
        const buffer = new ArrayBuffer(bytes.byteLength);
        new Uint8Array(buffer).set(bytes);
        return new DataView(buffer);
      }
      case 'date':
        return new Date(v.v === null ? Number.NaN : v.v);
      case 're':
        return new RegExp(v.s, v.f);
      case 'map': {
        const m = new Map();
        for (const [k, x] of v.v) m.set(decode(k), decode(x));
        return m;
      }
      case 'set': {
        const s = new Set();
        for (const x of v.v) s.add(decode(x));
        return s;
      }
      case 'err': {
        const C = { Error, TypeError, RangeError, SyntaxError, ReferenceError, EvalError, URIError }[v.n] || Error;
        const e = new C(v.m);
        if (C === Error && v.n !== 'Error') e.name = v.n;
        if (v.s !== undefined) e.stack = v.s;
        if (v.c !== undefined) e.code = decode(v.c);
        return e;
      }
      case 'obj':
        return decodeObject(v.v);
      default:
        return decodeObject(v);
    }
  }

  return {
    encode: (value) => encode(value, null),
    decode,
    /** A list of arguments, each encoded. */
    encodeArgs: (args) => {
      const out = new Array(args.length);
      for (let i = 0; i < args.length; i++) out[i] = encode(args[i], null);
      return out;
    },
    decodeArgs: (args) => (Array.isArray(args) ? args.map(decode) : []),
  };
}

/** Node's base64 (Buffer), for the main process and utility processes. */
const nodeBase64 = {
  encode: (bytes) => Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64'),
  decode: (text) => {
    const b = Buffer.from(text, 'base64');
    // A Uint8Array of its own (not a view of Buffer's shared pool), as a renderer's arrives in Electron's main process.
    const out = new Uint8Array(b.byteLength);
    out.set(b);
    return out;
  },
};

module.exports = { unboundCodec, codec: unboundCodec(nodeBase64) };

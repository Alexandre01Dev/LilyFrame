  // ---- Workers: a dedicated worker's global scope in a realm of its own that holds no object of the realm that made it
  // (C2, security audit of 2026-11-25: a worker given the page's own setTimeout, fetch or navigator reached the page's
  // global through their constructor, and with it everything the page was granted). The engine makes the realm
  // (__lily_new_worker_realm) with a native DOM of its own and runs this same script there in worker mode
  // (`workerOptions`); its event loop is pumped by the realm that made it, on the same clock. What passes between them
  // is a string: messages are serialized here and carried by the bridge's native message ports (ports.rs), the realm
  // that sends known natively, never by the message. A MessagePort transferred to or from a worker becomes such a native
  // port on both sides. A worker reads no capability (`lily.capabilities` is `{}` there) and the bridge refuses it
  // natively the host's files, programs, clipboard and opener (trust.rs). ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global allowConstruct:writable, sendNative:writable, closeNative:writable, portPoll:writable */
  /* global portsPending:writable, workersDue:writable, clock:writable, clockLive:writable, unhandledError:writable */

  // ---- Serialization (HTML's structured serialization, to a string): a JSON head of tagged nodes, then the bytes of the
  // ArrayBuffers, Blobs, ImageData and ImageBitmaps one after the other as binary strings. ----
  // What the canvas's and WebAssembly's objects become (audit of lily/wasm-canvas, E7: a worker given the page's own
  // OffscreenCanvas, ImageBitmap or Module reached the page's global through their constructors): their contents copied
  // by the bridge, natively, and objects of the receiving realm's own made of them there. An ImageData or ImageBitmap
  // passes as its size and its pixels. A Module passes as a random token for its compiled code, parked natively
  // (src/wasm.js, V8's bridge only) and claimed once by the receiving realm. An OffscreenCanvas (transferred only) passes
  // as its size and, when it shows in a canvas element (transferControlToOffscreen), the id of a native port to the realm
  // that holds the element: the realm that draws sends its frames there (0864-canvas.js), and never holds the element.
  //
  // The message is written as text by the bridge itself, from primitives, with built-ins taken as the DOM starts (the
  // check of lily/wasm-canvas, N2: a page that replaced JSON.stringify, Array.prototype.push or a typed array's getters
  // read what the bridge wrote of a message, an ImageBitmap's pixels among it, and changed it, its taint among it). The
  // page's own values are read as a structured clone reads them (their properties, their getters, their iterators of
  // Maps and Sets), and nothing of the bridge's is handed to a function the page may have replaced. Two facts go to
  // ports.rs beside the text, never in it: whether a bitmap of the message may not be read back (`tainted`: the receiving
  // bridge then taints every bitmap of the message, whatever its text says), and the tokens of its Modules (`modules`:
  // given back when ports.rs drops the message, N3).
  const S = Object.freeze({
    __proto__: null,
    apply: Reflect.apply, keys: Object.keys, isArray: Array.isArray, isView: ArrayBuffer.isView, isInteger: Number.isInteger,
    tagOf: Object.prototype.toString, mapGet: Map.prototype.get, mapSet: Map.prototype.set, mapHas: Map.prototype.has,
    mapForEach: Map.prototype.forEach, setHas: Set.prototype.has, setAdd: Set.prototype.add, setForEach: Set.prototype.forEach,
    wmGet: WeakMap.prototype.get, wmSet: WeakMap.prototype.set, getTime: Date.prototype.getTime,
    boolValue: Boolean.prototype.valueOf, numValue: Number.prototype.valueOf, strValue: String.prototype.valueOf,
    bigValue: typeof BigInt === 'function' ? BigInt.prototype.valueOf : null, bigString: typeof BigInt === 'function' ? BigInt.prototype.toString : null,
    slice: String.prototype.slice, indexOf: String.prototype.indexOf, charCodeAt: String.prototype.charCodeAt, fromCharCode: String.fromCharCode,
    U8: Uint8Array, U8C: Uint8ClampedArray, AB: ArrayBuffer,
    byteLength: Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), 'byteLength').get,
  });
  // A byte array's (a typed array of bytes) binary string, read natively (no getter of the page's on the way).
  function binaryOfView(view) {
    if (nativeBinary) return nativeBinary(view);
    const n = S.apply(S.byteLength, view, []);
    let s = '';
    for (let i = 0; i < n; i++) s += S.fromCharCode(view[i]);
    return s;
  }
  // A binary string's bytes as a new ArrayBuffer.
  function bufferOfBinary(s) {
    if (nativeBytes) return nativeBytes(s);
    const buffer = new S.AB(s.length);
    const u8 = new S.U8(buffer);
    for (let i = 0; i < s.length; i++) u8[i] = S.apply(S.charCodeAt, s, [i]);
    return buffer;
  }
  const quote = (s) => hostStringify('' + s);
  const SERIAL_DEPTH = 512;
  // The message's text and what goes beside it to ports.rs: { head, body, header (the native header after its "from"),
  // commit (once it is posted: the canvases and bitmaps transferred leave this realm), abort (it was not: the ports made
  // for it closed, its Modules given back) }. `error`: the head of a worker's uncaught error instead of a message's kind.
  function serializeMessage(message, transferList, error) {
    const list = transferList && typeof transferList === 'object' && !S.isArray(transferList) && 'transfer' in transferList ? transferList.transfer : transferList;
    const transferPorts = new Set(), transferBitmaps = new Set(), transferOffscreens = new Set();
    for (const t of list || []) {
      if (t instanceof MessagePort) {
        if (S.apply(S.setHas, transferPorts, [t])) throw fail('DataCloneError', 'A MessagePort is transferred twice.');
        S.apply(S.setAdd, transferPorts, [t]);
      } else if (bitmapSlots.has(t)) {
        if (S.apply(S.setHas, transferBitmaps, [t])) throw fail('DataCloneError', 'An ImageBitmap is transferred twice.');
        if (!bitmapSlots.get(t).px) throw fail('DataCloneError', 'An ImageBitmap could not be transferred because it was detached.');
        S.apply(S.setAdd, transferBitmaps, [t]);
      } else if (offscreenSlots.has(t)) {
        if (S.apply(S.setHas, transferOffscreens, [t])) throw fail('DataCloneError', 'An OffscreenCanvas is transferred twice.');
        const r = offscreenSlots.get(t);
        if (r.detached) throw fail('DataCloneError', 'An OffscreenCanvas could not be transferred because it was detached.');
        if (r.context) throw fail('InvalidStateError', 'An OffscreenCanvas could not be transferred because it had a rendering context.');
        S.apply(S.setAdd, transferOffscreens, [t]);
      } else if (!(t instanceof ArrayBuffer)) throw fail('DataCloneError', 'Only MessagePorts, ArrayBuffers, ImageBitmaps and OffscreenCanvases are transferred.');
    }
    const memory = new Map(); // a value of the page's -> its index in the message
    const portIds = new Map(); // a port -> its native id, made once
    const madePorts = new Set(); // the frames' ports made for this message (closed if it is not sent)
    const parked = new Set(); // its Modules' tokens (given back if it is not sent)
    let next = 0, body = '', lengths = '', chunks = 0, transfers = '', modules = '', tainted = false;
    const ids = []; // the native ports transferred, in the order of `transfers`
    const chunk = (s) => { body += s; lengths += (chunks ? ',' : '') + s.length; return chunks++; };
    const transfer = (id) => { transfers += (transfers ? ',' : '') + quote(id); ids[ids.length] = '' + id; };
    const pairs = (v, d) => {
      const ks = S.keys(v);
      let p = '';
      for (let k = 0; k < ks.length; k++) p += (k ? ',' : '') + '[' + quote(ks[k]) + ',' + node(v[ks[k]], d) + ']';
      return p;
    };
    const node = (v, depth) => {
      if (v === undefined) return '{"u":1}';
      if (v === null) return 'null';
      const type = typeof v;
      if (type === 'boolean') return v ? 'true' : 'false';
      if (type === 'string') return hostStringify(v);
      if (type === 'number') {
        if (numberIsNaN(v)) return '{"n":"NaN"}';
        if (v === Infinity) return '{"n":"Infinity"}';
        if (v === -Infinity) return '{"n":"-Infinity"}';
        if (v === 0 && 1 / v < 0) return '{"n":"-0"}';
        return hostStringify(v);
      }
      if (type === 'bigint') return '{"g":' + quote(S.apply(S.bigString, v, [])) + '}';
      if (type === 'symbol') throw fail('DataCloneError', 'A symbol could not be cloned.');
      if (S.apply(S.mapHas, memory, [v])) return '{"r":' + S.apply(S.mapGet, memory, [v]) + '}';
      if (type === 'function') throw fail('DataCloneError', `${v.name || 'A function'} could not be cloned.`);
      if (depth > SERIAL_DEPTH) throw fail('DataCloneError', 'The message is nested too deeply.');
      if (idOf(v) !== undefined || v === G) throw fail('DataCloneError', 'A DOM node could not be cloned.');
      const i = next++;
      S.apply(S.mapSet, memory, [v, i]);
      const d = depth + 1;
      const tag = S.apply(S.tagOf, v, []);
      if (v instanceof MessagePort) {
        if (!S.apply(S.setHas, transferPorts, [v])) throw fail('DataCloneError', 'A MessagePort could not be cloned without being transferred.');
        const id = exportPort(v);
        S.apply(S.mapSet, portIds, [v, id]);
        transfer(id);
        return '{"t":"P","i":' + i + ',"id":' + quote(id) + '}';
      }
      switch (tag) {
        case '[object ArrayBuffer]': return '{"t":"B","i":' + i + ',"d":' + chunk(binaryOfView(new S.U8(v))) + '}';
        case '[object Array]': {
          const l = v.length;
          return '{"t":"A","i":' + i + ',"l":' + (typeof l === 'number' && l >= 0 && l <= 4294967295 ? hostStringify(l) : '0') + ',"p":[' + pairs(v, d) + ']}';
        }
        case '[object Map]': {
          let e = '', n = 0;
          S.apply(S.mapForEach, v, [(x, k) => { e += (n++ ? ',' : '') + '[' + node(k, d) + ',' + node(x, d) + ']'; }]);
          return '{"t":"M","i":' + i + ',"e":[' + e + ']}';
        }
        case '[object Set]': {
          let e = '', n = 0;
          S.apply(S.setForEach, v, [(x) => { e += (n++ ? ',' : '') + node(x, d); }]);
          return '{"t":"S","i":' + i + ',"e":[' + e + ']}';
        }
        case '[object Date]': return '{"t":"D","i":' + i + ',"v":' + hostStringify(S.apply(S.getTime, v, [])) + '}';
        case '[object RegExp]': return '{"t":"R","i":' + i + ',"s":' + quote(hostStringOf(v.source)) + ',"f":' + quote(hostStringOf(v.flags)) + '}';
        case '[object Boolean]': return '{"t":"W","i":' + i + ',"k":"b","v":' + (S.apply(S.boolValue, v, []) ? 'true' : 'false') + '}';
        case '[object Number]': return '{"t":"W","i":' + i + ',"k":"n","v":' + node(S.apply(S.numValue, v, []), d) + '}';
        case '[object String]': return '{"t":"W","i":' + i + ',"k":"s","v":' + quote(S.apply(S.strValue, v, [])) + '}';
        case '[object BigInt]': return '{"t":"W","i":' + i + ',"k":"g","v":' + quote(S.apply(S.bigString, S.apply(S.bigValue, v, []), [])) + '}';
        case '[object Error]':
          return '{"t":"E","i":' + i + ',"n":' + quote(hostStringOf(v.name)) + ',"m":' + quote(hostStringOf(v.message)) + ',"s":' + quote(v.stack ? hostStringOf(v.stack) : '') + '}';
        default: break;
      }
      if (S.isView(v)) {
        const c = v instanceof DataView ? 'DataView' : v.constructor && v.constructor.name;
        const l = c === 'DataView' ? v.byteLength : v.length;
        return '{"t":"V","i":' + i + ',"c":' + quote(hostStringOf(c)) + ',"b":' + node(v.buffer, d) + ',"o":' + hostStringify(+v.byteOffset || 0) + ',"l":' + hostStringify(+l || 0) + '}';
      }
      if (v instanceof DOMException) return '{"t":"X","i":' + i + ',"n":' + quote(hostStringOf(v.name)) + ',"m":' + quote(hostStringOf(v.message)) + '}';
      // A CryptoKey: a copy parked natively for the receiving realm, named by a random token (076-crypto.js).
      if (isCryptoKey(v)) { const k = parkCryptoKey(v); return '{"t":"K","i":' + i + ',"s":' + quote(k.s) + ',"h":' + quote(k.h) + '}'; }
      if (imageDataSlots.has(v)) {
        const s = imageDataSlots.get(v);
        if (S.apply(S.byteLength, s.data, []) !== s.width * s.height * 4) throw fail('DataCloneError', 'An ImageData could not be cloned because its data was detached.');
        return '{"t":"G","i":' + i + ',"w":' + s.width + ',"h":' + s.height + ',"d":' + chunk(binaryOfView(s.data)) + '}';
      }
      if (bitmapSlots.has(v)) {
        const s = bitmapSlots.get(v);
        if (!s.px) throw fail('DataCloneError', 'An ImageBitmap could not be cloned because it was detached.');
        if (s.clean !== true) tainted = true;
        return '{"t":"I","i":' + i + ',"w":' + s.w + ',"h":' + s.h + ',"d":' + chunk(binaryOfView(s.px)) + '}';
      }
      if (offscreenSlots.has(v)) {
        if (!S.apply(S.setHas, transferOffscreens, [v])) throw fail('DataCloneError', 'An OffscreenCanvas could not be cloned because it was not transferred.');
        const r = offscreenSlots.get(v);
        // Its frames' port, transferred with it: made now for one whose placeholder element is this realm's.
        let port = r.placeholderPort || '';
        if (!port && r.placeholder) {
          const pair = showFramesOf(r);
          S.apply(S.setAdd, madePorts, [pair.mine]);
          S.apply(S.setAdd, madePorts, [pair.theirs]);
          port = pair.theirs;
        }
        if (port) transfer(port);
        return '{"t":"C","i":' + i + ',"w":' + hostStringify(r.width) + ',"h":' + hostStringify(r.height) + ',"p":' + quote(port) + '}';
      }
      if (tag === '[object WebAssembly.Module]' && wasmClone) {
        const s = wasmClone.park(v);
        if (s === null) throw fail('DataCloneError', 'A WebAssembly.Module could not be cloned: too many wait to be received, or the world has no room left for it.');
        if (s !== undefined) {
          S.apply(S.setAdd, parked, [s]);
          modules += (modules ? ',' : '') + quote(s);
          return '{"t":"Y","i":' + i + ',"s":' + quote(s) + '}';
        }
      }
      if (v instanceof Blob) {
        const b = blobData.get(v);
        const at = chunk(binaryOfView(b.bytes));
        const type = ',"y":' + quote(hostStringOf(b.type));
        return v instanceof File
          ? '{"t":"F","i":' + i + ',"d":' + at + type + ',"f":' + quote(hostStringOf(v.name)) + ',"lm":' + hostStringify(+v.lastModified || 0) + '}'
          : '{"t":"F","i":' + i + ',"d":' + at + type + '}';
      }
      if (tag !== '[object Object]') throw fail('DataCloneError', `${tag} could not be cloned.`);
      return '{"t":"O","i":' + i + ',"p":[' + pairs(v, d) + ']}';
    };
    const abort = () => {
      S.apply(S.setForEach, madePorts, [(id) => closeNative(id)]);
      if (wasmClone) S.apply(S.setForEach, parked, [(t) => wasmClone.release(t)]);
    };
    let tree;
    try {
      tree = node(message, 0);
    } catch (e) {
      abort();
      throw e;
    }
    // The ports transferred though not in the message are transferred all the same; the event's `ports` are all of
    // them, in the transfer list's order (`ps`).
    S.apply(S.setForEach, transferPorts, [(p) => {
      if (S.apply(S.mapHas, portIds, [p])) return;
      const id = exportPort(p);
      S.apply(S.mapSet, portIds, [p, id]);
      transfer(id);
    }]);
    let ps = '';
    S.apply(S.setForEach, transferPorts, [(p) => { ps += (ps ? ',' : '') + quote(S.apply(S.mapGet, portIds, [p])); }]);
    let kind = '';
    if (error) {
      kind = ',"k":"error","e":{"message":' + quote(error.message === undefined ? '' : hostStringOf(error.message)) + ',"filename":' +
        quote(error.filename === undefined ? '' : hostStringOf(error.filename)) + ',"lineno":' + hostStringify(+error.lineno || 0) +
        ',"colno":' + hostStringify(+error.colno || 0) + '}';
    }
    const commit = () => {
      S.apply(S.setForEach, transferOffscreens, [(o) => detachOffscreen(o)]);
      S.apply(S.setForEach, transferBitmaps, [(b) => { const s = bitmapSlots.get(b); s.px = null; s.w = 0; s.h = 0; }]);
    };
    return {
      head: '{"v":' + tree + ',"b":[' + lengths + ']' + (ps ? ',"ps":[' + ps + ']' : '') + kind + '}',
      body,
      header: ',"transfer":[' + transfers + '],"tainted":' + (tainted ? 'true' : 'false') + ',"modules":[' + modules + ']}',
      ids,
      commit,
      abort,
    };
  }
  // A message serialized by any realm of the world, as this realm's own values; its ports this realm's. `tainted`:
  // ports.rs says a bitmap of it may not be read back (every bitmap of it is then tainted).
  function deserializeMessage(text, tainted) {
    const nl = S.apply(S.indexOf, text, ['\n']);
    const head = hostParse(nl < 0 ? text : S.apply(S.slice, text, [0, nl]));
    const body = nl < 0 ? '' : S.apply(S.slice, text, [nl + 1]);
    const lengths = head.b;
    const count = S.isArray(lengths) ? lengths.length : 0;
    const starts = { __proto__: null };
    let at = 0;
    for (let k = 0; k < count; k++) {
      starts[k] = at;
      at += +lengths[k] || 0;
    }
    const bufferOf = (k) => (S.isInteger(k) && k >= 0 && k < count ? bufferOfBinary(S.apply(S.slice, body, [starts[k], starts[k] + (+lengths[k] || 0)])) : new S.AB(0));
    const made = new Map();
    // Its ports, each made once (in the data, and in `ps`: all those transferred, in the transfer list's order).
    const portsById = new Map();
    const portOf = (id) => {
      let p = S.apply(S.mapGet, portsById, [id]);
      if (!p) { p = importPort(id); S.apply(S.mapSet, portsById, [id, p]); }
      return p;
    };
    // An ImageData's or an ImageBitmap's pixels: its size's, or the message is malformed.
    const pixelsOf = (n) => {
      const w = n.w, h = n.h;
      const px = new S.U8C(bufferOf(n.d));
      if (!S.isInteger(w) || !S.isInteger(h) || w <= 0 || h <= 0 || S.apply(S.byteLength, px, []) !== w * h * 4) throw fail('DataCloneError', 'A malformed message.');
      return px;
    };
    const value = (n, depth) => {
      if (n === null || typeof n !== 'object') return n;
      if (depth > SERIAL_DEPTH + 2) throw fail('DataCloneError', 'The message is nested too deeply.');
      if (n.u) return undefined;
      if (n.n !== undefined) return n.n === 'NaN' ? Number.NaN : n.n === 'Infinity' ? Infinity : n.n === '-Infinity' ? -Infinity : -0;
      if (n.g !== undefined) return BigInt(n.g);
      if (n.r !== undefined) return made.get(n.r);
      const d = depth + 1;
      let out;
      switch (n.t) {
        case 'B': out = bufferOf(n.d); break;
        case 'A': out = new Array(n.l); made.set(n.i, out); for (const [k, x] of n.p) out[k] = value(x, d); return out;
        case 'O': out = {}; made.set(n.i, out); for (const [k, x] of n.p) out[k] = value(x, d); return out;
        case 'M': out = new Map(); made.set(n.i, out); for (const [k, x] of n.e) out.set(value(k, d), value(x, d)); return out;
        case 'S': out = new Set(); made.set(n.i, out); for (const x of n.e) out.add(value(x, d)); return out;
        case 'D': out = new Date(n.v); break;
        case 'R': out = new RegExp(n.s, n.f); break;
        case 'W': out = n.k === 'b' ? Object(!!n.v) : n.k === 'n' ? Object(Number(value(n.v, d))) : n.k === 's' ? Object(String(n.v)) : Object(BigInt(n.v)); break;
        case 'E': {
          const C = { EvalError, RangeError, ReferenceError, SyntaxError, TypeError, URIError }[n.n] || Error;
          out = new C(n.m);
          if (n.s) out.stack = n.s;
          break;
        }
        case 'X': out = new DOMException(n.m, n.n); break;
        case 'V': {
          const buffer = value(n.b, d);
          const C = n.c === 'DataView' ? DataView : ({ Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array, Float32Array, Float64Array, BigInt64Array, BigUint64Array })[n.c] || Uint8Array;
          out = new C(buffer, n.o, n.l);
          break;
        }
        case 'F': {
          const b = new Blob([new S.U8(bufferOf(n.d))], { type: n.y });
          out = n.f !== undefined ? new File([b], n.f, { type: n.y, lastModified: n.lm }) : b;
          break;
        }
        case 'P': out = portOf(String(n.id)); break;
        case 'K': out = claimCryptoKey(String(n.s), String(n.h)); break;
        // The canvas's objects and a Module, made here of what the sending realm's bridge wrote (0864-canvas.js's); a
        // bitmap's taint from ports.rs.
        case 'G': out = newImageData(n.w, n.h, 'postMessage', pixelsOf(n)); break;
        case 'I': out = makeImageBitmap(pixelsOf(n), n.w, n.h, tainted !== true); break;
        case 'C': out = adoptOffscreen(n.w, n.h, n.p ? String(n.p) : null); break;
        case 'Y':
          if (!wasmClone) throw fail('DataCloneError', 'A WebAssembly.Module could not be cloned: this engine has no WebAssembly.');
          out = wasmClone.claim(String(n.s));
          if (out === undefined) throw fail('DataCloneError', 'A malformed message.');
          break;
        default: throw fail('DataCloneError', 'A malformed message.');
      }
      made.set(n.i, out);
      return out;
    };
    const data = value(head.v, 0);
    const ports = [];
    if (S.isArray(head.ps)) for (let k = 0; k < head.ps.length; k++) ports[ports.length] = portOf(String(head.ps[k]));
    else S.apply(S.mapForEach, portsById, [(p) => { ports[ports.length] = p; }]);
    return { data, ports, kind: head.k, error: head.e };
  }

  // ---- Native message ports (ports.rs): a port whose peer is in another realm. ----
  const nativePorts = new Map(); // native id -> what receives its messages: a MessagePort, a Worker, the worker's scope
  // A port of this realm about to leave it with a message: its native id (made now for a port entangled in this realm,
  // its partner then a native port too); the port itself is neutered.
  function exportPort(port) {
    const s = portState.get(port);
    if (s.detached) throw fail('DataCloneError', 'A MessagePort was already transferred.');
    let id = s.native;
    if (id) nativePorts.delete(id);
    else {
      const [mine, theirs] = hostJson('lily.port.pair');
      id = mine;
      const other = s.other;
      if (other) {
        const os = portState.get(other);
        os.other = null;
        os.native = theirs;
        nativePorts.set(theirs, other);
      } else hostCall('lily.port.close', theirs);
    }
    s.detached = true; s.closed = true; s.other = null; s.native = null;
    return id;
  }
  // A port of another realm's that this realm now has (a message brought it).
  function importPort(id) {
    allowConstruct++;
    let p;
    try { p = new MessagePort(); } finally { allowConstruct--; }
    portState.get(p).native = id;
    nativePorts.set(id, p);
    return p;
  }
  // A message to the peer of native port `from` (`error`: a worker's uncaught error, for its Worker).
  function postNative(from, message, transfer, error) {
    const { head, body, header, commit, abort } = serializeMessage(message, transfer, error);
    try {
      hostCall('lily.port.post', '{"from":' + quote(from) + header + '\n' + head + '\n' + body);
    } catch (e) {
      abort();
      throw e;
    }
    commit();
  }
  sendNative = postNative;
  closeNative = (id) => { nativePorts.delete(id); try { hostCall('lily.port.close', id); } catch { /* gone */ } };
  // A frame for the canvas element of another realm (0864-canvas.js's takeCanvases): its size in the text, its pixels
  // copied natively, its taint beside the text (ports.rs). Throws what ports.rs refuses (a DataCloneError past 64 MiB).
  function postFrame(port, w, h, clean, px) {
    const pixels = binaryOfView(px);
    hostCall('lily.port.post', '{"from":' + quote(port) + ',"transfer":[],"tainted":' + (clean === true ? 'false' : 'true') + '}\n{"f":[' + w + ',' + h +
      '],"b":[' + pixels.length + ']}\n' + pixels);
  }
  // The Modules of a message this realm drops unread given back (ports.rs listed their tokens beside it).
  const releaseModules = (tokens) => {
    if (!wasmClone || !S.isArray(tokens)) return;
    for (let k = 0; k < tokens.length; k++) wasmClone.release('' + tokens[k]);
  };
  // A worker whose page was lowered before it posted what was just taken: lowered before any of it is heard. (Its thread looks at
  // each of its turns too, for a page that says nothing after; but a message could come between its look and the turn.)
  let lowerInTime = () => {};
  // What waits for this realm's native ports, as tasks (at each pump: 07-window.js).
  portPoll = () => {
    if (!nativePorts.size) return;
    const r = hostCall('lily.port.take');
    if (!r) return;
    lowerInTime();
    const nl = S.apply(S.indexOf, r, ['\n']);
    const list = hostParse(S.apply(S.slice, r, [0, nl]));
    let at = nl + 1;
    for (let k = 0; k < list.length; k++) {
      const entry = list[k];
      const to = entry[0], length = entry[2], tainted = entry[3] === true, tokens = entry[4];
      const text = S.apply(S.slice, r, [at, at + length]);
      at += length;
      const target = nativePorts.get(to);
      if (!target) { releaseModules(tokens); continue; }
      // An OffscreenCanvas's frame, shown at once (no script of the page runs for it): a message the drawing realm
      // posted after drawing finds the placeholder showing what it drew.
      const record = S.apply(S.wmGet, frameRecords, [target]);
      if (record) { takeFrame(record, text, tainted); continue; }
      let m;
      try { m = deserializeMessage(text, tainted); } catch {
        releaseModules(tokens);
        queueTask(() => fireEvent(target, new MessageEvent('messageerror', { data: null })));
        continue;
      }
      if (target instanceof MessagePort) { queueTask(() => deliverPort(target, m.data, m.ports)); continue; }
      const task = () => receive(target, m);
      task.lilyMessage = true;
      queueTask(task);
    }
  };
  portsPending = () => nativePorts.size > 0 && hostCall('lily.port.pending') !== '0';

  // ---- Messages between a page and its iframes' pages, each in a world of its own (the host's: `frame.post` and
  // `frame.up` carry their text, and say which origin they came from): structured clones with their transfer lists,
  // as between a page and its workers. The ports transferred are handed to the other world (`lily.port.give`), which
  // adopts them as it reads the message: the host has the worlds share their ports' hub (lfjs_new_in_port_hub). ----
  // postMessage's target origin and transfer list, of either form ((message, targetOrigin, transfer) and (message,
  // { targetOrigin, transfer })): the origin as the host compares it, '*', '/' (the sender's own) or an origin
  // serialized ('null' as a page of no origin of ours has: a file's, a srcdoc's); a SyntaxError for one that is no URL.
  const postTarget = (targetOrigin, transfer) => {
    let origin = targetOrigin, list = transfer;
    if (origin === undefined || (origin !== null && (typeof origin === 'object' || typeof origin === 'function'))) {
      const o = origin || {};
      origin = o.targetOrigin === undefined ? '/' : o.targetOrigin;
      list = o.transfer;
    }
    origin = hostStringOf(origin);
    if (origin !== '*' && origin !== '/' && origin !== 'null') {
      let parsed;
      try { parsed = new URL(origin).origin; } catch { parsed = undefined; }
      if (typeof parsed !== 'string') throw fail('SyntaxError', `Failed to execute 'postMessage' on 'Window': Invalid target origin '${origin}' in a call to 'postMessage'.`);
      origin = parsed;
    }
    return { origin, transfer: list === undefined || list === null ? [] : list };
  };
  // A message for the world of a frame or of the page around it: its text ('{transfer, tainted, modules}' as ports.rs
  // reads them, a newline, the message), its ports handed over; then `carried` with the host's answer to the
  // operation that carries it: '1', taken; '0', dropped (the window there is not of the target origin: what was
  // transferred leaves this realm all the same, its ports closed, as a browser drops such a message); undefined, no
  // host took it (nothing transferred left). Throws what the clone throws, before anything is sent.
  const frameMessage = (message, transfer) => {
    const m = serializeMessage(message, transfer);
    const given = [];
    const unsent = () => {
      for (let k = 0; k < given.length; k++) { try { hostCall('lily.port.close', given[k]); } catch { /* gone */ } }
      m.abort();
    };
    try {
      for (let k = 0; k < m.ids.length; k++) { hostCall('lily.port.give', m.ids[k]); given[given.length] = m.ids[k]; }
    } catch (e) {
      unsent();
      throw e;
    }
    const carried = (answer) => {
      if (answer !== undefined) m.commit();
      if (answer === undefined || answer === '0') unsent();
    };
    return { text: '{' + S.apply(S.slice, m.header, [1]) + '\n' + m.head + '\n' + m.body, carried };
  };
  // A message from the world of a frame or of the page around it (frameMessage's text): its ports adopted, its data
  // this realm's ({ data, ports }); null when it cannot be read (its ports closed, its Modules given back).
  const frameReceive = (text) => {
    const nl = S.apply(S.indexOf, text, ['\n']);
    if (nl < 0) return null;
    let meta;
    try { meta = hostParse(S.apply(S.slice, text, [0, nl])); } catch { return null; }
    if (!meta || typeof meta !== 'object') return null;
    const ids = S.isArray(meta.transfer) ? meta.transfer : [];
    try {
      for (let k = 0; k < ids.length; k++) hostCall('lily.port.adopt', '' + ids[k]);
      return deserializeMessage(S.apply(S.slice, text, [nl + 1]), meta.tainted === true);
    } catch {
      // (Each port of it closed, adopted here or not: none is left owned by nobody.)
      for (let k = 0; k < ids.length; k++) {
        const id = '' + ids[k];
        nativePorts.delete(id);
        try { hostCall('lily.port.adopt', id); } catch { /* adopted, or never handed */ }
        try { hostCall('lily.port.close', id); } catch { /* gone */ }
      }
      releaseModules(meta.modules);
      return null;
    }
  };
  // A message for a Worker (from its scope) or for the worker's scope (from its Worker).
  const receivers = new WeakMap(); // Worker or scope -> (message) => void
  function receive(target, m) {
    const r = receivers.get(target);
    if (r) r(m);
  }
  // The frames of an OffscreenCanvas transferred to another realm, for the canvas element of this realm it shows in
  // (its placeholder): a native port pair, `theirs` going with the OffscreenCanvas. What arrives on `mine` is a frame
  // (postFrame) that becomes the placeholder's bitmap as it is taken (portPoll): its size, its pixels of that size (else
  // it is dropped), tainted when ports.rs says so.
  const frameRecords = new WeakMap(); // the port's receiver -> the placeholder's record
  function showFramesOf(record) {
    const [mine, theirs] = hostJson('lily.port.pair');
    const sink = { __proto__: null };
    S.apply(S.wmSet, frameRecords, [sink, record]);
    nativePorts.set(mine, sink);
    return { mine, theirs };
  }
  function takeFrame(record, text, tainted) {
    const nl = S.apply(S.indexOf, text, ['\n']);
    if (nl < 0) return;
    let head;
    try { head = hostParse(S.apply(S.slice, text, [0, nl])); } catch { return; }
    const f = head && head.f;
    if (!S.isArray(f)) return;
    const w = f[0], h = f[1];
    const pixels = S.apply(S.slice, text, [nl + 1]);
    if (!S.isInteger(w) || !S.isInteger(h) || w <= 0 || h <= 0 || pixels.length !== w * h * 4) return;
    showFrame(record, w, h, tainted !== true, new S.U8C(bufferOfBinary(pixels)));
  }

  // A script's text by its address: a blob: URL's own bytes, a data: URL, a file of the site through the host. `own`: a
  // worker's own, of the page's origin only, by the host's word (086-frames.js).
  function workerScriptText(href, own) {
    if (href.startsWith('blob:')) {
      const blob = blobURLs.get(href);
      return blob ? new TextDecoderImpl().decode(blobData.get(blob).bytes) : undefined;
    }
    if (href.startsWith('data:')) {
      const r = hostFetchData(href);
      return r ? new TextDecoderImpl().decode(r) : undefined;
    }
    const text = hostCall('script.load', (own && shared.network ? 'own\n' : '') + sitePath(href));
    return typeof text === 'string' ? text : undefined;
  }
  function hostFetchData(href) {
    const m = /^data:([^,]*?)(;base64)?,([^#]*)/s.exec(href); // (without its fragment)
    if (!m) return null;
    return m[2] ? Uint8Array.from(atobImpl(m[3]), (c) => c.charCodeAt(0)) : percentDecodeBytes(m[3]);
  }

  // ---- The Worker (in the realm that makes it). ----
  const workerJson = JSON.stringify; // on primitives only (taken at start-up)
  // A page lowered (a later load at an untrustworthy address): its workers follow it down, and theirs.
  function lowerWorkerRealms() {
    for (const s of liveWorkers) { try { hostCall('lily.worker.lower', s.handle); } catch { /* ended */ } }
  }
  // A worker is a world of its own on a thread of its own (the bridge's workers.rs), never a realm of this world: no
  // function of it ever runs on this realm's stack, nor one of this realm's on its own (C2-ter: a worker called by the
  // page reached the page's global through its stack's frames). Its messages pass through the native ports; its requests
  // to the host are served by this realm's world.
  const liveWorkers = new Set(); // the states of this realm's workers, for lowerWorkerRealms and the host's turn
  // A host that gave the bridge no wake (lfjs_set_wake) learns of a worker's message only when it comes back to this
  // world: while workers live, it is told to come back soon (asked once, at the first worker).
  const WORKER_POLL_MS = 30;
  let hostWoken = null;
  workersDue = (now) => {
    if (liveWorkers.size === 0) return Infinity;
    if (hostWoken === null) {
      try { hostWoken = hostCall('lily.worker.woken') === '1'; } catch { hostWoken = true; }
    }
    return hostWoken ? Infinity : now + WORKER_POLL_MS;
  };
  const workerState = new WeakMap(); // Worker -> { port, closed, href }
  class Worker extends EventTarget {
    constructor(url, options = {}) {
      super();
      if (arguments.length === 0) throw new TypeError("Failed to construct 'Worker': 1 argument required, but only 0 present.");
      let href;
      try { href = new URL(String(url), documentBaseURL(N.main())).href; } catch { throw fail('SyntaxError', `Failed to construct 'Worker': '${url}' is not a valid URL.`); }
      // (Of this page's own origin alone: the host gives no other either, `own`, and a browser says so at once.)
      if (!/^(?:blob|data):/i.test(href) && (shared.network === true || corsPage) && originOfAddress(href) !== ownOrigin()) {
        throw fail('SecurityError', `Failed to construct 'Worker': Script at '${href}' cannot be accessed from origin '${ownOrigin()}'.`);
      }
      const type = options && options.type === 'module' ? 'module' : 'classic';
      const name = options && options.name !== undefined ? String(options.name) : '';
      const [mine, theirs] = hostJson('lily.port.pair');
      hostCall('lily.port.give', theirs);
      const state = { port: mine, theirs, closed: false, href };
      workerState.set(this, state);
      nativePorts.set(mine, this);
      const worker = this;
      receivers.set(this, (m) => {
        if (state.closed) return;
        if (m.kind === 'error') {
          const e = m.error || {};
          fireEvent(worker, new ErrorEvent('error', { message: String(e.message || ''), filename: String(e.filename || href), lineno: e.lineno | 0, colno: e.colno | 0, cancelable: true }));
          return;
        }
        fireEvent(worker, postedMessage('message', { data: m.data, ports: m.ports }));
      });
      const failed = (e) => {
        hostCall('console', '[' + hostString('error') + ',' + hostString(`Worker ${href}: ${consoleDetail ? e && (e.stack || e.message) || e : exceptionText(e)}`) + ']');
        fireEvent(worker, new ErrorEvent('error', { message: String(e && e.message || e), filename: href }));
      };
      queueTask(() => {
        if (state.closed) return;
        const source = workerScriptText(href, true);
        // (No world is asked for: the end handed to it is taken back, with what was posted to it. ports.rs, W4.)
        if (source === undefined) {
          closeNative(theirs);
          hostCall('console', '[' + hostString('error') + ',' + hostString(`Worker ${href}: ${href} could not be loaded`) + ']');
          fireEvent(worker, new Event('error', { cancelable: true }));
          return;
        }
        try {
          // Its secure context the page's, as Web Crypto decided it (076-crypto.js). The options written here, of
          // primitives: no toJSON of the page's is asked of anything.
          const options = '{"href":' + workerJson('' + href) + ',"name":' + workerJson('' + name) + ',"type":' + workerJson('' + type) +
            ',"port":' + workerJson('' + theirs) + ',"source":' + workerJson('' + source) + ',"viewport":[' + workerJson(+viewport[0]) + ',' +
            workerJson(+viewport[1]) + ',' + workerJson(+viewport[2]) + '],"secure":' + workerJson(pageSecureContext() === true) + ',"network":' + workerJson(shared.network === true) +
            ',"clock":' + workerJson(+clock) + '}';
          // Its own world on its own thread: started there (`__lily_worker_start`), with this clock.
          state.handle = hostCall('lily.worker.new', options);
          liveWorkers.add(state);
        } catch (e) {
          // (A string only: nothing of the worker's realm is kept from it.)
          failed(new Error(String(e && e.message || e)));
        }
      });
    }
    postMessage(message, transfer) {
      postMessageArity(arguments.length, 'Worker');
      const s = workerState.get(this);
      if (s.closed) return;
      postNative(s.port, message, transfer);
    }
    terminate() {
      const s = workerState.get(this);
      if (s.closed) return;
      s.closed = true;
      // (Natively: its thread told to stop, its engine interrupted; nothing of it is called from here. Its own ports
      // are closed when its world ends, ports.rs's forget_world: what still waited for them is dropped, its Modules
      // given back, N3.)
      if (s.handle) {
        liveWorkers.delete(s);
        try { hostCall('lily.worker.terminate', s.handle); } catch { /* ended */ }
      } else {
        // Terminated before its world was asked for (in the turn that made it): the end handed to it is taken back,
        // with what was posted to it, which no realm will ever take (ports.rs, W4).
        closeNative(s.theirs);
      }
      closeNative(s.port);
    }
    get onmessage() { return handlerOf(this, 'message'); }
    set onmessage(v) { setHandler(this, 'message', v); }
    get onmessageerror() { return handlerOf(this, 'messageerror'); }
    set onmessageerror(v) { setHandler(this, 'messageerror', v); }
    get onerror() { return handlerOf(this, 'error'); }
    set onerror(v) { setHandler(this, 'error', v); }
  }

  // ---- The worker's scope (this realm is a worker's: workerOptions). ----
  // What a dedicated worker's global scope keeps of a window's: the engine's own globals and these, each this realm's own.
  const WORKER_SCOPE = new Set(['setTimeout', 'setInterval', 'clearTimeout', 'clearInterval', 'queueMicrotask', 'fetch',
    'Request', 'Response', 'Headers', 'URL', 'URLSearchParams', 'Blob', 'File', 'FileReader', 'TextEncoder', 'TextDecoder',
    'crypto', 'Crypto', 'SubtleCrypto', 'CryptoKey', 'performance', 'structuredClone', 'atob', 'btoa', 'MessageChannel', 'MessagePort', 'MessageEvent', 'Event',
    'EventTarget', 'ErrorEvent', 'CustomEvent', 'AbortController', 'AbortSignal', 'DOMException', 'XMLHttpRequest',
    'ReadableStream', 'WritableStream', 'TransformStream', 'BroadcastChannel', 'navigator', 'indexedDB', 'caches',
    'TextEncoderStream', 'TextDecoderStream', 'CompressionStream', 'DecompressionStream', 'FormData', 'ImageData',
    'OffscreenCanvas', 'OffscreenCanvasRenderingContext2D', 'ImageBitmap', 'createImageBitmap', 'CanvasGradient', 'CanvasPattern',
    'Path2D', 'TextMetrics', 'WebSocket', 'requestAnimationFrame', 'cancelAnimationFrame', 'console', 'Worker', 'reportError',
    'PromiseRejectionEvent', 'ProgressEvent', 'CloseEvent', 'DOMParser', 'origin', 'isSecureContext',
    'addEventListener', 'removeEventListener', 'dispatchEvent']);
  // The uncaught errors a worker tells its Worker of in a turn of its event loop (below).
  const WORKER_ERRORS_A_TURN = 16;
  function workerEntries() {
    return {
      // The scope made and its script run, the realm that made it giving its clock.
      __lily_worker_start(now) {
        const o = workerOptions;
        hostFunctions.__lily_load(JSON.stringify({ href: o.href, name: o.name, viewport: o.viewport || [0, 0, 1], secureContext: o.secure === true }));
        // (What it makes workers of is of its page's origin, as its own text.)
        if (o.network === true) shared.network = true;
        clockLive = true;
        setClock(+now);
        hostCall('lily.port.adopt', o.port);
        const scope = G;
        let lowered = o.secure !== true;
        lowerInTime = () => {
          if (lowered || hostCall('lily.worker.lowered') !== '1') return;
          lowered = true;
          hostFunctions.__lily_insecure();
        };
        nativePorts.set(o.port, scope);
        let closed = false;
        receivers.set(scope, (m) => { if (!closed) fireEvent(scope, postedMessage('message', { data: m.data, ports: m.ports })); });
        // A window's own globals go: a worker has no document, no window, no host's files, no clipboard, no opener.
        const keep = (k) => (engineGlobals && engineGlobals.has(k)) || WORKER_SCOPE.has(k);
        for (const k of Object.getOwnPropertyNames(G)) {
          if (keep(k)) continue;
          try { delete G[k]; } catch { /* not configurable */ }
          if (k in G) try { Object.defineProperty(G, k, { value: undefined, configurable: true, writable: true }); } catch { /* kept */ }
        }
        // Its navigator: a WorkerNavigator's (no clipboard, no activation).
        const nav = {};
        for (const k of ['userAgent', 'appName', 'appCodeName', 'appVersion', 'product', 'platform', 'language', 'languages', 'onLine', 'hardwareConcurrency', 'deviceMemory', 'storage', 'userAgentData']) {
          if (navigator && navigator[k] !== undefined) nav[k] = navigator[k];
        }
        Object.defineProperty(G, 'navigator', { value: nav, configurable: true, writable: false });
        const u = new URL(o.href);
        const location = Object.freeze(Object.assign(Object.create(null), {
          href: u.href, origin: u.origin, protocol: u.protocol, host: u.host, hostname: u.hostname, port: u.port, pathname: u.pathname, search: u.search, hash: u.hash,
          toString: () => u.href,
        }));
        // Its global is a DedicatedWorkerGlobalScope (HTML), no longer the Window this script made it: libraries tell
        // where they run by it (VS Code's AMD loader reads self.constructor.name, others `self instanceof
        // WorkerGlobalScope`). Left a Window without a document, the scope was taken for Node.js: VS Code's TextMate
        // worker asked for `import('module')` to load its grammars and failed, and no line past the viewport was coloured.
        class WorkerGlobalScope extends EventTarget {
          constructor() { throw new TypeError('Illegal constructor'); }
        }
        class DedicatedWorkerGlobalScope extends WorkerGlobalScope {
          constructor() { throw new TypeError('Illegal constructor'); }
        }
        defineHandlers(WorkerGlobalScope.prototype, ['error', 'languagechange', 'offline', 'online', 'rejectionhandled', 'unhandledrejection']);
        for (const [scopeClass, tag] of [[WorkerGlobalScope, 'WorkerGlobalScope'], [DedicatedWorkerGlobalScope, 'DedicatedWorkerGlobalScope']]) {
          Object.defineProperty(scopeClass.prototype, Symbol.toStringTag, { value: tag, configurable: true });
          Object.defineProperty(G, tag, { value: scopeClass, configurable: true, writable: true, enumerable: false });
        }
        Object.setPrototypeOf(G, DedicatedWorkerGlobalScope.prototype);
        // (QuickJS's global has a tag of its own, "global", which would hide the scope's.)
        if (Object.prototype.hasOwnProperty.call(G, Symbol.toStringTag)) try { delete G[Symbol.toStringTag]; } catch { /* kept */ }
        const own = (k, value) => Object.defineProperty(G, k, { value, configurable: true, writable: true, enumerable: true });
        own('self', G);
        own('name', o.name || '');
        own('location', location);
        // (What its OffscreenCanvases drew before the message goes first: on a thread of its own, the page could take the
        // message before the frames the worker sends at the end of its turn.)
        own('postMessage', function postMessage(message, transfer) {
          postMessageArity(arguments.length, 'DedicatedWorkerGlobalScope');
          if (!closed) { takeCanvases(null); postNative(o.port, message, transfer); }
        });
        // (Its thread ends after this turn.)
        own('close', () => { closed = true; try { hostCall('lily.worker.close'); } catch { /* ending */ } });
        own('importScripts', (...urls) => {
          for (const x of urls) {
            const href = new URL(String(x), o.href).href;
            const text = workerScriptText(href);
            if (text === undefined) throw fail('NetworkError', `${href} could not be loaded.`);
            const foreign = shared.network === true && hostCall('script.foreign', sitePath(href)) === '1';
            if (!foreign) { evalScript(text, href, false); continue; }
            // (What another origin's throws is a NetworkError and no more, HTML's muted errors.)
            foreignScripts[href] = true;
            try { evalScript(text, href, false); } catch (e) {
              if (!thrownAbroad(errorWhere(e), true)) throw e;
              throw fail('NetworkError', `${href} could not be loaded.`);
            }
          }
        });
        for (const type of ['message', 'messageerror']) {
          Object.defineProperty(G, 'on' + type, { get: () => handlerOf(scope, type), set: (v) => { setHandler(scope, type, v); }, configurable: true });
        }
        // Its uncaught errors are told to its Worker too (an error event there) once its own error event is dispatched,
        // unless a handler of its canceled it (05-events.js's reportException, as Blink's
        // WorkerGlobalScope::ExceptionThrown), at most WORKER_ERRORS_A_TURN of them a turn of its event loop (pumpTurns,
        // 07-window.js); each is on its console. Blink tells them all; Edge 158 measured: a worker whose microtasks throw
        // without end sends its page some 830 000 error events in 3.7 s, and the page's 10 ms timer runs 31 times instead
        // of some 370. While a worker was a realm of its page's world, each error told was moreover a task of the page
        // whose checkpoint ran up to a thousand more of the worker's jobs: the page ran nothing else and its world ran
        // out of memory (the audit of 2026-11-26 on microtask-realms, F1). On a thread of its own a worker no longer
        // feeds its page's checkpoints, and the bound keeps its errors from flooding the page's tasks.
        let toldTurn = -1, told = 0;
        unhandledError = (e) => {
          if (closed) return;
          if (toldTurn !== pumpTurns) { toldTurn = pumpTurns; told = 0; }
          if (told >= WORKER_ERRORS_A_TURN) return;
          told++;
          try { postNative(o.port, null, undefined, { message: e.message, filename: e.filename, lineno: e.lineno, colno: e.colno }); } catch { /* the page is gone */ }
        };
        const failed = (e) => {
          hostCall('console', '[' + hostString('error') + ',' + hostString(`Worker ${o.href}: ${consoleDetail ? e && (e.stack || e.message) || e : exceptionText(e)}`) + ']');
          try { postNative(o.port, null, undefined, { message: String(e && e.message || e), filename: o.href }); } catch { /* gone */ }
        };
        try {
          // Its script's text, taken once from the bridge (workers.rs's without_source: never in the options this
          // scope keeps) and held by nothing here once it runs: V8 compiles a big one from its mapped file.
          const r = evalScript(hostCall('lily.worker.source'), o.href, o.type === 'module');
          if (r && typeof r.then === 'function') r.then(undefined, failed);
        } catch (e) {
          failed(e);
        }
        takeCanvases(null);
        return '';
      },
      // A turn of its event loop, then the frames of the OffscreenCanvases it drew into sent to the canvas elements they
      // show in (0864-canvas.js): a worker has no host of its own to give them to.
      __lily_pump(text) {
        const next = pump(+text || 0);
        takeCanvases(null);
        return next;
      },
      // (Its Worker terminated: nothing of this scope is called. Its thread is told to stop, its world freed, and its
      // native ports closed with it, what waits for them dropped and their Modules given back: workers.rs, ports.rs's
      // forget_world; its own workers are stopped by its world's release.)
      // Its page lowered to an untrustworthy address (076-crypto.js): so is this realm, and its own workers.
      __lily_insecure() {
        lowerSecureContext();
        lowerWorkerRealms();
        return '';
      },
    };
  }

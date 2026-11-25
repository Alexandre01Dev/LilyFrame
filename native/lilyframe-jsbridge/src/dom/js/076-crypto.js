  // ---- Web Crypto (W3C Web Cryptography API): crypto.getRandomValues, crypto.randomUUID, crypto.subtle, CryptoKey.
  // The native side (src/crypto/mod.rs, its threat model at its head) keeps the keys, decides what each key may do, and
  // calls the system's primitives (CNG on Windows, CommonCrypto and Security.framework on macOS). Here: WebIDL's
  // conversions, the algorithms' normalization, CryptoKey objects that hold a handle and nothing of the key, and the
  // promises, settled in a task of the bridge's event loop ("queue a global task"). The page may replace any built-in:
  // what is called here on its values is taken now, before any page script runs.
  //
  // Secure context: crypto.subtle, crypto.randomUUID, SubtleCrypto and CryptoKey exist only in one, decided as a browser
  // does (HTML's "is a secure context", Secure Contexts' "potentially trustworthy URL"): https:, wss:, file: (both hosts'
  // local site is file:), localhost and *.localhost, 127.0.0.0/8 and [::1], about:blank, about:srcdoc, data: and a
  // blob: URL whose creator's is; an iframe's also needs its parent's. A host may say it itself for its page
  // (`secureContext` in __lily_load). ----

  // (Its own scope: only these names are the DOM's.)
  const { cryptoObject, Crypto, SubtleCrypto, CryptoKey, isCryptoKey, cloneCryptoKey, cryptoKeySeal, cryptoKeyUnseal, applySecureContext, systemUUID } = (() => {
    const cryptoNative = N.crypto;
    const R = Reflect.apply;
    const U8 = Uint8Array;
    const PromiseC = Promise;
    const jsonStringify = JSON.stringify;
    const jsonParse = JSON.parse;
    const fromCharCode = String.fromCharCode;
    const stringIndexOf = String.prototype.indexOf;
    const stringSlice = String.prototype.slice;
    const wmGet = WeakMap.prototype.get;
    const wmSet = WeakMap.prototype.set;
    const u8Set = U8.prototype.set;
    const getterOf = (o, k) => Object.getOwnPropertyDescriptor(o, k).get;
    const TA = Object.getPrototypeOf(U8.prototype);
    const taTag = getterOf(TA, Symbol.toStringTag);
    const taBuffer = getterOf(TA, 'buffer');
    const taOffset = getterOf(TA, 'byteOffset');
    const taLength = getterOf(TA, 'byteLength');
    const dvBuffer = getterOf(DataView.prototype, 'buffer');
    const dvOffset = getterOf(DataView.prototype, 'byteOffset');
    const dvLength = getterOf(DataView.prototype, 'byteLength');
    const abLength = getterOf(ArrayBuffer.prototype, 'byteLength');

    // A native call's outputs (ArrayBuffers), or the DOMException (or TypeError) it failed with.
    function cryptoCall(...args) {
      const r = R(cryptoNative, N, args);
      if (typeof r !== 'string') return r;
      const i = r.indexOf(':');
      const name = r.slice(0, i), message = r.slice(i + 1);
      throw name === 'TypeError' ? new TypeError(message) : fail(name, message);
    }
    // The native side's ASCII texts (key descriptions, exported JWKs).
    function asciiOf(buffer) {
      const b = new U8(buffer);
      let s = '';
      for (let i = 0; i < b.length; i += 8192) s += R(fromCharCode, null, new U8(buffer, i, Math.min(8192, b.length - i)));
      return s;
    }

    // WebIDL's BufferSource: a Uint8Array over its bytes (a copy when `copy`: the spec's "a copy of the bytes held").
    function viewOf(v, what, copy) {
      let view = null;
      if (v !== null && (typeof v === 'object' || typeof v === 'function')) {
        if (R(taTag, v, []) !== undefined) view = new U8(R(taBuffer, v, []), R(taOffset, v, []), R(taLength, v, []));
        else {
          try { view = new U8(R(dvBuffer, v, []), R(dvOffset, v, []), R(dvLength, v, [])); } catch {
            try { R(abLength, v, []); view = new U8(v); } catch { /* not an ArrayBuffer */ }
          }
        }
      }
      if (!view) throw new TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value is not of type '(ArrayBuffer or ArrayBufferView)'.`);
      return copy ? new U8(view) : view;
    }
    const isBufferSource = (v) => { try { viewOf(v, '', false); return true; } catch { return false; } };

    // WebIDL integers: [EnforceRange] ones throw out of range; a plain unsigned long wraps.
    function enforceRange(v, max, what) {
      const n = Number(v);
      if (!Number.isFinite(n)) throw new TypeError(`${what} is not a finite number.`);
      const t = Math.trunc(n);
      if (t < 0 || t > max) throw new TypeError(`${what} is outside the range [0, ${max}].`);
      return t + 0;
    }
    function unsignedLong(v) {
      const n = Number(v);
      if (!Number.isFinite(n)) return 0;
      const t = Math.trunc(n) % 4294967296;
      return t < 0 ? t + 4294967296 : t + 0;
    }

    // ---- CryptoKey: a handle into the native store, and what the key says of itself. ----

    const keySlots = new WeakMap(); // CryptoKey -> { h, type, extractable, algorithm, usages }
    // A key collected: its native copy forgotten (and wiped). The world's end forgets the rest (lfjs_free).
    const keyRegistry = typeof FinalizationRegistry === 'function'
      ? new FinalizationRegistry((h) => { try { R(cryptoNative, N, ['release', String(h)]); } catch { /* the world is ending */ } })
      : null;
    let makingKey = false;
    class CryptoKey {
      constructor() { if (!makingKey) throw new TypeError('Illegal constructor'); }
      get type() { return keySlot(this).type; }
      get extractable() { return keySlot(this).extractable; }
      get algorithm() { return keySlot(this).algorithm; }
      get usages() { return keySlot(this).usages; }
    }
    const isCryptoKey = (v) => v !== null && typeof v === 'object' && R(wmGet, keySlots, [v]) !== undefined;
    function keySlot(key, what) {
      const s = key !== null && typeof key === 'object' ? R(wmGet, keySlots, [key]) : undefined;
      if (!s) throw new TypeError(what ? `Failed to execute '${what}' on 'SubtleCrypto': parameter is not of type 'CryptoKey'.` : 'Illegal invocation');
      return s;
    }
    // A key the native side made, from its description ({ h, type, extractable, algorithm, usages }).
    function makeKey(d) {
      makingKey = true;
      let key;
      try { key = new CryptoKey(); } finally { makingKey = false; }
      const algorithm = d.algorithm;
      if (algorithm.publicExponent) algorithm.publicExponent = new U8(algorithm.publicExponent);
      R(wmSet, keySlots, [key, { h: d.h, type: d.type, extractable: d.extractable, algorithm, usages: d.usages }]);
      if (keyRegistry) keyRegistry.register(key, d.h);
      return key;
    }
    function keysOf(buffer) {
      const d = jsonParse(asciiOf(buffer));
      // A CryptoKeyPair's members come out in a dictionary's (lexicographic) order.
      return d.publicKey ? { privateKey: makeKey(d.privateKey), publicKey: makeKey(d.publicKey) } : makeKey(d);
    }
    // A structured clone of a key (postMessage, structuredClone, a worker): another handle to a copy of the same key,
    // non-extractable still when it was; nothing of the key passes through here.
    const cloneCryptoKey = (key) => keysOf(cryptoCall('clone', String(keySlot(key).h))[0]);
    // For IndexedDB: a key as bytes sealed by the native side (AES-256-GCM under a key that never leaves the process), and
    // back. A record is valid in this process only; a tampered one gives a DataError.
    const cryptoKeySeal = (key) => new U8(cryptoCall('seal', String(keySlot(key).h))[0]);
    const cryptoKeyUnseal = (bytes) => keysOf(cryptoCall('unseal', viewOf(bytes, 'unseal', true))[0]);

    // ---- Algorithms: the names each operation knows, and their dictionaries' members (WebIDL's order). ----

    const DICTIONARIES = {
      Algorithm: [],
      AesCbcParams: [['iv', 'bytes', true]],
      AesCtrParams: [['counter', 'bytes', true], ['length', 'octet', true]],
      AesGcmParams: [['additionalData', 'bytes'], ['iv', 'bytes', true], ['tagLength', 'octet']],
      AesKeyGenParams: [['length', 'short', true]],
      AesDerivedKeyParams: [['length', 'short', true]],
      HmacImportParams: [['hash', 'hash', true], ['length', 'long']],
      HmacKeyGenParams: [['hash', 'hash', true], ['length', 'long']],
      RsaHashedKeyGenParams: [['modulusLength', 'long', true], ['publicExponent', 'bigint', true], ['hash', 'hash', true]],
      RsaHashedImportParams: [['hash', 'hash', true]],
      RsaPssParams: [['saltLength', 'long', true]],
      RsaOaepParams: [['label', 'bytes']],
      EcKeyGenParams: [['namedCurve', 'string', true]],
      EcKeyImportParams: [['namedCurve', 'string', true]],
      EcdsaParams: [['hash', 'hash', true]],
      EcdhKeyDeriveParams: [['public', 'key', true]],
      HkdfParams: [['hash', 'hash', true], ['info', 'bytes', true], ['salt', 'bytes', true]],
      Pbkdf2Params: [['hash', 'hash', true], ['iterations', 'long', true], ['salt', 'bytes', true]],
    };
    const RSA = ['RSASSA-PKCS1-v1_5', 'RSA-PSS', 'RSA-OAEP'];
    const AES = ['AES-CTR', 'AES-CBC', 'AES-GCM'];
    const table = (pairs) => Object.fromEntries(pairs);
    const CIPHERS = table([['RSA-OAEP', 'RsaOaepParams'], ['AES-CTR', 'AesCtrParams'], ['AES-CBC', 'AesCbcParams'], ['AES-GCM', 'AesGcmParams']]);
    const SIGNERS = table([['RSASSA-PKCS1-v1_5', 'Algorithm'], ['RSA-PSS', 'RsaPssParams'], ['ECDSA', 'EcdsaParams'], ['HMAC', 'Algorithm']]);
    const OPERATIONS = {
      encrypt: CIPHERS,
      decrypt: CIPHERS,
      sign: SIGNERS,
      verify: SIGNERS,
      digest: table(['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512'].map((n) => [n, 'Algorithm'])),
      generateKey: table([...RSA.map((n) => [n, 'RsaHashedKeyGenParams']), ['ECDSA', 'EcKeyGenParams'], ['ECDH', 'EcKeyGenParams'],
        ...AES.map((n) => [n, 'AesKeyGenParams']), ['HMAC', 'HmacKeyGenParams']]),
      deriveBits: table([['ECDH', 'EcdhKeyDeriveParams'], ['HKDF', 'HkdfParams'], ['PBKDF2', 'Pbkdf2Params']]),
      importKey: table([...RSA.map((n) => [n, 'RsaHashedImportParams']), ['ECDSA', 'EcKeyImportParams'], ['ECDH', 'EcKeyImportParams'],
        ['HMAC', 'HmacImportParams'], ...AES.map((n) => [n, 'Algorithm']), ['HKDF', 'Algorithm'], ['PBKDF2', 'Algorithm']]),
      'get key length': table([...AES.map((n) => [n, 'AesDerivedKeyParams']), ['HMAC', 'HmacImportParams'], ['HKDF', 'Algorithm'], ['PBKDF2', 'Algorithm']]),
      wrapKey: {},
      unwrapKey: {},
    };
    // Names the spec (or its drafts) has that LilyFrame does not do yet.
    const NOT_IMPLEMENTED = ['AES-KW', 'Ed25519', 'X25519', 'Ed448', 'X448', 'ChaCha20-Poly1305', 'SHA3-256', 'SHA3-384', 'SHA3-512',
      'cSHAKE128', 'cSHAKE256', 'Argon2d', 'Argon2i', 'Argon2id', 'KMAC128', 'KMAC256', 'ML-KEM-512', 'ML-KEM-768', 'ML-KEM-1024',
      'ML-DSA-44', 'ML-DSA-65', 'ML-DSA-87', 'AES-OCB'];
    const lowerAscii = (s) => s.replace(/[A-Z]/g, (c) => fromCharCode(c.charCodeAt(0) + 32));

    // The spec's "normalize an algorithm": a plain object of the dictionary's members, its BufferSources copied (Uint8Arrays),
    // its hash a name, its CryptoKey a handle.
    function normalize(alg, op) {
      if (alg === null || (typeof alg !== 'object' && typeof alg !== 'function')) alg = { name: String(alg) };
      const name = alg.name;
      if (name === undefined) throw new TypeError("Failed to normalize the algorithm: 'name' is required.");
      const wanted = lowerAscii(String(name));
      const known = OPERATIONS[op];
      const registered = Object.keys(known).find((k) => lowerAscii(k) === wanted);
      if (registered === undefined) {
        const missing = NOT_IMPLEMENTED.find((k) => lowerAscii(k) === wanted);
        throw fail('NotSupportedError', missing ? `${missing} is not implemented in LilyFrame's Web Crypto.` : 'Unrecognized algorithm name.');
      }
      const out = { name: registered };
      for (const [member, kind, required] of DICTIONARIES[known[registered]]) {
        const v = alg[member];
        if (v === undefined) {
          if (required) throw new TypeError(`Failed to normalize the algorithm: '${member}' is required in '${registered}'.`);
          continue;
        }
        switch (kind) {
          case 'bytes': out[member] = viewOf(v, op, true); break;
          case 'hash': out[member] = normalize(v, 'digest').name; break;
          case 'octet': out[member] = enforceRange(v, 255, member); break;
          case 'short': out[member] = enforceRange(v, 65535, member); break;
          case 'long': out[member] = enforceRange(v, 4294967295, member); break;
          case 'string': out[member] = String(v); break;
          case 'bigint':
            if (R(taTag, v, []) !== 'Uint8Array') throw new TypeError(`Failed to normalize the algorithm: '${member}' is not a Uint8Array.`);
            out[member] = new U8(v);
            break;
          case 'key': out[member] = keySlot(v, op).h; break;
        }
      }
      return out;
    }
    // What the native side takes as JSON (the binary members go as arguments of their own).
    function paramsOf(n) {
      const p = {};
      for (const k of ['name', 'hash', 'length', 'tagLength', 'saltLength', 'iterations', 'namedCurve', 'modulusLength', 'public'])
        if (n[k] !== undefined) p[k] = n[k];
      return p;
    }

    const KEY_FORMATS = ['raw', 'spki', 'pkcs8', 'jwk'];
    const KEY_USAGES = ['encrypt', 'decrypt', 'sign', 'verify', 'deriveKey', 'deriveBits', 'wrapKey', 'unwrapKey'];
    function keyFormat(v, what) {
      const s = String(v);
      if (!KEY_FORMATS.includes(s)) throw new TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value '${s}' is not a valid enum value of type KeyFormat.`);
      return s;
    }
    function keyUsages(v, what) {
      if (v === null || typeof v !== 'object' || typeof v[Symbol.iterator] !== 'function')
        throw new TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value cannot be converted to a sequence.`);
      const out = [];
      for (const u of v) {
        const s = String(u);
        if (!KEY_USAGES.includes(s)) throw new TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value '${s}' is not a valid enum value of type KeyUsage.`);
        out.push(s);
      }
      return out;
    }
    // WebIDL's JsonWebKey: its members as strings, booleans and lists, in its order, for the native side to read.
    function jsonWebKey(v, what) {
      if (v === null || typeof v !== 'object') throw new TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The key data is not a JsonWebKey.`);
      const out = {};
      for (const k of ['alg', 'crv', 'd', 'dp', 'dq', 'e', 'ext', 'k', 'key_ops', 'kty', 'n', 'oth', 'p', 'q', 'qi', 'use', 'x', 'y']) {
        const m = v[k];
        if (m === undefined) continue;
        if (k === 'ext') out[k] = !!m;
        else if (k === 'key_ops') out[k] = keyUsageStrings(m, what);
        else if (k === 'oth') out[k] = [];
        else out[k] = String(m);
      }
      return jsonStringify(out);
    }
    function keyUsageStrings(v, what) {
      if (v === null || typeof v !== 'object' || typeof v[Symbol.iterator] !== 'function')
        throw new TypeError(`Failed to execute '${what}' on 'SubtleCrypto': key_ops cannot be converted to a sequence.`);
      const out = [];
      for (const u of v) out.push(String(u));
      return out;
    }

    // The spec's "in parallel" steps, run now; the promise settled in a task of the event loop.
    function settled(work) {
      return new PromiseC((resolve, reject) => {
        let ok = false, value;
        try { value = work(); ok = true; } catch (e) { value = e; }
        queueTask(() => (ok ? resolve : reject)(value));
      });
    }
    const rejected = (e) => new PromiseC((_, reject) => reject(e));
    function needs(count, given, what) {
      if (given < count) throw new TypeError(`Failed to execute '${what}' on 'SubtleCrypto': ${count} arguments required, but only ${given} present.`);
    }

    // ---- SubtleCrypto ----

    let subtleObject = null;
    class SubtleCrypto {
      constructor() { throw new TypeError('Illegal constructor'); }

      encrypt(algorithm, key, data) { return cipher(this, 'encrypt', arguments.length, algorithm, key, data); }
      decrypt(algorithm, key, data) { return cipher(this, 'decrypt', arguments.length, algorithm, key, data); }

      sign(algorithm, key, data) {
        try {
          subtleThis(this);
          needs(3, arguments.length, 'sign');
          const k = keySlot(key, 'sign');
          const d = viewOf(data, 'sign', true);
          const n = normalize(algorithm, 'sign');
          return settled(() => cryptoCall('sign', jsonStringify({ alg: paramsOf(n), key: k.h }), d)[0]);
        } catch (e) { return rejected(e); }
      }

      verify(algorithm, key, signature, data) {
        try {
          subtleThis(this);
          needs(4, arguments.length, 'verify');
          const k = keySlot(key, 'verify');
          const s = viewOf(signature, 'verify', true);
          const d = viewOf(data, 'verify', true);
          const n = normalize(algorithm, 'verify');
          return settled(() => new U8(cryptoCall('verify', jsonStringify({ alg: paramsOf(n), key: k.h }), d, s)[0])[0] === 1);
        } catch (e) { return rejected(e); }
      }

      digest(algorithm, data) {
        try {
          subtleThis(this);
          needs(2, arguments.length, 'digest');
          const d = viewOf(data, 'digest', true);
          const n = normalize(algorithm, 'digest');
          return settled(() => cryptoCall('digest', jsonStringify({ hash: n.name }), d)[0]);
        } catch (e) { return rejected(e); }
      }

      generateKey(algorithm, extractable, keyUsages_) {
        try {
          subtleThis(this);
          needs(3, arguments.length, 'generateKey');
          const usages = keyUsages(keyUsages_, 'generateKey');
          const n = normalize(algorithm, 'generateKey');
          return settled(() => keysOf(cryptoCall('generate', jsonStringify({ alg: paramsOf(n), extractable: !!extractable, usages }), n.publicExponent)[0]));
        } catch (e) { return rejected(e); }
      }

      deriveKey(algorithm, baseKey, derivedKeyType, extractable, keyUsages_) {
        try {
          subtleThis(this);
          needs(5, arguments.length, 'deriveKey');
          const k = keySlot(baseKey, 'deriveKey');
          const usages = keyUsages(keyUsages_, 'deriveKey');
          const n = normalize(algorithm, 'deriveBits');
          const derived = { ...normalize(derivedKeyType, 'importKey'), ...normalize(derivedKeyType, 'get key length') };
          const p = { alg: paramsOf(n), key: k.h, derived: { alg: paramsOf(derived) }, extractable: !!extractable, usages };
          return settled(() => keysOf(cryptoCall('deriveKey', jsonStringify(p), n.salt, n.info)[0]));
        } catch (e) { return rejected(e); }
      }

      deriveBits(algorithm, baseKey, length) {
        try {
          subtleThis(this);
          needs(2, arguments.length, 'deriveBits');
          const k = keySlot(baseKey, 'deriveBits');
          const bits = length === undefined || length === null ? null : unsignedLong(length);
          const n = normalize(algorithm, 'deriveBits');
          return settled(() => cryptoCall('deriveBits', jsonStringify({ alg: paramsOf(n), key: k.h, length: bits }), n.salt, n.info)[0]);
        } catch (e) { return rejected(e); }
      }

      importKey(format, keyData, algorithm, extractable, keyUsages_) {
        try {
          subtleThis(this);
          needs(5, arguments.length, 'importKey');
          const f = keyFormat(format, 'importKey');
          let data;
          if (f === 'jwk') {
            if (isBufferSource(keyData)) throw new TypeError("Failed to execute 'importKey' on 'SubtleCrypto': A JWK is not a BufferSource.");
            data = jsonWebKey(keyData, 'importKey');
          } else {
            data = viewOf(keyData, 'importKey', true);
          }
          const usages = keyUsages(keyUsages_, 'importKey');
          const n = normalize(algorithm, 'importKey');
          return settled(() => keysOf(cryptoCall('import', jsonStringify({ format: f, alg: paramsOf(n), extractable: !!extractable, usages }), data)[0]));
        } catch (e) { return rejected(e); }
      }

      exportKey(format, key) {
        try {
          subtleThis(this);
          needs(2, arguments.length, 'exportKey');
          const f = keyFormat(format, 'exportKey');
          const k = keySlot(key, 'exportKey');
          return settled(() => {
            const out = cryptoCall('export', jsonStringify({ format: f, key: k.h }))[0];
            return f === 'jwk' ? jsonParse(asciiOf(out)) : out;
          });
        } catch (e) { return rejected(e); }
      }

      wrapKey(format, key, wrappingKey, wrapAlgorithm) {
        try {
          subtleThis(this);
          needs(4, arguments.length, 'wrapKey');
          const f = keyFormat(format, 'wrapKey');
          const k = keySlot(key, 'wrapKey');
          const w = keySlot(wrappingKey, 'wrapKey');
          let n;
          try { n = normalize(wrapAlgorithm, 'wrapKey'); } catch { n = normalize(wrapAlgorithm, 'encrypt'); }
          const p = { format: f, key: k.h, wrappingKey: w.h, alg: paramsOf(n) };
          return settled(() => cryptoCall('wrap', jsonStringify(p), n.iv || n.counter || n.label, n.additionalData)[0]);
        } catch (e) { return rejected(e); }
      }

      unwrapKey(format, wrappedKey, unwrappingKey, unwrapAlgorithm, unwrappedKeyAlgorithm, extractable, keyUsages_) {
        try {
          subtleThis(this);
          needs(7, arguments.length, 'unwrapKey');
          const f = keyFormat(format, 'unwrapKey');
          const wrapped = viewOf(wrappedKey, 'unwrapKey', true);
          const w = keySlot(unwrappingKey, 'unwrapKey');
          const usages = keyUsages(keyUsages_, 'unwrapKey');
          let n;
          try { n = normalize(unwrapAlgorithm, 'unwrapKey'); } catch { n = normalize(unwrapAlgorithm, 'decrypt'); }
          const imported = normalize(unwrappedKeyAlgorithm, 'importKey');
          const p = { format: f, unwrappingKey: w.h, alg: paramsOf(n), unwrapped: { alg: paramsOf(imported), extractable: !!extractable, usages } };
          return settled(() => keysOf(cryptoCall('unwrap', jsonStringify(p), wrapped, n.iv || n.counter || n.label, n.additionalData)[0]));
        } catch (e) { return rejected(e); }
      }
    }
    function subtleThis(o) {
      if (o !== subtleObject) throw new TypeError('Illegal invocation');
    }
    function cipher(self, op, given, algorithm, key, data) {
      try {
        subtleThis(self);
        needs(3, given, op);
        const k = keySlot(key, op);
        const d = viewOf(data, op, true);
        const n = normalize(algorithm, op);
        // The second and third bytes: AES's iv or counter, then GCM's additionalData; RSA-OAEP's label.
        return settled(() => cryptoCall(op, jsonStringify({ alg: paramsOf(n), key: k.h }), d, n.iv || n.counter || n.label, n.additionalData)[0]);
      } catch (e) { return rejected(e); }
    }

    // ---- Crypto ----

    // The typed arrays getRandomValues fills (not Float16/32/64Array, not DataView).
    const RANDOM_TYPES = ['Int8Array', 'Uint8Array', 'Uint8ClampedArray', 'Int16Array', 'Uint16Array', 'Int32Array', 'Uint32Array',
      'BigInt64Array', 'BigUint64Array'];
    const RANDOM_TYPE_SET = Object.freeze(Object.assign(Object.create(null), Object.fromEntries(RANDOM_TYPES.map((t) => [t, true]))));
    const sharedBufferLength = typeof SharedArrayBuffer === 'function' ? getterOf(SharedArrayBuffer.prototype, 'byteLength') : null;
    // The native side's "Name:message", as the exception it names (with the String methods taken at start-up).
    function systemFailure(r) {
      const i = R(stringIndexOf, r, [':']);
      const name = R(stringSlice, r, [0, i]), message = R(stringSlice, r, [i + 1]);
      return name === 'TypeError' ? new TypeError(message) : fail(name, message);
    }
    // A version 4 UUID from the system's CSPRNG, made natively (blob: URLs and form boundaries take it here).
    function systemUUID() {
      const r = R(cryptoNative, N, ['uuid']);
      if (typeof r === 'string') throw systemFailure(r);
      const uuid = r[0];
      if (typeof uuid !== 'string' || uuid.length !== 36) throw fail('OperationError', 'The system gave no UUID.');
      return uuid;
    }
    class Crypto {
      constructor() { throw new TypeError('Illegal constructor'); }
      get subtle() {
        if (this !== cryptoObject) throw new TypeError('Illegal invocation');
        return subtleObject;
      }
      getRandomValues(array) {
        if (this !== cryptoObject) throw new TypeError('Illegal invocation');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'getRandomValues' on 'Crypto': 1 argument required, but only 0 present.");
        const tag = array !== null && typeof array === 'object' ? R(taTag, array, []) : undefined;
        if (tag === undefined) {
          let view = false;
          try { R(dvLength, array, []); view = true; } catch { /* not a DataView */ }
          if (!view) throw new TypeError("Failed to execute 'getRandomValues' on 'Crypto': parameter 1 is not of type 'ArrayBufferView'.");
        }
        if (!(tag in RANDOM_TYPE_SET)) throw fail('TypeMismatchError', "The provided ArrayBufferView is of type '" + (tag || 'DataView') + "', which is not an integer array type.");
        if (sharedBufferLength) {
          let shared = false;
          try { R(sharedBufferLength, R(taBuffer, array, []), []); shared = true; } catch { /* not shared */ }
          // As WebIDL's ArrayBufferView without [AllowShared].
          if (shared) throw new TypeError("Failed to execute 'getRandomValues' on 'Crypto': The provided ArrayBufferView value must not be shared.");
        }
        // Only the system's CSPRNG, into the array's own memory: its type (the intrinsic tag, checked natively against
        // its element size), quota and memory are read natively from its internal slots.
        const r = R(cryptoNative, N, ['fill', array, tag]);
        if (r !== undefined) throw systemFailure(r);
        return array;
      }
      randomUUID() {
        if (this !== cryptoObject) throw new TypeError('Illegal invocation');
        return systemUUID();
      }
    }
    const cryptoObject = Object.create(Crypto.prototype);
    subtleObject = Object.create(SubtleCrypto.prototype);
    for (const C of [Crypto, SubtleCrypto, CryptoKey]) {
      Object.defineProperty(C.prototype, Symbol.toStringTag, { value: C.name, configurable: true });
      for (const k of Object.getOwnPropertyNames(C.prototype)) {
        const d = Object.getOwnPropertyDescriptor(C.prototype, k);
        if (k !== 'constructor') Object.defineProperty(C.prototype, k, { ...d, enumerable: true });
      }
    }

    // ---- The secure context ----

    // The members [SecureContext] gives, kept to be put back when a page of a secure context comes.
    const secureMembers = ['subtle', 'randomUUID'].map((k) => [k, Object.getOwnPropertyDescriptor(Crypto.prototype, k)]);
    function trustworthyURL(href) {
      href = String(href);
      if (/^about:(blank|srcdoc)([?#]|$)/i.test(href)) return true;
      let u;
      try { u = new URL(href); } catch { return false; }
      const scheme = u.protocol.slice(0, -1).toLowerCase();
      if (scheme === 'data') return true;
      // A blob: URL's origin is its creator's (blob:null/… from a file: page: the creator decides, through the parent).
      if (scheme === 'blob') return u.pathname.startsWith('null/') || trustworthyURL(u.pathname);
      if (scheme === 'https' || scheme === 'wss' || scheme === 'file') return true;
      const host = u.hostname.toLowerCase();
      return host === 'localhost' || host.endsWith('.localhost') || /^127\.\d+\.\d+\.\d+$/.test(host) || host === '[::1]';
    }
    // Called by __lily_load (09-host.js) once the page's address is known; `declared` is the host's own word, if any.
    function applySecureContext(declared) {
      let secure = typeof declared === 'boolean' ? declared : trustworthyURL(currentURL());
      if (secure && realmParent) {
        try { secure = realmParent.isSecureContext === true; } catch { secure = false; }
      }
      Object.defineProperty(G, 'isSecureContext', { value: secure, writable: true, configurable: true, enumerable: true });
      for (const [k, d] of secureMembers) {
        if (secure) Object.defineProperty(Crypto.prototype, k, d);
        else delete Crypto.prototype[k];
      }
      for (const [k, C] of [['SubtleCrypto', SubtleCrypto], ['CryptoKey', CryptoKey]]) {
        if (secure) Object.defineProperty(G, k, { value: C, writable: true, configurable: true, enumerable: false });
        else delete G[k];
      }
    }
    return { cryptoObject, Crypto, SubtleCrypto, CryptoKey, isCryptoKey, cloneCryptoKey, cryptoKeySeal, cryptoKeyUnseal, applySecureContext, systemUUID };
  })();

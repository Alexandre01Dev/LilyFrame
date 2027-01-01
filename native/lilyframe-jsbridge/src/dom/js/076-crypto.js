  // ---- Web Crypto (W3C Web Cryptography API): crypto.getRandomValues, crypto.randomUUID, crypto.subtle, CryptoKey.
  // The native side (src/crypto/mod.rs, its threat model at its head) keeps the keys, decides what each key may do, and
  // calls the system's primitives. Here: WebIDL's conversions, the algorithms' normalization, CryptoKey objects that
  // hold a handle and nothing of the key, and the promises, settled in a task of the bridge's event loop ("queue a
  // global task"); what may take long (RSA generation, PBKDF2) runs natively on a thread of its own, polled from the
  // event loop.
  //
  // A surface (its Crypto, SubtleCrypto and CryptoKey, and a native store of its own, named by a random token) for
  // each realm, and one for each worker: a realm or a worker cannot name another's keys; a key passes from one to
  // another only as a structured clone (a copy, made natively). A key's handle is 64 random bits.
  //
  // The page may replace any built-in (a getter, a global, a prototype method, Object.prototype.toJSON, a setter on
  // Array.prototype[0]): everything called here at call time was taken at start-up, internal records have no
  // prototype, internal lists are filled by definitions (no setter runs), the JSON sent to the native side is written
  // here (no toJSON is asked), and what the native side gives back is read as own properties.
  //
  // Secure context: crypto.subtle, crypto.randomUUID, SubtleCrypto and CryptoKey exist only in one, decided as a browser
  // does (HTML's "is a secure context", Secure Contexts' "potentially trustworthy URL"): https:, wss:, file: (both hosts'
  // local site is file:), localhost and *.localhost, 127.0.0.0/8 and [::1], about:blank, about:srcdoc, data:, and a
  // blob: URL by its creator (one of this realm's own blob: URLs, or one whose origin is trustworthy; not blob:null at
  // the top). An iframe's is decided by its parent (in its realm's first __lily_load). The host may decide its page's
  // (`secureContext` in the first __lily_load); a later __lily_load can only lower it (the host's entry points are no
  // page's to call since lily/trust-capabilities, and the rule stays). A worker's realm is its page's, given as it is
  // made (0865-workers.js). isSecureContext reads it. ----

  // (Its own scope: only these names are the DOM's.)
  const { cryptoObject, Crypto, SubtleCrypto, CryptoKey, isCryptoKey, cloneCryptoKey, applySecureContext, frameSecureContext,
    workerCrypto, systemUUID, digestOf, parkCryptoKey, claimCryptoKey, pageSecureContext, lowerSecureContext } = (() => {
    // This realm's secure context as its parent decided it when it made the realm (__lily_new_realm's fourth argument;
    // none at the top, where the host's first __lily_load decides).
    const realmSecure = globalThis.__lily_realm_secure === true;
    delete globalThis.__lily_realm_secure;
    // ---- Taken at start-up: what is called at call time. ----
    const cryptoNative = N.crypto;
    const R = Reflect.apply;
    const U8 = Uint8Array;
    const PromiseC = Promise;
    const ErrorTypes = { TypeError };
    const jsonStringify = JSON.stringify; // on primitives only (no toJSON is looked up on them)
    const jsonParse = JSON.parse;
    const StringOf = String, NumberOf = Number, isFiniteNumber = Number.isFinite, trunc = Math.trunc;
    const isArray = Array.isArray;
    const fromCharCode = String.fromCharCode;
    const stringIndexOf = String.prototype.indexOf, stringSlice = String.prototype.slice, charCodeAt = String.prototype.charCodeAt;
    const hasOwn = Object.prototype.hasOwnProperty;
    const objectKeys = Object.keys, defineProperty = Object.defineProperty, create = Object.create, freeze = Object.freeze;
    const getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor, getPrototypeOf = Object.getPrototypeOf;
    const getOwnPropertyNames = Object.getOwnPropertyNames;
    const wmGet = WeakMap.prototype.get, wmSet = WeakMap.prototype.set, wmHas = WeakMap.prototype.has;
    const mapHas = Map.prototype.has;
    const Registry = typeof FinalizationRegistry === 'function' ? FinalizationRegistry : null;
    const registryRegister = Registry ? Registry.prototype.register : null;
    const getterOf = (o, k) => getOwnPropertyDescriptor(o, k).get;
    const TA = getPrototypeOf(U8.prototype);
    const taTag = getterOf(TA, Symbol.toStringTag);
    const taBuffer = getterOf(TA, 'buffer');
    const taOffset = getterOf(TA, 'byteOffset');
    const taLength = getterOf(TA, 'byteLength');
    const dvBuffer = getterOf(DataView.prototype, 'buffer');
    const dvOffset = getterOf(DataView.prototype, 'byteOffset');
    const dvLength = getterOf(DataView.prototype, 'byteLength');
    const abLength = getterOf(ArrayBuffer.prototype, 'byteLength');
    const sabLength = typeof SharedArrayBuffer === 'function' ? getterOf(SharedArrayBuffer.prototype, 'byteLength') : null;

    // ---- Safe helpers: records without a prototype, own reads, lists filled by definitions, JSON written here. ----
    const record = () => create(null);
    const own = (o, k) => (o !== null && typeof o === 'object' && R(hasOwn, o, [k]) ? o[k] : undefined);
    const append = (list, v) => R(defineProperty, null, [list, list.length, { __proto__: null, value: v, writable: true, enumerable: true, configurable: true }]);
    const set = (o, k, v) => R(defineProperty, null, [o, k, { __proto__: null, value: v, writable: true, enumerable: true, configurable: true }]);
    // A record's or list's JSON (only this file's own: records, lists, strings, numbers, booleans, null).
    function toJson(v) {
      if (v === null || typeof v !== 'object') return jsonStringify(v);
      let s = '';
      if (isArray(v)) {
        for (let i = 0; i < v.length; i++) s += (i ? ',' : '') + toJson(v[i]);
        return '[' + s + ']';
      }
      const keys = objectKeys(v);
      for (let i = 0; i < keys.length; i++) {
        const x = v[keys[i]];
        if (x === undefined) continue;
        s += (s ? ',' : '') + jsonStringify(keys[i]) + ':' + toJson(x);
      }
      return '{' + s + '}';
    }
    function lowerAscii(s) {
      let out = '';
      for (let i = 0; i < s.length; i++) {
        const c = R(charCodeAt, s, [i]);
        out += R(fromCharCode, null, [c >= 65 && c <= 90 ? c + 32 : c]);
      }
      return out;
    }
    const startsWith = (s, prefix) => R(stringSlice, s, [0, prefix.length]) === prefix;
    // A string's UTF-8, in a Uint8Array (read in place by the native side, then wiped), and the wiping.
    function utf8Bytes(s) {
      let n = 0;
      for (let i = 0; i < s.length; i++) {
        const c = R(charCodeAt, s, [i]);
        if (c < 0x80) n += 1;
        else if (c < 0x800) n += 2;
        else if (c >= 0xd800 && c < 0xdc00 && i + 1 < s.length) { const d = R(charCodeAt, s, [i + 1]); if (d >= 0xdc00 && d < 0xe000) { n += 4; i++; } else n += 3; }
        else n += 3;
      }
      const out = new U8(n);
      let j = 0;
      for (let i = 0; i < s.length; i++) {
        let c = R(charCodeAt, s, [i]);
        if (c >= 0xd800 && c < 0xdc00 && i + 1 < s.length) {
          const d = R(charCodeAt, s, [i + 1]);
          if (d >= 0xdc00 && d < 0xe000) { c = 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00); i++; }
        }
        if (c >= 0xd800 && c < 0xe000) c = 0xfffd;
        if (c < 0x80) out[j++] = c;
        else if (c < 0x800) { out[j++] = 0xc0 | (c >> 6); out[j++] = 0x80 | (c & 63); }
        else if (c < 0x10000) { out[j++] = 0xe0 | (c >> 12); out[j++] = 0x80 | ((c >> 6) & 63); out[j++] = 0x80 | (c & 63); }
        else { out[j++] = 0xf0 | (c >> 18); out[j++] = 0x80 | ((c >> 12) & 63); out[j++] = 0x80 | ((c >> 6) & 63); out[j++] = 0x80 | (c & 63); }
      }
      return out;
    }
    const wipeBytes = (b) => { const n = R(taLength, b, []); for (let i = 0; i < n; i++) b[i] = 0; };
    // An enum value of a table (whose keys are lower-cased), matched exactly.
    const exact = (t, s) => { const f = own(t, lowerAscii(s)); return !!f && f[0] === s; };

    // The native side's "Name:message", as the exception it names.
    function systemFailure(r) {
      const i = R(stringIndexOf, r, [':']);
      const name = R(stringSlice, r, [0, i]), message = R(stringSlice, r, [i + 1]);
      return name === 'TypeError' ? new ErrorTypes.TypeError(message) : fail(name, message);
    }
    // A native call: its outputs (a native list: own elements), or the exception it failed with. Its arguments are
    // listed one by one (no spread: an iterator is the page's to replace).
    function native(op, a1, a2, a3, a4, a5) {
      const r = R(cryptoNative, N, [op, a1, a2, a3, a4, a5]);
      if (typeof r === 'string') throw systemFailure(r);
      return r;
    }
    // The digest of bytes for the bridge itself, secure context or not (a fetch's `integrity`, 07-window.js): `sha256`, `sha384`, `sha512`.
    function digestOf(kind, bytes) {
      const p = record();
      p.hash = kind === 'sha256' ? 'SHA-256' : kind === 'sha384' ? 'SHA-384' : 'SHA-512';
      return native('digest', toJson(p), bytes)[0];
    }
    // A version 4 UUID from the system's CSPRNG, made natively (blob: URLs and form boundaries take it here).
    function systemUUID() {
      const r = R(cryptoNative, N, ['uuid']);
      if (typeof r === 'string') throw systemFailure(r);
      const uuid = r[0];
      if (typeof uuid !== 'string' || uuid.length !== 36) throw fail('OperationError', 'The system gave no UUID.');
      return uuid;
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
      if (!view) throw new ErrorTypes.TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value is not of type '(ArrayBuffer or ArrayBufferView)'.`);
      return copy ? new U8(view) : view;
    }
    const isBufferSource = (v) => { try { viewOf(v, '', false); return true; } catch { return false; } };

    // WebIDL integers: [EnforceRange] ones throw out of range; a plain unsigned long wraps.
    function enforceRange(v, max, what) {
      const n = NumberOf(v);
      if (!isFiniteNumber(n)) throw new ErrorTypes.TypeError(`${what} is not a finite number.`);
      const t = trunc(n);
      if (t < 0 || t > max) throw new ErrorTypes.TypeError(`${what} is outside the range [0, ${max}].`);
      return t + 0;
    }
    function unsignedLong(v) {
      const n = NumberOf(v);
      if (!isFiniteNumber(n)) return 0;
      const t = trunc(n) % 4294967296;
      return t < 0 ? t + 4294967296 : t + 0;
    }

    // ---- Algorithms: the names each operation knows, and their dictionaries' members (WebIDL's order). ----

    const DICTIONARIES = {
      __proto__: null,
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
    // An operation's names, lower-cased (a name matches case-insensitively), to [the registered name, its dictionary].
    const table = (pairs) => {
      const t = record();
      for (const [name, dictionary] of pairs) t[lowerAscii(name)] = freeze([name, dictionary]);
      return freeze(t);
    };
    const CIPHERS = [['RSA-OAEP', 'RsaOaepParams'], ['AES-CTR', 'AesCtrParams'], ['AES-CBC', 'AesCbcParams'], ['AES-GCM', 'AesGcmParams']];
    const SIGNERS = [['RSASSA-PKCS1-v1_5', 'Algorithm'], ['RSA-PSS', 'RsaPssParams'], ['ECDSA', 'EcdsaParams'], ['HMAC', 'Algorithm']];
    const OPERATIONS = freeze({
      __proto__: null,
      encrypt: table(CIPHERS),
      decrypt: table(CIPHERS),
      sign: table(SIGNERS),
      verify: table(SIGNERS),
      digest: table(['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512'].map((n) => [n, 'Algorithm'])),
      generateKey: table([...RSA.map((n) => [n, 'RsaHashedKeyGenParams']), ['ECDSA', 'EcKeyGenParams'], ['ECDH', 'EcKeyGenParams'],
        ...AES.map((n) => [n, 'AesKeyGenParams']), ['HMAC', 'HmacKeyGenParams']]),
      deriveBits: table([['ECDH', 'EcdhKeyDeriveParams'], ['HKDF', 'HkdfParams'], ['PBKDF2', 'Pbkdf2Params']]),
      importKey: table([...RSA.map((n) => [n, 'RsaHashedImportParams']), ['ECDSA', 'EcKeyImportParams'], ['ECDH', 'EcKeyImportParams'],
        ['HMAC', 'HmacImportParams'], ...AES.map((n) => [n, 'Algorithm']), ['HKDF', 'Algorithm'], ['PBKDF2', 'Algorithm']]),
      'get key length': table([...AES.map((n) => [n, 'AesDerivedKeyParams']), ['HMAC', 'HmacImportParams'], ['HKDF', 'Algorithm'], ['PBKDF2', 'Algorithm']]),
      wrapKey: table([]),
      unwrapKey: table([]),
    });
    // Names the spec (or its drafts) has that LilyFrame does not do yet.
    const NOT_IMPLEMENTED = table(['AES-KW', 'Ed25519', 'X25519', 'Ed448', 'X448', 'ChaCha20-Poly1305', 'SHA3-256', 'SHA3-384',
      'SHA3-512', 'cSHAKE128', 'cSHAKE256', 'Argon2d', 'Argon2i', 'Argon2id', 'KMAC128', 'KMAC256', 'ML-KEM-512', 'ML-KEM-768',
      'ML-KEM-1024', 'ML-DSA-44', 'ML-DSA-65', 'ML-DSA-87', 'AES-OCB'].map((n) => [n, '']));
    const PARAMS = freeze(['name', 'hash', 'length', 'tagLength', 'saltLength', 'iterations', 'namedCurve', 'modulusLength', 'public']);
    const KEY_FORMATS = table([['raw', ''], ['spki', ''], ['pkcs8', ''], ['jwk', '']]);
    const KEY_USAGES = table(['encrypt', 'decrypt', 'sign', 'verify', 'deriveKey', 'deriveBits', 'wrapKey', 'unwrapKey'].map((n) => [n, '']));
    const JWK_MEMBERS = freeze(['alg', 'crv', 'd', 'dp', 'dq', 'e', 'ext', 'k', 'key_ops', 'kty', 'n', 'oth', 'p', 'q', 'qi', 'use', 'x', 'y']);
    const RSA_NAMES = table(RSA.map((n) => [n, '']));
    const RANDOM_TYPES = table(['Int8Array', 'Uint8Array', 'Uint8ClampedArray', 'Int16Array', 'Uint16Array', 'Int32Array', 'Uint32Array',
      'BigInt64Array', 'BigUint64Array'].map((n) => [n, '']));

    function keyFormat(v, what) {
      const s = StringOf(v);
      if (!exact(KEY_FORMATS, s)) throw new ErrorTypes.TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value '${s}' is not a valid enum value of type KeyFormat.`);
      return s;
    }
    // (the page's own iterable: iterating it runs the page's code, as WebIDL's sequence does)
    function keyUsages(v, what) {
      if (v === null || typeof v !== 'object' || typeof v[Symbol.iterator] !== 'function')
        throw new ErrorTypes.TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value cannot be converted to a sequence.`);
      const out = [];
      for (const u of v) {
        const s = StringOf(u);
        if (!exact(KEY_USAGES, s)) throw new ErrorTypes.TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The provided value '${s}' is not a valid enum value of type KeyUsage.`);
        append(out, s);
      }
      return out;
    }
    function keyUsageStrings(v, what) {
      if (v === null || typeof v !== 'object' || typeof v[Symbol.iterator] !== 'function')
        throw new ErrorTypes.TypeError(`Failed to execute '${what}' on 'SubtleCrypto': key_ops cannot be converted to a sequence.`);
      const out = [];
      for (const u of v) append(out, StringOf(u));
      return out;
    }
    // WebIDL's JsonWebKey: its members as strings, booleans and lists, in its order, as JSON for the native side.
    function jsonWebKey(v, what) {
      if (v === null || typeof v !== 'object') throw new ErrorTypes.TypeError(`Failed to execute '${what}' on 'SubtleCrypto': The key data is not a JsonWebKey.`);
      const out = record();
      for (let i = 0; i < JWK_MEMBERS.length; i++) {
        const k = JWK_MEMBERS[i];
        const m = v[k];
        if (m === undefined) continue;
        out[k] = k === 'ext' ? !!m : k === 'key_ops' ? keyUsageStrings(m, what) : k === 'oth' ? [] : StringOf(m);
      }
      return toJson(out);
    }

    // The spec's "in parallel" steps, run now; the promise settled in a task of the event loop.
    function settled(work) {
      return new PromiseC((resolve, reject) => {
        let ok = false, value;
        try { value = work(); ok = true; } catch (e) { value = e; }
        queueTask(() => (ok ? resolve : reject)(value));
      });
    }
    // The same, the work native and on a thread of its own (a job), polled from the event loop until it is done.
    function settledJob(op, json, bytes, then) {
      return new PromiseC((resolve, reject) => {
        let job;
        try { job = native('start', op, json, bytes)[0]; } catch (e) { queueTask(() => reject(e)); return; }
        const poll = () => {
          const r = R(cryptoNative, N, ['poll', job]);
          if (typeof r === 'string') { reject(systemFailure(r)); return; }
          if (r.length === 0) { addInternalTimer(poll, 1); return; }
          try { resolve(then(r[0])); } catch (e) { reject(e); }
        };
        addInternalTimer(poll, 0);
      });
    }
    const rejected = (e) => new PromiseC((_, reject) => reject(e));
    function needs(count, given, what) {
      if (given < count) throw new ErrorTypes.TypeError(`Failed to execute '${what}' on 'SubtleCrypto': ${count} arguments required, but only ${given} present.`);
    }

    // ---- The surfaces: one for this realm's window, one for each worker. ----

    const surfaces = []; // this realm's (its window's, its workers')
    const surfaceOfGlobal = new WeakMap(); // a worker's global -> its surface
    const surfaceOf = (key) => {
      for (let i = 0; i < surfaces.length; i++) if (R(wmHas, surfaces[i].keys, [key])) return surfaces[i];
      return null;
    };
    const isCryptoKey = (v) => v !== null && typeof v === 'object' && surfaceOf(v) !== null;
    // A structured clone of a key (postMessage, structuredClone, a worker): a copy of the same key in the receiving
    // surface's store (`into`: its global; the key's own surface when none), non-extractable still when it was. Made
    // natively: nothing of the key passes here.
    function cloneCryptoKey(key, into) {
      const from = surfaceOf(key);
      const to = (into && R(wmGet, surfaceOfGlobal, [into])) || (into === G && surfaces[0]) || from;
      const p = record();
      p.store = from.store;
      p.into = to.store;
      p.key = R(wmGet, from.keys, [key]).h;
      return to.keysOf(native('clone', toJson(p))[0]);
    }
    // A key sent to a realm that shares no object with this one (a worker's, 0865-workers.js): a copy in a store of its
    // own, named by a random token only the message carries ({ s: token, h: handle }); the receiving realm copies it into
    // its own store and forgets the transit's (claimCryptoKey). Made natively: nothing of the key passes here.
    function parkCryptoKey(key) {
      const from = surfaceOf(key);
      const p = record();
      p.store = from.store;
      p.into = systemUUID();
      p.transit = 'into'; // (the page's: its workers run in worlds of their own)
      p.key = R(wmGet, from.keys, [key]).h;
      const d = jsonParse(native('clone', toJson(p))[0]);
      return { __proto__: null, s: p.into, h: own(d, 'h') };
    }
    function claimCryptoKey(transit, h) {
      const p = record();
      p.store = StringOf(transit);
      p.into = main.store;
      p.transit = 'store';
      p.key = StringOf(h);
      const key = main.keysOf(native('clone', toJson(p))[0]);
      const r = record();
      r.store = p.store;
      r.transit = 'store';
      r.key = p.key;
      try { R(cryptoNative, N, ['release', toJson(r)]); } catch { /* already gone */ }
      return key;
    }

    function makeSurface(secure) {
      // This surface's store: its token is in no global and no object the page reaches.
      const store = systemUUID();
      const keys = new WeakMap(); // CryptoKey -> { h, type, extractable, algorithm, usages } (a record)
      // A key collected: its native copy forgotten (and wiped). The world's end forgets the rest (lfjs_free).
      const registry = Registry ? new Registry((h) => {
        const p = record();
        p.store = store;
        p.key = h;
        try { R(cryptoNative, N, ['release', toJson(p)]); } catch { /* the world is ending */ }
      }) : null;
      let making = false;
      class CryptoKey {
        constructor() { if (!making) throw new ErrorTypes.TypeError('Illegal constructor'); }
        get type() { return slotOf(this).type; }
        get extractable() { return slotOf(this).extractable; }
        get algorithm() { return slotOf(this).algorithm; }
        get usages() { return slotOf(this).usages; }
      }
      function slotOf(key, what) {
        const s = key !== null && typeof key === 'object' ? R(wmGet, keys, [key]) : undefined;
        if (!s) throw new ErrorTypes.TypeError(what ? `Failed to execute '${what}' on 'SubtleCrypto': parameter is not of type 'CryptoKey'.` : 'Illegal invocation');
        return s;
      }
      // A key the native side made, from its description ({ h, type, extractable, algorithm, usages }, read as own
      // properties of what JSON.parse made).
      function makeKey(d) {
        const h = own(d, 'h');
        if (typeof h !== 'string' || h.length !== 16) throw fail('OperationError', 'The native side gave no key.');
        making = true;
        let key;
        try { key = new CryptoKey(); } finally { making = false; }
        const algorithm = own(d, 'algorithm');
        const exponent = own(algorithm, 'publicExponent');
        if (isArray(exponent)) {
          const e = new U8(exponent.length);
          for (let i = 0; i < exponent.length; i++) e[i] = exponent[i];
          set(algorithm, 'publicExponent', e);
        }
        const slot = record();
        slot.h = h;
        slot.type = own(d, 'type');
        slot.extractable = own(d, 'extractable') === true;
        slot.algorithm = algorithm;
        slot.usages = own(d, 'usages');
        R(wmSet, keys, [key, slot]);
        if (registry) R(registryRegister, registry, [key, h]);
        return key;
      }
      function keysOf(text) {
        const d = jsonParse(text);
        // A CryptoKeyPair's members come out in a dictionary's (lexicographic) order.
        if (own(d, 'publicKey') !== undefined) return { privateKey: makeKey(own(d, 'privateKey')), publicKey: makeKey(own(d, 'publicKey')) };
        return makeKey(d);
      }
      // The parameters' record: the store, the algorithm's members (its binary ones go as arguments of their own).
      function paramsOf(n) {
        const p = record();
        for (let i = 0; i < PARAMS.length; i++) if (n[PARAMS[i]] !== undefined) p[PARAMS[i]] = n[PARAMS[i]];
        return p;
      }
      function request(n) {
        const p = record();
        p.store = store;
        if (n) p.alg = paramsOf(n);
        return p;
      }

      // The spec's "normalize an algorithm": a record of the dictionary's members, its BufferSources copied (Uint8Arrays),
      // its hash a name, its CryptoKey a handle (of this surface's keys).
      function normalize(alg, op) {
        if (alg === null || (typeof alg !== 'object' && typeof alg !== 'function')) {
          const named = record();
          named.name = StringOf(alg);
          alg = named;
        }
        const name = alg.name;
        if (name === undefined) throw new ErrorTypes.TypeError("Failed to normalize the algorithm: 'name' is required.");
        const wanted = lowerAscii(StringOf(name));
        const found = own(OPERATIONS[op], wanted);
        if (!found) {
          const missing = own(NOT_IMPLEMENTED, wanted);
          throw fail('NotSupportedError', missing ? `${missing[0]} is not implemented in LilyFrame's Web Crypto.` : 'Unrecognized algorithm name.');
        }
        const registered = found[0];
        const out = record();
        out.name = registered;
        const members = DICTIONARIES[found[1]];
        for (let i = 0; i < members.length; i++) {
          const member = members[i][0], kind = members[i][1], required = members[i][2];
          const v = alg[member];
          if (v === undefined) {
            if (required) throw new ErrorTypes.TypeError(`Failed to normalize the algorithm: '${member}' is required in '${registered}'.`);
            continue;
          }
          if (kind === 'bytes') out[member] = viewOf(v, op, true);
          else if (kind === 'hash') out[member] = normalize(v, 'digest').name;
          else if (kind === 'octet') out[member] = enforceRange(v, 255, member);
          else if (kind === 'short') out[member] = enforceRange(v, 65535, member);
          else if (kind === 'long') out[member] = enforceRange(v, 4294967295, member);
          else if (kind === 'string') out[member] = StringOf(v);
          else if (kind === 'bigint') {
            if (R(taTag, v, []) !== 'Uint8Array') throw new ErrorTypes.TypeError(`Failed to normalize the algorithm: '${member}' is not a Uint8Array.`);
            out[member] = new U8(v);
          } else if (kind === 'key') out[member] = slotOf(v, op).h;
        }
        return out;
      }
      // The second and third bytes: AES's iv or counter, then GCM's additionalData; RSA-OAEP's label; HKDF's, PBKDF2's salt.
      const first = (n) => n.iv || n.counter || n.label || n.salt;
      const second = (n) => n.additionalData || n.info;

      let subtleObject = null;
      // A method taken in a secure context goes on working only while the context is secure (a page lowered by a later
      // __lily_load, a worker of it, a reference taken before): a SecurityError otherwise.
      const subtleThis = (o) => {
        if (o !== subtleObject) throw new ErrorTypes.TypeError('Illegal invocation');
        if (!surface.secure) throw fail('SecurityError', 'crypto.subtle is only available in a secure context.');
      };
      function cipher(self, op, given, algorithm, key, data) {
        try {
          subtleThis(self);
          needs(3, given, op);
          const k = slotOf(key, op);
          const d = viewOf(data, op, true);
          const n = normalize(algorithm, op);
          const p = request(n);
          p.key = k.h;
          return settled(() => native(op, toJson(p), d, first(n), second(n))[0]);
        } catch (e) { return rejected(e); }
      }
      class SubtleCrypto {
        constructor() { throw new ErrorTypes.TypeError('Illegal constructor'); }

        encrypt(algorithm, key, data) { return cipher(this, 'encrypt', arguments.length, algorithm, key, data); }
        decrypt(algorithm, key, data) { return cipher(this, 'decrypt', arguments.length, algorithm, key, data); }

        sign(algorithm, key, data) {
          try {
            subtleThis(this);
            needs(3, arguments.length, 'sign');
            const k = slotOf(key, 'sign');
            const d = viewOf(data, 'sign', true);
            const p = request(normalize(algorithm, 'sign'));
            p.key = k.h;
            return settled(() => native('sign', toJson(p), d)[0]);
          } catch (e) { return rejected(e); }
        }

        verify(algorithm, key, signature, data) {
          try {
            subtleThis(this);
            needs(4, arguments.length, 'verify');
            const k = slotOf(key, 'verify');
            const s = viewOf(signature, 'verify', true);
            const d = viewOf(data, 'verify', true);
            const p = request(normalize(algorithm, 'verify'));
            p.key = k.h;
            return settled(() => new U8(native('verify', toJson(p), d, s)[0])[0] === 1);
          } catch (e) { return rejected(e); }
        }

        digest(algorithm, data) {
          try {
            subtleThis(this);
            needs(2, arguments.length, 'digest');
            const d = viewOf(data, 'digest', true);
            const p = record();
            p.hash = normalize(algorithm, 'digest').name;
            return settled(() => native('digest', toJson(p), d)[0]);
          } catch (e) { return rejected(e); }
        }

        generateKey(algorithm, extractable, keyUsages_) {
          try {
            subtleThis(this);
            needs(3, arguments.length, 'generateKey');
            const usages = keyUsages(keyUsages_, 'generateKey');
            const n = normalize(algorithm, 'generateKey');
            const p = request(n);
            p.extractable = !!extractable;
            p.usages = usages;
            // An RSA key pair is made on a thread of its own (seconds for 4096 bits and more).
            if (exact(RSA_NAMES, n.name)) return settledJob('generate', toJson(p), n.publicExponent, keysOf);
            return settled(() => keysOf(native('generate', toJson(p), n.publicExponent)[0]));
          } catch (e) { return rejected(e); }
        }

        deriveKey(algorithm, baseKey, derivedKeyType, extractable, keyUsages_) {
          try {
            subtleThis(this);
            needs(5, arguments.length, 'deriveKey');
            const k = slotOf(baseKey, 'deriveKey');
            const usages = keyUsages(keyUsages_, 'deriveKey');
            const n = normalize(algorithm, 'deriveBits');
            const imported = normalize(derivedKeyType, 'importKey'), length = normalize(derivedKeyType, 'get key length');
            const derived = record();
            const alg = paramsOf(imported);
            if (length.length !== undefined) alg.length = length.length;
            derived.alg = alg;
            const p = request(n);
            p.key = k.h;
            p.derived = derived;
            p.extractable = !!extractable;
            p.usages = usages;
            if (n.name === 'PBKDF2') return settledJob('deriveKey', toJson(p), n.salt, keysOf);
            return settled(() => keysOf(native('deriveKey', toJson(p), first(n), second(n))[0]));
          } catch (e) { return rejected(e); }
        }

        deriveBits(algorithm, baseKey, length) {
          try {
            subtleThis(this);
            needs(2, arguments.length, 'deriveBits');
            const k = slotOf(baseKey, 'deriveBits');
            const bits = length === undefined || length === null ? null : unsignedLong(length);
            const n = normalize(algorithm, 'deriveBits');
            const p = request(n);
            p.key = k.h;
            p.length = bits;
            if (n.name === 'PBKDF2') return settledJob('deriveBits', toJson(p), n.salt, (out) => out);
            return settled(() => native('deriveBits', toJson(p), first(n), second(n))[0]);
          } catch (e) { return rejected(e); }
        }

        importKey(format, keyData, algorithm, extractable, keyUsages_) {
          try {
            subtleThis(this);
            needs(5, arguments.length, 'importKey');
            const f = keyFormat(format, 'importKey');
            let data;
            if (f === 'jwk') {
              if (isBufferSource(keyData)) throw new ErrorTypes.TypeError("Failed to execute 'importKey' on 'SubtleCrypto': A JWK is not a BufferSource.");
              data = utf8Bytes(jsonWebKey(keyData, 'importKey'));
            } else {
              data = viewOf(keyData, 'importKey', true);
            }
            const usages = keyUsages(keyUsages_, 'importKey');
            const p = request(normalize(algorithm, 'importKey'));
            p.format = f;
            p.extractable = !!extractable;
            p.usages = usages;
            return settled(() => {
              try { return keysOf(native('import', toJson(p), data)[0]); } finally { if (f === 'jwk') wipeBytes(data); }
            });
          } catch (e) { return rejected(e); }
        }

        exportKey(format, key) {
          try {
            subtleThis(this);
            needs(2, arguments.length, 'exportKey');
            const f = keyFormat(format, 'exportKey');
            const k = slotOf(key, 'exportKey');
            const p = request(null);
            p.format = f;
            p.key = k.h;
            return settled(() => {
              const out = native('export', toJson(p))[0];
              return f === 'jwk' ? jsonParse(out) : out;
            });
          } catch (e) { return rejected(e); }
        }

        wrapKey(format, key, wrappingKey, wrapAlgorithm) {
          try {
            subtleThis(this);
            needs(4, arguments.length, 'wrapKey');
            const f = keyFormat(format, 'wrapKey');
            const k = slotOf(key, 'wrapKey');
            const w = slotOf(wrappingKey, 'wrapKey');
            let n;
            try { n = normalize(wrapAlgorithm, 'wrapKey'); } catch { n = normalize(wrapAlgorithm, 'encrypt'); }
            const p = request(n);
            p.format = f;
            p.key = k.h;
            p.wrappingKey = w.h;
            return settled(() => native('wrap', toJson(p), first(n), second(n))[0]);
          } catch (e) { return rejected(e); }
        }

        unwrapKey(format, wrappedKey, unwrappingKey, unwrapAlgorithm, unwrappedKeyAlgorithm, extractable, keyUsages_) {
          try {
            subtleThis(this);
            needs(7, arguments.length, 'unwrapKey');
            const f = keyFormat(format, 'unwrapKey');
            const wrapped = viewOf(wrappedKey, 'unwrapKey', true);
            const w = slotOf(unwrappingKey, 'unwrapKey');
            const usages = keyUsages(keyUsages_, 'unwrapKey');
            let n;
            try { n = normalize(unwrapAlgorithm, 'unwrapKey'); } catch { n = normalize(unwrapAlgorithm, 'decrypt'); }
            const unwrapped = record();
            unwrapped.alg = paramsOf(normalize(unwrappedKeyAlgorithm, 'importKey'));
            unwrapped.extractable = !!extractable;
            unwrapped.usages = usages;
            const p = request(n);
            p.format = f;
            p.unwrappingKey = w.h;
            p.unwrapped = unwrapped;
            return settled(() => keysOf(native('unwrap', toJson(p), wrapped, first(n), second(n))[0]));
          } catch (e) { return rejected(e); }
        }
      }

      class Crypto {
        constructor() { throw new ErrorTypes.TypeError('Illegal constructor'); }
        get subtle() {
          if (this !== cryptoObject) throw new ErrorTypes.TypeError('Illegal invocation');
          return subtleObject;
        }
        getRandomValues(array) {
          if (this !== cryptoObject) throw new ErrorTypes.TypeError('Illegal invocation');
          if (arguments.length < 1) throw new ErrorTypes.TypeError("Failed to execute 'getRandomValues' on 'Crypto': 1 argument required, but only 0 present.");
          const tag = array !== null && typeof array === 'object' ? R(taTag, array, []) : undefined;
          if (tag === undefined) {
            let view = false;
            try { R(dvLength, array, []); view = true; } catch { /* not a DataView */ }
            if (!view) throw new ErrorTypes.TypeError("Failed to execute 'getRandomValues' on 'Crypto': parameter 1 is not of type 'ArrayBufferView'.");
          }
          if (tag === undefined || !exact(RANDOM_TYPES, tag)) throw fail('TypeMismatchError', "The provided ArrayBufferView is of type '" + (tag || 'DataView') + "', which is not an integer array type.");
          if (sabLength) {
            let shared = false;
            try { R(sabLength, R(taBuffer, array, []), []); shared = true; } catch { /* not shared */ }
            // As WebIDL's ArrayBufferView without [AllowShared].
            if (shared) throw new ErrorTypes.TypeError("Failed to execute 'getRandomValues' on 'Crypto': The provided ArrayBufferView value must not be shared.");
          }
          // Only the system's CSPRNG, into the array's own memory: its type (the intrinsic tag, checked natively against
          // its element size), quota and memory are read natively from its internal slots.
          // (its offset and length by the intrinsic getters: they follow a resizable buffer, QuickJS's internal length does not)
          const r = R(cryptoNative, N, ['fill', array, tag, R(taOffset, array, []), R(taLength, array, [])]);
          if (r !== undefined) throw systemFailure(r);
          return array;
        }
        randomUUID() {
          if (this !== cryptoObject) throw new ErrorTypes.TypeError('Illegal invocation');
          if (!surface.secure) throw fail('SecurityError', 'crypto.randomUUID is only available in a secure context.');
          return systemUUID();
        }
      }
      const cryptoObject = create(Crypto.prototype);
      subtleObject = create(SubtleCrypto.prototype);
      // (Made at run time for a worker: nothing here runs the page's code, no iterator, no descriptor with a prototype.)
      const classes = [Crypto, SubtleCrypto, CryptoKey];
      const enumerable = (d) => own(d, 'get') !== undefined || own(d, 'set') !== undefined
        ? { __proto__: null, get: own(d, 'get'), set: own(d, 'set'), enumerable: true, configurable: true }
        : { __proto__: null, value: own(d, 'value'), writable: true, enumerable: true, configurable: true };
      for (let c = 0; c < classes.length; c++) {
        const C = classes[c];
        defineProperty(C.prototype, Symbol.toStringTag, { __proto__: null, value: C.name, configurable: true });
        const names = getOwnPropertyNames(C.prototype);
        for (let i = 0; i < names.length; i++) {
          if (names[i] !== 'constructor') defineProperty(C.prototype, names[i], enumerable(getOwnPropertyDescriptor(C.prototype, names[i])));
        }
      }
      // The members [SecureContext] gives, kept to be put back when a page of a secure context comes.
      const secureMembers = [['subtle', enumerable(getOwnPropertyDescriptor(Crypto.prototype, 'subtle'))],
        ['randomUUID', enumerable(getOwnPropertyDescriptor(Crypto.prototype, 'randomUUID'))]];
      const surface = { __proto__: null, store, keys, cryptoObject, Crypto, SubtleCrypto, CryptoKey, keysOf, secure: true };
      surface.setSecure = (secure) => {
        surface.secure = secure;
        for (let i = 0; i < secureMembers.length; i++) {
          if (secure) defineProperty(Crypto.prototype, secureMembers[i][0], secureMembers[i][1]);
          else delete Crypto.prototype[secureMembers[i][0]];
        }
      };
      surface.setSecure(secure);
      append(surfaces, surface);
      return surface;
    }

    // This realm's window's surface: never secure until decided (an iframe's by its parent, at its making).
    const main = makeSurface(realmParent ? realmSecure : false);

    // ---- The secure context ----

    // A URL's scheme and host, read here (not by the URL class, whose getters a page may replace).
    function schemeAndHost(href) {
      const colon = R(stringIndexOf, href, [':']);
      if (colon <= 0) return null;
      const scheme = lowerAscii(R(stringSlice, href, [0, colon]));
      let host = '';
      if (R(stringSlice, href, [colon + 1, colon + 3]) === '//') {
        let end = colon + 3;
        if (R(stringSlice, href, [end, end + 1]) === '[') {
          const close = R(stringIndexOf, href, [']', end]);
          if (close < 0) return null;
          host = R(stringSlice, href, [end, close + 1]);
        } else {
          while (end < href.length) {
            const c = R(stringSlice, href, [end, end + 1]);
            if (c === '/' || c === '?' || c === '#' || c === ':' || c === '\\') break;
            end++;
          }
          host = R(stringSlice, href, [colon + 3, end]);
          const at = R(stringIndexOf, host, ['@']);
          if (at >= 0) host = R(stringSlice, host, [at + 1]);
          host = lowerAscii(host);
        }
      }
      return { __proto__: null, scheme, host, rest: R(stringSlice, href, [colon + 1]) };
    }
    function loopback(host) {
      if (host === 'localhost' || host === '[::1]') return true;
      if (host.length > 10 && R(stringSlice, host, [host.length - 10]) === '.localhost') return true;
      if (!startsWith(host, '127.')) return false;
      let dots = 0;
      for (let i = 0; i < host.length; i++) {
        const c = R(charCodeAt, host, [i]);
        if (c === 46) dots++;
        else if (c < 48 || c > 57) return false;
      }
      return dots === 3;
    }
    // Secure Contexts' "is a URL potentially trustworthy", for a page at the top (blob:null/… is not: an opaque origin).
    function trustworthyURL(href) {
      href = StringOf(href);
      let u = schemeAndHost(href);
      if (!u) return false;
      // A blob: URL is as trustworthy as the URL it wraps, unwrapped once, never unwound: a blob: inside a blob: is no
      // URL a browser makes, refused (an address of a million of them, the host's, once exhausted the stack here).
      if (u.scheme === 'blob') {
        if (startsWith(u.rest, 'null/')) return false;
        u = schemeAndHost(u.rest);
        if (!u || u.scheme === 'blob') return false;
      }
      if (u.scheme === 'about') return u.rest === 'blank' || u.rest === 'srcdoc' || startsWith(u.rest, 'blank?') || startsWith(u.rest, 'blank#') ||
        startsWith(u.rest, 'srcdoc?') || startsWith(u.rest, 'srcdoc#');
      if (u.scheme === 'data') return true;
      if (u.scheme === 'https' || u.scheme === 'wss' || u.scheme === 'file') return true;
      return loopback(u.host);
    }
    // An iframe's: decided by its parent (this realm): the parent's, and the frame's address's (a blob: URL by its
    // creator: one of this realm's own inherits this realm's).
    function frameSecureContext(url) {
      if (!main.secure) return false;
      url = StringOf(url);
      if (startsWith(url, 'blob:') && R(mapHas, blobURLs, [url])) return true;
      return trustworthyURL(url);
    }
    let decided = !!realmParent;
    let accessor = false;
    // Called by __lily_load (09-host.js) once the page's address is known; `declared` is the host's word (or, for an
    // iframe's realm, its parent's), honoured on the first load only: a later one can only lower it.
    function applySecureContext(declared) {
      const computed = trustworthyURL(currentURL());
      // The host's word on the top's first load; after it (and always in an iframe's realm, decided at its making), only
      // lower.
      const secure = !decided ? (typeof declared === 'boolean' ? declared : computed) : main.secure && computed;
      decided = true;
      main.setSecure(secure);
      // Its workers follow it down.
      if (!secure) for (let i = 0; i < surfaces.length; i++) surfaces[i].setSecure(false);
      // isSecureContext reads it (no setter: assigning it changes nothing).
      if (!accessor) {
        defineProperty(G, 'isSecureContext', { __proto__: null, get: () => main.secure, enumerable: true, configurable: true });
        accessor = true;
      }
      exposeInterfaces(G, main);
    }
    // Lowered by the realm that made this one (a worker's, as its page is lowered): it stays so.
    function lowerSecureContext() {
      decided = true;
      for (let i = 0; i < surfaces.length; i++) surfaces[i].setSecure(false);
      if (!accessor) {
        defineProperty(G, 'isSecureContext', { __proto__: null, get: () => main.secure, enumerable: true, configurable: true });
        accessor = true;
      }
      exposeInterfaces(G, main);
    }
    // SubtleCrypto and CryptoKey on a global, in a secure context only.
    function exposeInterfaces(g, s) {
      const names = ['SubtleCrypto', 'CryptoKey'], classes = [s.SubtleCrypto, s.CryptoKey];
      for (let i = 0; i < names.length; i++) {
        if (s.secure) defineProperty(g, names[i], { __proto__: null, value: classes[i], writable: true, configurable: true, enumerable: false });
        else delete g[names[i]];
      }
    }
    // A worker's crypto: a surface of its own (its own store), its secure context the page's.
    function workerCrypto(g) {
      const s = makeSurface(main.secure);
      R(wmSet, surfaceOfGlobal, [g, s]);
      defineProperty(g, 'crypto', { __proto__: null, value: s.cryptoObject, writable: true, configurable: true, enumerable: true });
      defineProperty(g, 'Crypto', { __proto__: null, value: s.Crypto, writable: true, configurable: true, enumerable: false });
      defineProperty(g, 'isSecureContext', { __proto__: null, get: () => s.secure, enumerable: true, configurable: true });
      exposeInterfaces(g, s);
    }

    return {
      cryptoObject: main.cryptoObject, Crypto: main.Crypto, SubtleCrypto: main.SubtleCrypto, CryptoKey: main.CryptoKey, isCryptoKey,
      cloneCryptoKey, applySecureContext, frameSecureContext, workerCrypto, systemUUID, digestOf, parkCryptoKey, claimCryptoKey,
      // This realm's secure context as decided (a worker's realm is given its page's: 0865-workers.js), and lowered
      // there when its page's is (a later load at an untrustworthy address).
      pageSecureContext: () => main.secure,
      lowerSecureContext,
    };
  })();

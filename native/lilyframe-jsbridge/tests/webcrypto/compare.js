// The same Web Crypto work in two runtimes (LilyFrame's bridge and Node 22's webcrypto), from one seed. What is
// deterministic must come out byte for byte the same, errors by name; what is not (ECDSA, RSA-PSS, RSA-OAEP, generated
// keys) is checked across: each runtime imports the other's keys in every format and exports them again identically,
// verifies the other's signatures (RSASSA-PKCS1-v1_5's it makes again), decrypts the other's RSA-OAEP ciphertexts.
// Used by src/crypto/tests.rs (the bridge) and tests/webcrypto/node.mjs (Node).
(function () {
  'use strict';
  const subtle = crypto.subtle;
  const HASHES = ['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512'];
  const u8 = (b) => (ArrayBuffer.isView(b) ? new Uint8Array(b.buffer, b.byteOffset, b.byteLength) : new Uint8Array(b));
  const hex = (b) => Array.from(u8(b), (x) => x.toString(16).padStart(2, '0')).join('');
  const unhex = (h) => new Uint8Array((h.match(/../g) || []).map((x) => Number.parseInt(x, 16)));
  const canon = (o) => JSON.stringify(o, Object.keys(o).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)));
  async function attempt(f) {
    try { return await f(); } catch (e) { return 'ERR ' + (e && e.name); }
  }
  const show = (r) => (typeof r === 'string' ? r : typeof r === 'boolean' ? String(r) : r && r.type ? 'key ' + r.type : hex(r));

  globalThis.webcryptoCompare = async function (seed, rounds) {
    let s = seed >>> 0 || 1;
    const next = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s; };
    const bytes = (n) => { const b = new Uint8Array(n); for (let i = 0; i < n; i++) b[i] = next() & 255; return b; };
    const pick = (a) => a[next() % a.length];
    const det = [];
    const put = async (label, f) => { det.push([label, show(await attempt(f))]); };

    for (let r = 0; r < rounds; r++) {
      const hash = pick(HASHES);
      const data = bytes(next() % 300);
      await put(`digest ${hash}`, () => subtle.digest(hash, data));
      const hk = await subtle.importKey('raw', bytes(1 + (next() % 100)), { name: 'HMAC', hash }, true, ['sign', 'verify']);
      await put(`HMAC ${hash}`, () => subtle.sign('HMAC', hk, data));
      await put('HMAC jwk', async () => canon(await subtle.exportKey('jwk', hk)));
      const pk = await subtle.importKey('raw', bytes(next() % 40), 'PBKDF2', false, ['deriveBits', 'deriveKey']);
      await put(`PBKDF2 ${hash}`, () => subtle.deriveBits({ name: 'PBKDF2', hash, salt: bytes(next() % 30), iterations: 1 + (next() % 40) }, pk, 8 * (1 + (next() % 64))));
      const kk = await subtle.importKey('raw', bytes(1 + (next() % 60)), 'HKDF', false, ['deriveBits', 'deriveKey']);
      await put(`HKDF ${hash}`, () => subtle.deriveBits({ name: 'HKDF', hash, salt: bytes(next() % 40), info: bytes(next() % 40) }, kk, 8 * (1 + (next() % 64))));
      const aesLength = pick([128, 256]);
      await put('HKDF deriveKey AES', async () => subtle.exportKey('raw', await subtle.deriveKey({ name: 'HKDF', hash, salt: bytes(8), info: bytes(8) }, kk,
        { name: 'AES-GCM', length: aesLength }, true, ['encrypt'])));
      const hmacHash = pick(HASHES);
      await put('PBKDF2 deriveKey HMAC', async () => subtle.exportKey('raw', await subtle.deriveKey({ name: 'PBKDF2', hash, salt: bytes(8), iterations: 3 }, pk,
        { name: 'HMAC', hash: hmacHash }, true, ['sign'])));
      const length = pick([128, 192, 256]);
      const raw = bytes(length / 8);
      for (const name of ['AES-CBC', 'AES-CTR', 'AES-GCM']) {
        const k = await subtle.importKey('raw', raw, name, true, ['encrypt', 'decrypt', 'wrapKey', 'unwrapKey']);
        const params = name === 'AES-CBC' ? { name, iv: bytes(16) }
          : name === 'AES-CTR' ? { name, counter: bytes(16), length: 1 + (next() % 128) }
          : { name, iv: bytes(12), additionalData: bytes(next() % 50), tagLength: pick([32, 64, 96, 104, 112, 120, 128]) };
        const c = await attempt(() => subtle.encrypt(params, k, data));
        det.push([`${name}-${length} encrypt`, show(c)]);
        if (typeof c !== 'string') {
          await put(`${name} decrypt`, () => subtle.decrypt(params, k, c));
          const t = new Uint8Array(c);
          if (t.length) {
            t[next() % t.length] ^= 1 << (next() % 8);
            await put(`${name} decrypt tampered`, () => subtle.decrypt(params, k, t));
          }
        }
        await put(`${name} jwk`, async () => canon(await subtle.exportKey('jwk', k)));
        await put(`${name} wrapKey raw`, () => subtle.wrapKey('raw', hk, k, params));
      }
    }

    // Errors, by name.
    const data = bytes(40);
    const gcm = await subtle.importKey('raw', bytes(16), 'AES-GCM', false, ['encrypt', 'decrypt']);
    const cbc = await subtle.importKey('raw', bytes(16), 'AES-CBC', false, ['encrypt']);
    const ctr = await subtle.importKey('raw', bytes(16), 'AES-CTR', false, ['encrypt']);
    const hkdf = await subtle.importKey('raw', bytes(16), 'HKDF', false, ['deriveBits']);
    const pbkdf2 = await subtle.importKey('raw', bytes(16), 'PBKDF2', false, ['deriveBits']);
    const hmacVerifyOnly = await subtle.importKey('raw', bytes(16), { name: 'HMAC', hash: 'SHA-256' }, false, ['verify']);
    const ecdh = await subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveBits']);
    const ecdh384 = await subtle.generateKey({ name: 'ECDH', namedCurve: 'P-384' }, false, ['deriveBits']);
    const ecdsa = await subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-384' }, true, ['sign', 'verify']);
    const oct = (k, more) => ({ kty: 'oct', k, ...more });
    const k16 = 'AAECAwQFBgcICQoLDA0ODw';
    const errors = [
      ['GCM tagLength 33', () => subtle.encrypt({ name: 'AES-GCM', iv: bytes(12), tagLength: 33 }, gcm, data)],
      ['GCM tagLength 256', () => subtle.encrypt({ name: 'AES-GCM', iv: bytes(12), tagLength: 256 }, gcm, data)],
      ['GCM empty iv', () => subtle.encrypt({ name: 'AES-GCM', iv: new Uint8Array(0) }, gcm, data)],
      ['GCM no iv', () => subtle.encrypt({ name: 'AES-GCM' }, gcm, data)],
      ['GCM short data', () => subtle.decrypt({ name: 'AES-GCM', iv: bytes(12) }, gcm, bytes(15))],
      ['CBC iv 15', () => subtle.encrypt({ name: 'AES-CBC', iv: bytes(15) }, cbc, data)],
      ['CTR length 0', () => subtle.encrypt({ name: 'AES-CTR', counter: bytes(16), length: 0 }, ctr, data)],
      ['CTR length 129', () => subtle.encrypt({ name: 'AES-CTR', counter: bytes(16), length: 129 }, ctr, data)],
      ['CTR counter 8', () => subtle.encrypt({ name: 'AES-CTR', counter: bytes(8), length: 64 }, ctr, data)],
      ['CTR wraps too soon', () => subtle.encrypt({ name: 'AES-CTR', counter: bytes(16), length: 1 }, ctr, bytes(48))],
      ['decrypt without usage', () => subtle.decrypt({ name: 'AES-CBC', iv: bytes(16) }, cbc, bytes(32))],
      ['algorithm of another key', () => subtle.encrypt({ name: 'AES-CTR', counter: bytes(16), length: 64 }, cbc, data)],
      ['HMAC empty key', () => subtle.importKey('raw', new Uint8Array(0), { name: 'HMAC', hash: 'SHA-256' }, true, ['sign'])],
      ['HMAC length too long', () => subtle.importKey('raw', bytes(16), { name: 'HMAC', hash: 'SHA-256', length: 129 }, true, ['sign'])],
      ['HMAC sign with verify only', () => subtle.sign('HMAC', hmacVerifyOnly, data)],
      ['AES 17 bytes', () => subtle.importKey('raw', bytes(17), 'AES-GCM', true, ['encrypt'])],
      ['AES usage sign', () => subtle.importKey('raw', bytes(16), 'AES-GCM', true, ['sign'])],
      ['AES spki', () => subtle.importKey('spki', bytes(16), 'AES-GCM', true, ['encrypt'])],
      ['PBKDF2 extractable', () => subtle.importKey('raw', bytes(16), 'PBKDF2', true, ['deriveBits'])],
      ['PBKDF2 jwk', () => subtle.importKey('jwk', oct(k16), 'PBKDF2', false, ['deriveBits'])],
      ['PBKDF2 0 iterations', () => subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: bytes(8), iterations: 0 }, pbkdf2, 128)],
      ['PBKDF2 length 7', () => subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: bytes(8), iterations: 1 }, pbkdf2, 7)],
      ['PBKDF2 length null', () => subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: bytes(8), iterations: 1 }, pbkdf2, null)],
      ['HKDF length null', () => subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt: bytes(8), info: bytes(2) }, hkdf, null)],
      ['HKDF length 12', () => subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt: bytes(8), info: bytes(2) }, hkdf, 12)],
      ['HKDF too long', () => subtle.deriveBits({ name: 'HKDF', hash: 'SHA-1', salt: bytes(8), info: bytes(2) }, hkdf, 8 * 20 * 256)],
      ['HKDF export', () => subtle.exportKey('raw', hkdf)],
      ['ECDH bits too long', () => subtle.deriveBits({ name: 'ECDH', public: ecdh.publicKey }, ecdh.privateKey, 264)],
      ['ECDH other curve', () => subtle.deriveBits({ name: 'ECDH', public: ecdh384.publicKey }, ecdh.privateKey, 256)],
      ['ECDH public as base', () => subtle.deriveBits({ name: 'ECDH', public: ecdh.publicKey }, ecdh.publicKey, 256)],
      ['ECDSA sign with public', () => subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, ecdsa.publicKey, data)],
      ['ECDSA pkcs8 of public', () => subtle.exportKey('pkcs8', ecdsa.publicKey)],
      ['ECDSA spki of private', () => subtle.exportKey('spki', ecdsa.privateKey)],
      ['ECDSA P-384 spki as P-256', async () => subtle.importKey('spki', await subtle.exportKey('spki', ecdsa.publicKey), { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify'])],
      ['ECDSA raw off the curve', () => subtle.importKey('raw', new Uint8Array([4, ...bytes(64)]), { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify'])],
      ['ECDSA spki garbage', () => subtle.importKey('spki', bytes(91), { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify'])],
      ['ECDSA pkcs8 garbage', () => subtle.importKey('pkcs8', bytes(138), { name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign'])],
      ['ECDSA private without usages', async () => subtle.importKey('pkcs8', await subtle.exportKey('pkcs8', ecdsa.privateKey), { name: 'ECDSA', namedCurve: 'P-384' }, true, [])],
      ['ECDSA P-192', () => subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-192' }, true, ['sign'])],
      ['ECDH public usages', async () => subtle.importKey('spki', await subtle.exportKey('spki', ecdsa.publicKey), { name: 'ECDH', namedCurve: 'P-384' }, true, ['deriveBits'])],
      ['jwk kty', () => subtle.importKey('jwk', { kty: 'EC', k: k16 }, 'AES-GCM', true, ['encrypt'])],
      ['jwk alg', () => subtle.importKey('jwk', oct(k16, { alg: 'A256GCM' }), 'AES-GCM', true, ['encrypt'])],
      ['jwk use', () => subtle.importKey('jwk', oct(k16, { use: 'sig' }), 'AES-GCM', true, ['encrypt'])],
      ['jwk ext', () => subtle.importKey('jwk', oct(k16, { ext: false }), 'AES-GCM', true, ['encrypt'])],
      ['jwk key_ops', () => subtle.importKey('jwk', oct(k16, { key_ops: ['decrypt'] }), 'AES-GCM', true, ['encrypt'])],
      ['jwk key_ops repeated', () => subtle.importKey('jwk', oct(k16, { key_ops: ['encrypt', 'encrypt'] }), 'AES-GCM', true, ['encrypt'])],
      ['jwk k not base64url', () => subtle.importKey('jwk', oct('AAEC!wQF'), 'AES-GCM', true, ['encrypt'])],
      ['jwk no k', () => subtle.importKey('jwk', { kty: 'oct' }, 'AES-GCM', true, ['encrypt'])],
      ['jwk HMAC alg', () => subtle.importKey('jwk', oct(k16, { alg: 'HS512' }), { name: 'HMAC', hash: 'SHA-256' }, true, ['sign'])],
      ['generate AES 100', () => subtle.generateKey({ name: 'AES-GCM', length: 100 }, true, ['encrypt'])],
      ['generate AES no usages', () => subtle.generateKey({ name: 'AES-GCM', length: 128 }, true, [])],
      ['generate HMAC length 0', () => subtle.generateKey({ name: 'HMAC', hash: 'SHA-256', length: 0 }, true, ['sign'])],
      ['generate PBKDF2', () => subtle.generateKey({ name: 'PBKDF2' }, false, ['deriveBits'])],
      ['unknown algorithm', () => subtle.digest('SHA-3', data)],
      ['AES-KW', () => subtle.generateKey({ name: 'AES-KW', length: 128 }, true, ['wrapKey'])],
      ['digest no hash name', () => subtle.digest({}, data)],
      ['export non-extractable', () => subtle.exportKey('raw', gcm)],
      ['wrap non-extractable', () => subtle.wrapKey('raw', gcm, gcm, { name: 'AES-GCM', iv: bytes(12) })],
      ['bad format', () => subtle.exportKey('pem', gcm)],
      ['bad usage', () => subtle.importKey('raw', bytes(16), 'AES-GCM', true, ['encrypt', 'fly'])],
      ['not a key', () => subtle.encrypt({ name: 'AES-GCM', iv: bytes(12) }, {}, data)],
      ['data not a BufferSource', () => subtle.digest('SHA-256', 'abc')],
    ];
    for (const [label, f] of errors) await put('error ' + label, f);

    // Keys made here, for the other runtime to take.
    const keys = [];
    for (const [name, curve] of [['ECDSA', 'P-256'], ['ECDSA', 'P-384'], ['ECDSA', 'P-521'], ['ECDH', 'P-256'], ['ECDH', 'P-384'], ['ECDH', 'P-521']]) {
      const pair = await subtle.generateKey({ name, namedCurve: curve }, true, name === 'ECDSA' ? ['sign', 'verify'] : ['deriveBits']);
      const e = {
        name, curve,
        pkcs8: hex(await subtle.exportKey('pkcs8', pair.privateKey)),
        spki: hex(await subtle.exportKey('spki', pair.publicKey)),
        raw: hex(await subtle.exportKey('raw', pair.publicKey)),
        jwk: await subtle.exportKey('jwk', pair.privateKey),
        jwkPublic: await subtle.exportKey('jwk', pair.publicKey),
        sigs: [],
      };
      if (name === 'ECDSA') {
        for (const hash of HASHES) {
          const msg = bytes(next() % 100);
          e.sigs.push([hash, hex(msg), hex(await subtle.sign({ name, hash }, pair.privateKey, msg))]);
        }
      } else {
        e.self = hex(await subtle.deriveBits({ name, public: pair.publicKey }, pair.privateKey, null));
      }
      keys.push(e);
    }
    for (const name of ['RSASSA-PKCS1-v1_5', 'RSA-PSS', 'RSA-OAEP']) {
      for (const bits of [1024, 2048]) {
        const hash = name === 'RSA-OAEP' && bits === 1024 ? pick(['SHA-1', 'SHA-256']) : pick(HASHES);
        const usages = name === 'RSA-OAEP' ? ['encrypt', 'decrypt'] : ['sign', 'verify'];
        const pair = await subtle.generateKey({ name, modulusLength: bits, publicExponent: new Uint8Array([1, 0, 1]), hash }, true, usages);
        const e = {
          name, hash, bits,
          pkcs8: hex(await subtle.exportKey('pkcs8', pair.privateKey)),
          spki: hex(await subtle.exportKey('spki', pair.publicKey)),
          jwk: await subtle.exportKey('jwk', pair.privateKey),
          jwkPublic: await subtle.exportKey('jwk', pair.publicKey),
          sigs: [],
        };
        for (let i = 0; i < 3; i++) {
          const msg = bytes(next() % 60);
          if (name === 'RSA-OAEP') {
            const label = next() % 2 ? bytes(next() % 20) : null;
            const params = label ? { name, label } : { name };
            e.sigs.push([label ? hex(label) : null, hex(msg), hex(await subtle.encrypt(params, pair.publicKey, msg))]);
          } else if (name === 'RSA-PSS') {
            const saltLength = pick([0, 20, 32]);
            e.sigs.push([saltLength, hex(msg), hex(await subtle.sign({ name, saltLength }, pair.privateKey, msg))]);
          } else {
            e.sigs.push([null, hex(msg), hex(await subtle.sign(name, pair.privateKey, msg))]);
          }
        }
        keys.push(e);
      }
    }
    // Keys wrapped here (each format, by each wrapping algorithm), for the other runtime to unwrap: the wrapping key's
    // bytes go along (a test's), and what the unwrapped key must export.
    const wrapped = [];
    const ecdsaPair = await subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify']);
    const hmacKey = await subtle.importKey('raw', bytes(32), { name: 'HMAC', hash: 'SHA-384' }, true, ['sign']);
    const oaep = await subtle.generateKey({ name: 'RSA-OAEP', modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, true, ['wrapKey', 'unwrapKey']);
    const oaepPkcs8 = hex(await subtle.exportKey('pkcs8', oaep.privateKey));
    for (const [format, key, alg, usages] of [['raw', hmacKey, { name: 'HMAC', hash: 'SHA-384' }, ['sign']], ['jwk', hmacKey, { name: 'HMAC', hash: 'SHA-384' }, ['sign']],
      ['pkcs8', ecdsaPair.privateKey, { name: 'ECDSA', namedCurve: 'P-256' }, ['sign']], ['jwk', ecdsaPair.privateKey, { name: 'ECDSA', namedCurve: 'P-256' }, ['sign']],
      ['spki', ecdsaPair.publicKey, { name: 'ECDSA', namedCurve: 'P-256' }, ['verify']]]) {
      const expected = hex(await subtle.exportKey(format === 'jwk' ? (key.type === 'secret' ? 'raw' : 'pkcs8') : format, key));
      for (const name of ['AES-GCM', 'AES-CBC', 'AES-CTR']) {
        const raw = bytes(32);
        const w = await subtle.importKey('raw', raw, name, false, ['wrapKey']);
        const params = name === 'AES-CBC' ? { name, iv: bytes(16) } : name === 'AES-CTR' ? { name, counter: bytes(16), length: 64 } : { name, iv: bytes(12), additionalData: bytes(5) };
        const out = await subtle.wrapKey(format, key, w, params);
        const json = { name };
        for (const k of ['iv', 'counter', 'additionalData']) if (params[k]) json[k] = hex(params[k]);
        if (params.length) json.length = params.length;
        wrapped.push({ format, alg, usages, by: hex(raw), params: json, wrapped: hex(out), expected });
      }
      if (format === 'raw') {
        const out = await subtle.wrapKey(format, key, oaep.publicKey, { name: 'RSA-OAEP' });
        wrapped.push({ format, alg, usages, by: oaepPkcs8, params: { name: 'RSA-OAEP' }, wrapped: hex(out), expected });
      }
    }
    return { det, keys, wrapped };
  };

  // What the other runtime made, checked here: [label, true] for each check that holds.
  globalThis.webcryptoVerifyOther = async function (other) {
    const report = [];
    const check = (label, ok) => report.push([label, ok === true]);
    for (const e of other.keys) {
      const label = `${e.name} ${e.curve || e.bits}`;
      const ec = !!e.curve;
      const alg = ec ? { name: e.name, namedCurve: e.curve } : { name: e.name, hash: e.hash };
      const [pubUsages, privUsages] = e.name === 'ECDSA' ? [['verify'], ['sign']] : e.name === 'ECDH' ? [[], ['deriveBits']]
        : e.name === 'RSA-OAEP' ? [['encrypt'], ['decrypt']] : [['verify'], ['sign']];
      const r = await attempt(async () => {
        const priv = await subtle.importKey('pkcs8', unhex(e.pkcs8), alg, true, privUsages);
        const privJ = await subtle.importKey('jwk', e.jwk, alg, true, privUsages);
        const pub = await subtle.importKey('spki', unhex(e.spki), alg, true, pubUsages);
        const pubJ = await subtle.importKey('jwk', e.jwkPublic, alg, true, pubUsages);
        check(`${label} pkcs8 exported again`, hex(await subtle.exportKey('pkcs8', priv)) === e.pkcs8);
        check(`${label} pkcs8 of the jwk`, hex(await subtle.exportKey('pkcs8', privJ)) === e.pkcs8);
        check(`${label} spki exported again`, hex(await subtle.exportKey('spki', pub)) === e.spki);
        check(`${label} spki of the jwk`, hex(await subtle.exportKey('spki', pubJ)) === e.spki);
        check(`${label} jwk exported again`, canon(await subtle.exportKey('jwk', priv)) === canon(e.jwk));
        check(`${label} public jwk exported again`, canon(await subtle.exportKey('jwk', pub)) === canon(e.jwkPublic));
        if (ec) {
          const pubR = await subtle.importKey('raw', unhex(e.raw), alg, true, pubUsages);
          check(`${label} raw exported again`, hex(await subtle.exportKey('raw', pubR)) === e.raw);
        }
        if (e.name === 'ECDH') {
          check(`${label} shared secret`, hex(await subtle.deriveBits({ name: 'ECDH', public: pub }, priv, null)) === e.self);
          check(`${label} shared secret (jwk keys)`, hex(await subtle.deriveBits({ name: 'ECDH', public: pubJ }, privJ, null)) === e.self);
        }
        for (const [p, msg, out] of e.sigs) {
          const m = unhex(msg);
          if (e.name === 'ECDSA') {
            check(`${label} ${p} signature verified`, await subtle.verify({ name: 'ECDSA', hash: p }, pub, unhex(out), m));
            const bad = unhex(out);
            bad[0] ^= 1;
            check(`${label} ${p} altered signature refused`, (await subtle.verify({ name: 'ECDSA', hash: p }, pub, bad, m)) === false);
          } else if (e.name === 'RSA-PSS') {
            check(`${label} salt ${p} signature verified`, await subtle.verify({ name: e.name, saltLength: p }, pub, unhex(out), m));
            const bad = unhex(out);
            bad[bad.length - 1] ^= 1;
            check(`${label} altered signature refused`, (await subtle.verify({ name: e.name, saltLength: p }, pub, bad, m)) === false);
          } else if (e.name === 'RSASSA-PKCS1-v1_5') {
            check(`${label} signature made again`, hex(await subtle.sign(e.name, priv, m)) === out);
            check(`${label} signature verified`, await subtle.verify(e.name, pubJ, unhex(out), m));
          } else {
            const params = p ? { name: e.name, label: unhex(p) } : { name: e.name };
            check(`${label} decrypted`, hex(await subtle.decrypt(params, priv, unhex(out))) === msg);
            check(`${label} decrypted (jwk key)`, hex(await subtle.decrypt(params, privJ, unhex(out))) === msg);
          }
        }
      });
      if (typeof r === 'string') check(`${label}: ${r}`, false);
    }
    for (const w of other.wrapped || []) {
      const label = `unwrap ${w.format} ${w.alg.name} by ${w.params.name}`;
      const r = await attempt(async () => {
        const params = { ...w.params };
        for (const k of ['iv', 'counter', 'additionalData']) if (params[k]) params[k] = unhex(params[k]);
        const by = params.name === 'RSA-OAEP'
          ? await subtle.importKey('pkcs8', unhex(w.by), { name: 'RSA-OAEP', hash: 'SHA-256' }, false, ['unwrapKey'])
          : await subtle.importKey('raw', unhex(w.by), params.name, false, ['unwrapKey']);
        const key = await subtle.unwrapKey(w.format, unhex(w.wrapped), by, params, w.alg, true, w.usages);
        const format = w.format === 'jwk' ? (key.type === 'secret' ? 'raw' : 'pkcs8') : w.format;
        check(label, hex(await subtle.exportKey(format, key)) === w.expected);
      });
      if (typeof r === 'string') check(`${label}: ${r}`, false);
    }
    return report;
  };
})();

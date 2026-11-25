//! The threat model's properties (mod.rs), each tested: extractable and usages enforced natively whatever the surface
//! sends; non-extractable keys never leave as bytes (exportKey, wrapKey, structured clones, IndexedDB's sealed records,
//! a page that replaces built-ins); system key handles destroyed and key material wiped; malformed imports refused
//! without a panic (seeded fuzzing); AES-GCM's lengths and tampering; verifications that say false for any change; no
//! secret in an error message.

use super::tests::{World, aes, err, handle_of, import, import_params, ok, owner, pair_handles, to_hex};
use super::*;

/// A seeded xorshift: the fuzzing's inputs, the same at every run (LFCRYPTO_FUZZ_SEED changes them).
struct Rng(u64);

impl Rng {
    fn new(salt: u64) -> Rng {
        let seed: u64 = std::env::var("LFCRYPTO_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x5eed_2026_1125);
        Rng((seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15)) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

fn params(key: &str, alg: &str) -> String {
    format!(r#"{{"alg":{alg},"key":{key}}}"#)
}

// ---- extractable ----

#[test]
fn a_non_extractable_key_never_leaves_as_bytes() {
    let o = owner();
    let secret = b"NON-EXTRACTABLE!";
    let h = import(o, "raw", r#"{"name":"AES-CBC"}"#, false, r#"["encrypt","decrypt","wrapKey"]"#, secret);
    let wrapper = aes(o, "AES-CBC", &[7; 16], r#"["wrapKey","unwrapKey"]"#);
    for format in ["raw", "jwk", "spki", "pkcs8"] {
        let e = err(o, &[b"export", format!(r#"{{"format":"{format}","key":{h}}}"#).as_bytes()]);
        assert_eq!(e, "InvalidAccessError", "{format}");
        let p = format!(r#"{{"format":"{format}","key":{h},"wrappingKey":{wrapper},"alg":{{"name":"AES-CBC"}}}}"#);
        assert_eq!(err(o, &[b"wrap", p.as_bytes(), &[0; 16]]), "InvalidAccessError", "wrap {format}");
    }
    // A clone (postMessage, structuredClone, a worker) is the same key in the receiving store, non-extractable still.
    let clone = handle_of(&ok(o, &[b"clone", format!(r#"{{"key":{h},"into":""}}"#).as_bytes()])[0]);
    assert_eq!(err(o, &[b"export", format!(r#"{{"format":"raw","key":{clone}}}"#).as_bytes()]), "InvalidAccessError");
    let encrypt = |k: &str, store: &str| ok(o, &[b"encrypt", format!(r#"{{"store":"{store}","alg":{{"name":"AES-CBC"}},"key":{k}}}"#).as_bytes(), b"same", &[1; 16]]).remove(0);
    assert_eq!(encrypt(&h, ""), encrypt(&clone, ""));
    // Into another store (a worker's): there it works, here its handle names nothing; and the original's handle names
    // nothing there. A store's keys are its own.
    let other = handle_of(&ok(o, &[b"clone", format!(r#"{{"key":{h},"into":"worker-store"}}"#).as_bytes()])[0]);
    assert_eq!(encrypt(&h, ""), encrypt(&other, "worker-store"));
    assert_eq!(err(o, &[b"encrypt", format!(r#"{{"alg":{{"name":"AES-CBC"}},"key":{other}}}"#).as_bytes(), b"x", &[1; 16]]), "TypeError");
    assert_eq!(err(o, &[b"encrypt", format!(r#"{{"store":"worker-store","alg":{{"name":"AES-CBC"}},"key":{h}}}"#).as_bytes(), b"x", &[1; 16]]), "TypeError");
    assert_eq!(err(o, &[b"export", format!(r#"{{"store":"worker-store","format":"raw","key":{other}}}"#).as_bytes()]), "InvalidAccessError");
    // No sealed records any more (IndexedDB keeps no CryptoKey until a key the system keeps can bind them).
    assert_eq!(err(o, &[b"seal", format!(r#"{{"key":{h}}}"#).as_bytes()]), "NotSupportedError");
    assert_eq!(err(o, &[b"unseal", b"{}"]), "NotSupportedError");
    // Handles: 64 random bits, in no order (a page cannot guess its neighbour's).
    let a = import(o, "raw", r#"{"name":"AES-CBC"}"#, true, r#"["encrypt"]"#, secret);
    let b = import(o, "raw", r#"{"name":"AES-CBC"}"#, true, r#"["encrypt"]"#, secret);
    let n = |h: &str| u64::from_str_radix(h.trim_matches('"'), 16).unwrap();
    assert!(n(&a).abs_diff(n(&b)) > 1 << 32, "{a} {b}");
}

#[test]
fn in_a_page_extractable_false_holds_through_export_wrap_clone_post_message_and_a_worker() {
    let w = World::at("https://example.com/", "");
    let r = w.run(
        "const s = crypto.subtle; const out = [];
         const k = await s.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
         const kw = await s.generateKey({ name: 'AES-GCM', length: 256 }, true, ['wrapKey']);
         const name = async (p) => { try { await p; return 'ok'; } catch (e) { return e.name; } };
         out.push(await name(s.exportKey('raw', k)), await name(s.exportKey('jwk', k)));
         out.push(await name(s.wrapKey('raw', k, kw, { name: 'AES-GCM', iv: new Uint8Array(12) })));
         const iv = new Uint8Array(12);
         const c = await s.encrypt({ name: 'AES-GCM', iv }, k, new TextEncoder().encode('hello'));
         const clone = structuredClone(k);
         out.push(clone instanceof CryptoKey, clone !== k, clone.extractable, await name(s.exportKey('raw', clone)));
         out.push(new TextDecoder().decode(await s.decrypt({ name: 'AES-GCM', iv }, clone, c)));
         const posted = await new Promise((resolve) => { window.onmessage = (e) => resolve(e.data); window.postMessage({ key: k }, '*'); });
         out.push(posted.key instanceof CryptoKey, posted.key.extractable, await name(s.exportKey('raw', posted.key)));
         out.push(new TextDecoder().decode(await s.decrypt({ name: 'AES-GCM', iv }, posted.key, c)));
         const kp = await s.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign', 'verify']);
         out.push(await name(s.exportKey('pkcs8', kp.privateKey)), await name(s.exportKey('jwk', kp.privateKey)), await name(s.exportKey('spki', kp.publicKey)));
         return out;",
    );
    assert_eq!(
        r,
        r#"["InvalidAccessError","InvalidAccessError","InvalidAccessError",true,true,false,"InvalidAccessError","hello",true,false,"InvalidAccessError","hello","InvalidAccessError","InvalidAccessError","ok"]"#
    );
    // A worker: the key arrives as a key, non-extractable, usable.
    let r = w.run(
        "const s = crypto.subtle;
         const k = await s.generateKey({ name: 'AES-GCM', length: 128 }, false, ['encrypt', 'decrypt']);
         const iv = new Uint8Array(12);
         const c = await s.encrypt({ name: 'AES-GCM', iv }, k, new TextEncoder().encode('to the worker'));
         const code = `onmessage = async (e) => {
           const out = [e.data.key instanceof CryptoKey, e.data.key.extractable];
           try { await crypto.subtle.exportKey('raw', e.data.key); out.push('exported'); } catch (x) { out.push(x.name); }
           out.push(new TextDecoder().decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: e.data.iv }, e.data.key, e.data.c)));
           postMessage(out);
         };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         return await new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage({ key: k, iv, c }); });",
    );
    assert_eq!(r, r#"[true,false,"InvalidAccessError","to the worker"]"#);
}

#[test]
fn a_page_that_replaces_built_ins_sees_no_key_bytes_and_cannot_forge_a_key() {
    let w = World::at("https://example.com/", "");
    // The page records everything that passes through the built-ins the surface might call.
    let seen = w.run(
        "const seen = []; const push = Array.prototype.push; const stringify = JSON.stringify; let inSpy = false;
         const show = (v) => { try { if (v instanceof ArrayBuffer) v = new Uint8Array(v);
           if (ArrayBuffer.isView(v)) return Array.from(new Uint8Array(v.buffer, v.byteOffset, v.byteLength), (x) => x.toString(16).padStart(2, '0')).join('');
           return typeof v === 'object' ? stringify(v) : String(v); } catch { return '?'; } };
         const spy = (o, k) => { const f = o[k]; o[k] = function (...a) { if (!inSpy) { inSpy = true; try { push.call(seen, k + ' ' + a.map(show).join(' ') + ' ' + show(this)); } finally { inSpy = false; } } return f.apply(this, a); }; };
         const s0 = crypto.subtle;
         const k = await s0.generateKey({ name: 'AES-CBC', length: 128 }, false, ['encrypt', 'decrypt', 'wrapKey']);
         const hk = await s0.generateKey({ name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
         const ek = await s0.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveKey', 'deriveBits']);
         spy(JSON, 'parse'); spy(JSON, 'stringify'); spy(WeakMap.prototype, 'get'); spy(WeakMap.prototype, 'set');
         spy(Uint8Array.prototype, 'set'); spy(Uint8Array.prototype, 'slice'); spy(Uint8Array.prototype, 'subarray');
         spy(ArrayBuffer.prototype, 'slice'); spy(Array.prototype, 'push'); spy(String.prototype, 'slice');
         spy(String.prototype, 'indexOf'); spy(Object, 'defineProperty'); spy(Promise.prototype, 'then');
         const iv = new Uint8Array(16);
         const c = await s0.encrypt({ name: 'AES-CBC', iv }, k, new Uint8Array(32));
         await s0.decrypt({ name: 'AES-CBC', iv }, k, c);
         await s0.sign('HMAC', hk, new Uint8Array(8));
         const d = await s0.deriveKey({ name: 'ECDH', public: ek.publicKey }, ek.privateKey, { name: 'AES-GCM', length: 256 }, false, ['encrypt']);
         try { await s0.wrapKey('raw', d, k, { name: 'AES-CBC', iv }); } catch {}
         try { await s0.exportKey('jwk', k); } catch {}
         structuredClone([k, hk, d]);
         // Forgeries: a CryptoKey made by hand, a WeakMap that answers for it.
         const fake = Object.create(CryptoKey.prototype);
         WeakMap.prototype.get = function () { return { h: 1, type: 'secret', extractable: true, algorithm: { name: 'AES-CBC' }, usages: ['encrypt'] }; };
         const forged = [];
         for (const f of [() => s0.exportKey('raw', fake), () => s0.encrypt({ name: 'AES-CBC', iv }, fake, new Uint8Array(1)), () => fake.algorithm])
           try { await f(); forged.push('ok'); } catch (e) { forged.push(e.name); }
         globalThis.keep = [k, hk, ek, d];
         return { seen, forged };",
    );
    let v = json::parse(seen.as_bytes()).unwrap_or_else(|_| panic!("{seen}"));
    assert_eq!(super::tests::to_json(v.get("forged").unwrap()), r#"["TypeError","TypeError","TypeError"]"#);
    // Every key of the world's store: its bytes, as hex, appear nowhere in what the page saw.
    let materials: Vec<String> = world_materials(w.owner()).iter().map(|m| to_hex(m)).collect();
    // k, hk, ek (two), d, and their clones while the engine keeps them (V8 collects later than QuickJS).
    assert!(materials.len() >= 5, "{}", materials.len());
    let seen = super::tests::to_json(v.get("seen").unwrap());
    for m in &materials {
        // A public key's point may be seen (it is public); the rest may not. 16 bytes of any key are enough to tell.
        let probe = &m[m.len().saturating_sub(32)..];
        assert!(!seen.contains(probe) || m.starts_with("04") && m.len() == 130, "a key's bytes were seen by the page");
    }
}

/// A CryptoKey the page no longer reaches is released natively (FinalizationRegistry), its bytes wiped. QuickJS frees
/// by reference count, so it is soon; V8 and Bellard's QuickJS (its cycle collector runs them) decide when (not checked
/// there: the world's end wipes what is left).
#[cfg(not(any(feature = "v8", feature = "bellard")))]
#[test]
fn a_key_the_page_drops_is_released_natively() {
    let w = World::at("https://example.com/", "");
    w.run("globalThis.kept = await crypto.subtle.generateKey({ name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);");
    let kept = stored_keys(w.owner());
    w.run("for (let i = 0; i < 50; i++) await crypto.subtle.generateKey({ name: 'AES-GCM', length: 128 }, false, ['encrypt']);");
    w.run("await new Promise((r) => setTimeout(r, 1));");
    assert_eq!(stored_keys(w.owner()), kept, "the dropped keys are still stored");
    w.run("globalThis.kept = null; await new Promise((r) => setTimeout(r, 1));");
    assert_eq!(stored_keys(w.owner()), kept - 1);
}

// ---- usages ----

#[test]
fn every_operation_needs_its_usage_and_its_algorithm_natively() {
    let o = owner();
    // (algorithm, import params, raw key, the usages it may have)
    let cases: [(&str, &str, Vec<u8>, &[&str]); 6] = [
        ("AES-CBC", r#"{"name":"AES-CBC"}"#, vec![1; 16], &["encrypt", "decrypt", "wrapKey", "unwrapKey"]),
        ("AES-GCM", r#"{"name":"AES-GCM"}"#, vec![1; 16], &["encrypt", "decrypt", "wrapKey", "unwrapKey"]),
        ("AES-CTR", r#"{"name":"AES-CTR"}"#, vec![1; 16], &["encrypt", "decrypt", "wrapKey", "unwrapKey"]),
        ("HMAC", r#"{"name":"HMAC","hash":"SHA-256"}"#, vec![1; 16], &["sign", "verify"]),
        ("HKDF", r#"{"name":"HKDF"}"#, vec![1; 16], &["deriveKey", "deriveBits"]),
        ("PBKDF2", r#"{"name":"PBKDF2"}"#, vec![1; 16], &["deriveKey", "deriveBits"]),
    ];
    let target = aes(o, "AES-CBC", &[2; 16], r#"["encrypt"]"#);
    for (name, alg, raw, allowed) in &cases {
        let op_alg = match *name {
            "AES-CBC" => r#"{"name":"AES-CBC"}"#.to_string(),
            "AES-GCM" => r#"{"name":"AES-GCM"}"#.to_string(),
            "AES-CTR" => r#"{"name":"AES-CTR","length":64}"#.to_string(),
            "HMAC" => r#"{"name":"HMAC"}"#.to_string(),
            "HKDF" => r#"{"name":"HKDF","hash":"SHA-256"}"#.to_string(),
            _ => r#"{"name":"PBKDF2","hash":"SHA-256","iterations":2}"#.to_string(),
        };
        let extractable = !matches!(*name, "HKDF" | "PBKDF2");
        for usage in allowed.iter() {
            let others: Vec<String> = allowed.iter().filter(|u| *u != usage).map(|u| format!("\"{u}\"")).collect();
            let h = import(o, "raw", alg, extractable, &format!("[{}]", others.join(",")), raw);
            let p = params(&h, &op_alg);
            let iv = [0u8; 16];
            let gcm_iv = [0u8; 12];
            let iv: &[u8] = if *name == "AES-GCM" { &gcm_iv } else { &iv };
            let e = match *usage {
                "encrypt" => err(o, &[b"encrypt", p.as_bytes(), b"data", iv]),
                "decrypt" => err(o, &[b"decrypt", p.as_bytes(), &[0; 32], iv]),
                "sign" => err(o, &[b"sign", p.as_bytes(), b"data"]),
                "verify" => err(o, &[b"verify", p.as_bytes(), b"data", &[0; 32]]),
                "deriveBits" => err(o, &[b"deriveBits", format!(r#"{{"alg":{op_alg},"key":{h},"length":128}}"#).as_bytes(), b"salt", b"info"]),
                "deriveKey" => err(
                    o,
                    &[
                        b"deriveKey",
                        format!(r#"{{"alg":{op_alg},"key":{h},"derived":{{"alg":{{"name":"AES-GCM","length":128}}}},"extractable":true,"usages":["encrypt"]}}"#)
                            .as_bytes(),
                        b"salt",
                        b"info",
                    ],
                ),
                "wrapKey" => err(o, &[b"wrap", format!(r#"{{"format":"raw","key":{target},"wrappingKey":{h},"alg":{op_alg}}}"#).as_bytes(), iv]),
                _ => err(
                    o,
                    &[
                        b"unwrap",
                        format!(r#"{{"format":"raw","unwrappingKey":{h},"alg":{op_alg},"unwrapped":{{"alg":{{"name":"AES-CBC"}},"extractable":true,"usages":["encrypt"]}}}}"#)
                            .as_bytes(),
                        &[0; 32],
                        iv,
                    ],
                ),
            };
            assert_eq!(e, "InvalidAccessError", "{name} without {usage}");
        }
        // A usage the algorithm does not have at all: refused at import (SyntaxError).
        let foreign = if allowed.contains(&"sign") { "encrypt" } else { "sign" };
        let p = import_params("raw", alg, extractable, &format!(r#"["{foreign}"]"#));
        assert_eq!(err(o, &[b"import", p.as_bytes(), raw]), "SyntaxError", "{name} {foreign}");
    }
    // Another algorithm's key, with the usage: refused all the same.
    let cbc = aes(o, "AES-CBC", &[1; 16], r#"["encrypt"]"#);
    assert_eq!(err(o, &[b"encrypt", params(&cbc, r#"{"name":"AES-GCM"}"#).as_bytes(), b"x", &[0; 12]]), "InvalidAccessError");
    // Key pairs: the private key signs, the public one verifies, and not the other way round.
    let gp = r#"{"alg":{"name":"ECDSA","namedCurve":"P-256"},"extractable":false,"usages":["sign","verify"]}"#;
    let (public, private) = pair_handles(&ok(o, &[b"generate", gp.as_bytes()])[0]);
    let alg = r#"{"name":"ECDSA","hash":"SHA-256"}"#;
    assert_eq!(err(o, &[b"sign", params(&public, alg).as_bytes(), b"x"]), "InvalidAccessError");
    assert_eq!(err(o, &[b"verify", params(&private, alg).as_bytes(), b"x", &[0; 64]]), "InvalidAccessError");
    // A handle that is not one of this world's keys.
    assert_eq!(err(o, &[b"export", br#"{"format":"raw","key":999999}"#]), "TypeError");
    assert_eq!(err(owner(), &[b"encrypt", params(&cbc, r#"{"name":"AES-CBC"}"#).as_bytes(), b"x", &[0; 16]]), "TypeError");
}

// ---- randomness ----

#[test]
fn randomness_comes_from_the_system_only() {
    // No other source in the surface: the old fallback (Math.random when the host did not answer) is gone.
    let surface = include_str!("../dom/js/076-crypto.js");
    assert!(!surface.contains("Math.random"));
    assert!(!crate::DOM_SOURCE.contains("hostCall('random'"));
    assert_eq!(err(owner(), &[b"random", b"65537"]), "QuotaExceededError");
    let a = ok(owner(), &[b"random", b"65536"]).remove(0);
    let b = ok(owner(), &[b"random", b"65536"]).remove(0);
    assert_eq!(a.len(), 65536);
    assert_ne!(a, b);
    // Each byte value about equally often (65536 bytes: 256 expected each; a bias would show far beyond 4 sigma).
    let mut counts = [0usize; 256];
    for x in &a {
        counts[*x as usize] += 1;
    }
    // Chi-square over the 256 values (255 degrees of freedom: about 255 +- 23 from a uniform source; 400 is beyond 6
    // sigma, so a sound source fails it next to never and a biased one at once).
    let chi2: f64 = counts.iter().map(|&c| (c as f64 - 256.0).powi(2) / 256.0).sum();
    assert!(chi2 < 400.0 && counts.iter().all(|&c| c > 0), "chi-square {chi2}: {counts:?}");
}

// ---- Fuzzing ----

fn mutate(rng: &mut Rng, valid: &[u8]) -> Vec<u8> {
    let mut v = valid.to_vec();
    for _ in 0..1 + rng.below(4) {
        match rng.below(7) {
            0 if !v.is_empty() => {
                let i = rng.below(v.len());
                v[i] ^= 1 << rng.below(8);
            }
            1 if !v.is_empty() => {
                let i = rng.below(v.len());
                v[i] = rng.next() as u8;
            }
            2 => v.truncate(rng.below(v.len() + 1)),
            3 => {
                let n = rng.below(8);
                let extra = rng.bytes(n);
                let at = rng.below(v.len() + 1);
                v.splice(at..at, extra);
            }
            4 if v.len() > 2 => {
                // A DER length byte made long or short.
                let i = 1 + rng.below(v.len() - 1);
                v[i] = [0x00, 0x7f, 0x80, 0x81, 0x82, 0x84, 0x85, 0xff][rng.below(8)];
            }
            5 => {
                let n = rng.below(200);
                v = rng.bytes(n);
            }
            _ => {
                let i = rng.below(v.len() + 1);
                v.insert(i, [0x30, 0x02, 0x03, 0x04, 0x05, 0x06, 0xa0, 0xa1][rng.below(8)]);
            }
        }
    }
    v
}

/// JWKs broken at the JSON level: members dropped, replaced by other types, base64url damaged.
fn mutate_jwk(rng: &mut Rng, valid: &[u8]) -> Vec<u8> {
    let mut parsed = json::parse(valid).unwrap();
    let json::Value::Object(members) = &mut parsed else { unreachable!() };
    for _ in 0..1 + rng.below(3) {
        if members.is_empty() {
            break;
        }
        let i = rng.below(members.len());
        match rng.below(8) {
            0 => {
                members.remove(i);
            }
            1 => members[i].1 = json::Value::Number((rng.next() % 1000) as f64 - 500.0),
            2 => members[i].1 = json::Value::Array(vec![json::Value::String("x".into()), json::Value::Null]),
            3 => members[i].1 = json::Value::Object(vec![("a".into(), json::Value::Bool(true))]),
            4 => {
                let n = rng.below(100);
                members[i].1 = json::Value::String(base64url_encode(&rng.bytes(n)));
            }
            5 => {
                if let json::Value::String(s) = &mut members[i].1 {
                    // (at a character's boundary: an earlier insertion may be two bytes long)
                    let boundaries: Vec<usize> = s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
                    let at = boundaries[rng.below(boundaries.len())];
                    s.insert(at, ['=', '+', '/', ' ', '!', '\u{e9}'][rng.below(6)]);
                }
            }
            6 => members.push((["kty", "crv", "alg", "use", "ext", "key_ops", "oth", "d"][rng.below(8)].to_string(), json::Value::String("P-256".into()))),
            _ => return mutate(rng, valid),
        }
    }
    super::tests::to_json(&parsed).into_bytes()
}

#[test]
fn malformed_imports_of_every_format_are_refused_without_a_panic() {
    let o = owner();
    // Valid encodings to start from: every format of every kind of key.
    let mut seeds: Vec<(String, String, Vec<u8>)> = Vec::new(); // (format, import params, bytes)
    let export = |h: &str, format: &str| ok(o, &[b"export", format!(r#"{{"format":"{format}","key":{h}}}"#).as_bytes()]).remove(0);
    for curve in ["P-256", "P-384", "P-521"] {
        for name in ["ECDSA", "ECDH"] {
            let usages = if name == "ECDSA" { r#"["sign","verify"]"# } else { r#"["deriveBits"]"# };
            let g = format!(r#"{{"alg":{{"name":"{name}","namedCurve":"{curve}"}},"extractable":true,"usages":{usages}}}"#);
            let (public, private) = pair_handles(&ok(o, &[b"generate", g.as_bytes()])[0]);
            let alg = format!(r#"{{"name":"{name}","namedCurve":"{curve}"}}"#);
            let (pu, su) = if name == "ECDSA" { (r#"["verify"]"#, r#"["sign"]"#) } else { ("[]", r#"["deriveBits"]"#) };
            for (format, h, u) in [("spki", &public, pu), ("raw", &public, pu), ("jwk", &public, pu), ("pkcs8", &private, su), ("jwk", &private, su)] {
                seeds.push((format.into(), import_params(format, &alg, true, u), export(h, format)));
            }
        }
    }
    for name in ["RSASSA-PKCS1-v1_5", "RSA-OAEP"] {
        let usages = if name == "RSA-OAEP" { r#"["encrypt","decrypt"]"# } else { r#"["sign","verify"]"# };
        let g = format!(r#"{{"alg":{{"name":"{name}","hash":"SHA-256","modulusLength":1024}},"extractable":true,"usages":{usages}}}"#);
        let (public, private) = pair_handles(&ok(o, &[b"generate", g.as_bytes(), &[1, 0, 1]])[0]);
        let alg = format!(r#"{{"name":"{name}","hash":"SHA-256"}}"#);
        let (pu, su) = if name == "RSA-OAEP" { (r#"["encrypt"]"#, r#"["decrypt"]"#) } else { (r#"["verify"]"#, r#"["sign"]"#) };
        for (format, h, u) in [("spki", &public, pu), ("jwk", &public, pu), ("pkcs8", &private, su), ("jwk", &private, su)] {
            seeds.push((format.into(), import_params(format, &alg, true, u), export(h, format)));
        }
    }
    for (alg, u) in [(r#"{"name":"AES-GCM"}"#, r#"["encrypt"]"#), (r#"{"name":"HMAC","hash":"SHA-384"}"#, r#"["sign"]"#)] {
        let h = import(o, "raw", alg, true, u, &[9; 32]);
        for format in ["raw", "jwk"] {
            seeds.push((format.into(), import_params(format, alg, true, u), export(&h, format)));
        }
    }
    let mut rng = Rng::new(1);
    let iterations: usize = std::env::var("LFCRYPTO_FUZZ").ok().and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let (mut accepted, mut refused) = (0usize, std::collections::BTreeMap::<&str, usize>::new());
    let mut accepted_by = std::collections::BTreeMap::<String, usize>::new();
    let fuzz_owner = owner();
    for i in 0..iterations {
        let (format, p, valid) = &seeds[i % seeds.len()];
        let input = if format == "jwk" && rng.below(3) != 0 { mutate_jwk(&mut rng, valid) } else { mutate(&mut rng, valid) };
        let result = std::panic::catch_unwind(|| call(fuzz_owner, &[b"import", p.as_bytes(), &input]));
        match result {
            Err(_) => panic!("a panic importing {format} ({p}): {}", to_hex(&input)),
            Ok(Ok(out)) => {
                accepted += 1;
                let kind = format!("{format} {}", p.split(r#""name":""#).nth(1).and_then(|r| r.split('"').next()).unwrap_or("?"));
                // An RSA private key still taken: only its d may differ (the system signs by the CRT and checks the rest).
                if format == "pkcs8" && kind.contains("RSA") {
                    let h = handle_of(&out[0]);
                    let again = Rsa::from_pkcs8(&ok(fuzz_owner, &[b"export", format!(r#"{{"format":"pkcs8","key":{h}}}"#).as_bytes()])[0]).unwrap();
                    let original = Rsa::from_pkcs8(valid).unwrap();
                    for (a, b) in [(&again.n, &original.n), (&again.e, &original.e), (&again.p, &original.p), (&again.q, &original.q), (&again.dp, &original.dp), (&again.dq, &original.dq), (&again.qi, &original.qi)] {
                        assert_eq!(a, b, "an RSA private key whose numbers disagree was taken");
                    }
                    if again.d != original.d {
                        *accepted_by.entry("pkcs8 RSA, d changed".into()).or_default() += 1;
                    }
                }
                *accepted_by.entry(kind).or_default() += 1;
            }
            Ok(Err((name, _))) => {
                assert!(matches!(name, "DataError" | "NotSupportedError" | "SyntaxError"), "{name} importing {format}");
                *refused.entry(name).or_default() += 1;
            }
        }
        if i % 1000 == 999 {
            release_world(fuzz_owner);
        }
    }
    release_world(fuzz_owner);
    eprintln!("{iterations} malformed imports: {accepted} still valid keys (a change that kept them valid: {accepted_by:?}), refused {refused:?}");
    // The readers themselves, on bytes alone.
    for _ in 0..50_000 {
        let n = rng.below(120);
        let b = rng.bytes(n);
        let _ = json::parse(&b);
        let _ = der::Rsa::from_pkcs8(&b);
        let _ = der::Rsa::from_spki(&b);
        let _ = der::ec_pkcs8_read(&b, Curve::P256, false);
        let _ = der::ec_spki_read(&b, Curve::P384, true);
        let _ = base64url_decode(std::str::from_utf8(&b).unwrap_or(""));
    }
}

// ---- AES-GCM ----

#[test]
fn aes_gcm_checks_its_lengths_and_refuses_any_change() {
    let o = owner();
    let h = aes(o, "AES-GCM", &[3; 32], r#"["encrypt","decrypt"]"#);
    let iv = [4u8; 12];
    let plain = b"a plaintext of some length, over two blocks";
    for tag in [32u32, 64, 96, 104, 112, 120, 128] {
        let p = format!(r#"{{"alg":{{"name":"AES-GCM","tagLength":{tag}}},"key":{h}}}"#);
        let c = ok(o, &[b"encrypt", p.as_bytes(), plain, &iv, b"aad"]).remove(0);
        assert_eq!(c.len(), plain.len() + tag as usize / 8);
        assert_eq!(ok(o, &[b"decrypt", p.as_bytes(), &c, &iv, b"aad"])[0], plain);
        // Every bit of the ciphertext and tag, the additional data, the iv: any change refused.
        for i in 0..c.len() * 8 {
            let mut bad = c.clone();
            bad[i / 8] ^= 1 << (i % 8);
            assert_eq!(err(o, &[b"decrypt", p.as_bytes(), &bad, &iv, b"aad"]), "OperationError", "tag {tag}, bit {i}");
        }
        assert_eq!(err(o, &[b"decrypt", p.as_bytes(), &c, &iv, b"aae"]), "OperationError");
        assert_eq!(err(o, &[b"decrypt", p.as_bytes(), &c, &[5; 12], b"aad"]), "OperationError");
        assert_eq!(err(o, &[b"decrypt", p.as_bytes(), &c[..c.len() - 1], &iv, b"aad"]), "OperationError");
        assert_eq!(err(o, &[b"decrypt", p.as_bytes(), &c[..tag as usize / 8 - 1], &iv, b"aad"]), "OperationError");
        // The short tags are the full tag's start.
        let full = ok(o, &[b"encrypt", params(&h, r#"{"name":"AES-GCM"}"#).as_bytes(), plain, &iv, b"aad"]).remove(0);
        assert_eq!(c, full[..c.len()]);
    }
    for bad_tag in [0u32, 8, 16, 33, 65, 95, 97, 129, 255] {
        let p = format!(r#"{{"alg":{{"name":"AES-GCM","tagLength":{bad_tag}}},"key":{h}}}"#);
        assert_eq!(err(o, &[b"encrypt", p.as_bytes(), plain, &iv]), "OperationError", "tag {bad_tag}");
        assert_eq!(err(o, &[b"decrypt", p.as_bytes(), &[0; 64], &iv]), "OperationError", "tag {bad_tag}");
    }
    let p = params(&h, r#"{"name":"AES-GCM"}"#);
    assert_eq!(err(o, &[b"encrypt", p.as_bytes(), plain, b""]), "OperationError");
    for n in [1usize, 8, 11, 13, 16, 64] {
        assert_eq!(err(o, &[b"encrypt", p.as_bytes(), plain, &vec![0; n]]), "NotSupportedError", "iv {n}");
    }
    // Empty plaintext, empty additional data.
    let c = ok(o, &[b"encrypt", p.as_bytes(), b"", &iv]).remove(0);
    assert_eq!(c.len(), 16);
    assert_eq!(ok(o, &[b"decrypt", p.as_bytes(), &c, &iv])[0], b"");
}

// ---- Verifications ----

#[test]
fn a_verification_says_false_for_any_change() {
    let o = owner();
    let key = import(o, "raw", r#"{"name":"HMAC","hash":"SHA-256"}"#, false, r#"["sign","verify"]"#, b"an hmac key");
    let p = params(&key, r#"{"name":"HMAC"}"#);
    let mac = ok(o, &[b"sign", p.as_bytes(), b"message"]).remove(0);
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"message", &mac])[0], [1]);
    for i in 0..mac.len() * 8 {
        let mut bad = mac.clone();
        bad[i / 8] ^= 1 << (i % 8);
        assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"message", &bad])[0], [0], "bit {i}");
    }
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"message", &mac[..31]])[0], [0]);
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"message", &[mac.as_slice(), &[0]].concat()])[0], [0]);
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"messagf", &mac])[0], [0]);
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"message", b""])[0], [0]);
    // The comparison: equal only when every byte is.
    assert!(os::constant_time_eq(b"abc", b"abc") && !os::constant_time_eq(b"abc", b"abd") && !os::constant_time_eq(b"abc", b"ab"));
    // Signatures (the system verifies): any bit of an ECDSA or RSA signature changed, false.
    for (generation, alg, exponent) in [
        (r#"{"alg":{"name":"ECDSA","namedCurve":"P-384"},"extractable":false,"usages":["sign","verify"]}"#, r#"{"name":"ECDSA","hash":"SHA-384"}"#, &[][..]),
        (r#"{"alg":{"name":"RSA-PSS","hash":"SHA-256","modulusLength":1024},"extractable":false,"usages":["sign","verify"]}"#, r#"{"name":"RSA-PSS","saltLength":32}"#, &[1, 0, 1][..]),
        (r#"{"alg":{"name":"RSASSA-PKCS1-v1_5","hash":"SHA-1","modulusLength":1024},"extractable":false,"usages":["sign","verify"]}"#, r#"{"name":"RSASSA-PKCS1-v1_5"}"#, &[1, 0, 1][..]),
    ] {
        let (public, private) = pair_handles(&ok(o, &[b"generate", generation.as_bytes(), exponent])[0]);
        let sig = ok(o, &[b"sign", params(&private, alg).as_bytes(), b"message"]).remove(0);
        let vp = params(&public, alg);
        assert_eq!(ok(o, &[b"verify", vp.as_bytes(), b"message", &sig])[0], [1]);
        for i in (0..sig.len() * 8).step_by(7) {
            let mut bad = sig.clone();
            bad[i / 8] ^= 1 << (i % 8);
            assert_eq!(ok(o, &[b"verify", vp.as_bytes(), b"message", &bad])[0], [0], "{alg} bit {i}");
        }
        assert_eq!(ok(o, &[b"verify", vp.as_bytes(), b"message", &sig[1..]])[0], [0]);
    }
}

// ---- Handles and wiping ----

#[test]
fn system_handles_are_destroyed_and_key_material_wiped() {
    // Every operation on this thread, failures included: no system key handle outlives its call.
    let o = owner();
    let live = || LIVE_SYSTEM_KEYS.with(|c| c.get());
    assert_eq!(live(), 0);
    let gcm = aes(o, "AES-GCM", &[1; 16], r#"["encrypt","decrypt"]"#);
    let p = params(&gcm, r#"{"name":"AES-GCM"}"#);
    let c = ok(o, &[b"encrypt", p.as_bytes(), b"x", &[0; 12]]).remove(0);
    let _ = err(o, &[b"decrypt", p.as_bytes(), &[c.as_slice(), &[1]].concat(), &[0; 12]]);
    let (public, private) =
        pair_handles(&ok(o, &[b"generate", br#"{"alg":{"name":"ECDH","namedCurve":"P-256"},"extractable":true,"usages":["deriveBits"]}"#])[0]);
    ok(o, &[b"deriveBits", format!(r#"{{"alg":{{"name":"ECDH","public":{public}}},"key":{private},"length":256}}"#).as_bytes()]);
    let (public, private) = pair_handles(
        &ok(o, &[b"generate", br#"{"alg":{"name":"RSA-OAEP","hash":"SHA-256","modulusLength":1024},"extractable":true,"usages":["encrypt","decrypt"]}"#, &[1, 0, 1]])[0],
    );
    let c = ok(o, &[b"encrypt", params(&public, r#"{"name":"RSA-OAEP"}"#).as_bytes(), b"x"]).remove(0);
    ok(o, &[b"decrypt", params(&private, r#"{"name":"RSA-OAEP"}"#).as_bytes(), &c]);
    let _ = err(o, &[b"decrypt", params(&private, r#"{"name":"RSA-OAEP"}"#).as_bytes(), &c[1..]]);
    derive_some(o);
    let _ = err(o, &[b"import", import_params("raw", r#"{"name":"ECDSA","namedCurve":"P-256"}"#, true, r#"["verify"]"#).as_bytes(), &[4; 65]]);
    assert_eq!(live(), 0, "system key handles left alive");
    // A key released, a world freed: their bytes wiped (counted), their entries gone.
    let before = WIPED_BYTES.with(|c| c.get());
    let h = import(o, "raw", r#"{"name":"AES-CBC"}"#, false, r#"["encrypt"]"#, &[0x42; 32]);
    let n = stored_keys(o);
    let start = WIPED_BYTES.with(|c| c.get());
    ok(o, &[b"release", format!(r#"{{"key":{h}}}"#).as_bytes()]);
    assert_eq!(stored_keys(o), n - 1);
    assert!(WIPED_BYTES.with(|c| c.get()) - start >= 32);
    assert!(start > before, "the import's own copies are wiped too");
    let start = WIPED_BYTES.with(|c| c.get());
    release_world(o);
    assert_eq!(stored_keys(o), 0);
    assert!(WIPED_BYTES.with(|c| c.get()) - start >= 16 + 97 + 600, "the world's keys wiped");
    // A page's world: its keys forgotten when the world is freed (lfjs_free).
    let w = World::at("https://example.com/", "");
    w.run("globalThis.keep = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt']);");
    let world = w.owner();
    assert!(stored_keys(world) >= 1);
    drop(w);
    assert_eq!(stored_keys(world), 0);
}

fn derive_some(o: usize) {
    let h = import(o, "raw", r#"{"name":"HKDF"}"#, false, r#"["deriveBits"]"#, b"ikm");
    ok(o, &[b"deriveBits", format!(r#"{{"alg":{{"name":"HKDF","hash":"SHA-256"}},"key":{h},"length":256}}"#).as_bytes(), b"salt", b"info"]);
}

// ---- Messages ----

#[test]
fn no_error_message_holds_a_key_or_a_plaintext() {
    let o = owner();
    let secret = b"SECRET-KEY-BYTES";
    let plain = b"SECRET-PLAINTEXT-BYTES";
    let forms = |b: &[u8]| vec![String::from_utf8_lossy(b).into_owned(), to_hex(b), base64url_encode(b), to_hex(b).to_uppercase()];
    let mut messages = Vec::new();
    let mut collect = |args: &[&[u8]]| {
        if let Err((_, m)) = call(o, args) {
            messages.push(m);
        }
    };
    let h = import(o, "raw", r#"{"name":"AES-GCM"}"#, false, r#"["encrypt","decrypt"]"#, secret);
    let p = params(&h, r#"{"name":"AES-GCM"}"#);
    collect(&[b"decrypt", p.as_bytes(), plain, &[0; 12]]);
    collect(&[b"encrypt", p.as_bytes(), plain, &[0; 13]]);
    collect(&[b"export", format!(r#"{{"format":"raw","key":{h}}}"#).as_bytes()]);
    for format in ["raw", "jwk", "spki", "pkcs8"] {
        for alg in [r#"{"name":"AES-GCM"}"#, r#"{"name":"HMAC","hash":"SHA-256","length":7}"#, r#"{"name":"ECDSA","namedCurve":"P-256"}"#, r#"{"name":"RSA-PSS","hash":"SHA-1"}"#] {
            let data = if format == "jwk" { format!(r#"{{"kty":"oct","k":"{}","alg":"bad"}}"#, base64url_encode(secret)).into_bytes() } else { secret.to_vec() };
            collect(&[b"import", import_params(format, alg, true, r#"["encrypt"]"#).as_bytes(), &data]);
            collect(&[b"import", import_params(format, alg, true, r#"["sign"]"#).as_bytes(), &data]);
        }
    }
    let cbc = aes(o, "AES-CBC", secret, r#"["decrypt"]"#);
    collect(&[b"decrypt", params(&cbc, r#"{"name":"AES-CBC"}"#).as_bytes(), &[0x55; 32], &[0; 16]]);
    collect(&[b"decrypt", params(&cbc, r#"{"name":"AES-CBC"}"#).as_bytes(), plain, &[0; 16]]);
    assert!(messages.len() > 20);
    for m in &messages {
        for s in forms(secret).iter().chain(forms(plain).iter()) {
            assert!(!m.contains(s.as_str()), "a message holds a secret: {m}");
        }
    }
    // A page's errors: the same messages, nothing added.
    let w = World::at("https://example.com/", "");
    let r = w.run(
        "const s = crypto.subtle; const out = [];
         const k = await s.importKey('raw', new TextEncoder().encode('SECRET-KEY-BYTES'), 'AES-GCM', false, ['decrypt']);
         for (const f of [() => s.decrypt({ name: 'AES-GCM', iv: new Uint8Array(12) }, k, new TextEncoder().encode('SECRET-PLAINTEXT-BYTES')),
                          () => s.exportKey('jwk', k), () => s.importKey('jwk', { kty: 'oct', k: 'U0VDUkVULUtFWS1CWVRFUw', alg: 'x' }, 'AES-GCM', true, ['encrypt'])])
           try { await f(); } catch (e) { out.push(String(e.message) + ' ' + String(e.stack || '')); }
         return out.join('|');",
    );
    for s in ["SECRET-KEY-BYTES", "SECRET-PLAINTEXT", "U0VDUkVULUtFWS1CWVRFUw"] {
        assert!(!r.contains(s), "{r}");
    }
}

/// Every operation with garbage parameters: an error of the spec's, never a panic. The key members (key, public,
/// wrappingKey, unwrappingKey) are mostly the world's real keys, as the surface gives them (quoted handles), so that
/// the calls get past the key and into each algorithm's own checks; no store member is drawn (a page cannot give one).
#[test]
fn every_operation_refuses_garbage_parameters_without_a_panic() {
    let o = owner();
    let make_keys = || -> Vec<String> {
        let pair = |alg: &str, usages: &str| pair_handles(&ok(o, &[b"generate", format!(r#"{{"alg":{alg},"extractable":true,"usages":{usages}}}"#).as_bytes()])[0]);
        let (ecdh_public, ecdh_private) = pair(r#"{"name":"ECDH","namedCurve":"P-256"}"#, r#"["deriveBits","deriveKey"]"#);
        let (ecdsa_public, ecdsa_private) = pair(r#"{"name":"ECDSA","namedCurve":"P-256"}"#, r#"["sign","verify"]"#);
        vec![
            aes(o, "AES-GCM", &[1; 16], r#"["encrypt","decrypt","wrapKey","unwrapKey"]"#),
            aes(o, "AES-CBC", &[3; 32], r#"["encrypt","decrypt","wrapKey","unwrapKey"]"#),
            aes(o, "AES-CTR", &[4; 16], r#"["encrypt","decrypt"]"#),
            import(o, "raw", r#"{"name":"HMAC","hash":"SHA-1"}"#, true, r#"["sign","verify"]"#, &[2; 20]),
            import(o, "raw", r#"{"name":"PBKDF2"}"#, false, r#"["deriveBits","deriveKey"]"#, b"pw"),
            import(o, "raw", r#"{"name":"HKDF"}"#, false, r#"["deriveBits","deriveKey"]"#, &[5; 32]),
            ecdh_public,
            ecdh_private,
            ecdsa_public,
            ecdsa_private,
        ]
    };
    let mut keys = make_keys();
    let junk = ["0", "4294967295", "-1", "1.5", "\"7\"", "\"ffffffffffffffff\"", "null", "{}"];
    let ops = ["random", "uuid", "digest", "generate", "import", "export", "encrypt", "decrypt", "sign", "verify", "deriveBits", "deriveKey", "wrap",
        "unwrap", "release", "clone", "", "nonsense"];
    let names = ["AES-GCM", "AES-CBC", "AES-CTR", "HMAC", "PBKDF2", "HKDF", "ECDSA", "ECDH", "RSASSA-PKCS1-v1_5", "RSA-PSS", "RSA-OAEP", "aes-gcm", "X"];
    let formats = ["raw", "jwk", "spki", "pkcs8", "der", ""];
    let mut rng = Rng::new(2);
    let value = |rng: &mut Rng| -> String {
        match rng.below(8) {
            0 => (rng.next() % 300).to_string(),
            1 => ["0", "7", "8", "64", "96", "128", "129", "256", "512", "1024", "4096", "-3", "1e400", "0.5"][rng.below(14)].to_string(),
            2 => format!("\"{}\"", ["SHA-1", "SHA-256", "SHA-512", "MD5", "P-256", "P-521", "P-192", "raw", "jwk", "spki", "pkcs8", ""][rng.below(12)]),
            3 => "true".into(),
            4 => "null".into(),
            5 => format!("[{}]", ["\"encrypt\"", "\"sign\"", "\"deriveBits\"", "\"wrapKey\"", "\"fly\"", "3"][..rng.below(7).min(6)].join(",")),
            6 => format!("\"{}\"", names[rng.below(names.len())]),
            _ => "{}".into(),
        }
    };
    let key = |rng: &mut Rng, keys: &[String]| -> String {
        if rng.below(8) != 0 { keys[rng.below(keys.len())].clone() } else { junk[rng.below(junk.len())].to_string() }
    };
    let members = ["name", "hash", "length", "tagLength", "saltLength", "iterations", "namedCurve", "modulusLength", "extractable", "usages"];
    // The parameters of an operation: each member it reads there most of the time (left out now and then), garbage or
    // not; the others at random.
    let object = |rng: &mut Rng, keys: &[String], op: &str| -> String {
        match op {
            "random" => return ["0", "1", "16", "65536", "65537", "-1", "1e9", "x", ""][rng.below(9)].to_string(),
            "digest" if rng.below(5) != 0 => return format!("{{\"hash\":{}}}", if rng.below(3) != 0 { format!("\"{}\"", ["SHA-1", "SHA-256", "SHA-384", "SHA-512", "sha-256"][rng.below(5)]) } else { value(rng) }),
            _ => {}
        }
        let mut parts = Vec::new();
        for _ in 0..rng.below(6) {
            parts.push(format!("\"{}\":{}", members[rng.below(members.len())], value(rng)));
        }
        for (k, odds) in [("key", 10), ("public", 3), ("wrappingKey", 3), ("unwrappingKey", 3)] {
            if rng.below(odds) != 0 {
                parts.push(format!("\"{k}\":{}", key(rng, keys)));
            }
        }
        if rng.below(10) != 0 {
            let f = if rng.below(6) != 0 { format!("\"{}\"", formats[rng.below(formats.len())]) } else { value(rng) };
            parts.push(format!("\"format\":{f}"));
        }
        if rng.below(if op == "clone" { 10 } else { 2 }) != 0 {
            parts.push(format!("\"into\":\"{}\"", ["", "s", "w1"][rng.below(3)]));
        }
        for k in ["alg", "derived", "unwrapped"] {
            if rng.below(10) != 0 {
                let mut inner = vec![format!("\"name\":\"{}\"", names[rng.below(names.len())])];
                for _ in 0..rng.below(5) {
                    inner.push(format!("\"{}\":{}", members[rng.below(8)], value(rng)));
                }
                let nested = if k == "alg" { inner.join(",") } else { format!("\"alg\":{{{}}}", inner.join(",")) };
                parts.push(format!("\"{k}\":{{{nested}}}"));
            }
        }
        format!("{{{}}}", parts.join(","))
    };
    let iterations: usize = std::env::var("LFCRYPTO_FUZZ").ok().and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let mut outcomes = std::collections::BTreeMap::<&str, usize>::new();
    let mut why = std::collections::BTreeMap::<String, usize>::new();
    for i in 0..iterations {
        let op = ops[rng.below(ops.len())];
        let garbage = rng.below(30);
        let params = if rng.below(20) == 0 { String::from_utf8_lossy(&rng.bytes(garbage)).into_owned() } else { object(&mut rng, &keys, op) };
        let args: Vec<Vec<u8>> = (0..rng.below(4)).map(|_| { let n = [0, 1, 12, 16, 32, 65, 200][rng.below(7)]; rng.bytes(n) }).collect();
        let mut list: Vec<&[u8]> = vec![op.as_bytes(), params.as_bytes()];
        list.extend(args.iter().map(|a| a.as_slice()));
        match std::panic::catch_unwind(|| call(o, &list)) {
            Err(_) => panic!("a panic: {op} {params}"),
            Ok(Ok(_)) => *outcomes.entry("ok").or_default() += 1,
            Ok(Err((name, message))) => {
                assert!(
                    matches!(name, "DataError" | "OperationError" | "NotSupportedError" | "InvalidAccessError" | "SyntaxError" | "TypeError" | "QuotaExceededError"),
                    "{name}: {op} {params}"
                );
                *outcomes.entry(name).or_default() += 1;
                if name == "TypeError" { *why.entry(format!("{op}: {message}")).or_default() += 1; }
            }
        }
        // A key released: the world's keys made again (the next calls are about the operations, not a missing key); and
        // every 2,000 calls, the world emptied (what the calls made would fill its store in a long run).
        if (i + 1) % 2000 == 0 {
            release_world(o);
            keys = make_keys();
        } else if op == "release" {
            keys = make_keys();
        }
    }
    eprintln!("{iterations} calls with garbage parameters: {outcomes:?}");
    // (the TypeErrors' most frequent causes: a member left out or garbage on purpose; the messages are fixed texts)
    let mut causes: Vec<_> = why.into_iter().collect();
    causes.sort_by(|a, b| b.1.cmp(&a.1));
    for (cause, n) in causes.iter().take(10) {
        eprintln!("  TypeError {n}: {cause}");
    }
    // Most calls get past their key into the algorithms' checks (before: 14,146 of 20,000 ended in a TypeError, the
    // handles in a format the store no longer took).
    let type_errors = outcomes.get("TypeError").copied().unwrap_or(0);
    assert!(type_errors * 2 < iterations, "{type_errors} of {iterations} calls ended in a TypeError");
    assert!(outcomes.get("ok").copied().unwrap_or(0) * 10 > iterations, "too few calls succeeded: {outcomes:?}");
    release_world(o);
}

#[test]
fn an_rsa_key_and_a_parsed_jwk_are_wiped_when_dropped() {
    let rsa = Rsa::from_pkcs1(&Rsa { n: vec![9; 128], e: vec![1, 0, 1], d: vec![3; 128], p: vec![5; 64], q: vec![6; 64], dp: vec![7; 64], dq: vec![8; 64], qi: vec![4; 64] }.pkcs1(), true).unwrap();
    let before = WIPED_BYTES.with(|c| c.get());
    drop(rsa);
    assert!(WIPED_BYTES.with(|c| c.get()) - before >= 128 + 3 + 128 + 5 * 64);
    let jwk = Jwk::parse(br#"{"kty":"oct","k":"U0VDUkVUU0VDUkVUU0VDUkVU"}"#).unwrap();
    let before = WIPED_BYTES.with(|c| c.get());
    drop(jwk);
    assert!(WIPED_BYTES.with(|c| c.get()) - before >= 24 + 3 + 3 + 1);
}

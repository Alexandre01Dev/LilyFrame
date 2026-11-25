//! The audit of 2026-11-25 (`audit-webcrypto-2026-11-25.md`), its probes as tests: invalid EC points and scalars (P1,
//! P2: they run on a Mac too once apple.rs is on), degenerate RSA keys (F3), a page that forges or swaps handles
//! through prototype pollution (M2: P6, P12, P13), a secure context a page tries to grant itself (M1: P7), the native
//! side's limits and jobs (M3: P5, P8), wiping (F1), the JSON reader (F4).

use super::tests::{World, err, hex, import_params, ok, owner, pair_handles};
use super::*;

const P256_P: &str = "ffffffff00000001000000000000000000000000ffffffffffffffffffffffff";
const P256_N: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";
const P256_GX: &str = "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296";
const P256_GY: &str = "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5";

fn point(x: &[u8], y: &[u8]) -> Vec<u8> {
    [&[4u8][..], x, y].concat()
}

fn add1(v: &[u8]) -> Vec<u8> {
    let mut v = v.to_vec();
    for b in v.iter_mut().rev() {
        let (n, carry) = b.overflowing_add(1);
        *b = n;
        if !carry {
            break;
        }
    }
    v
}

fn p_minus(y: &[u8]) -> Vec<u8> {
    let p = hex(P256_P);
    let mut out = vec![0u8; 32];
    let mut borrow = 0i32;
    for i in (0..32).rev() {
        let mut d = p[i] as i32 - y[i] as i32 - borrow;
        borrow = if d < 0 {
            d += 256;
            1
        } else {
            0
        };
        out[i] = d as u8;
    }
    out
}

fn ec_import(o: usize, format: &str, alg: &str, usages: &str, data: &[u8]) -> std::result::Result<String, &'static str> {
    match call(o, &[b"import", import_params(format, &format!(r#"{{"name":"{alg}","namedCurve":"P-256"}}"#), true, usages).as_bytes(), data]) {
        Ok(out) => Ok(String::from_utf8(out[0].to_vec()).unwrap()),
        Err((name, _)) => Err(name),
    }
}

/// P1: a public point off the curve, at infinity or with a coordinate of p or more is refused in every format, for
/// ECDH (the invalid-curve attack) and ECDSA; G and -G are taken, and ECDH with -G works.
#[test]
fn invalid_ec_public_points_are_refused_in_every_format() {
    let o = owner();
    let (gx, gy) = (hex(P256_GX), hex(P256_GY));
    let bad: [(&str, Vec<u8>); 6] = [
        ("off the curve (y+1)", point(&gx, &add1(&gy))),
        ("infinity (all zero)", point(&[0; 32], &[0; 32])),
        ("x = p", point(&hex(P256_P), &gy)),
        ("y = p", point(&gx, &hex(P256_P))),
        ("x = 0, y = 1", point(&[0; 32], &add1(&[0; 32]))),
        ("ff..ff", point(&[0xff; 32], &[0xff; 32])),
    ];
    let good = [("G", point(&gx, &gy)), ("-G", point(&gx, &p_minus(&gy)))];
    let spki = |pt: &[u8]| der::ec_spki_write(Curve::P256, pt).to_vec();
    let jwk = |pt: &[u8]| format!(r#"{{"kty":"EC","crv":"P-256","x":"{}","y":"{}"}}"#, base64url_encode(&pt[1..33]), base64url_encode(&pt[33..])).into_bytes();
    for alg in ["ECDH", "ECDSA"] {
        let usages = if alg == "ECDH" { "[]" } else { r#"["verify"]"# };
        for (label, pt) in &bad {
            for (format, data) in [("raw", pt.clone()), ("spki", spki(pt)), ("jwk", jwk(pt))] {
                assert_eq!(ec_import(o, format, alg, usages, &data).err(), Some("DataError"), "{alg} {label} {format}");
            }
        }
        for (label, pt) in &good {
            for (format, data) in [("raw", pt.clone()), ("spki", spki(pt)), ("jwk", jwk(pt))] {
                assert!(ec_import(o, format, alg, usages, &data).is_ok(), "{alg} {label} {format}");
            }
        }
    }
    let g = br#"{"alg":{"name":"ECDH","namedCurve":"P-256"},"extractable":true,"usages":["deriveBits"]}"#;
    let (_, private) = pair_handles(&ok(o, &[b"generate", g])[0]);
    let peer = super::tests::handle_of(ec_import(o, "raw", "ECDH", "[]", &good[1].1).unwrap().as_bytes());
    let p = format!(r#"{{"alg":{{"name":"ECDH","public":{peer}}},"key":{private},"length":256}}"#);
    assert_eq!(ok(o, &[b"deriveBits", p.as_bytes()])[0].len(), 32);
    release_world(o);
}

/// P2: a private scalar of 0, n, n+1 or more is refused; 1 and n-1 are taken.
#[test]
fn ec_private_scalars_out_of_range_are_refused() {
    let o = owner();
    let n = hex(P256_N);
    let pkcs8 = |d: &[u8]| {
        let ec = der::sequence(&[&der::integer(&[1]), &der::tlv(der::TAG_OCTET_STRING, d)]);
        let alg = der::sequence(&[&der::tlv(der::TAG_OID, der::OID_EC_PUBLIC_KEY), &der::tlv(der::TAG_OID, der::OID_P256)]);
        der::sequence(&[&der::integer(&[0]), &alg, &der::tlv(der::TAG_OCTET_STRING, &ec)]).to_vec()
    };
    let one = {
        let mut v = vec![0u8; 32];
        v[31] = 1;
        v
    };
    let n_minus_1 = {
        let mut v = n.clone();
        v[31] -= 1;
        v
    };
    for (label, d, accepted) in [("0", vec![0u8; 32], false), ("n", n.clone(), false), ("n+1", add1(&n), false), ("ff..ff", vec![0xff; 32], false), ("1", one, true), ("n-1", n_minus_1, true)] {
        let r = ec_import(o, "pkcs8", "ECDSA", r#"["sign"]"#, &pkcs8(&d));
        assert_eq!(r.is_ok(), accepted, "d = {label}: {r:?}");
        if !accepted {
            assert_eq!(r.err(), Some("DataError"), "d = {label}");
        }
    }
    release_world(o);
}

/// F3: an RSA public key with e = 1, an even e or an even n is refused (with e = 1, anyone forges a signature).
#[test]
fn degenerate_rsa_public_keys_are_refused() {
    let o = owner();
    let g = br#"{"alg":{"name":"RSASSA-PKCS1-v1_5","hash":"SHA-256","modulusLength":1024},"extractable":true,"usages":["sign","verify"]}"#;
    let (public, _) = pair_handles(&ok(o, &[b"generate", g, &[1, 0, 1]])[0]);
    let spki = ok(o, &[b"export", format!(r#"{{"format":"spki","key":{public}}}"#).as_bytes()]).remove(0);
    let rsa = Rsa::from_spki(&spki).unwrap();
    let params = import_params("spki", r#"{"name":"RSASSA-PKCS1-v1_5","hash":"SHA-256"}"#, true, r#"["verify"]"#);
    for (label, n, e) in [("e = 1", rsa.n.clone(), vec![1]), ("e = 2", rsa.n.clone(), vec![2]), ("e even", rsa.n.clone(), vec![1, 0, 0]), ("n even", {
        let mut n = rsa.n.clone();
        *n.last_mut().unwrap() &= 0xfe;
        n
    }, rsa.e.clone())] {
        let key = Rsa::public(n, e).spki();
        assert_eq!(err(o, &[b"import", params.as_bytes(), &key]), "DataError", "{label}");
    }
    assert!(call(o, &[b"import", params.as_bytes(), &spki]).is_ok());
    release_world(o);
}

/// M3: the native side's limits: an HMAC key's length, an import's size, PBKDF2's work, a world's store; an
/// allocation a page sizes fails as an error, not an abort.
#[test]
fn the_native_side_has_limits() {
    let o = owner();
    let hmac = |length: u64| format!(r#"{{"alg":{{"name":"HMAC","hash":"SHA-256","length":{length}}},"extractable":false,"usages":["sign"]}}"#);
    assert_eq!(err(o, &[b"generate", hmac(4294967295).as_bytes()]), "OperationError");
    assert_eq!(err(o, &[b"generate", hmac(524289).as_bytes()]), "OperationError");
    assert!(call(o, &[b"generate", hmac(524288).as_bytes()]).is_ok());
    let raw = import_params("raw", r#"{"name":"HMAC","hash":"SHA-256"}"#, false, r#"["sign"]"#);
    assert_eq!(err(o, &[b"import", raw.as_bytes(), &vec![1u8; MAX_KEY_BYTES + 1]]), "DataError");
    assert_eq!(err(o, &[b"import", raw.as_bytes(), &vec![1u8; MAX_IMPORT_BYTES + 1]]), "DataError");
    let derive = |name: &str| import_params("raw", &format!(r#"{{"name":"{name}"}}"#), false, r#"["deriveBits"]"#);
    assert_eq!(err(o, &[b"import", derive("PBKDF2").as_bytes(), &vec![1u8; MAX_KEY_BYTES + 1]]), "DataError");
    // PBKDF2: iterations times blocks above 10^8 refused before any work (2^32-1 iterations would take hours).
    let h = super::tests::handle_of(&ok(o, &[b"import", derive("PBKDF2").as_bytes(), b"pw"])[0]);
    let p = |iterations: u64, bits: u32| format!(r#"{{"alg":{{"name":"PBKDF2","hash":"SHA-512","iterations":{iterations}}},"key":{h},"length":{bits}}}"#);
    let t = std::time::Instant::now();
    assert_eq!(err(o, &[b"deriveBits", p(4294967295, 512).as_bytes(), b"salt"]), "OperationError");
    assert_eq!(err(o, &[b"deriveBits", p(50_000_001, 1024).as_bytes(), b"salt"]), "OperationError");
    assert!(t.elapsed() < std::time::Duration::from_millis(100));
    // A world's store: 16 MiB of key material at most (here, 64 KiB HMAC keys: 256 fit, the next one does not).
    let w = owner();
    let mut stored = 0;
    loop {
        match call(w, &[b"generate", hmac(524288).as_bytes()]) {
            Ok(_) => stored += 1,
            Err((name, _)) => {
                assert_eq!(name, "OperationError");
                break;
            }
        }
        assert!(stored <= 256);
    }
    assert_eq!(stored, 256);
    release_world(w);
    assert!(call(w, &[b"generate", hmac(524288).as_bytes()]).is_ok());
    release_world(w);
    // An allocation a page sizes: an error when it cannot be had.
    assert!(Secret::try_zeroed(usize::MAX / 2).is_err());
    release_world(o);
}

/// M3: RSA generation and PBKDF2 run as jobs, off the JS thread: a page's event loop goes on meanwhile, and the jobs
/// of a world are capped and dropped with it.
#[test]
fn long_operations_run_as_jobs_off_the_js_thread() {
    let o = owner();
    let g = br#"{"alg":{"name":"RSA-PSS","hash":"SHA-256","modulusLength":2048},"extractable":false,"usages":["sign"]}"#;
    let t = std::time::Instant::now();
    let id = String::from_utf8(ok(o, &[b"start", b"generate", g, &[1, 0, 1]]).remove(0)).unwrap();
    assert!(t.elapsed() < std::time::Duration::from_millis(50), "the start waited for the work");
    let mut polls = 0;
    let desc = loop {
        let out = ok(o, &[b"poll", id.as_bytes()]);
        if let Some(d) = out.first() {
            break d.clone();
        }
        polls += 1;
        assert!(polls < 100_000);
    };
    assert!(String::from_utf8_lossy(&desc).contains("\"privateKey\""));
    // A job's id is another world's to no one.
    assert_eq!(err(owner(), &[b"poll", id.as_bytes()]), "TypeError");
    // Four at once at most.
    let ids: Vec<String> = (0..4).map(|_| String::from_utf8(ok(o, &[b"start", b"generate", g, &[1, 0, 1]]).remove(0)).unwrap()).collect();
    assert_eq!(err(o, &[b"start", b"generate", g, &[1, 0, 1]]), "OperationError");
    release_world(o);
    for id in &ids {
        assert_eq!(err(o, &[b"poll", id.as_bytes()]), "TypeError");
    }
    // In a page: its timers run while a 4096-bit key is being made (budget of 200 ms, the key takes longer).
    let w = World::at("https://example.com/", "");
    unsafe { crate::lfjs_set_budget(w.js, 200) };
    let r = w.run(
        "let ticks = 0; const tick = () => { ticks++; if (ticks < 1e9) setTimeout(tick, 1); }; setTimeout(tick, 1);
         const k = await crypto.subtle.generateKey({ name: 'RSASSA-PKCS1-v1_5', modulusLength: 4096, publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, false, ['sign', 'verify']);
         const km = await crypto.subtle.importKey('raw', new Uint8Array(8), 'PBKDF2', false, ['deriveBits']);
         const bits = await crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: new Uint8Array(8), iterations: 300000 }, km, 256);
         return [k.privateKey.type, bits.byteLength, ticks > 2];",
    );
    assert_eq!(r, r#"["private",32,true]"#);
}

/// M2 (P6, P12, P13): a page that pollutes prototypes reads no handle, swaps none, forges no key, releases none it
/// does not hold, and does not stop its keys being released; getRandomValues and randomUUID stay the system's.
#[test]
fn a_polluting_page_neither_reads_nor_forges_handles() {
    let w = World::at("https://example.com/", "");
    let r = w.run(
        "const s = crypto.subtle; const iv = new Uint8Array(12); const data = new Uint8Array(16);
         const A = await s.generateKey({ name: 'AES-GCM', length: 128 }, false, ['encrypt']);
         const B = await s.generateKey({ name: 'AES-GCM', length: 128 }, true, ['encrypt']);
         const hex = (b) => Array.from(new Uint8Array(b), (x) => x.toString(16).padStart(2, '0')).join('');
         const cA = hex(await s.encrypt({ name: 'AES-GCM', iv }, A, data));
         const cB = hex(await s.encrypt({ name: 'AES-GCM', iv }, B, data));
         const out = {};
         // 1. toJSON sees nothing (the JSON is written by the surface, of records without a prototype).
         let seen = []; Object.prototype.toJSON = function () { seen.push(Object.keys(this).join('+')); return this; };
         Object.defineProperty(Object.prototype, 'key', { set(v) { seen.push('set key ' + v); }, configurable: true });
         Object.defineProperty(Object.prototype, 'store', { set(v) { seen.push('set store ' + v); }, configurable: true });
         await s.encrypt({ name: 'AES-GCM', iv }, A, data);
         out.toJSONSaw = seen.length;
         // 2. Nor can it swap the key a call is made with.
         Object.prototype.toJSON = function () { return Object.assign({}, this, { key: 'ffffffffffffffff' }); };
         out.encryptsWithB = hex(await s.encrypt({ name: 'AES-GCM', iv }, B, data)) === cB;
         delete Object.prototype.toJSON; delete Object.prototype.key; delete Object.prototype.store;
         // 3. A key description from the page (getters on Object.prototype) is not taken.
         const lie = { h: '0000000000000001', type: 'secret', extractable: true, algorithm: { name: 'AES-GCM', length: 128 }, usages: ['encrypt', 'decrypt'] };
         for (const k of ['publicKey', 'privateKey', 'h', 'type', 'extractable', 'algorithm', 'usages'])
           Object.defineProperty(Object.prototype, k, { get() { return lie[k]; }, configurable: true });
         const made = await s.generateKey({ name: 'AES-GCM', length: 128 }, true, ['encrypt']);
         for (const k of ['publicKey', 'privateKey', 'h', 'type', 'extractable', 'algorithm', 'usages']) delete Object.prototype[k];
         out.madeIsAKey = made instanceof CryptoKey;
         out.madeUsages = made.usages.join('+');
         // 4. An accessor on Array.prototype[0] does not swallow the native output nor give its own.
         const fake = JSON.stringify(lie);
         Object.defineProperty(Array.prototype, '0', { set(v) {}, get() { return fake; }, configurable: true });
         let k2; try { k2 = await s.generateKey({ name: 'AES-GCM', length: 128 }, true, ['encrypt']); } finally { delete Array.prototype[0]; }
         out.arrayAccessor = [k2 instanceof CryptoKey, k2.usages.join('+'), k2.extractable].join();
         // 5. FinalizationRegistry.prototype.register replaced: keys are still released (taken at start-up).
         FinalizationRegistry.prototype.register = function () {};
         globalThis.K = A;
         out.Astill = hex(await s.encrypt({ name: 'AES-GCM', iv }, A, data)) === cA;
         // 6. getRandomValues and randomUUID with String, Math.min, %TypedArray%.prototype.length replaced.
         const g = crypto.getRandomValues.bind(crypto), u = crypto.randomUUID.bind(crypto);
         const S = String, M = Math.min;
         globalThis.String = () => '0'; Math.min = () => 0;
         Object.defineProperty(Object.getPrototypeOf(Uint8Array.prototype), 'length', { get: () => 0, configurable: true });
         const a = g(new Uint8Array(32)); const id = u();
         globalThis.String = S; Math.min = M; delete Object.getPrototypeOf(Uint8Array.prototype).length;
         let nonzero = false; for (let i = 0; i < 32; i++) if (a[i]) nonzero = true;
         out.random = nonzero; out.uuid = id.length;
         return out;",
    );
    assert_eq!(r, r#"{"toJSONSaw":0,"encryptsWithB":true,"madeIsAKey":true,"madeUsages":"encrypt","arrayAccessor":"true,encrypt,true","Astill":true,"random":true,"uuid":36}"#);
    // 5 (cont.): with register replaced, keys the page drops are still released.
    #[cfg(not(any(feature = "v8", feature = "bellard")))]
    {
        w.run("await new Promise((r) => setTimeout(r, 1));");
        let before = stored_keys(w.owner());
        w.run("for (let i = 0; i < 50; i++) await crypto.subtle.generateKey({ name: 'AES-GCM', length: 128 }, false, ['encrypt']); await new Promise((r) => setTimeout(r, 5));");
        assert_eq!(stored_keys(w.owner()), before, "dropped keys were kept");
    }
}

/// M1 (P7): a page cannot make its context secure: not by calling __lily_load with secureContext, not by assigning
/// isSecureContext (and an iframe then made is not secure either), and blob:null at the top is not secure.
#[test]
fn a_page_cannot_grant_itself_a_secure_context() {
    let probe = "[typeof crypto.subtle, isSecureContext].join()";
    let w = World::at("http://example.com/", "");
    assert_eq!(w.eval(probe), "undefined,false");
    w.eval("__lily_load(JSON.stringify({ href: 'https://example.com/', secureContext: true }));");
    assert_eq!(w.eval(probe), "undefined,false");
    let w = World::at("http://example.com/", r#","frameScripts":true"#);
    let r = w.run(
        "isSecureContext = true; Object.defineProperty(window, 'isSecureContext', { value: true, configurable: true });
         Object.prototype.toJSON = function () { return Object.assign({}, this, { secureContext: true }); };
         const f = document.createElement('iframe'); f.srcdoc = '<p>y'; document.body.appendChild(f);
         await new Promise((r) => setTimeout(r, 10)); delete Object.prototype.toJSON;
         const c = f.contentWindow; return [c.isSecureContext, typeof c.crypto.subtle].join();",
    );
    assert_eq!(r, r#""false,undefined""#);
    for (href, expected) in [("blob:null/0d4f", "undefined,false"), ("blob:http://example.com/0d4f", "undefined,false"), ("blob:https://example.com/0d4f", "object,true"), ("data:text/html,x", "object,true")] {
        assert_eq!(World::at(href, "").eval(probe), expected, "{href}");
    }
    // A secure page's own blob: iframe is secure; the decision is the parent's.
    let w = World::at("https://example.com/", r#","frameScripts":true"#);
    let r = w.run(
        "const f = document.createElement('iframe'); f.src = URL.createObjectURL(new Blob(['<p>x'], { type: 'text/html' })); document.body.appendChild(f);
         await new Promise((r) => setTimeout(r, 10)); const c = f.contentWindow; return [c.isSecureContext, typeof c.crypto.subtle].join();",
    );
    assert_eq!(r, r#""true,object""#);
}

/// F1: a Secret wipes its whole allocation, a truncation its cut bytes.
#[test]
fn a_secret_wipes_its_capacity_and_what_a_truncation_cuts() {
    let before = WIPED_BYTES.with(|c| c.get());
    let mut s = Secret(Vec::with_capacity(64));
    s.0.extend_from_slice(&[0x5a; 48]);
    s.truncate(16);
    assert_eq!(WIPED_BYTES.with(|c| c.get()) - before, 32);
    // The cut bytes, still in the allocation, are zeros.
    let spare = s.0.spare_capacity_mut();
    assert!(spare[..32].iter().all(|b| unsafe { b.assume_init() } == 0));
    drop(s);
    // A DER writer's buffer is a Secret.
    let d = der::integer(&[0x80; 8]);
    let wiped = WIPED_BYTES.with(|c| c.get());
    drop(d);
    assert!(WIPED_BYTES.with(|c| c.get()) - wiped >= 10);
    // A JWK whose parse fails after a secret member: what was read is wiped (dropped as the error goes up).
    let wiped = WIPED_BYTES.with(|c| c.get());
    assert!(json::parse(br#"{"kty":"oct","k":"U0VDUkVUU0VDUkVUU0VDUkVU","x":}"#).is_err());
    assert!(WIPED_BYTES.with(|c| c.get()) - wiped >= 24);
}

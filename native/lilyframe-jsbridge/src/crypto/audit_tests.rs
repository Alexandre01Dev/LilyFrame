//! The audit of 2026-11-25 (`audit-webcrypto-2026-11-25.md`), its probes as tests: invalid EC points and scalars (P1,
//! P2: they run on a Mac too once apple.rs is on), degenerate RSA keys (F3), a page that forges or swaps handles
//! through prototype pollution (M2: P6, P12, P13), a secure context a page tries to grant itself (M1: P7), the native
//! side's limits and jobs (M3: P5, P8), wiping (F1), the JSON reader (F4). Then the counter-check of 596fd04: an
//! iframe's realm reached before its first load (R7), a page that lowers itself (R14), mixed RSA keys (R3, P4),
//! degenerate ECDSA signatures (P3), hostile DER (P9), AES-CTR's counter against Node (P11), the process's jobs.

use super::tests::{World, aes, err, hex, import_params, ok, owner, pair_handles, to_hex};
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
        if accepted && cfg!(target_os = "macos") {
            // (Security.framework does not compute the public point this one lacks: refused, not as out of range.)
            assert_eq!(r.err(), Some("NotSupportedError"), "d = {label}");
            continue;
        }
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
    // PBKDF2: iterations times blocks above 10^8 refused before any work (2^32-1 iterations would take hours), and an
    // output above 64 KiB (2^32-8 bits would be 512 MiB). Asked on a thread of its own, waited for 5 s at most: were
    // a cap gone, the test fails then instead of running for hours.
    let h = super::tests::handle_of(&ok(o, &[b"import", derive("PBKDF2").as_bytes(), b"pw"])[0]);
    let p = move |iterations: u64, bits: u64| format!(r#"{{"alg":{{"name":"PBKDF2","hash":"SHA-512","iterations":{iterations}}},"key":{h},"length":{bits}}}"#);
    let (tx, rx) = std::sync::mpsc::channel();
    let asked = p.clone();
    std::thread::spawn(move || {
        let t = std::time::Instant::now();
        let refused: Vec<&str> = [(4294967295, 512), (50_000_001, 1024), (1, 4294967288), (1, 65536 * 8 + 8)]
            .iter()
            .map(|&(iterations, bits)| match call(o, &[b"deriveBits", asked(iterations, bits).as_bytes(), b"salt"]) {
                Ok(_) => "derived",
                Err((name, _)) => name,
            })
            .collect();
        let _ = tx.send((refused, t.elapsed()));
    });
    let (refused, took) = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("PBKDF2 past its caps was not refused at once (still running)");
    assert_eq!(refused, ["OperationError"; 4]);
    assert!(took < std::time::Duration::from_millis(100), "{took:?}");
    // 64 KiB itself is derived.
    assert_eq!(ok(o, &[b"deriveBits", p(1, 65536 * 8).as_bytes(), b"salt"])[0].len(), 65536);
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
    // In a page: generateKey (RSA, 4096 bits: a second or more) and deriveBits (PBKDF2, 4·10^6 iterations: as long)
    // return at once, each its work a job of the page's world: were either done in the call, on the JS thread, no job
    // would be there (what is checked, whatever the machine's speed), and the call would take the work's time or be
    // stopped by the JS thread's budget (1 s: room for a machine loaded by the other tests). The page's timers run
    // meanwhile.
    let w = World::at("https://example.com/", "");
    unsafe { crate::lfjs_set_budget(w.js, 1000) };
    w.run("globalThis.km = await crypto.subtle.importKey('raw', new Uint8Array(8), 'PBKDF2', false, ['deriveBits']);");
    let t = std::time::Instant::now();
    w.eval(
        "globalThis.ticks = 0; const tick = () => { ticks++; if (ticks < 1e9) setTimeout(tick, 1); }; setTimeout(tick, 1);
         globalThis.P = crypto.subtle.generateKey({ name: 'RSASSA-PKCS1-v1_5', modulusLength: 4096, publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, false, ['sign', 'verify']);
         globalThis.Q = crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: new Uint8Array(8), iterations: 4000000 }, km, 256); 0",
    );
    let calls = t.elapsed();
    assert_eq!(world_jobs(w.owner()), 2, "generateKey (RSA) or deriveBits (PBKDF2) did its work in the call, on the JS thread");
    assert!(calls < std::time::Duration::from_millis(1000), "the calls took {calls:?}");
    let r = w.run("const k = await P; const bits = await Q; return [k.privateKey.type, bits.byteLength, ticks > 2];");
    assert_eq!(r, r#"["private",32,true]"#);
    assert_eq!(world_jobs(w.owner()), 0);
}

/// A job's thread outlives its world (it cannot be stopped): it is counted until it ends, and the process runs
/// MAX_PROCESS_JOBS at most, whichever worlds started them, so a host that makes worlds again and again cannot pile up
/// threads. Run in a process of its own (the count is the process's, and other tests start jobs).
#[test]
fn the_process_runs_a_bounded_number_of_jobs_even_after_their_worlds() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "crypto::audit_tests::process_job_cap_in_a_process_of_its_own", "--ignored", "--test-threads=1", "--nocapture"])
        .env("LFCRYPTO_JOB_CAP_CHILD", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains("1 passed"), "{text}{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
#[ignore = "run by the_process_runs_a_bounded_number_of_jobs_even_after_their_worlds, in a process of its own"]
fn process_job_cap_in_a_process_of_its_own() {
    if std::env::var_os("LFCRYPTO_JOB_CAP_CHILD").is_none() {
        return;
    }
    let g = br#"{"alg":{"name":"RSA-PSS","hash":"SHA-256","modulusLength":2048},"extractable":false,"usages":["sign"]}"#;
    let start = |o: usize| call(o, &[b"start", b"generate", g, &[1, 0, 1]]).map(|_| ()).map_err(|(name, _)| name);
    let worlds: Vec<usize> = (0..=MAX_PROCESS_JOBS / MAX_WORLD_JOBS).map(|_| owner()).collect();
    for &o in &worlds[..MAX_PROCESS_JOBS / MAX_WORLD_JOBS] {
        for _ in 0..MAX_WORLD_JOBS {
            assert_eq!(start(o), Ok(()));
        }
    }
    let last = worlds[worlds.len() - 1];
    assert_eq!(start(last), Err("OperationError"), "a fresh world past the process's cap");
    for &o in &worlds[..worlds.len() - 1] {
        release_world(o);
        assert_eq!(world_jobs(o), 0);
    }
    assert_eq!(start(last), Err("OperationError"), "their worlds gone, the jobs still run and count");
    let t = std::time::Instant::now();
    while RUNNING_JOBS.load(Ordering::SeqCst) > 0 {
        assert!(t.elapsed() < std::time::Duration::from_secs(120), "the jobs never ended");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(start(last), Ok(()), "once they ended");
    release_world(last);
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

/// M1 (P7): a page cannot make its context secure: it cannot call __lily_load at all (the host's entry points are no
/// page's: lily/trust-capabilities), a later load of the host's own with secureContext does not raise it, nor does
/// assigning isSecureContext (and an iframe then made is not secure either), and blob:null at the top is not secure.
#[test]
fn a_page_cannot_grant_itself_a_secure_context() {
    let probe = "[typeof crypto.subtle, isSecureContext].join()";
    let w = World::at("http://example.com/", "");
    assert_eq!(w.eval(probe), "undefined,false");
    assert_eq!(w.eval("[typeof __lily_load, typeof globalThis.__lily_load].join()"), "undefined,undefined");
    w.call("__lily_load", r#"{"href":"https://example.com/","secureContext":true}"#);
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

// ---- The counter-check of 596fd04 (2026-11-25): its probes as tests ----

/// R7: a page that reaches an iframe's realm before its first load (Map.prototype.set and Set.prototype.add replaced,
/// a toJSON on Object.prototype asked while the message is written, frameScripts turned on by its own __lily_load)
/// gets no working crypto.subtle: the realm is never secure until its parent decided it, at its making.
#[test]
fn a_page_gets_no_subtle_from_an_iframe_realm_before_its_first_load() {
    let try_subtle = "let t = 'none'; if (S && typeof S.digest === 'function') { try { await S.digest('SHA-256', new Uint8Array(0)); t = 'digested'; } catch (e) { t = e.name; } }";
    let map_set = "const set = Map.prototype.set; Map.prototype.set = function (k, v) { if (!S && v && typeof v === 'object' && v.realm) { try { S = v.realm.crypto.subtle; } catch {} } return set.call(this, k, v); };
         const add = Set.prototype.add; Set.prototype.add = function (v) { if (!S && v && v.crypto) { try { S = v.crypto.subtle; } catch {} } return add.call(this, v); };";
    let to_json = "Object.prototype.toJSON = function () { if (!S) { try { S = document.querySelector('iframe').contentWindow.crypto.subtle; } catch {} } return this; };";
    for (label, setup) in [("Map.prototype.set", map_set), ("toJSON", to_json)] {
        let w = World::at("http://example.com/", r#","frameScripts":true"#);
        let r = w.run(&format!(
            "let S = null; {setup}
             const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.appendChild(f);
             await new Promise((r) => setTimeout(r, 10));
             {try_subtle}
             return [t, f.contentWindow.isSecureContext, typeof f.contentWindow.crypto.subtle, typeof crypto.subtle].join();"
        ));
        assert_eq!(r, r#""none,false,undefined,undefined""#, "{label}");
    }
    // frameScripts asked by a later __lily_load (the host's own: a page can make none): ignored (the host's first load
    // said no), so no realm at all.
    let w = World::at("http://example.com/", "");
    w.call("__lily_load", r#"{"href":"http://example.com/","frameScripts":true,"html":"<body></body>"}"#);
    w.call("__lily_run", "");
    let r = w.run(&format!(
        "let S = null; {map_set}
         const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.appendChild(f);
         await new Promise((r) => setTimeout(r, 10));
         {try_subtle}
         return [t, f.contentWindow.crypto === crypto, typeof f.contentWindow.crypto.subtle].join();"
    ));
    assert_eq!(r, r#""none,true,undefined""#);
    // A secure parent's iframe is secure (made so by its parent, at its making).
    let w = World::at("https://example.com/", r#","frameScripts":true"#);
    let r = w.run(
        "const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.appendChild(f); await new Promise((r) => setTimeout(r, 10));
         const c = f.contentWindow; return [c.isSecureContext, new Uint8Array(await c.crypto.subtle.digest('SHA-256', new Uint8Array(0)))[0]].join();",
    );
    assert_eq!(r, r#""true,227""#);
}

/// R14: a secure page lowered (a later __lily_load to http:, the host's: a page can make none) keeps no working subtle:
/// neither the one it took before, nor a randomUUID taken before, nor its worker's (taken before too, in a realm of its
/// own); and a later load cannot raise it again.
#[test]
fn a_page_that_lowers_itself_keeps_no_working_subtle() {
    let w = World::at("https://example.com/", "");
    let first = w.run(
        r#"const S = crypto.subtle; const u = crypto.randomUUID.bind(crypto);
         const code = `const S = crypto.subtle;
           onmessage = async () => { let r; try { await S.digest('SHA-256', new Uint8Array(0)); r = 'digested'; } catch (e) { r = e.name; }
             postMessage([r, isSecureContext, typeof crypto.subtle].join('+')); };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         const ask = () => new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage(1); });
         globalThis.taken = { S, u, ask };
         return await ask();"#,
    );
    assert_eq!(first, r#""digested+true+object""#);
    w.call("__lily_load", r#"{"href":"http://example.com/"}"#);
    let r = w.run(
        r#"const { S, u, ask } = globalThis.taken; const out = [];
         try { await S.generateKey({ name: 'AES-GCM', length: 128 }, false, ['encrypt']); out.push('generated'); } catch (e) { out.push(e.name); }
         try { u(); out.push('uuid'); } catch (e) { out.push(e.name); }
         out.push(await ask());
         out.push(typeof crypto.subtle, isSecureContext, crypto.getRandomValues(new Uint8Array(4)).length);
         return out.join();"#,
    );
    assert_eq!(r, r#""SecurityError,SecurityError,SecurityError+false+undefined,undefined,false,4""#);
    w.call("__lily_load", r#"{"href":"https://example.com/","secureContext":true}"#);
    assert_eq!(w.eval("[typeof crypto.subtle, isSecureContext].join()"), "undefined,false");
}

/// The same of a page that posts to its worker as it is lowered, whose worker has just looked whether it was and takes its messages
/// next: what the page posted after is heard in a context that is no longer secure.
#[test]
fn a_page_lowered_as_its_worker_takes_its_messages_keeps_no_working_subtle() {
    let w = World::at("https://example.com/", "");
    let first = w.run(
        r#"const code = `const S = crypto.subtle;
             onmessage = async (m) => { let r; try { await S.digest('SHA-256', new Uint8Array(0)); r = 'digested'; } catch (e) { r = e.name; }
               postMessage([m.data, r, isSecureContext, typeof crypto.subtle].join('+')); };`;
           const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })), { name: 'lowered late' });
           globalThis.heard = []; globalThis.its = worker;
           return await new Promise((resolve) => { worker.onmessage = (e) => { heard.push(e.data); resolve(e.data); }; worker.postMessage('first'); });"#,
    );
    assert_eq!(first, r#""first+digested+true+object""#);
    // (It is woken, looks, and waits before it takes this one: meanwhile its page is lowered, and posts another.)
    w.eval("its.postMessage('wakes'); 0");
    std::thread::sleep(std::time::Duration::from_millis(40));
    w.call("__lily_load", r#"{"href":"http://example.com/"}"#);
    w.eval("its.postMessage('after'); 0");
    let after = w.run("for (let i = 0; i < 400 && heard.length < 3; i++) await new Promise((r) => setTimeout(r, 10)); return heard.find((h) => h.startsWith('after'));");
    assert_eq!(after, r#""after+SecurityError+false+undefined""#);
}

/// R3, P4: an RSA private key mixed from two (n and d of one, primes and CRT of the other; n of one, the rest of the
/// other; the CRT of the other) is refused; a changed d alone is taken (documented in cng.rs: the system signs by the
/// CRT, and two d are valid, modulo φ(n) and modulo λ(n)).
#[test]
fn mixed_rsa_private_keys_are_refused() {
    let o = owner();
    let g = br#"{"alg":{"name":"RSA-PSS","hash":"SHA-256","modulusLength":1024},"extractable":true,"usages":["sign","verify"]}"#;
    let jwk_of = |h: &str| json::parse(&ok(o, &[b"export", format!(r#"{{"format":"jwk","key":{h}}}"#).as_bytes()])[0]).unwrap();
    let (_, a) = pair_handles(&ok(o, &[b"generate", g, &[1, 0, 1]])[0]);
    let (_, b) = pair_handles(&ok(o, &[b"generate", g, &[1, 0, 1]])[0]);
    let (ja, jb) = (jwk_of(&a), jwk_of(&b));
    let names = ["n", "d", "p", "q", "dp", "dq", "qi"];
    let jwk = |from: [&json::Value; 7]| {
        let members: Vec<String> = names.iter().zip(from).map(|(k, j)| format!(r#""{k}":"{}""#, j.get(k).and_then(json::Value::as_str).unwrap())).collect();
        format!(r#"{{"kty":"RSA","e":"AQAB",{}}}"#, members.join(","))
    };
    let p = import_params("jwk", r#"{"name":"RSA-PSS","hash":"SHA-256"}"#, true, r#"["sign"]"#);
    let (x, y) = (&ja, &jb);
    assert!(call(o, &[b"import", p.as_bytes(), jwk([x; 7]).as_bytes()]).is_ok());
    for (label, from) in [("n, d of A; the primes and CRT of B", [x, x, y, y, y, y, y]), ("n of A; the rest of B", [x, y, y, y, y, y, y]), ("the CRT of B", [x, x, x, x, y, y, y]), ("qi of B", [x, x, x, x, x, x, y])] {
        assert_eq!(err(o, &[b"import", p.as_bytes(), jwk(from).as_bytes()]), "DataError", "{label}");
    }
    let d = ja.get("d").and_then(json::Value::as_str).unwrap().to_string();
    let mut changed = base64url_decode(&d).unwrap();
    changed[5] ^= 0x40;
    let text = jwk([x; 7]).replace(&d, &base64url_encode(&changed));
    assert!(call(o, &[b"import", p.as_bytes(), text.as_bytes()]).is_ok(), "a changed d alone (documented)");
    release_world(o);
}

/// P3: degenerate ECDSA signatures (r = s = 0, n, 1, ff..ff) verify false.
#[test]
fn degenerate_ecdsa_signatures_verify_false() {
    let o = owner();
    let g = br#"{"alg":{"name":"ECDSA","namedCurve":"P-256"},"extractable":true,"usages":["sign","verify"]}"#;
    let (public, _) = pair_handles(&ok(o, &[b"generate", g])[0]);
    let n = hex(P256_N);
    let mut one = vec![0u8; 64];
    (one[31], one[63]) = (1, 1);
    let p = format!(r#"{{"alg":{{"name":"ECDSA","hash":"SHA-256"}},"key":{public}}}"#);
    for (label, sig) in [("r = s = 0", vec![0u8; 64]), ("r = s = n", [n.clone(), n].concat()), ("r = s = 1", one), ("r = s = ff..ff", vec![0xff; 64])] {
        assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"msg", &sig])[0], [0], "{label}");
    }
    release_world(o);
}

/// P9: hostile DER and JSON refused at once: a length of 0xffffffff in four bytes, the indefinite length, 300 KiB of
/// nested sequences, a \u escape without its four hex digits.
#[test]
fn hostile_der_and_json_are_refused_at_once() {
    let o = owner();
    let t = std::time::Instant::now();
    for (format, usages) in [("spki", r#"["verify"]"#), ("pkcs8", r#"["sign"]"#)] {
        let p = import_params(format, r#"{"name":"RSA-PSS","hash":"SHA-256"}"#, true, usages);
        for (label, data) in [("a length of ffffffff", vec![0x30, 0x84, 0xff, 0xff, 0xff, 0xff, 0]), ("the indefinite length", vec![0x30, 0x80, 0, 0]), ("300 KiB", vec![0x30; 300 * 1024])] {
            assert_eq!(err(o, &[b"import", p.as_bytes(), &data]), "DataError", "{format}: {label}");
        }
    }
    let p = import_params("jwk", r#"{"name":"AES-GCM"}"#, true, r#"["encrypt"]"#);
    assert_eq!(err(o, &[b"import", p.as_bytes(), br#"{"kty":"oct","k":"AAAAAAAAAAAAAAAAAAAAAA","alg":"A128G\u+0043M"}"#]), "DataError");
    assert!(t.elapsed() < std::time::Duration::from_millis(200), "{:?}", t.elapsed());
    release_world(o);
}

/// P11: AES-CTR's counter wraps as Node 22's does (its outputs, taken from Node for this key, these counters and
/// lengths: the counter's low `length` bits wrap, the rest stays; past 2^length blocks, an OperationError).
#[test]
fn aes_ctr_counter_wraps_as_node_does() {
    let o = owner();
    let h = aes(o, "AES-CTR", &[0x11; 16], r#"["encrypt"]"#);
    for (length, counter, n, node) in [
        (8u32, "000102030405060708090a0b0c0d0efe", 64usize, "214ea4296d718423630d6186533f1acfb85db58d4d3345504d6eb77429979f03f5bfeab77c688f6c41a5ad6d28ecacc8ded54fa22f51adfc46d0dea4a1e6702c"),
        (1, "ffffffffffffffffffffffffffffffff", 32, "88280b2cd6d2936d957a7795401f7445f9eebd16d52ebc2b8e4bf3ad9824fbe0"),
        (1, "ffffffffffffffffffffffffffffffff", 33, "OperationError"),
        (128, "ffffffffffffffffffffffffffffffff", 48, "88280b2cd6d2936d957a7795401f7445e0d541314e00102d6dfca8bc007b6c8a93c25119975f5efca9f4fb08462e7ec5"),
        (64, "0000000000000000ffffffffffffffff", 32, "2b49a070b546a2bf8fcf4129a1989366e0d541314e00102d6dfca8bc007b6c8a"),
    ] {
        let p = format!(r#"{{"alg":{{"name":"AES-CTR","length":{length}}},"key":{h}}}"#);
        let ours = match call(o, &[b"encrypt", p.as_bytes(), &vec![0u8; n], &hex(counter)]) {
            Ok(out) => to_hex(&out[0]),
            Err((name, _)) => name.to_string(),
        };
        assert_eq!(ours, node, "length {length}, counter {counter}, {n} bytes");
    }
    release_world(o);
}

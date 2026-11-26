//! Web Crypto, tested from Rust alone: known vectors (FIPS 180, RFC 4231, RFC 6070, RFC 5869, SP 800-38A, GCM, RFC 5903,
//! RFC 6979), the security properties of the threat model (mod.rs), seeded fuzzing of every import format, and the
//! page's `crypto.subtle` run in a world (QuickJS or V8) and compared with Node's.

use super::*;

// ---- Helpers ----

pub(super) fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && *c != '\\').collect();
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

pub(super) fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// An owner of its own for each test (the store is per world).
pub(super) fn owner() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0x7000_0000);
    NEXT.fetch_add(16, Ordering::SeqCst)
}

pub(super) fn ok(owner: usize, args: &[&[u8]]) -> Vec<Vec<u8>> {
    match call(owner, args) {
        Ok(out) => out.iter().map(|s| s.to_vec()).collect(),
        Err((name, message)) => panic!("{:?} failed: {name}: {message}", String::from_utf8_lossy(args[0])),
    }
}

pub(super) fn err(owner: usize, args: &[&[u8]]) -> &'static str {
    match call(owner, args) {
        Ok(_) => panic!("{:?} {:?} succeeded", String::from_utf8_lossy(args[0]), String::from_utf8_lossy(args.get(1).copied().unwrap_or(b""))),
        Err((name, _)) => name,
    }
}

/// A key's handle from its description, as JSON (a quoted string: `{"key":{h}}` is then valid).
pub(super) fn handle_of(desc: &[u8]) -> String {
    let v = json::parse(desc).unwrap();
    match v.get("h") {
        Some(json::Value::String(h)) if h.len() == 16 => json::quote(h),
        _ => panic!("no handle in {}", String::from_utf8_lossy(desc)),
    }
}

pub(super) fn pair_handles(desc: &[u8]) -> (String, String) {
    let v = json::parse(desc).unwrap();
    let h = |k: &str| match v.get(k).and_then(|x| x.get("h")) {
        Some(json::Value::String(h)) if h.len() == 16 => json::quote(h),
        _ => panic!("no {k}"),
    };
    (h("publicKey"), h("privateKey"))
}

pub(super) fn import_params(format: &str, alg: &str, extractable: bool, usages: &str) -> String {
    format!(r#"{{"format":"{format}","alg":{alg},"extractable":{extractable},"usages":{usages}}}"#)
}

pub(super) fn import(owner: usize, format: &str, alg: &str, extractable: bool, usages: &str, data: &[u8]) -> String {
    handle_of(&ok(owner, &[b"import", import_params(format, alg, extractable, usages).as_bytes(), data])[0])
}

fn digest(name: &str, data: &[u8]) -> String {
    to_hex(&ok(owner(), &[b"digest", format!(r#"{{"hash":"{name}"}}"#).as_bytes(), data])[0])
}

fn hmac(hash: &str, key: &[u8], data: &[u8]) -> String {
    let o = owner();
    let h = import(o, "raw", &format!(r#"{{"name":"HMAC","hash":"{hash}"}}"#), false, r#"["sign","verify"]"#, key);
    to_hex(&ok(o, &[b"sign", format!(r#"{{"alg":{{"name":"HMAC"}},"key":{h}}}"#).as_bytes(), data])[0])
}

fn derive(alg: &str, name: &str, key: &[u8], salt: &[u8], info: &[u8], bits: u32) -> String {
    let o = owner();
    let h = import(o, "raw", &format!(r#"{{"name":"{name}"}}"#), false, r#"["deriveBits"]"#, key);
    let p = format!(r#"{{"alg":{alg},"key":{h},"length":{bits}}}"#);
    to_hex(&ok(o, &[b"deriveBits", p.as_bytes(), salt, info])[0])
}

pub(super) fn aes(o: usize, name: &str, key: &[u8], usages: &str) -> String {
    import(o, "raw", &format!(r#"{{"name":"{name}"}}"#), true, usages, key)
}

// ---- Known vectors ----

#[test]
fn sha_digests_are_fips_180s() {
    assert_eq!(digest("SHA-1", b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(digest("SHA-256", b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        digest("SHA-384", b"abc"),
        "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"
    );
    assert_eq!(
        digest("SHA-512", b"abc"),
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
    );
    assert_eq!(digest("SHA-256", b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    let million = vec![b'a'; 1_000_000];
    assert_eq!(digest("SHA-1", &million), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
    assert_eq!(err(owner(), &[b"digest", br#"{"hash":"MD5"}"#, b""]), "NotSupportedError");
}

#[test]
fn hmac_is_rfc_4231s() {
    let cases: [(Vec<u8>, Vec<u8>, &str, &str, &str); 6] = [
        (vec![0x0b; 20], b"Hi There".to_vec(),
         "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
         "afd03944d84895626b0825f4ab46907f15f9dadbe4101ec682aa034c7cebc59cfaea9ea9076ede7f4af152e8b2fa9cb6",
         "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854"),
        (b"Jefe".to_vec(), b"what do ya want for nothing?".to_vec(),
         "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
         "af45d2e376484031617f78d2b58a6b1b9c7ef464f5a01b47e42ec3736322445e8e2240ca5e69e2c78b3239ecfab21649",
         "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"),
        (vec![0xaa; 20], vec![0xdd; 50],
         "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
         "88062608d3e6ad8a0aa2ace014c8a86f0aa635d947ac9febe83ef4e55966144b2a5ab39dc13814b94e3ab6e101a34f27",
         "fa73b0089d56a284efb0f0756c890be9b1b5dbdd8ee81a3655f83e33b2279d39bf3e848279a722c806b485a47e67c807b946a337bee8942674278859e13292fb"),
        (hex("0102030405060708090a0b0c0d0e0f10111213141516171819"), vec![0xcd; 50],
         "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
         "3e8a69b7783c25851933ab6290af6ca77a9981480850009cc5577c6e1f573b4e6801dd23c4a7d679ccf8a386c674cffb",
         "b0ba465637458c6990e5a8c5f61d4af7e576d97ff94b872de76f8050361ee3dba91ca5c11aa25eb4d679275cc5788063a5f19741120c4f2de2adebeb10a298dd"),
        (vec![0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First".to_vec(),
         "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
         "4ece084485813e9088d2c63a041bc5b44f9ef1012a2b588f3cd11f05033ac4c60c2ef6ab4030fe8296248df163f44952",
         "80b24263c7c1a3ebb71493c1dd7be8b49b46d1f41b4aeec1121b013783f8f3526b56d037e05f2598bd0fd2215d6a1e5295e64f73f63f0aec8b915a985d786598"),
        (vec![0xaa; 131], b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.".to_vec(),
         "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
         "6617178e941f020d351e2f254e8fd32c602420feb0b8fb9adccebb82461e99c5a678cc31e799176d3860e6110c46523e",
         "e37b6a775dc87dbaa4dfa9f96e5e3ffddebd71f8867289865df5a32d20cdc944b6022cac3c4982b10d5eeb55c3e4de15134676fb6de0446065c97440fa8c6a58"),
    ];
    for (key, data, sha256, sha384, sha512) in &cases {
        assert_eq!(hmac("SHA-256", key, data), *sha256);
        assert_eq!(hmac("SHA-384", key, data), *sha384);
        assert_eq!(hmac("SHA-512", key, data), *sha512);
    }
    // Test case 5: the MAC truncated to 128 bits is the full MAC's start.
    assert!(hmac("SHA-256", &[0x0c; 20], b"Test With Truncation").starts_with("a3b6167473100ee06e0c796c2955552b"));
}

#[test]
fn pbkdf2_is_rfc_6070s() {
    let alg = |iterations: u32| format!(r#"{{"name":"PBKDF2","hash":"SHA-1","iterations":{iterations}}}"#);
    assert_eq!(derive(&alg(1), "PBKDF2", b"password", b"salt", b"", 160), "0c60c80f961f0e71f3a9b524af6012062fe037a6");
    assert_eq!(derive(&alg(2), "PBKDF2", b"password", b"salt", b"", 160), "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957");
    assert_eq!(derive(&alg(4096), "PBKDF2", b"password", b"salt", b"", 160), "4b007901b765489abead49d926f721d065a429c1");
    assert_eq!(
        derive(&alg(4096), "PBKDF2", b"passwordPASSWORDpassword", b"saltSALTsaltSALTsaltSALTsaltSALTsalt", b"", 200),
        "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038"
    );
    assert_eq!(derive(&alg(4096), "PBKDF2", b"pass\0word", b"sa\0lt", b"", 128), "56fa6aa75548099dcc37d7f03425e0c3");
    // An empty password and salt (HMAC's empty key), as Node gives it.
    assert_eq!(
        derive(r#"{"name":"PBKDF2","hash":"SHA-256","iterations":1}"#, "PBKDF2", b"", b"", b"", 256),
        "f7ce0b653d2d72a4108cf5abe912ffdd777616dbbb27a70e8204f3ae2d0f6fad"
    );
}

#[test]
fn hkdf_is_rfc_5869s() {
    let ikm = vec![0x0b; 22];
    let salt = hex("000102030405060708090a0b0c");
    let info = hex("f0f1f2f3f4f5f6f7f8f9");
    let sha256 = r#"{"name":"HKDF","hash":"SHA-256"}"#;
    let sha1 = r#"{"name":"HKDF","hash":"SHA-1"}"#;
    assert_eq!(
        derive(sha256, "HKDF", &ikm, &salt, &info, 42 * 8),
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
    );
    let ikm2: Vec<u8> = (0..0x50).collect();
    let salt2: Vec<u8> = (0x60..0xb0).collect();
    let info2: Vec<u8> = (0xb0..=0xff).collect();
    assert_eq!(
        derive(sha256, "HKDF", &ikm2, &salt2, &info2, 82 * 8),
        "b11e398dc80327a1c8e7f78c596a49344f012eda2d4efad8a050cc4c19afa97c59045a99cac7827271cb41c65e590e09da3275600c2f09b8367793a9aca3db71cc30c58179ec3e87c14c01d5c1f3434f1d87"
    );
    // Test 3: no salt and no info (the empty salt is HashLen zeros).
    assert_eq!(
        derive(sha256, "HKDF", &ikm, b"", b"", 42 * 8),
        "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8"
    );
    assert_eq!(
        derive(sha1, "HKDF", &[0x0b; 11], &salt, &info, 42 * 8),
        "085a01ea1b10f36933068b56efa5ad81a4f14b822f5b091568a9cdd4f155fda2c22e422478d305f3f896"
    );
    assert_eq!(
        derive(sha1, "HKDF", &[0x0c; 22], b"", b"", 42 * 8),
        "2c91117204d745f3500d636a62f64f0ab3bae548aa53d423b0d1f27ebba6f5e5673a081d70cce7acfc48"
    );
    // RFC 5869 built over the system's HMAC (macOS's way, and Windows' without CNG's HKDF) gives the same.
    let ours = hkdf_over_hmac(Hash::Sha256, &ikm2, &salt2, &info2, 82).unwrap();
    assert_eq!(to_hex(&ours), derive(sha256, "HKDF", &ikm2, &salt2, &info2, 82 * 8));
    let ours = hkdf_over_hmac(Hash::Sha1, &[0x0c; 22], b"", b"", 42).unwrap();
    assert_eq!(to_hex(&ours), "2c91117204d745f3500d636a62f64f0ab3bae548aa53d423b0d1f27ebba6f5e5673a081d70cce7acfc48");
}

#[test]
fn aes_cbc_ctr_gcm_are_nists() {
    let o = owner();
    let key = hex("2b7e151628aed2a6abf7158809cf4f3c");
    let plain = hex(
        "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710",
    );
    // SP 800-38A F.2.1, then PKCS #7's whole padding block.
    let h = aes(o, "AES-CBC", &key, r#"["encrypt","decrypt"]"#);
    let p = format!(r#"{{"alg":{{"name":"AES-CBC"}},"key":{h}}}"#);
    let iv = hex("000102030405060708090a0b0c0d0e0f");
    let c = ok(o, &[b"encrypt", p.as_bytes(), &plain, &iv]).remove(0);
    assert_eq!(c.len(), 80);
    assert_eq!(
        to_hex(&c[..64]),
        "7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b273bed6b8e3c1743b7116e69e222295163ff1caa1681fac09120eca307586e1a7"
    );
    assert_eq!(ok(o, &[b"decrypt", p.as_bytes(), &c, &iv])[0], plain);
    // F.5.1: CTR.
    let h = aes(o, "AES-CTR", &key, r#"["encrypt","decrypt"]"#);
    let p = format!(r#"{{"alg":{{"name":"AES-CTR","length":64}},"key":{h}}}"#);
    let counter = hex("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff");
    let c = ok(o, &[b"encrypt", p.as_bytes(), &plain, &counter]).remove(0);
    assert_eq!(
        to_hex(&c),
        "874d6191b620e3261bef6864990db6ce9806f66b7970fdff8617187bb9fffdff5ae4df3edbd5d35e5b4f09020db03eab1e031dda2fbe03d1792170a0f3009cee"
    );
    assert_eq!(ok(o, &[b"decrypt", p.as_bytes(), &c, &counter])[0], plain);
    // The GCM specification's test cases 4 (AES-128) and 16 (AES-256), with additional data.
    let key = hex("feffe9928665731c6d6a8f9467308308");
    let iv = hex("cafebabefacedbaddecaf888");
    let plain = hex(
        "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39",
    );
    let aad = hex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
    let h = aes(o, "AES-GCM", &key, r#"["encrypt","decrypt"]"#);
    let p = format!(r#"{{"alg":{{"name":"AES-GCM"}},"key":{h}}}"#);
    let c = ok(o, &[b"encrypt", p.as_bytes(), &plain, &iv, &aad]).remove(0);
    assert_eq!(
        to_hex(&c),
        "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e091\
         5bc94fbc3221a5db94fae95ae7121a47"
    );
    assert_eq!(ok(o, &[b"decrypt", p.as_bytes(), &c, &iv, &aad])[0], plain);
    let key = hex("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308");
    let h = aes(o, "AES-GCM", &key, r#"["encrypt","decrypt"]"#);
    let p = format!(r#"{{"alg":{{"name":"AES-GCM"}},"key":{h}}}"#);
    let c = ok(o, &[b"encrypt", p.as_bytes(), &plain, &iv, &aad]).remove(0);
    assert_eq!(
        to_hex(&c),
        "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662\
         76fc6ece0f4e1768cddf8853bb2d551b"
    );
}

#[test]
fn ecdh_is_rfc_5903s_and_ecdsa_verifies_rfc_6979s_signature() {
    let o = owner();
    // RFC 5903 8.1 (ECP-256): i and r, their points, the shared x.
    let jwk = |d: &str, x: &str, y: &str| {
        let d = if d.is_empty() { String::new() } else { format!(r#","d":"{}""#, base64url_encode(&hex(d))) };
        format!(r#"{{"kty":"EC","crv":"P-256","x":"{}","y":"{}"{d}}}"#, base64url_encode(&hex(x)), base64url_encode(&hex(y)))
    };
    let i = import(
        o,
        "jwk",
        r#"{"name":"ECDH","namedCurve":"P-256"}"#,
        false,
        r#"["deriveBits"]"#,
        jwk(
            "C88F01F510D9AC3F70A292DAA2316DE544E9AAB8AFE84049C62A9C57862D1433",
            "DAD0B65394221CF9B051E1FECA5787D098DFE637FC90B9EF945D0C3772581180",
            "5271A0461CDB8252D61F1C456FA3E59AB1F45B33ACCF5F58389E0577B8990BB3",
        )
        .as_bytes(),
    );
    let gr = import(
        o,
        "jwk",
        r#"{"name":"ECDH","namedCurve":"P-256"}"#,
        true,
        r#"[]"#,
        jwk("", "D12DFB5289C8D4F81208B70270398C342296970A0BCCB74C736FC7554494BF63", "56FBF3CA366CC23E8157854C13C58D6AAC23F046ADA30F8353E74F33039872AB")
            .as_bytes(),
    );
    let p = format!(r#"{{"alg":{{"name":"ECDH","public":{gr}}},"key":{i},"length":null}}"#);
    assert_eq!(to_hex(&ok(o, &[b"deriveBits", p.as_bytes()])[0]), "d6840f6b42f6edafd13116e0e12565202fef8e9ece7dce03812464d04b9442de");
    // RFC 6979 A.2.5: P-256, SHA-256, "sample".
    let q = import(
        o,
        "raw",
        r#"{"name":"ECDSA","namedCurve":"P-256"}"#,
        true,
        r#"["verify"]"#,
        &hex("0460FED4BA255A9D31C961EB74C6356D68C049B8923B61FA6CE669622E60F29FB67903FE1008B8BC99A41AE9E95628BC64F2F1B20C2D7E9F5177A3C294D4462299"),
    );
    let sig = hex("EFD48B2AACB6A8FD1140DD9CD45E81D69D2C877B56AAF991C34D0EA84EAF3716F7CB1C942D657C41D436C7A1B6E29F65F3E900DBB9AFF4064DC4AB2F843ACDA8");
    let p = format!(r#"{{"alg":{{"name":"ECDSA","hash":"SHA-256"}},"key":{q}}}"#);
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"sample", &sig])[0], [1]);
    let mut bad = sig.clone();
    bad[10] ^= 1;
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"sample", &bad])[0], [0]);
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"samplf", &sig])[0], [0]);
    assert_eq!(ok(o, &[b"verify", p.as_bytes(), b"sample", &sig[..63]])[0], [0]);
}

#[test]
fn keys_are_generated_and_round_trip_through_every_format() {
    let o = owner();
    for (name, curve) in [("ECDSA", "P-256"), ("ECDSA", "P-384"), ("ECDSA", "P-521"), ("ECDH", "P-256"), ("ECDH", "P-384")] {
        let usages = if name == "ECDSA" { r#"["sign","verify"]"# } else { r#"["deriveBits"]"# };
        let alg = format!(r#"{{"name":"{name}","namedCurve":"{curve}"}}"#);
        let p = format!(r#"{{"alg":{alg},"extractable":true,"usages":{usages}}}"#);
        let (public, private) = pair_handles(&ok(o, &[b"generate", p.as_bytes()])[0]);
        for (format, h, private_usages) in [("spki", &public, "[]"), ("raw", &public, "[]"), ("jwk", &public, "[]"), ("pkcs8", &private, usages), ("jwk", &private, usages)] {
            let exported = ok(o, &[b"export", format!(r#"{{"format":"{format}","key":{h}}}"#).as_bytes()]).remove(0);
            let usages = if name == "ECDSA" && private_usages == "[]" { r#"["verify"]"# } else if private_usages == "[]" { "[]" } else if name == "ECDSA" { r#"["sign"]"# } else { usages };
            let again = import(o, format, &alg, true, usages, &exported);
            let back = ok(o, &[b"export", format!(r#"{{"format":"{format}","key":{again}}}"#).as_bytes()]).remove(0);
            assert_eq!(back, exported, "{name} {curve} {format}");
        }
        if name == "ECDSA" {
            let sp = format!(r#"{{"alg":{{"name":"ECDSA","hash":"SHA-512"}},"key":{private}}}"#);
            let sig = ok(o, &[b"sign", sp.as_bytes(), b"message"]).remove(0);
            let vp = format!(r#"{{"alg":{{"name":"ECDSA","hash":"SHA-512"}},"key":{public}}}"#);
            assert_eq!(ok(o, &[b"verify", vp.as_bytes(), b"message", &sig])[0], [1], "{curve}");
        }
    }
    for name in ["RSASSA-PKCS1-v1_5", "RSA-PSS", "RSA-OAEP"] {
        let usages = if name == "RSA-OAEP" { r#"["encrypt","decrypt"]"# } else { r#"["sign","verify"]"# };
        let alg = format!(r#"{{"name":"{name}","hash":"SHA-256","modulusLength":1024}}"#);
        let p = format!(r#"{{"alg":{alg},"extractable":true,"usages":{usages}}}"#);
        let (public, private) = pair_handles(&ok(o, &[b"generate", p.as_bytes(), &[1, 0, 1]])[0]);
        let (pu, su) = if name == "RSA-OAEP" { (r#"["encrypt"]"#, r#"["decrypt"]"#) } else { (r#"["verify"]"#, r#"["sign"]"#) };
        for (format, h, u) in [("spki", &public, pu), ("jwk", &public, pu), ("pkcs8", &private, su), ("jwk", &private, su)] {
            let exported = ok(o, &[b"export", format!(r#"{{"format":"{format}","key":{h}}}"#).as_bytes()]).remove(0);
            let again = import(o, format, &alg, true, u, &exported);
            let back = ok(o, &[b"export", format!(r#"{{"format":"{format}","key":{again}}}"#).as_bytes()]).remove(0);
            assert_eq!(back, exported, "{name} {format}");
        }
        assert_eq!(err(o, &[b"generate", p.as_bytes(), &[3]]), "NotSupportedError");
    }
}

// ---- A world (the page's crypto.subtle, as a host runs it) ----

pub(super) struct World {
    pub js: *mut crate::Lfjs,
    _console: Box<Vec<String>>,
}

unsafe extern "C" fn quiet_host(
    _user: *mut std::ffi::c_void,
    _js: *mut crate::Lfjs,
    _op: *const std::ffi::c_char,
    _op_length: usize,
    _arg: *const std::ffi::c_char,
    _arg_length: usize,
) -> std::ffi::c_int {
    0
}

const BODY: &str = r##"{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}"##;

impl World {
    /// A world whose page is at `href` (`extra`: more members of __lily_load's message).
    pub fn at(href: &str, extra: &str) -> World {
        // The test process's code cache (src/tests.rs), never the user's.
        crate::tests::test_code_cache();
        let mut console = Box::new(Vec::new());
        let js = unsafe { crate::lfjs_new(Some(quiet_host), (&mut *console) as *mut Vec<String> as *mut std::ffi::c_void, 256 << 20, 1 << 20, crate::LFJS_DOM) };
        assert!(!js.is_null());
        unsafe { crate::lfjs_set_budget(js, 20_000) };
        let w = World { js, _console: console };
        w.call("__lily_load", &format!(r#"{{"href":{},"viewport":[400,300,1]{extra},"document":{BODY}}}"#, json::quote(href)));
        w.call("__lily_run", "");
        w
    }

    pub fn call(&self, name: &str, arg: &str) -> String {
        let name = std::ffi::CString::new(name).unwrap();
        let status = unsafe { crate::lfjs_call(self.js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) };
        unsafe { crate::lfjs_run_jobs(self.js) };
        assert_eq!(status, crate::LFJS_OK, "{}", self.error());
        self.text()
    }

    pub fn eval(&self, code: &str) -> String {
        let code = format!("{code}\0");
        let status = unsafe { crate::lfjs_eval(self.js, code.as_ptr().cast(), code.len() - 1, c"test.js".as_ptr(), 0) };
        unsafe { crate::lfjs_run_jobs(self.js) };
        assert_eq!(status, crate::LFJS_OK, "{}", self.error());
        self.text()
    }

    fn text(&self) -> String {
        let mut n = 0usize;
        let p = unsafe { crate::lfjs_text(self.js, &mut n) };
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned() }
    }

    fn error(&self) -> String {
        let mut n = 0usize;
        let p = unsafe { crate::lfjs_error(self.js, &mut n) };
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned() }
    }

    /// Runs an async function's body; the event loop pumped until it settles: its result as JSON, or "ERR name: message".
    pub fn run(&self, body: &str) -> String {
        self.eval(&format!(
            "globalThis.__done = undefined; (async () => {{ {body} \n}})().then((r) => {{ globalThis.__done = JSON.stringify(r === undefined ? null : r); }}, \
             (e) => {{ globalThis.__done = 'ERR ' + (e && e.name) + ': ' + (e && e.message); }});"
        ));
        for t in 1..200_000 {
            let done = self.eval("globalThis.__done === undefined ? '' : 'x' + globalThis.__done");
            if !done.is_empty() {
                return done[1..].to_string();
            }
            self.call("__lily_pump", &t.to_string());
            // (A worker runs on a thread of its own: real time passes now and then.)
            if t % 64 == 0 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        panic!("the script never settled");
    }

    /// What Web Crypto knows the world by (its id, not its address: `crypto::world_id`).
    pub fn owner(&self) -> usize {
        super::world_id(self.js as usize)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        unsafe { crate::lfjs_free(self.js) };
    }
}

#[test]
fn get_random_values_fills_integer_arrays_from_the_system_only_and_refuses_the_rest() {
    let w = World::at("http://example.com/", "");
    // Available outside a secure context too; filled (16 zero bytes would be a 2^-128 event).
    assert_eq!(w.eval("const a = new Uint8Array(16); crypto.getRandomValues(a) === a && a.some((x) => x !== 0)"), "true");
    assert_eq!(w.eval("crypto.getRandomValues(new Uint32Array(16384)).length"), "16384");
    assert_eq!(w.eval("crypto.getRandomValues(new BigInt64Array(2)).length"), "2");
    let threw = |code: &str| w.eval(&format!("try {{ {code}; 'none' }} catch (e) {{ e.name + (e.code !== undefined ? ' ' + e.code : '') }}"));
    assert_eq!(threw("crypto.getRandomValues(new Uint8Array(65537))"), "QuotaExceededError 22");
    assert_eq!(threw("crypto.getRandomValues(new Float32Array(4))"), "TypeMismatchError 17");
    assert_eq!(threw("crypto.getRandomValues(new Float64Array(4))"), "TypeMismatchError 17");
    assert_eq!(threw("crypto.getRandomValues(new DataView(new ArrayBuffer(4)))"), "TypeMismatchError 17");
    assert_eq!(threw("crypto.getRandomValues(new ArrayBuffer(4))"), "TypeError");
    assert_eq!(threw("crypto.getRandomValues()"), "TypeError");
    assert_eq!(threw("crypto.getRandomValues.call({}, new Uint8Array(4))"), "TypeError");
    // No other source: Math.random replaced, the bytes still come (from the system).
    assert_eq!(w.eval("Math.random = () => 0; crypto.getRandomValues(new Uint8Array(64)).some((x) => x !== 0)"), "true");
    // Two draws differ, and a byte's values spread (a crude check of the source, 64 KB).
    assert_eq!(w.eval("const b = crypto.getRandomValues(new Uint8Array(65536)); const seen = new Set(b); seen.size"), "256");
}

#[test]
fn crypto_subtle_is_there_only_in_a_secure_context() {
    let absent = "[typeof crypto.subtle, 'subtle' in crypto, typeof crypto.randomUUID, typeof SubtleCrypto, typeof CryptoKey, isSecureContext].join()";
    for href in ["http://example.com/", "http://192.168.1.2/page.html", "ws://example.com/"] {
        assert_eq!(World::at(href, "").eval(absent), "undefined,false,undefined,undefined,undefined,false", "{href}");
    }
    for href in ["https://example.com/", "file:///C:/site/index.html", "http://localhost:8080/", "http://app.localhost/", "http://127.0.0.1/", "http://[::1]/", "about:blank"] {
        assert_eq!(World::at(href, "").eval(absent), "object,true,function,function,function,true", "{href}");
    }
    // The host's word wins.
    assert_eq!(World::at("http://example.com/", r#","secureContext":true"#).eval("typeof crypto.subtle"), "object");
    assert_eq!(World::at("https://example.com/", r#","secureContext":false"#).eval("typeof crypto.subtle"), "undefined");
    // An iframe (its own realm): its address and its parent's.
    let frames = |parent: &str, frame: &str| {
        let w = World::at(parent, r#","frameScripts":true"#);
        w.eval(&format!("const f = document.createElement('iframe'); f.{frame}; document.body.appendChild(f); ''"));
        w.run("await new Promise((r) => setTimeout(r, 10)); const c = document.querySelector('iframe').contentWindow; return [c.isSecureContext, typeof c.crypto.subtle].join();")
    };
    assert_eq!(frames("https://example.com/", "srcdoc = '<p>x'"), r#""true,object""#);
    assert_eq!(frames("http://example.com/", "srcdoc = '<p>x'"), r#""false,undefined""#);
    // A secure context's randomUUID: version 4, variant 10.
    let uuid = World::at("https://example.com/", "").eval("crypto.randomUUID()");
    assert!(uuid.len() == 36 && uuid.as_bytes()[14] == b'4' && b"89ab".contains(&uuid.as_bytes()[19]), "{uuid}");
}

/// A million nested blob: prefixes, as the host's address of a page or a URL a page makes: a blob: URL is the URL it
/// wraps, unwrapped once, a blob: inside a blob: refused, nothing unwound (trustworthyURL and URL's origin unwound them
/// by recursion: "Maximum call stack size exceeded", the host's __lily_load failed). Run in a child process of its
/// own: a recursion come back ends that process, failing this test only.
#[test]
fn nested_blob_addresses_are_refused_without_recursion() {
    let exe = std::env::current_exe().unwrap();
    let out = std::process::Command::new(exe)
        .args(["--exact", "crypto::tests::nested_blob_addresses_in_a_child", "--ignored", "--nocapture", "--test-threads=1"])
        .env("LFJS_NESTED_BLOB_CHILD", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("1 passed"),
        "the child process: {:?}\n{text}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `nested_blob_addresses_are_refused_without_recursion`'s body, in the child process it starts (alone, it does nothing).
#[test]
#[ignore]
fn nested_blob_addresses_in_a_child() {
    if std::env::var_os("LFJS_NESTED_BLOB_CHILD").is_none() {
        return;
    }
    let state = "[typeof crypto.subtle, isSecureContext].join()";
    // the host's address: __lily_load succeeds (World::at checks it), the page is no secure context
    let nested = format!("{}https://example.com/", "blob:".repeat(1_000_000));
    assert_eq!(World::at(&nested, "").eval(state), "undefined,false");
    assert_eq!(World::at("blob:blob:https://example.com/0b5c", "").eval(state), "undefined,false");
    // one blob: is the origin it wraps
    assert_eq!(World::at("blob:https://example.com/0b5c", "").eval(state), "object,true");
    assert_eq!(World::at("blob:http://example.com/0b5c", "").eval(state), "undefined,false");
    assert_eq!(World::at("blob:null/0b5c", "").eval(state), "undefined,false");
    // a URL the page makes: its origin
    let w = World::at("https://example.com/", "");
    assert_eq!(w.eval("new URL('blob:'.repeat(1000000) + 'https://example.com/').origin"), "null");
    assert_eq!(w.eval("new URL('blob:blob:https://example.com/x').origin"), "null");
    assert_eq!(w.eval("new URL('blob:https://example.com/x').origin"), "https://example.com");
}

// ---- Node 22, the same work ----

pub(super) fn to_json(v: &json::Value) -> String {
    match v {
        json::Value::Null => "null".into(),
        json::Value::Bool(b) => b.to_string(),
        json::Value::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
        json::Value::Number(n) => n.to_string(),
        json::Value::String(s) => json::quote(s),
        json::Value::Array(items) => format!("[{}]", items.iter().map(to_json).collect::<Vec<_>>().join(",")),
        json::Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}:{}", json::quote(k), to_json(v))).collect::<Vec<_>>().join(",")),
    }
}

fn pairs(v: Option<&json::Value>) -> Vec<(String, String)> {
    let Some(json::Value::Array(items)) = v else { panic!("not a list") };
    items
        .iter()
        .map(|i| match i {
            json::Value::Array(p) => (to_json(&p[0]).trim_matches('"').to_string(), to_json(&p[1]).trim_matches('"').to_string()),
            _ => panic!("not a pair"),
        })
        .collect()
}

/// Where the bridge and Node 22 differ on purpose: (label, ours, Node's). Ours is the spec's in each but AES-KW.
const KNOWN_DIFFERENCES: &[(&str, &str, &str)] = &[
    // HMAC import: "If the length member is greater than the length of data in bits, throw a DataError".
    ("HMAC length too long", "ERR DataError", "ERR NotSupportedError"),
    // ECDSA/ECDH export: "If the [[type]] internal slot of key is not "private" (pkcs8) / "public" (spki), throw an
    // InvalidAccessError".
    ("ECDSA pkcs8 of public", "ERR InvalidAccessError", "ERR NotSupportedError"),
    ("ECDSA spki of private", "ERR InvalidAccessError", "ERR NotSupportedError"),
    // HMAC generateKey: a zero length member throws an OperationError.
    ("generate HMAC length 0", "ERR OperationError", "ERR DataError"),
    // AES-KW is not implemented here (NotSupportedError says so).
    ("AES-KW", "ERR NotSupportedError", "key secret"),
    // Node names it InvalidAccessException; the spec's DOMException is InvalidAccessError.
    ("export non-extractable", "ERR InvalidAccessError", "ERR InvalidAccessException"),
    ("wrap non-extractable", "ERR InvalidAccessError", "ERR InvalidAccessException"),
];

#[test]
fn subtle_agrees_with_node_22() {
    let seed: u32 = std::env::var("LFCRYPTO_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20261125);
    let rounds: u32 = std::env::var("LFCRYPTO_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    if std::process::Command::new("node").arg("--version").output().is_err() {
        // Under CI (or LFCRYPTO_REQUIRE_NODE), a missing Node is a failure, not a silent pass.
        assert!(std::env::var_os("CI").is_none() && std::env::var_os("LFCRYPTO_REQUIRE_NODE").is_none(), "Node 22 is required for the comparison");
        eprintln!("Node is not installed: the comparison is skipped");
        return;
    }
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("webcrypto");
    let w = World::at("https://example.com/", "");
    w.eval(&std::fs::read_to_string(dir.join("compare.js")).unwrap());
    let ours = w.run(&format!("return await webcryptoCompare({seed}, {rounds});"));
    assert!(!ours.starts_with("ERR"), "{ours}");
    let path = std::env::temp_dir().join(format!("lfcrypto-ours-{}-{seed}.json", std::process::id()));
    std::fs::write(&path, &ours).unwrap();
    let out = std::process::Command::new("node")
        .arg(dir.join("node.mjs"))
        .arg(dir.join("compare.js"))
        .arg(seed.to_string())
        .arg(rounds.to_string())
        .arg(&path)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let node = json::parse(&out.stdout).unwrap();
    let theirs = node.get("theirs").unwrap();
    let ours = json::parse(ours.as_bytes()).unwrap();
    let (a, b) = (pairs(ours.get("det")), pairs(theirs.get("det")));
    assert_eq!(a.len(), b.len());
    let mut failures = Vec::new();
    let mut known = 0;
    for ((label, x), (label2, y)) in a.iter().zip(&b) {
        assert_eq!(label, label2);
        if x != y {
            if KNOWN_DIFFERENCES.iter().any(|(l, o, n)| label.ends_with(l) && x == o && y == n) {
                known += 1;
            } else {
                failures.push(format!("{label}: ours {x}, Node's {y}"));
            }
        }
    }
    let by_node = pairs(node.get("verified"));
    for (label, ok) in &by_node {
        if ok != "true" {
            failures.push(format!("Node checking ours: {label}"));
        }
    }
    let by_us = w.run(&format!("return await webcryptoVerifyOther({});", to_json(theirs)));
    let by_us = pairs(json::parse(by_us.as_bytes()).ok().as_ref());
    for (label, ok) in &by_us {
        if ok != "true" {
            failures.push(format!("ours checking Node's: {label}"));
        }
    }
    eprintln!(
        "seed {seed}, {rounds} rounds: {} results compared ({} equal, {known} known differences), {} checks by Node, {} by the bridge",
        a.len(),
        a.len() - failures.iter().filter(|f| !f.contains("checking")).count() - known,
        by_node.len(),
        by_us.len()
    );
    assert!(failures.is_empty(), "{} differences:\n{}", failures.len(), failures.join("\n"));
}

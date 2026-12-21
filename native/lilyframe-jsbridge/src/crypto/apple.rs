//! macOS: the primitives from CommonCrypto (libSystem: digests, HMAC, PBKDF2, AES, the random generator) and
//! Security.framework (SecKey: EC and RSA keys, ECDSA, ECDH, RSA signatures and RSA-OAEP), declared by hand. AES-GCM is
//! CommonCrypto's `CCCryptorGCMOneshotEncrypt`/`Decrypt` (exported by libcommonCrypto since macOS 10.13, declared in
//! its CommonCryptorSPI.h). Its tests ran on macOS 27 (Apple M1 Pro) on 2026-12-21, the comparison with Node 22 with
//! them; type-checked on Windows with `--cfg lfcrypto_apple_check`.
//!
//! What Security.framework does not do itself, padded here as RFC 8017 says over its raw RSA: RSA-PSS with a salt other
//! than the hash's length (Security's PSS salt is the digest's length), RSA-OAEP with a label. What macOS cannot do as
//! Web Crypto asks, refused with a NotSupportedError: a public exponent other than 65537, an EC private key imported
//! without its public point (Security does not compute it). HKDF is RFC 5869 over CCHmac (mod.rs), CommonCrypto having
//! no public HKDF.
//!
//! Wiping: the buffers handed to the system are ours (CFDataCreateWithBytesNoCopy over a `Secret`, wiped when dropped);
//! what Security copies inside its key objects is corecrypto's, freed (and cleared) by it; a CFData it returns is copied
//! into a `Secret` and released.

use super::{Curve, Hash, Result, Rsa, Secret, count_system_key, data_error, not_supported, operation_error};
use std::ffi::c_void;
use std::ptr::null;

type CFTypeRef = *const c_void;
type CFIndex = isize;

#[repr(C)]
struct Opaque {
    _private: [u8; 0],
}

#[cfg_attr(target_os = "macos", link(name = "CoreFoundation", kind = "framework"))]
unsafe extern "C" {
    static kCFAllocatorNull: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: Opaque;
    static kCFTypeDictionaryValueCallBacks: Opaque;
    fn CFDataCreateWithBytesNoCopy(allocator: CFTypeRef, bytes: *const u8, length: CFIndex, deallocator: CFTypeRef) -> CFTypeRef;
    fn CFDataGetLength(data: CFTypeRef) -> CFIndex;
    fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
    fn CFNumberCreate(allocator: CFTypeRef, kind: CFIndex, value: *const c_void) -> CFTypeRef;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: CFIndex,
        key_callbacks: *const Opaque,
        value_callbacks: *const Opaque,
    ) -> CFTypeRef;
    fn CFRelease(object: CFTypeRef);
}

#[cfg_attr(target_os = "macos", link(name = "Security", kind = "framework"))]
unsafe extern "C" {
    static kSecAttrKeyType: CFTypeRef;
    static kSecAttrKeyTypeECSECPrimeRandom: CFTypeRef;
    static kSecAttrKeyTypeRSA: CFTypeRef;
    static kSecAttrKeySizeInBits: CFTypeRef;
    static kSecAttrKeyClass: CFTypeRef;
    static kSecAttrKeyClassPublic: CFTypeRef;
    static kSecAttrKeyClassPrivate: CFTypeRef;
    static kSecKeyAlgorithmECDSASignatureDigestRFC4754: CFTypeRef;
    static kSecKeyAlgorithmECDHKeyExchangeStandard: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA1: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA256: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA384: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA512: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPSSSHA1: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPSSSHA256: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPSSSHA384: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureDigestPSSSHA512: CFTypeRef;
    static kSecKeyAlgorithmRSASignatureRaw: CFTypeRef;
    static kSecKeyAlgorithmRSAEncryptionRaw: CFTypeRef;
    static kSecKeyAlgorithmRSAEncryptionOAEPSHA1: CFTypeRef;
    static kSecKeyAlgorithmRSAEncryptionOAEPSHA256: CFTypeRef;
    static kSecKeyAlgorithmRSAEncryptionOAEPSHA384: CFTypeRef;
    static kSecKeyAlgorithmRSAEncryptionOAEPSHA512: CFTypeRef;
    fn SecKeyCreateRandomKey(parameters: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
    fn SecKeyCreateWithData(data: CFTypeRef, attributes: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
    fn SecKeyCopyExternalRepresentation(key: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
    fn SecKeyCreateSignature(key: CFTypeRef, algorithm: CFTypeRef, data: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
    fn SecKeyVerifySignature(key: CFTypeRef, algorithm: CFTypeRef, data: CFTypeRef, signature: CFTypeRef, error: *mut CFTypeRef) -> u8;
    fn SecKeyCopyKeyExchangeResult(private: CFTypeRef, algorithm: CFTypeRef, public: CFTypeRef, parameters: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
    fn SecKeyCreateEncryptedData(key: CFTypeRef, algorithm: CFTypeRef, plaintext: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
    fn SecKeyCreateDecryptedData(key: CFTypeRef, algorithm: CFTypeRef, ciphertext: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
}

// CommonCrypto (libSystem).
unsafe extern "C" {
    fn CCRandomGenerateBytes(bytes: *mut c_void, count: usize) -> i32;
    fn CC_SHA1(data: *const c_void, length: u32, md: *mut u8) -> *mut u8;
    fn CC_SHA256(data: *const c_void, length: u32, md: *mut u8) -> *mut u8;
    fn CC_SHA384(data: *const c_void, length: u32, md: *mut u8) -> *mut u8;
    fn CC_SHA512(data: *const c_void, length: u32, md: *mut u8) -> *mut u8;
    fn CCHmac(algorithm: u32, key: *const c_void, key_length: usize, data: *const c_void, data_length: usize, mac: *mut c_void);
    fn CCKeyDerivationPBKDF(
        algorithm: u32,
        password: *const u8,
        password_length: usize,
        salt: *const u8,
        salt_length: usize,
        prf: u32,
        rounds: u32,
        derived: *mut u8,
        derived_length: usize,
    ) -> i32;
    fn CCCrypt(
        op: u32,
        algorithm: u32,
        options: u32,
        key: *const c_void,
        key_length: usize,
        iv: *const c_void,
        input: *const c_void,
        input_length: usize,
        output: *mut c_void,
        output_available: usize,
        output_moved: *mut usize,
    ) -> i32;
    fn CCCryptorGCMOneshotEncrypt(
        algorithm: u32,
        key: *const c_void,
        key_length: usize,
        iv: *const c_void,
        iv_length: usize,
        aad: *const c_void,
        aad_length: usize,
        input: *const c_void,
        input_length: usize,
        output: *mut c_void,
        tag: *mut c_void,
        tag_length: usize,
    ) -> i32;
    fn CCCryptorGCMOneshotDecrypt(
        algorithm: u32,
        key: *const c_void,
        key_length: usize,
        iv: *const c_void,
        iv_length: usize,
        aad: *const c_void,
        aad_length: usize,
        input: *const c_void,
        input_length: usize,
        output: *mut c_void,
        tag: *const c_void,
        tag_length: usize,
    ) -> i32;
    fn timingsafe_bcmp(a: *const c_void, b: *const c_void, length: usize) -> i32;
}

const K_CC_ENCRYPT: u32 = 0;
const K_CC_DECRYPT: u32 = 1;
const K_CC_ALGORITHM_AES: u32 = 0;
const K_CC_OPTION_PKCS7_PADDING: u32 = 1;
const K_CC_OPTION_ECB_MODE: u32 = 2;
const K_CC_PBKDF2: u32 = 2;
const K_CF_NUMBER_SINT32: CFIndex = 3;

/// A Core Foundation object, released when dropped.
struct Cf(CFTypeRef);

impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

/// A SecKey, counted (the tests check none outlives its operation) and released when dropped.
struct Key(Cf);

impl Key {
    fn new(k: CFTypeRef) -> Option<Key> {
        if k.is_null() {
            return None;
        }
        count_system_key(1);
        Some(Key(Cf(k)))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        count_system_key(-1);
    }
}

/// A CFData over our bytes (no copy: the bytes stay ours, wiped by their owner).
fn data(b: &[u8]) -> Cf {
    static ONE: [u8; 1] = [0];
    let p = if b.is_empty() { ONE.as_ptr() } else { b.as_ptr() };
    Cf(unsafe { CFDataCreateWithBytesNoCopy(null(), p, b.len() as CFIndex, kCFAllocatorNull) })
}

/// A CFData the system made, copied out (into a buffer wiped when dropped) and released.
fn take(d: CFTypeRef) -> Option<Secret> {
    if d.is_null() {
        return None;
    }
    let d = Cf(d);
    let n = unsafe { CFDataGetLength(d.0) } as usize;
    let p = unsafe { CFDataGetBytePtr(d.0) };
    Some(Secret(if n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(p, n) }.to_vec() }))
}

fn release_error(e: CFTypeRef) {
    if !e.is_null() {
        unsafe { CFRelease(e) };
    }
}

fn number(n: i32) -> Cf {
    Cf(unsafe { CFNumberCreate(null(), K_CF_NUMBER_SINT32, (&n as *const i32).cast()) })
}

fn dictionary(pairs: &[(CFTypeRef, CFTypeRef)]) -> Cf {
    let keys: Vec<CFTypeRef> = pairs.iter().map(|p| p.0).collect();
    let values: Vec<CFTypeRef> = pairs.iter().map(|p| p.1).collect();
    Cf(unsafe {
        CFDictionaryCreate(
            null(),
            keys.as_ptr(),
            values.as_ptr(),
            pairs.len() as CFIndex,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    })
}

pub fn random(out: &mut [u8]) -> Result<()> {
    if out.is_empty() {
        return Ok(());
    }
    if unsafe { CCRandomGenerateBytes(out.as_mut_ptr().cast(), out.len()) } != 0 {
        return Err(operation_error("The system's random generator failed."));
    }
    Ok(())
}

pub fn digest(hash: Hash, input: &[u8]) -> Result<Vec<u8>> {
    let n = u32::try_from(input.len()).map_err(|_| operation_error("The data is too long."))?;
    let mut out = vec![0u8; hash.len()];
    let f = match hash {
        Hash::Sha1 => CC_SHA1,
        Hash::Sha256 => CC_SHA256,
        Hash::Sha384 => CC_SHA384,
        Hash::Sha512 => CC_SHA512,
    };
    unsafe { f(input.as_ptr().cast(), n, out.as_mut_ptr()) };
    Ok(out)
}

fn hmac_algorithm(hash: Hash) -> u32 {
    match hash {
        Hash::Sha1 => 0,
        Hash::Sha256 => 2,
        Hash::Sha384 => 3,
        Hash::Sha512 => 4,
    }
}

pub fn hmac(hash: Hash, key: &[u8], input: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0u8; hash.len()];
    unsafe { CCHmac(hmac_algorithm(hash), key.as_ptr().cast(), key.len(), input.as_ptr().cast(), input.len(), out.as_mut_ptr().cast()) };
    Ok(out)
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && (a.is_empty() || unsafe { timingsafe_bcmp(a.as_ptr().cast(), b.as_ptr().cast(), a.len()) } == 0)
}

pub fn pbkdf2(hash: Hash, password: &[u8], salt: &[u8], iterations: u32, length: usize) -> Result<Secret> {
    // An empty password is one zero byte to HMAC (its key padded with zeros): CommonCrypto may refuse an empty one.
    let password: &[u8] = if password.is_empty() { &[0] } else { password };
    let prf = match hash {
        Hash::Sha1 => 1,
        Hash::Sha256 => 3,
        Hash::Sha384 => 4,
        Hash::Sha512 => 5,
    };
    let mut out = Secret::try_zeroed(length)?;
    let status =
        unsafe { CCKeyDerivationPBKDF(K_CC_PBKDF2, password.as_ptr(), password.len(), salt.as_ptr(), salt.len(), prf, iterations, out.as_mut_ptr(), length) };
    if status != 0 {
        return Err(operation_error("PBKDF2 failed (CommonCrypto)."));
    }
    Ok(out)
}

pub fn hkdf(hash: Hash, ikm: &[u8], salt: &[u8], info: &[u8], length: usize) -> Result<Secret> {
    super::hkdf_over_hmac(hash, ikm, salt, info, length)
}

fn crypt(op: u32, options: u32, key: &[u8], iv: Option<&[u8]>, input: &[u8], capacity: usize) -> std::result::Result<Secret, i32> {
    let mut out = Secret::try_zeroed(capacity).map_err(|_| -4302)?; // kCCMemoryFailure
    let mut moved = 0usize;
    let status = unsafe {
        CCCrypt(
            op,
            K_CC_ALGORITHM_AES,
            options,
            key.as_ptr().cast(),
            key.len(),
            iv.map_or(null(), |v| v.as_ptr().cast()),
            input.as_ptr().cast(),
            input.len(),
            out.as_mut_ptr().cast(),
            capacity,
            &mut moved,
        )
    };
    if status != 0 {
        return Err(status);
    }
    out.truncate(moved);
    Ok(out)
}

pub fn aes_ecb_encrypt(key: &[u8], blocks: &[u8]) -> Result<Secret> {
    crypt(K_CC_ENCRYPT, K_CC_OPTION_ECB_MODE, key, None, blocks, blocks.len()).map_err(|_| operation_error("AES failed (CommonCrypto)."))
}

pub fn aes_cbc(encrypt: bool, key: &[u8], iv: &[u8], input: &[u8]) -> Result<Secret> {
    if encrypt {
        return crypt(K_CC_ENCRYPT, K_CC_OPTION_PKCS7_PADDING, key, Some(iv), input, input.len() / 16 * 16 + 16)
            .map_err(|_| operation_error("AES-CBC encryption failed."));
    }
    // The padding is checked here (every byte of the last block looked at, one error): CommonCrypto's PKCS#7 gives back
    // the whole of the blocks, with no error, when their padding does not hold.
    let failed = || operation_error("The data could not be decrypted (AES-CBC padding).");
    if input.is_empty() || !input.len().is_multiple_of(16) {
        return Err(failed());
    }
    let mut out = crypt(K_CC_DECRYPT, 0, key, Some(iv), input, input.len()).map_err(|_| failed())?;
    if out.len() != input.len() {
        return Err(failed());
    }
    let last = &out[input.len() - 16..];
    let padding = last[15];
    let mut wrong = u8::from(padding == 0) | u8::from(padding > 16);
    for (i, &b) in last.iter().enumerate() {
        let counted = u8::from(16 - i <= usize::from(padding)).wrapping_neg();
        wrong |= counted & (b ^ padding);
    }
    if std::hint::black_box(wrong) != 0 {
        return Err(failed());
    }
    out.truncate(input.len() - usize::from(padding));
    Ok(out)
}

pub fn aes_gcm_encrypt(key: &[u8], iv: &[u8], aad: &[u8], input: &[u8], tag_length: usize) -> Result<Secret> {
    let mut out = Secret::try_zeroed(input.len() + tag_length)?;
    let (body, tag) = out.0.split_at_mut(input.len());
    let status = unsafe {
        CCCryptorGCMOneshotEncrypt(
            K_CC_ALGORITHM_AES,
            key.as_ptr().cast(),
            key.len(),
            iv.as_ptr().cast(),
            iv.len(),
            aad.as_ptr().cast(),
            aad.len(),
            input.as_ptr().cast(),
            input.len(),
            body.as_mut_ptr().cast(),
            tag.as_mut_ptr().cast(),
            tag_length,
        )
    };
    if status != 0 {
        return Err(operation_error("AES-GCM encryption failed (CommonCrypto)."));
    }
    Ok(out)
}

pub fn aes_gcm_decrypt(key: &[u8], iv: &[u8], aad: &[u8], ciphertext: &[u8], tag: &[u8]) -> Result<Secret> {
    let mut out = Secret::try_zeroed(ciphertext.len())?;
    let status = unsafe {
        CCCryptorGCMOneshotDecrypt(
            K_CC_ALGORITHM_AES,
            key.as_ptr().cast(),
            key.len(),
            iv.as_ptr().cast(),
            iv.len(),
            aad.as_ptr().cast(),
            aad.len(),
            ciphertext.as_ptr().cast(),
            ciphertext.len(),
            out.as_mut_ptr().cast(),
            tag.as_ptr().cast(),
            tag.len(),
        )
    };
    if status != 0 {
        super::wipe(&mut out);
        return Err(operation_error("The data is not authentic (AES-GCM tag)."));
    }
    Ok(out)
}

// ---- SecKey ----

fn ec_bits(curve: Curve) -> i32 {
    curve.bits() as i32
}

/// A key from its external representation (EC: X9.63; RSA: PKCS #1), public or private.
fn import(rsa: bool, private: bool, bits: i32, bytes: &[u8]) -> Option<Key> {
    let d = data(bytes);
    let size = number(bits);
    let attributes = unsafe {
        dictionary(&[
            (kSecAttrKeyType, if rsa { kSecAttrKeyTypeRSA } else { kSecAttrKeyTypeECSECPrimeRandom }),
            (kSecAttrKeyClass, if private { kSecAttrKeyClassPrivate } else { kSecAttrKeyClassPublic }),
            (kSecAttrKeySizeInBits, size.0),
        ])
    };
    let mut error: CFTypeRef = null();
    let key = unsafe { SecKeyCreateWithData(d.0, attributes.0, &mut error) };
    release_error(error);
    Key::new(key)
}

fn generate(rsa: bool, bits: i32) -> Result<Secret> {
    let size = number(bits);
    let parameters =
        unsafe { dictionary(&[(kSecAttrKeyType, if rsa { kSecAttrKeyTypeRSA } else { kSecAttrKeyTypeECSECPrimeRandom }), (kSecAttrKeySizeInBits, size.0)]) };
    let mut error: CFTypeRef = null();
    let key = Key::new(unsafe { SecKeyCreateRandomKey(parameters.0, &mut error) });
    release_error(error);
    let key = key.ok_or_else(|| operation_error("The system could not generate the key."))?;
    let mut error: CFTypeRef = null();
    let out = take(unsafe { SecKeyCopyExternalRepresentation(key.0.0, &mut error) });
    release_error(error);
    out.ok_or_else(|| operation_error("The system could not export the key."))
}

pub fn ec_generate(curve: Curve) -> Result<Secret> {
    let out = generate(false, ec_bits(curve))?;
    if out.len() != 1 + 3 * curve.size() {
        return Err(operation_error("The system's key is not the curve's size."));
    }
    Ok(out)
}

pub fn ec_check_public(curve: Curve, point: &[u8]) -> Result<()> {
    import(false, false, ec_bits(curve), point).map(drop).ok_or_else(|| data_error("The key is not valid for its curve."))
}

/// Security does not compute a public point from a private scalar: mod.rs checks the one given instead.
pub fn ec_public_of(_: Curve, _: &[u8]) -> Result<Secret> {
    Err(not_supported("The system does not compute a public key from a private one."))
}

fn sign_with(key: &Key, algorithm: CFTypeRef, digest: &[u8]) -> Result<Vec<u8>> {
    let d = data(digest);
    let mut error: CFTypeRef = null();
    let out = take(unsafe { SecKeyCreateSignature(key.0.0, algorithm, d.0, &mut error) });
    release_error(error);
    out.map(|s| s.to_vec()).ok_or_else(|| operation_error("The signature could not be made."))
}

fn verify_with(key: &Key, algorithm: CFTypeRef, digest: &[u8], signature: &[u8]) -> bool {
    let (d, s) = (data(digest), data(signature));
    let mut error: CFTypeRef = null();
    let ok = unsafe { SecKeyVerifySignature(key.0.0, algorithm, d.0, s.0, &mut error) } != 0;
    release_error(error);
    ok
}

pub fn ecdsa_sign(curve: Curve, digest: &[u8], private: &[u8]) -> Result<Vec<u8>> {
    let key = import(false, true, ec_bits(curve), private).ok_or_else(|| data_error("The key is not valid for its curve."))?;
    sign_with(&key, unsafe { kSecKeyAlgorithmECDSASignatureDigestRFC4754 }, digest)
}

pub fn ecdsa_verify(curve: Curve, digest: &[u8], public: &[u8], signature: &[u8]) -> Result<bool> {
    let key = import(false, false, ec_bits(curve), public).ok_or_else(|| data_error("The key is not valid for its curve."))?;
    Ok(verify_with(&key, unsafe { kSecKeyAlgorithmECDSASignatureDigestRFC4754 }, digest, signature))
}

pub fn ecdh(curve: Curve, private: &[u8], public: &[u8]) -> Result<Secret> {
    let mine = import(false, true, ec_bits(curve), private).ok_or_else(|| data_error("The key is not valid for its curve."))?;
    let theirs = import(false, false, ec_bits(curve), public).ok_or_else(|| data_error("The key is not valid for its curve."))?;
    let parameters = dictionary(&[]);
    let mut error: CFTypeRef = null();
    let out = take(unsafe { SecKeyCopyKeyExchangeResult(mine.0.0, kSecKeyAlgorithmECDHKeyExchangeStandard, theirs.0.0, parameters.0, &mut error) });
    release_error(error);
    out.ok_or_else(|| operation_error("The key agreement failed."))
}

pub fn rsa_check(rsa: &Rsa) -> Result<()> {
    let der = rsa.pkcs1();
    import(true, rsa.is_private(), rsa.modulus_bits() as i32, &der).map(drop).ok_or_else(|| data_error("The RSA key is not valid."))
}

pub fn rsa_generate(bits: u32, e: &[u8]) -> Result<Rsa> {
    if e != [1, 0, 1] {
        return Err(not_supported("Only the public exponent 65537 is supported (Security.framework's)."));
    }
    if !(1024..=8192).contains(&bits) || bits % 8 != 0 {
        return Err(operation_error("The modulus length is not one the system generates (1024 to 8192, by 8)."));
    }
    let der = generate(true, bits as i32)?;
    Rsa::from_pkcs1(&der, true)
}

fn rsa_key(rsa: &Rsa) -> Result<Key> {
    let der = rsa.pkcs1();
    import(true, rsa.is_private(), rsa.modulus_bits() as i32, &der).ok_or_else(|| data_error("The RSA key is not valid."))
}

fn rsa_signature_algorithm(hash: Hash, pss: bool) -> CFTypeRef {
    unsafe {
        match (hash, pss) {
            (Hash::Sha1, false) => kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA1,
            (Hash::Sha256, false) => kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA256,
            (Hash::Sha384, false) => kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA384,
            (Hash::Sha512, false) => kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA512,
            (Hash::Sha1, true) => kSecKeyAlgorithmRSASignatureDigestPSSSHA1,
            (Hash::Sha256, true) => kSecKeyAlgorithmRSASignatureDigestPSSSHA256,
            (Hash::Sha384, true) => kSecKeyAlgorithmRSASignatureDigestPSSSHA384,
            (Hash::Sha512, true) => kSecKeyAlgorithmRSASignatureDigestPSSSHA512,
        }
    }
}

/// MGF1 (RFC 8017, B.2.1) over `seed`, exclusive-ored into `into`.
fn mgf1_xor(hash: Hash, seed: &[u8], into: &mut [u8]) -> Result<()> {
    let mut block = Secret(Vec::with_capacity(seed.len() + 4));
    block.0.extend_from_slice(seed);
    block.0.extend_from_slice(&[0; 4]);
    for (counter, part) in into.chunks_mut(hash.len()).enumerate() {
        block.0[seed.len()..].copy_from_slice(&(counter as u32).to_be_bytes());
        let mask = Secret(digest(hash, &block)?);
        part.iter_mut().zip(mask.iter()).for_each(|(b, m)| *b ^= m);
    }
    Ok(())
}

/// The hash EMSA-PSS ends its message with: of 8 zero bytes, the digest and the salt.
fn pss_hash(hash: Hash, message: &[u8], salt: &[u8]) -> Result<Vec<u8>> {
    let mut m = vec![0u8; 8];
    m.extend_from_slice(message);
    m.extend_from_slice(salt);
    digest(hash, &m)
}

/// EMSA-PSS-ENCODE (RFC 8017, 9.1.1) of a digest with a salt of `salt` random bytes, for a modulus of `bits` bits, as a
/// block of the modulus's bytes.
fn pss_encode(hash: Hash, message: &[u8], salt: usize, bits: usize) -> Result<Vec<u8>> {
    let (h, block) = (hash.len(), bits.div_ceil(8));
    let length = (bits - 1).div_ceil(8);
    if length < h + salt + 2 {
        return Err(operation_error("The salt is too long for the key."));
    }
    let mut salted = vec![0u8; salt];
    random(&mut salted)?;
    let hashed = pss_hash(hash, message, &salted)?;
    let mut out = vec![0u8; block];
    let em = &mut out[block - length..];
    let db = length - h - 1;
    em[db - salt - 1] = 1;
    em[db - salt..db].copy_from_slice(&salted);
    mgf1_xor(hash, &hashed, &mut em[..db])?;
    em[0] &= 0xff >> (8 * length - (bits - 1));
    em[db..db + h].copy_from_slice(&hashed);
    em[length - 1] = 0xbc;
    Ok(out)
}

/// EMSA-PSS-VERIFY (RFC 8017, 9.1.2) of the block a signature gives with the public key (nothing here is a secret).
fn pss_verify(hash: Hash, message: &[u8], salt: usize, bits: usize, block: &[u8]) -> Result<bool> {
    let h = hash.len();
    let length = (bits - 1).div_ceil(8);
    if block.len() != bits.div_ceil(8) || length < h + salt + 2 {
        return Ok(false);
    }
    let (before, em) = block.split_at(block.len() - length);
    let unused = !(0xffu8 >> (8 * length - (bits - 1)));
    if before.iter().any(|&b| b != 0) || em[length - 1] != 0xbc || em[0] & unused != 0 {
        return Ok(false);
    }
    let mut db = em[..length - h - 1].to_vec();
    let hashed = &em[length - h - 1..length - 1];
    mgf1_xor(hash, hashed, &mut db)?;
    db[0] &= !unused;
    let start = db.len() - salt;
    if db[..start - 1].iter().any(|&b| b != 0) || db[start - 1] != 1 {
        return Ok(false);
    }
    Ok(constant_time_eq(&pss_hash(hash, message, &db[start..])?, hashed))
}

/// The key's number raised (its public operation, or its private one), with no padding: a block of the modulus's bytes.
fn rsa_raw(key: &Key, private: bool, input: &[u8]) -> Option<Secret> {
    let d = data(input);
    let mut error: CFTypeRef = null();
    let out = take(unsafe {
        if private {
            SecKeyCreateDecryptedData(key.0.0, kSecKeyAlgorithmRSAEncryptionRaw, d.0, &mut error)
        } else {
            SecKeyCreateEncryptedData(key.0.0, kSecKeyAlgorithmRSAEncryptionRaw, d.0, &mut error)
        }
    });
    release_error(error);
    out.filter(|o| o.len() == input.len())
}

pub fn rsa_sign(hash: Hash, pss_salt: Option<u32>, digest: &[u8], rsa: &Rsa) -> Result<Vec<u8>> {
    let key = rsa_key(rsa)?;
    match pss_salt {
        Some(salt) if salt as usize != hash.len() => {
            let block = pss_encode(hash, digest, salt as usize, rsa.modulus_bits())?;
            sign_with(&key, unsafe { kSecKeyAlgorithmRSASignatureRaw }, &block)
        }
        _ => sign_with(&key, rsa_signature_algorithm(hash, pss_salt.is_some()), digest),
    }
}

pub fn rsa_verify(hash: Hash, pss_salt: Option<u32>, digest: &[u8], rsa: &Rsa, signature: &[u8]) -> Result<bool> {
    let key = rsa_key(rsa)?;
    match pss_salt {
        Some(salt) if salt as usize != hash.len() => {
            // (A signature is as long as the modulus, and less than it: s and s + n are not both one.)
            let n = super::der::trim(&rsa.n);
            if signature.len() != n.len() || signature >= &n[..] {
                return Ok(false);
            }
            match rsa_raw(&key, false, signature) {
                Some(block) => pss_verify(hash, digest, salt as usize, rsa.modulus_bits(), &block),
                None => Ok(false),
            }
        }
        _ => Ok(verify_with(&key, rsa_signature_algorithm(hash, pss_salt.is_some()), digest, signature)),
    }
}

/// RSA-OAEP with a label (RFC 8017, 7.1): Security.framework takes none, so its padding is made here over the raw key.
fn oaep_labelled(encrypt: bool, hash: Hash, label: &[u8], rsa: &Rsa, input: &[u8]) -> Result<Secret> {
    let key = rsa_key(rsa)?;
    let (h, k) = (hash.len(), rsa.modulus_bits().div_ceil(8));
    let labelled = digest(hash, label)?;
    if encrypt {
        let failed = || operation_error("RSA-OAEP encryption failed.");
        if k < 2 * h + 2 || input.len() > k - 2 * h - 2 {
            return Err(failed());
        }
        let mut block = Secret::zeroed(k);
        let (seed, db) = block.0[1..].split_at_mut(h);
        random(seed)?;
        db[..h].copy_from_slice(&labelled);
        let at = db.len() - input.len();
        db[at - 1] = 1;
        db[at..].copy_from_slice(input);
        mgf1_xor(hash, seed, db)?;
        mgf1_xor(hash, db, seed)?;
        return rsa_raw(&key, false, &block).ok_or_else(failed);
    }
    // One error whatever was wrong, and every byte looked at whatever the first ones say: which part of the padding does
    // not hold is not to be told, by a message or by the time taken (Manger's attack).
    let failed = || operation_error("The data could not be decrypted (RSA-OAEP).");
    if k < 2 * h + 2 || input.len() != k {
        return Err(failed());
    }
    let mut block = rsa_raw(&key, true, input).ok_or_else(failed)?;
    let (first, rest) = block.0.split_at_mut(1);
    let (seed, db) = rest.split_at_mut(h);
    mgf1_xor(hash, db, seed)?;
    mgf1_xor(hash, seed, db)?;
    let mut wrong = first[0] | u8::from(!constant_time_eq(&db[..h], &labelled));
    // `found` turns to all ones at the first byte that is not zero, which must be 1; `at` counts the bytes up to it.
    let (mut found, mut at) = (0u8, 0usize);
    for &b in &db[h..] {
        let zero = ((u16::from(b).wrapping_sub(1)) >> 8) as u8;
        let one = ((u16::from(b ^ 1).wrapping_sub(1)) >> 8) as u8;
        wrong |= !found & !zero & !one;
        at += usize::from(!found & 1);
        found |= !zero;
    }
    wrong |= !found;
    if std::hint::black_box(wrong) != 0 {
        return Err(failed());
    }
    Ok(Secret(db[h + at..].to_vec()))
}

pub fn rsa_oaep(encrypt: bool, hash: Hash, label: &[u8], rsa: &Rsa, input: &[u8]) -> Result<Secret> {
    if !label.is_empty() {
        return oaep_labelled(encrypt, hash, label, rsa, input);
    }
    let key = rsa_key(rsa)?;
    let algorithm = unsafe {
        match hash {
            Hash::Sha1 => kSecKeyAlgorithmRSAEncryptionOAEPSHA1,
            Hash::Sha256 => kSecKeyAlgorithmRSAEncryptionOAEPSHA256,
            Hash::Sha384 => kSecKeyAlgorithmRSAEncryptionOAEPSHA384,
            Hash::Sha512 => kSecKeyAlgorithmRSAEncryptionOAEPSHA512,
        }
    };
    let d = data(input);
    let mut error: CFTypeRef = null();
    let out = take(unsafe {
        if encrypt {
            SecKeyCreateEncryptedData(key.0.0, algorithm, d.0, &mut error)
        } else {
            SecKeyCreateDecryptedData(key.0.0, algorithm, d.0, &mut error)
        }
    });
    release_error(error);
    out.ok_or_else(|| operation_error(if encrypt { "RSA-OAEP encryption failed." } else { "The data could not be decrypted (RSA-OAEP)." }))
}

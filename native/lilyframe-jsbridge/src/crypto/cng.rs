//! Windows: the primitives from CNG (`bcrypt.dll`, Windows 10 and later), declared by hand (`raw-dylib`: no import
//! library needed, MSVC or MinGW). Algorithm handles are opened once and shared (CNG allows it: nothing is set on them
//! after they are opened); key handles live for one operation and are destroyed when dropped.

use super::{Curve, Hash, Result, Rsa, Secret, count_system_key, data_error, not_supported, operation_error};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

type Handle = *mut c_void;

#[link(name = "bcrypt", kind = "raw-dylib")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(algorithm: *mut Handle, id: *const u16, implementation: *const u16, flags: u32) -> i32;
    fn BCryptSetProperty(object: Handle, property: *const u16, input: *const u8, input_length: u32, flags: u32) -> i32;
    fn BCryptGenRandom(algorithm: Handle, buffer: *mut u8, length: u32, flags: u32) -> i32;
    fn BCryptHash(algorithm: Handle, secret: *const u8, secret_length: u32, input: *const u8, input_length: u32, output: *mut u8, output_length: u32) -> i32;
    fn BCryptDeriveKeyPBKDF2(
        prf: Handle,
        password: *const u8,
        password_length: u32,
        salt: *const u8,
        salt_length: u32,
        iterations: u64,
        derived: *mut u8,
        derived_length: u32,
        flags: u32,
    ) -> i32;
    fn BCryptGenerateSymmetricKey(algorithm: Handle, key: *mut Handle, object: *mut u8, object_length: u32, secret: *const u8, secret_length: u32, flags: u32) -> i32;
    fn BCryptEncrypt(
        key: Handle,
        input: *const u8,
        input_length: u32,
        padding: *const c_void,
        iv: *mut u8,
        iv_length: u32,
        output: *mut u8,
        output_length: u32,
        result: *mut u32,
        flags: u32,
    ) -> i32;
    fn BCryptDecrypt(
        key: Handle,
        input: *const u8,
        input_length: u32,
        padding: *const c_void,
        iv: *mut u8,
        iv_length: u32,
        output: *mut u8,
        output_length: u32,
        result: *mut u32,
        flags: u32,
    ) -> i32;
    fn BCryptDestroyKey(key: Handle) -> i32;
    fn BCryptGenerateKeyPair(algorithm: Handle, key: *mut Handle, length: u32, flags: u32) -> i32;
    fn BCryptFinalizeKeyPair(key: Handle, flags: u32) -> i32;
    fn BCryptExportKey(key: Handle, export_key: Handle, blob_type: *const u16, output: *mut u8, output_length: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptImportKeyPair(algorithm: Handle, import_key: Handle, blob_type: *const u16, key: *mut Handle, input: *const u8, input_length: u32, flags: u32) -> i32;
    fn BCryptSignHash(key: Handle, padding: *const c_void, input: *const u8, input_length: u32, output: *mut u8, output_length: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptVerifySignature(key: Handle, padding: *const c_void, hash: *const u8, hash_length: u32, signature: *const u8, signature_length: u32, flags: u32) -> i32;
    fn BCryptSecretAgreement(private: Handle, public: Handle, secret: *mut Handle, flags: u32) -> i32;
    fn BCryptDeriveKey(secret: Handle, kdf: *const u16, parameters: *const c_void, derived: *mut u8, derived_length: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptDestroySecret(secret: Handle) -> i32;
    fn BCryptKeyDerivation(key: Handle, parameters: *const BufferDesc, derived: *mut u8, derived_length: u32, result: *mut u32, flags: u32) -> i32;
}

const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x2;
const BCRYPT_ALG_HANDLE_HMAC_FLAG: u32 = 0x8;
const BCRYPT_BLOCK_PADDING: u32 = 0x1;
const BCRYPT_PAD_PKCS1: u32 = 0x2;
const BCRYPT_PAD_OAEP: u32 = 0x4;
const BCRYPT_PAD_PSS: u32 = 0x8;
const STATUS_INVALID_SIGNATURE: i32 = 0xC000_A000_u32 as i32;
const STATUS_AUTH_TAG_MISMATCH: i32 = 0xC000_A002_u32 as i32;
const KDF_HKDF_INFO: u32 = 0x14;

#[repr(C)]
struct Buffer {
    length: u32,
    kind: u32,
    data: *mut c_void,
}

#[repr(C)]
struct BufferDesc {
    version: u32,
    count: u32,
    buffers: *mut Buffer,
}

#[repr(C)]
struct AuthInfo {
    size: u32,
    version: u32,
    nonce: *mut u8,
    nonce_length: u32,
    auth_data: *mut u8,
    auth_data_length: u32,
    tag: *mut u8,
    tag_length: u32,
    mac_context: *mut u8,
    mac_context_length: u32,
    aad_length: u32,
    data_length: u64,
    flags: u32,
}

#[repr(C)]
struct Pkcs1Info {
    algorithm: *const u16,
}

#[repr(C)]
struct PssInfo {
    algorithm: *const u16,
    salt: u32,
}

#[repr(C)]
struct OaepInfo {
    algorithm: *const u16,
    label: *mut u8,
    label_length: u32,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn check(status: i32, what: &str) -> Result<()> {
    if status >= 0 { Ok(()) } else { Err(operation_error(format!("{what} failed (NTSTATUS 0x{:08X}).", status as u32))) }
}

fn len32(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| operation_error("The data is too long."))
}

/// A slice's pointer, never null (CNG refuses a null pointer even with a zero length in places).
fn ptr(b: &[u8]) -> *const u8 {
    static ONE: [u8; 1] = [0];
    if b.is_empty() { ONE.as_ptr() } else { b.as_ptr() }
}

/// An algorithm handle, opened once for the process (0 when the system lacks the algorithm).
struct Provider {
    cell: OnceLock<usize>,
    id: &'static str,
    flags: u32,
    chaining: Option<&'static str>,
}

impl Provider {
    const fn new(id: &'static str, flags: u32, chaining: Option<&'static str>) -> Provider {
        Provider { cell: OnceLock::new(), id, flags, chaining }
    }

    fn get(&self) -> Result<Handle> {
        let h = *self.cell.get_or_init(|| unsafe {
            let mut h: Handle = null_mut();
            if BCryptOpenAlgorithmProvider(&mut h, wide(self.id).as_ptr(), null(), self.flags) < 0 {
                return 0;
            }
            if let Some(mode) = self.chaining {
                let value = wide(mode);
                if BCryptSetProperty(h, wide("ChainingMode").as_ptr(), value.as_ptr().cast(), (value.len() * 2) as u32, 0) < 0 {
                    return 0;
                }
            }
            h as usize
        });
        if h == 0 { Err(not_supported(format!("The system has no {} (CNG).", self.id))) } else { Ok(h as Handle) }
    }
}

static SHA: [Provider; 4] =
    [Provider::new("SHA1", 0, None), Provider::new("SHA256", 0, None), Provider::new("SHA384", 0, None), Provider::new("SHA512", 0, None)];
static HMAC: [Provider; 4] = [
    Provider::new("SHA1", BCRYPT_ALG_HANDLE_HMAC_FLAG, None),
    Provider::new("SHA256", BCRYPT_ALG_HANDLE_HMAC_FLAG, None),
    Provider::new("SHA384", BCRYPT_ALG_HANDLE_HMAC_FLAG, None),
    Provider::new("SHA512", BCRYPT_ALG_HANDLE_HMAC_FLAG, None),
];
static AES_ECB: Provider = Provider::new("AES", 0, Some("ChainingModeECB"));
static AES_CBC: Provider = Provider::new("AES", 0, Some("ChainingModeCBC"));
static AES_GCM: Provider = Provider::new("AES", 0, Some("ChainingModeGCM"));
static HKDF: Provider = Provider::new("HKDF", 0, None);
static ECDSA: [Provider; 3] = [Provider::new("ECDSA_P256", 0, None), Provider::new("ECDSA_P384", 0, None), Provider::new("ECDSA_P521", 0, None)];
static ECDH: [Provider; 3] = [Provider::new("ECDH_P256", 0, None), Provider::new("ECDH_P384", 0, None), Provider::new("ECDH_P521", 0, None)];
static RSA: Provider = Provider::new("RSA", 0, None);

fn hash_index(h: Hash) -> usize {
    h as usize
}

fn hash_id(h: Hash) -> Vec<u16> {
    wide(match h {
        Hash::Sha1 => "SHA1",
        Hash::Sha256 => "SHA256",
        Hash::Sha384 => "SHA384",
        Hash::Sha512 => "SHA512",
    })
}

/// A key handle, destroyed when dropped.
struct Key(Handle);

impl Key {
    fn new(h: Handle) -> Key {
        count_system_key(1);
        Key(h)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { BCryptDestroyKey(self.0) };
        count_system_key(-1);
    }
}

pub fn random(out: &mut [u8]) -> Result<()> {
    for chunk in out.chunks_mut(1 << 20) {
        let status = unsafe { BCryptGenRandom(null_mut(), chunk.as_mut_ptr(), chunk.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        check(status, "BCryptGenRandom")?;
    }
    Ok(())
}

pub fn digest(hash: Hash, data: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0u8; hash.len()];
    let status = unsafe { BCryptHash(SHA[hash_index(hash)].get()?, null(), 0, ptr(data), len32(data.len())?, out.as_mut_ptr(), out.len() as u32) };
    check(status, "BCryptHash")?;
    Ok(out)
}

pub fn hmac(hash: Hash, key: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    // HMAC pads its key with zeros to the block: an empty key is one zero byte (CNG refuses an empty secret).
    let key: &[u8] = if key.is_empty() { &[0] } else { key };
    let mut out = vec![0u8; hash.len()];
    let status =
        unsafe { BCryptHash(HMAC[hash_index(hash)].get()?, key.as_ptr(), len32(key.len())?, ptr(data), len32(data.len())?, out.as_mut_ptr(), out.len() as u32) };
    check(status, "BCryptHash (HMAC)")?;
    Ok(out)
}

/// Equal in constant time: every byte is looked at whatever differs (Windows has no such function to call).
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= std::hint::black_box(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

pub fn pbkdf2(hash: Hash, password: &[u8], salt: &[u8], iterations: u32, length: usize) -> Result<Secret> {
    let password: &[u8] = if password.is_empty() { &[0] } else { password };
    let mut out = Secret::try_zeroed(length)?;
    let status = unsafe {
        BCryptDeriveKeyPBKDF2(
            HMAC[hash_index(hash)].get()?,
            password.as_ptr(),
            len32(password.len())?,
            ptr(salt),
            len32(salt.len())?,
            iterations as u64,
            out.as_mut_ptr(),
            len32(length)?,
            0,
        )
    };
    check(status, "BCryptDeriveKeyPBKDF2")?;
    Ok(out)
}

/// HKDF by CNG's own (Windows 10 2004 and later), or else RFC 5869 over its HMAC.
pub fn hkdf(hash: Hash, ikm: &[u8], salt: &[u8], info: &[u8], length: usize) -> Result<Secret> {
    match hkdf_cng(hash, ikm, salt, info, length) {
        Ok(out) => Ok(out),
        Err(_) => super::hkdf_over_hmac(hash, ikm, salt, info, length),
    }
}

pub(super) fn hkdf_cng(hash: Hash, ikm: &[u8], salt: &[u8], info: &[u8], length: usize) -> Result<Secret> {
    if ikm.is_empty() {
        return Err(operation_error("CNG's HKDF takes no empty key."));
    }
    let mut h: Handle = null_mut();
    check(unsafe { BCryptGenerateSymmetricKey(HKDF.get()?, &mut h, null_mut(), 0, ikm.as_ptr(), len32(ikm.len())?, 0) }, "BCryptGenerateSymmetricKey (HKDF)")?;
    let key = Key::new(h);
    let id = hash_id(hash);
    check(
        unsafe { BCryptSetProperty(key.0, wide("HkdfHashAlgorithm").as_ptr(), id.as_ptr().cast(), (id.len() * 2) as u32, 0) },
        "BCryptSetProperty (HKDF hash)",
    )?;
    check(
        unsafe { BCryptSetProperty(key.0, wide("HkdfSaltAndFinalize").as_ptr(), ptr(salt), len32(salt.len())?, 0) },
        "BCryptSetProperty (HKDF salt)",
    )?;
    let mut buffer = Buffer { length: len32(info.len())?, kind: KDF_HKDF_INFO, data: ptr(info) as *mut c_void };
    let desc = BufferDesc { version: 0, count: 1, buffers: &mut buffer };
    let mut out = Secret::try_zeroed(length)?;
    let mut written = 0u32;
    check(unsafe { BCryptKeyDerivation(key.0, &desc, out.as_mut_ptr(), len32(length)?, &mut written, 0) }, "BCryptKeyDerivation (HKDF)")?;
    if written as usize != length {
        return Err(operation_error("CNG's HKDF gave another length."));
    }
    Ok(out)
}

fn symmetric(provider: &Provider, secret: &[u8]) -> Result<Key> {
    let mut h: Handle = null_mut();
    check(
        unsafe { BCryptGenerateSymmetricKey(provider.get()?, &mut h, null_mut(), 0, secret.as_ptr(), len32(secret.len())?, 0) },
        "BCryptGenerateSymmetricKey",
    )?;
    Ok(Key::new(h))
}

pub fn aes_ecb_encrypt(key: &[u8], blocks: &[u8]) -> Result<Secret> {
    let k = symmetric(&AES_ECB, key)?;
    let mut out = Secret::try_zeroed(blocks.len())?;
    let mut written = 0u32;
    let n = len32(blocks.len())?;
    check(
        unsafe { BCryptEncrypt(k.0, ptr(blocks), n, null(), null_mut(), 0, out.as_mut_ptr(), n, &mut written, 0) },
        "BCryptEncrypt (AES-ECB)",
    )?;
    Ok(out)
}

pub fn aes_cbc(encrypt: bool, key: &[u8], iv: &[u8], data: &[u8]) -> Result<Secret> {
    let k = symmetric(&AES_CBC, key)?;
    let mut iv = iv.to_vec();
    let capacity = if encrypt { data.len() / 16 * 16 + 16 } else { data.len() };
    let mut out = Secret::try_zeroed(capacity)?;
    let mut written = 0u32;
    let status = unsafe {
        let f = if encrypt { BCryptEncrypt } else { BCryptDecrypt };
        f(k.0, ptr(data), len32(data.len())?, null(), iv.as_mut_ptr(), 16, out.as_mut_ptr(), len32(capacity)?, &mut written, BCRYPT_BLOCK_PADDING)
    };
    if status < 0 {
        return Err(operation_error(if encrypt { "AES-CBC encryption failed." } else { "The data could not be decrypted (AES-CBC padding)." }));
    }
    out.truncate(written as usize);
    Ok(out)
}

fn gcm_info(iv: &[u8], aad: &[u8], tag: &mut [u8]) -> AuthInfo {
    AuthInfo {
        size: std::mem::size_of::<AuthInfo>() as u32,
        version: 1,
        nonce: iv.as_ptr() as *mut u8,
        nonce_length: iv.len() as u32,
        auth_data: if aad.is_empty() { null_mut() } else { aad.as_ptr() as *mut u8 },
        auth_data_length: aad.len() as u32,
        tag: tag.as_mut_ptr(),
        tag_length: tag.len() as u32,
        mac_context: null_mut(),
        mac_context_length: 0,
        aad_length: 0,
        data_length: 0,
        flags: 0,
    }
}

/// The ciphertext followed by a tag of `tag_length` bytes (12 to 16).
pub fn aes_gcm_encrypt(key: &[u8], iv: &[u8], aad: &[u8], data: &[u8], tag_length: usize) -> Result<Secret> {
    let k = symmetric(&AES_GCM, key)?;
    len32(aad.len())?;
    let mut out = Secret::try_zeroed(data.len() + tag_length)?;
    let (body, tag) = out.0.split_at_mut(data.len());
    let info = gcm_info(iv, aad, tag);
    let mut written = 0u32;
    let n = len32(data.len())?;
    check(
        unsafe { BCryptEncrypt(k.0, ptr(data), n, (&info as *const AuthInfo).cast(), null_mut(), 0, body.as_mut_ptr(), n, &mut written, 0) },
        "BCryptEncrypt (AES-GCM)",
    )?;
    Ok(out)
}

pub fn aes_gcm_decrypt(key: &[u8], iv: &[u8], aad: &[u8], ciphertext: &[u8], tag: &[u8]) -> Result<Secret> {
    let k = symmetric(&AES_GCM, key)?;
    len32(aad.len())?;
    let mut tag = tag.to_vec();
    let info = gcm_info(iv, aad, &mut tag);
    let mut out = Secret::try_zeroed(ciphertext.len())?;
    let mut written = 0u32;
    let n = len32(ciphertext.len())?;
    let status =
        unsafe { BCryptDecrypt(k.0, ptr(ciphertext), n, (&info as *const AuthInfo).cast(), null_mut(), 0, out.as_mut_ptr(), n, &mut written, 0) };
    if status == STATUS_AUTH_TAG_MISMATCH || status < 0 {
        super::wipe(&mut out);
        return Err(operation_error("The data is not authentic (AES-GCM tag)."));
    }
    Ok(out)
}

// ---- Elliptic curves: X9.63 forms in and out, BCRYPT_ECCKEY_BLOB inside. ----

fn ec_magic(curve: Curve, ecdh: bool, private: bool) -> u32 {
    let index = match curve {
        Curve::P256 => 1,
        Curve::P384 => 3,
        Curve::P521 => 5,
    } + private as u32;
    // 'ECS1'.. ECDSA, 'ECK1'.. ECDH: the digit is the last byte.
    let base = if ecdh { 0x004B_4345 } else { 0x0053_4345 };
    base | ((0x30 + index) << 24)
}

fn ec_provider(curve: Curve, ecdh: bool) -> &'static Provider {
    let i = curve as usize;
    if ecdh { &ECDH[i] } else { &ECDSA[i] }
}

/// A key from its X9.63 form: 04 || X || Y, then D for a private key.
fn ec_import(curve: Curve, ecdh: bool, x963: &[u8]) -> Result<Key> {
    let size = curve.size();
    let private = x963.len() == 1 + 3 * size;
    if x963.first() != Some(&4) || (x963.len() != 1 + 2 * size && !private) {
        return Err(data_error("The key is not a point of the curve."));
    }
    let mut blob = Secret(Vec::with_capacity(8 + 3 * size));
    blob.0.extend_from_slice(&ec_magic(curve, ecdh, private).to_le_bytes());
    blob.0.extend_from_slice(&(size as u32).to_le_bytes());
    blob.0.extend_from_slice(&x963[1..]);
    let kind = wide(if private { "ECCPRIVATEBLOB" } else { "ECCPUBLICBLOB" });
    let mut h: Handle = null_mut();
    let status = unsafe { BCryptImportKeyPair(ec_provider(curve, ecdh).get()?, null_mut(), kind.as_ptr(), &mut h, blob.as_ptr(), blob.len() as u32, 0) };
    if status < 0 {
        return Err(data_error("The key is not valid for its curve."));
    }
    Ok(Key::new(h))
}

fn export_blob(key: &Key, kind: &str) -> Result<Secret> {
    let kind = wide(kind);
    let mut n = 0u32;
    check(unsafe { BCryptExportKey(key.0, null_mut(), kind.as_ptr(), null_mut(), 0, &mut n, 0) }, "BCryptExportKey")?;
    let mut out = Secret::try_zeroed(n as usize)?;
    check(unsafe { BCryptExportKey(key.0, null_mut(), kind.as_ptr(), out.as_mut_ptr(), n, &mut n, 0) }, "BCryptExportKey")?;
    out.truncate(n as usize);
    Ok(out)
}

/// An ECCKEY blob back to X9.63.
fn ec_x963(blob: &[u8], size: usize, private: bool) -> Result<Secret> {
    let want = 8 + if private { 3 } else { 2 } * size;
    if blob.len() < want {
        return Err(operation_error("The system's key blob is shorter than expected."));
    }
    let mut out = Secret(Vec::with_capacity(want - 7));
    out.0.push(4);
    out.0.extend_from_slice(&blob[8..want]);
    Ok(out)
}

pub fn ec_generate(curve: Curve) -> Result<Secret> {
    let mut h: Handle = null_mut();
    check(unsafe { BCryptGenerateKeyPair(ec_provider(curve, false).get()?, &mut h, curve.bits() as u32, 0) }, "BCryptGenerateKeyPair (EC)")?;
    let key = Key::new(h);
    check(unsafe { BCryptFinalizeKeyPair(key.0, 0) }, "BCryptFinalizeKeyPair (EC)")?;
    ec_x963(&export_blob(&key, "ECCPRIVATEBLOB")?, curve.size(), true)
}

pub fn ec_check_public(curve: Curve, point: &[u8]) -> Result<()> {
    ec_import(curve, false, point).map(drop)
}

/// The public point of a private scalar: the scalar imported with a zero point, which CNG computes on import.
pub fn ec_public_of(curve: Curve, d: &[u8]) -> Result<Secret> {
    let size = curve.size();
    let mut x963 = Secret(vec![0u8; 1 + 2 * size]);
    x963[0] = 4;
    x963.0.extend_from_slice(d);
    let key = ec_import(curve, false, &x963).map_err(|_| data_error("The private key is not a scalar of the curve."))?;
    let public = ec_x963(&export_blob(&key, "ECCPUBLICBLOB")?, size, false)?;
    if public[1..].iter().all(|&b| b == 0) {
        return Err(not_supported("The system does not compute a public key from a private one."));
    }
    Ok(public)
}

pub fn ecdsa_sign(curve: Curve, digest: &[u8], private: &[u8]) -> Result<Vec<u8>> {
    let key = ec_import(curve, false, private)?;
    let mut out = vec![0u8; 2 * curve.size()];
    let mut written = 0u32;
    check(
        unsafe { BCryptSignHash(key.0, null(), digest.as_ptr(), digest.len() as u32, out.as_mut_ptr(), out.len() as u32, &mut written, 0) },
        "BCryptSignHash (ECDSA)",
    )?;
    out.truncate(written as usize);
    Ok(out)
}

pub fn ecdsa_verify(curve: Curve, digest: &[u8], public: &[u8], signature: &[u8]) -> Result<bool> {
    let key = ec_import(curve, false, public)?;
    let status = unsafe { BCryptVerifySignature(key.0, null(), digest.as_ptr(), digest.len() as u32, signature.as_ptr(), len32(signature.len())?, 0) };
    // STATUS_INVALID_SIGNATURE, or any other failure: not valid.
    let _ = STATUS_INVALID_SIGNATURE;
    Ok(status == 0)
}

struct SecretHandle(Handle);

impl Drop for SecretHandle {
    fn drop(&mut self) {
        unsafe { BCryptDestroySecret(self.0) };
        count_system_key(-1);
    }
}

/// The shared secret (the X coordinate, big-endian, the curve's size).
pub fn ecdh(curve: Curve, private: &[u8], public: &[u8]) -> Result<Secret> {
    let mine = ec_import(curve, true, private)?;
    let theirs = ec_import(curve, true, public)?;
    let mut h: Handle = null_mut();
    check(unsafe { BCryptSecretAgreement(mine.0, theirs.0, &mut h, 0) }, "BCryptSecretAgreement")?;
    count_system_key(1);
    let secret = SecretHandle(h);
    let kdf = wide("TRUNCATE"); // BCRYPT_KDF_RAW_SECRET: the secret itself, little-endian
    let mut n = 0u32;
    check(unsafe { BCryptDeriveKey(secret.0, kdf.as_ptr(), null(), null_mut(), 0, &mut n, 0) }, "BCryptDeriveKey")?;
    let mut out = Secret::try_zeroed(n as usize)?;
    check(unsafe { BCryptDeriveKey(secret.0, kdf.as_ptr(), null(), out.as_mut_ptr(), n, &mut n, 0) }, "BCryptDeriveKey")?;
    out.truncate(n as usize);
    out.reverse();
    Ok(out)
}

// ---- RSA: PKCS #1 numbers in and out, BCRYPT_RSAKEY_BLOB inside. ----

const RSA_PUBLIC_MAGIC: u32 = 0x3141_5352; // RSA1
const RSA_PRIVATE_MAGIC: u32 = 0x3241_5352; // RSA2
const RSA_FULL_PRIVATE_MAGIC: u32 = 0x3341_5352; // RSA3

/// `v` left-padded with zeros to `n` bytes, appended (no temporary copy).
fn put_padded(out: &mut Vec<u8>, v: &[u8], n: usize) {
    out.resize(out.len() + n.saturating_sub(v.len()), 0);
    out.extend_from_slice(&v[v.len().saturating_sub(n)..]);
}

fn rsa_import(rsa: &Rsa) -> Result<Key> {
    let private = rsa.is_private();
    let (cn, cp, cq) = (rsa.n.len(), rsa.p.len(), rsa.q.len());
    let mut blob = Secret(Vec::with_capacity(24 + rsa.e.len() + 2 * cn + 3 * cp + 2 * cq));
    for v in [
        if private { RSA_FULL_PRIVATE_MAGIC } else { RSA_PUBLIC_MAGIC },
        rsa.modulus_bits() as u32,
        rsa.e.len() as u32,
        cn as u32,
        if private { cp as u32 } else { 0 },
        if private { cq as u32 } else { 0 },
    ] {
        blob.0.extend_from_slice(&v.to_le_bytes());
    }
    blob.0.extend_from_slice(&rsa.e);
    blob.0.extend_from_slice(&rsa.n);
    if private {
        if rsa.dp.len() > cp || rsa.dq.len() > cq || rsa.qi.len() > cp || rsa.d.len() > cn {
            return Err(data_error("The RSA private key's numbers do not fit its primes."));
        }
        for (v, n) in [(&rsa.p, cp), (&rsa.q, cq), (&rsa.dp, cp), (&rsa.dq, cq), (&rsa.qi, cp), (&rsa.d, cn)] {
            put_padded(&mut blob.0, v, n);
        }
    }
    let kind = wide(if private { "RSAFULLPRIVATEBLOB" } else { "RSAPUBLICBLOB" });
    let mut h: Handle = null_mut();
    let status = unsafe { BCryptImportKeyPair(RSA.get()?, null_mut(), kind.as_ptr(), &mut h, blob.as_ptr(), len32(blob.len())?, 0) };
    if status < 0 {
        return Err(data_error("The RSA key is not valid."));
    }
    Ok(Key::new(h))
}

/// An RSA key the system takes. A private key's other numbers are computed by CNG from e, n, p and q (an
/// RSAPRIVATEBLOB, exported again whole) and must be the ones given: CNG would take a full blob whose numbers disagree
/// and sign right all the same (it checks its CRT result and computes again without it).
pub fn rsa_check(rsa: &Rsa) -> Result<()> {
    if !rsa.is_private() {
        return rsa_import(rsa).map(drop);
    }
    let (cn, cp, cq) = (rsa.n.len(), rsa.p.len(), rsa.q.len());
    let mut blob = Secret(Vec::with_capacity(24 + rsa.e.len() + cn + cp + cq));
    for v in [RSA_PRIVATE_MAGIC, rsa.modulus_bits() as u32, rsa.e.len() as u32, cn as u32, cp as u32, cq as u32] {
        blob.0.extend_from_slice(&v.to_le_bytes());
    }
    for v in [&rsa.e, &rsa.n, &rsa.p, &rsa.q] {
        blob.0.extend_from_slice(v);
    }
    let kind = wide("RSAPRIVATEBLOB");
    let mut h: Handle = null_mut();
    let status = unsafe { BCryptImportKeyPair(RSA.get()?, null_mut(), kind.as_ptr(), &mut h, blob.as_ptr(), len32(blob.len())?, 0) };
    if status < 0 {
        return Err(data_error("The RSA key is not valid."));
    }
    let key = Key::new(h);
    let computed = rsa_of_full_blob(&export_blob(&key, "RSAFULLPRIVATEBLOB")?)?;
    let same = |a: &[u8], b: &[u8]| constant_time_eq(&super::der::trim(a), &super::der::trim(b));
    // d is not compared: CNG and OpenSSL choose different valid ones (modulo phi(n) or lambda(n)); dp, dq and qi are
    // the same whichever d.
    if !(same(&computed.n, &rsa.n) && same(&computed.dp, &rsa.dp) && same(&computed.dq, &rsa.dq) && same(&computed.qi, &rsa.qi)) {
        return Err(data_error("The RSA private key's numbers do not agree."));
    }
    Ok(())
}

/// The numbers of an RSAFULLPRIVATEBLOB.
fn rsa_of_full_blob(blob: &[u8]) -> Result<Rsa> {
    if blob.len() < 24 {
        return Err(operation_error("The system's RSA blob is too short."));
    }
    let field = |i: usize| u32::from_le_bytes([blob[i], blob[i + 1], blob[i + 2], blob[i + 3]]) as usize;
    let (ce, cn, cp, cq) = (field(8), field(12), field(16), field(20));
    let mut at = 24;
    let mut take = |n: usize| -> Result<Vec<u8>> {
        let v = blob.get(at..at + n).ok_or_else(|| operation_error("The system's RSA blob is too short."))?;
        at += n;
        Ok(super::der::trim(v))
    };
    Ok(Rsa { e: take(ce)?, n: take(cn)?, p: take(cp)?, q: take(cq)?, dp: take(cp)?, dq: take(cq)?, qi: take(cp)?, d: take(cn)? })
}

pub fn rsa_generate(bits: u32, e: &[u8]) -> Result<Rsa> {
    if e != [1, 0, 1] {
        return Err(not_supported("Only the public exponent 65537 is supported (CNG's)."));
    }
    if !(512..=16384).contains(&bits) || bits % 64 != 0 {
        return Err(operation_error("The modulus length is not one the system generates (512 to 16384, by 64)."));
    }
    let mut h: Handle = null_mut();
    check(unsafe { BCryptGenerateKeyPair(RSA.get()?, &mut h, bits, 0) }, "BCryptGenerateKeyPair (RSA)")?;
    let key = Key::new(h);
    check(unsafe { BCryptFinalizeKeyPair(key.0, 0) }, "BCryptFinalizeKeyPair (RSA)")?;
    rsa_of_full_blob(&export_blob(&key, "RSAFULLPRIVATEBLOB")?)
}

pub fn rsa_sign(hash: Hash, pss_salt: Option<u32>, digest: &[u8], rsa: &Rsa) -> Result<Vec<u8>> {
    let key = rsa_import(rsa)?;
    let id = hash_id(hash);
    let pkcs1 = Pkcs1Info { algorithm: id.as_ptr() };
    let pss = PssInfo { algorithm: id.as_ptr(), salt: pss_salt.unwrap_or(0) };
    let (info, flags): (*const c_void, u32) =
        if pss_salt.is_some() { ((&pss as *const PssInfo).cast(), BCRYPT_PAD_PSS) } else { ((&pkcs1 as *const Pkcs1Info).cast(), BCRYPT_PAD_PKCS1) };
    let mut out = vec![0u8; rsa.n.len()];
    let mut written = 0u32;
    let status = unsafe { BCryptSignHash(key.0, info, digest.as_ptr(), digest.len() as u32, out.as_mut_ptr(), out.len() as u32, &mut written, flags) };
    if status < 0 {
        return Err(operation_error("The RSA signature could not be made (a salt too long for the key?)."));
    }
    out.truncate(written as usize);
    Ok(out)
}

pub fn rsa_verify(hash: Hash, pss_salt: Option<u32>, digest: &[u8], rsa: &Rsa, signature: &[u8]) -> Result<bool> {
    let key = rsa_import(rsa)?;
    let id = hash_id(hash);
    let pkcs1 = Pkcs1Info { algorithm: id.as_ptr() };
    let pss = PssInfo { algorithm: id.as_ptr(), salt: pss_salt.unwrap_or(0) };
    let (info, flags): (*const c_void, u32) =
        if pss_salt.is_some() { ((&pss as *const PssInfo).cast(), BCRYPT_PAD_PSS) } else { ((&pkcs1 as *const Pkcs1Info).cast(), BCRYPT_PAD_PKCS1) };
    let status = unsafe { BCryptVerifySignature(key.0, info, digest.as_ptr(), digest.len() as u32, ptr(signature), len32(signature.len())?, flags) };
    Ok(status == 0)
}

pub fn rsa_oaep(encrypt: bool, hash: Hash, label: &[u8], rsa: &Rsa, data: &[u8]) -> Result<Secret> {
    let key = rsa_import(rsa)?;
    let id = hash_id(hash);
    let info = OaepInfo { algorithm: id.as_ptr(), label: if label.is_empty() { null_mut() } else { label.as_ptr() as *mut u8 }, label_length: len32(label.len())? };
    let mut out = Secret::try_zeroed(rsa.n.len())?;
    let mut written = 0u32;
    let status = unsafe {
        let f = if encrypt { BCryptEncrypt } else { BCryptDecrypt };
        f(key.0, ptr(data), len32(data.len())?, (&info as *const OaepInfo).cast(), null_mut(), 0, out.as_mut_ptr(), out.len() as u32, &mut written, BCRYPT_PAD_OAEP)
    };
    if status < 0 {
        return Err(operation_error(if encrypt { "RSA-OAEP encryption failed (the data too long for the key?)." } else { "The data could not be decrypted (RSA-OAEP)." }));
    }
    out.truncate(written as usize);
    Ok(out)
}

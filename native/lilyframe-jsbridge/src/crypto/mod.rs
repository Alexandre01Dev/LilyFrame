//! Web Crypto for the bridge: what `crypto.getRandomValues`, `crypto.randomUUID` and `crypto.subtle` (the JS surface in
//! `src/dom/js/076-crypto.js`) ask of the native side through `__dom.crypto(op, params, ...bytes)`. Both hosts (the C#
//! host, FrogLight) get it from this library with no code of their own.
//!
//! # Threat model
//!
//! - **The page's JavaScript is not trusted.** It runs in the same realm as the JS surface and can replace any built-in
//!   (`JSON.parse`, `Uint8Array.prototype.slice`, `Promise.prototype.then`, getters on the objects it passes in). So no
//!   key material ever lives in the JS heap: keys are kept here, in a store per realm and worker, and a `CryptoKey`
//!   stands for a handle (64 random bits, in a WeakMap the page cannot reach) useless outside its store. What a key can
//!   be used for is decided here again, whatever the surface sent: its algorithm, its usages (`usages`), its type, and `extractable`, which only `export` and
//!   `wrap` read; a structured clone copies a key from store to store natively (its bytes never in the JS heap), and
//!   IndexedDB does not keep CryptoKeys yet (no sealed records until they can be bound to an origin and a key the
//!   system keeps: DPAPI, the Keychain).
//! - **What is protected:** the keys, non-extractable ones above all; the plaintexts and the derived secrets on their way
//!   (each buffer holding one is wiped when dropped: `Secret`); the system's key handles (destroyed when dropped).
//! - **Inputs are hostile:** every format (raw, spki, pkcs8, jwk) and every parameter is checked here; malformed input
//!   gives a `DataError` or `OperationError`, never a panic (a panic is caught at the C boundary all the same) and no
//!   unsafe access (the DER and JSON readers are safe Rust over slices).
//! - **The primitives are the system's:** CNG (`bcrypt.dll`) on Windows, CommonCrypto and Security.framework on macOS,
//!   called through declarations written by hand. No cryptography is written here. Built here from the system's
//!   primitives: AES-CTR's counter as Web Crypto counts it (over AES-ECB), AES-GCM's 32- and 64-bit tags (the system's
//!   full tag, truncated; on decryption the plaintext from the counter and the tag computed again), HKDF on macOS (over
//!   CCHmac: RFC 5869's extract and expand). Randomness comes only from the system's CSPRNG (`BCryptGenRandom` with
//!   the system-preferred RNG, `CCRandomGenerateBytes`); signatures are verified by the system; an HMAC is compared in
//!   constant time (`timingsafe_bcmp` on macOS; on Windows, which has none, a loop without early exit).
//! - **The secure context is not the page's to decide:** the host's first `__lily_load` decides the top's (a page's own
//!   `__lily_load` can only lower it, its workers with it), a parent decides its iframe's as it makes the realm, and a
//!   realm is never secure before; every `crypto.subtle` method and `randomUUID` checks it at each call.
//! - **A page cannot stall the bridge or the process:** RSA generation and PBKDF2 run as jobs on threads of their own
//!   (MAX_WORLD_JOBS a world, MAX_PROCESS_JOBS the process, counted until their threads end); the sizes a page gives are
//!   capped (a key, an import, PBKDF2's work and output, a world's store), and an allocation it sizes fails as an error.
//! - **No secret in a message:** errors say what is wrong with an input (its length, its kind), never its bytes; nothing
//!   here logs.
//! - **Not covered:** side channels of the system's primitives themselves; the memory the JS engine keeps of a result a
//!   page asked for (a decryption's plaintext, an exported key) — the page owns those; a process that can read this
//!   process's memory.

mod der;
mod json;

#[cfg(windows)]
mod cng;
#[cfg(windows)]
use cng as os;
// macOS: Security.framework and CommonCrypto (apple.rs). It was off until its tests had run on a Mac, the audit
// (2026-11-25) having found that two of this module's guarantees rest on behaviours nobody had seen there: they ran on
// macOS 27 on 2026-12-21, and both hold (SecKeyCreateWithData refuses a point off the curve, CCCryptorGCMOneshotDecrypt
// checks the tag). A third did not: CommonCrypto accepts any PKCS#7 padding (`aes_cbc` checks it).
#[cfg(any(target_os = "macos", lfcrypto_apple_check))]
#[cfg_attr(lfcrypto_apple_check, allow(dead_code))]
mod apple;
#[cfg(target_os = "macos")]
use apple as os;
#[cfg(not(any(windows, target_os = "macos")))]
mod none;
#[cfg(not(any(windows, target_os = "macos")))]
use none as os;

pub use der::Rsa;
use json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::Ordering;

/// A DOMException: its name, and a message that never holds key material or data.
pub type Error = (&'static str, String);
pub type Result<T> = std::result::Result<T, Error>;

pub fn data_error(message: impl Into<String>) -> Error {
    ("DataError", message.into())
}
pub fn operation_error(message: impl Into<String>) -> Error {
    ("OperationError", message.into())
}
pub fn not_supported(message: impl Into<String>) -> Error {
    ("NotSupportedError", message.into())
}
fn access_error(message: impl Into<String>) -> Error {
    ("InvalidAccessError", message.into())
}
fn syntax_error(message: impl Into<String>) -> Error {
    ("SyntaxError", message.into())
}
fn type_error(message: impl Into<String>) -> Error {
    ("TypeError", message.into())
}

thread_local! {
    /// The system's key handles alive now on this thread (the backends count them; an operation makes and destroys its
    /// own on its thread): the tests check they go back to zero.
    pub static LIVE_SYSTEM_KEYS: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    /// The bytes wiped so far on this thread (the tests check a key's are).
    pub static WIPED_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn count_system_key(delta: isize) {
    LIVE_SYSTEM_KEYS.with(|c| c.set(c.get() + delta));
}

/// Bytes that are wiped when dropped: keys, plaintexts, derived secrets.
#[derive(Default)]
pub struct Secret(pub Vec<u8>);

impl Secret {
    pub fn new(v: Vec<u8>) -> Secret {
        Secret(v)
    }
    pub fn zeroed(n: usize) -> Secret {
        Secret(vec![0; n])
    }
    /// `n` zero bytes, or an OperationError when they cannot be had (no abort on a size a page chose).
    pub fn try_zeroed(n: usize) -> Result<Secret> {
        let mut v = Vec::new();
        v.try_reserve_exact(n).map_err(|_| operation_error("Not enough memory for the operation."))?;
        v.resize(n, 0);
        Ok(Secret(v))
    }
    /// Cuts to `n` bytes, the cut ones wiped.
    pub fn truncate(&mut self, n: usize) {
        if n < self.0.len() {
            wipe(&mut self.0[n..]);
            self.0.truncate(n);
        }
    }
}

impl Clone for Secret {
    fn clone(&self) -> Secret {
        Secret(self.0.clone())
    }
}

impl std::ops::Deref for Secret {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl std::ops::DerefMut for Secret {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
        // And what lies past the length in the allocation (a truncation's or a growth's leftovers).
        for b in self.0.spare_capacity_mut() {
            // SAFETY: a valid, aligned, exclusive slot of the allocation.
            unsafe { std::ptr::write_volatile(b.as_mut_ptr(), 0) };
        }
        std::sync::atomic::compiler_fence(Ordering::SeqCst);
    }
}

#[cfg(test)]
thread_local! {
    /// Makes the system's generator fail on this thread (the tests of the failure path).
    pub static FAIL_RANDOM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The system's CSPRNG, the only source of randomness here (a test may make it fail).
fn system_random(out: &mut [u8]) -> Result<()> {
    #[cfg(test)]
    if FAIL_RANDOM.with(|f| f.get()) {
        return Err(operation_error("The system's random generator failed."));
    }
    os::random(out)
}

/// The most getRandomValues gives at a time (Web Crypto's quota).
pub const RANDOM_QUOTA: usize = 65536;

/// getRandomValues: the view's own bytes (the glue gives its memory, read from its internal slots), within the quota.
pub fn fill(out: &mut [u8]) -> Result<()> {
    if out.len() > RANDOM_QUOTA {
        return Err(("QuotaExceededError", "getRandomValues takes at most 65536 bytes at a time.".into()));
    }
    system_random(out)
}

/// Writes zeros the compiler may not remove.
pub fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // SAFETY: a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(Ordering::SeqCst);
    WIPED_BYTES.with(|c| c.set(c.get() + bytes.len()));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

/// The digest of `data`; None where the system gives none.
pub(crate) fn digest(hash: Hash, data: &[u8]) -> Option<Vec<u8>> {
    os::digest(hash, data).ok()
}

impl Hash {
    fn parse(name: &str) -> Result<Hash> {
        match name {
            "SHA-1" => Ok(Hash::Sha1),
            "SHA-256" => Ok(Hash::Sha256),
            "SHA-384" => Ok(Hash::Sha384),
            "SHA-512" => Ok(Hash::Sha512),
            _ => Err(not_supported("The hash is not one Web Crypto knows (SHA-1, SHA-256, SHA-384, SHA-512).")),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Hash::Sha1 => "SHA-1",
            Hash::Sha256 => "SHA-256",
            Hash::Sha384 => "SHA-384",
            Hash::Sha512 => "SHA-512",
        }
    }
    pub fn len(self) -> usize {
        match self {
            Hash::Sha1 => 20,
            Hash::Sha256 => 32,
            Hash::Sha384 => 48,
            Hash::Sha512 => 64,
        }
    }
    fn block_bits(self) -> u32 {
        match self {
            Hash::Sha1 | Hash::Sha256 => 512,
            Hash::Sha384 | Hash::Sha512 => 1024,
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Hash::Sha1 => "1",
            Hash::Sha256 => "256",
            Hash::Sha384 => "384",
            Hash::Sha512 => "512",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Curve {
    P256,
    P384,
    P521,
}

impl Curve {
    fn parse(name: &str) -> Result<Curve> {
        match name {
            "P-256" => Ok(Curve::P256),
            "P-384" => Ok(Curve::P384),
            "P-521" => Ok(Curve::P521),
            _ => Err(not_supported("The named curve is not one Web Crypto knows (P-256, P-384, P-521).")),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Curve::P256 => "P-256",
            Curve::P384 => "P-384",
            Curve::P521 => "P-521",
        }
    }
    /// A coordinate's or the private scalar's length in bytes.
    pub fn size(self) -> usize {
        match self {
            Curve::P256 => 32,
            Curve::P384 => 48,
            Curve::P521 => 66,
        }
    }
    /// The order of its base point (SEC 2): a private scalar is less.
    #[rustfmt::skip]
    fn order(self) -> &'static [u8] {
        match self {
            Curve::P256 => &[
                0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xbc, 0xe6,
                0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63, 0x25, 0x51,
            ],
            Curve::P384 => &[
                0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
                0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc7, 0x63, 0x4d, 0x81, 0xf4, 0x37, 0x2d, 0xdf, 0x58, 0x1a, 0x0d, 0xb2,
                0x48, 0xb0, 0xa7, 0x7a, 0xec, 0xec, 0x19, 0x6a, 0xcc, 0xc5, 0x29, 0x73,
            ],
            Curve::P521 => &[
                0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
                0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfa, 0x51, 0x86,
                0x87, 0x83, 0xbf, 0x2f, 0x96, 0x6b, 0x7f, 0xcc, 0x01, 0x48, 0xf7, 0x09, 0xa5, 0xd0, 0x3b, 0xb5, 0xc9, 0xb8,
                0x89, 0x9c, 0x47, 0xae, 0xbb, 0x6f, 0xb7, 0x1e, 0x91, 0x38, 0x64, 0x09,
            ],
        }
    }
    pub fn bits(self) -> usize {
        match self {
            Curve::P256 => 256,
            Curve::P384 => 384,
            Curve::P521 => 521,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Alg {
    AesCtr,
    AesCbc,
    AesGcm,
    Hmac,
    Pbkdf2,
    Hkdf,
    Ecdsa,
    Ecdh,
    RsassaPkcs1,
    RsaPss,
    RsaOaep,
}

const ALGS: [(Alg, &str); 11] = [
    (Alg::AesCtr, "AES-CTR"),
    (Alg::AesCbc, "AES-CBC"),
    (Alg::AesGcm, "AES-GCM"),
    (Alg::Hmac, "HMAC"),
    (Alg::Pbkdf2, "PBKDF2"),
    (Alg::Hkdf, "HKDF"),
    (Alg::Ecdsa, "ECDSA"),
    (Alg::Ecdh, "ECDH"),
    (Alg::RsassaPkcs1, "RSASSA-PKCS1-v1_5"),
    (Alg::RsaPss, "RSA-PSS"),
    (Alg::RsaOaep, "RSA-OAEP"),
];

impl Alg {
    fn parse(name: &str) -> Result<Alg> {
        ALGS.iter()
            .find(|(_, n)| *n == name)
            .map(|(a, _)| *a)
            .ok_or_else(|| not_supported("The algorithm is not supported for this operation."))
    }
    fn name(self) -> &'static str {
        ALGS.iter().find(|(a, _)| *a == self).unwrap().1
    }
    fn is_aes(self) -> bool {
        matches!(self, Alg::AesCtr | Alg::AesCbc | Alg::AesGcm)
    }
    fn is_rsa(self) -> bool {
        matches!(self, Alg::RsassaPkcs1 | Alg::RsaPss | Alg::RsaOaep)
    }
    fn is_ec(self) -> bool {
        matches!(self, Alg::Ecdsa | Alg::Ecdh)
    }
}

// Key usages, in the order Web Crypto lists them (a key's `usages` come out in it).
const ENCRYPT: u8 = 1;
const DECRYPT: u8 = 2;
const SIGN: u8 = 4;
const VERIFY: u8 = 8;
const DERIVE_KEY: u8 = 16;
const DERIVE_BITS: u8 = 32;
const WRAP_KEY: u8 = 64;
const UNWRAP_KEY: u8 = 128;
const USAGES: [(u8, &str); 8] = [
    (ENCRYPT, "encrypt"),
    (DECRYPT, "decrypt"),
    (SIGN, "sign"),
    (VERIFY, "verify"),
    (DERIVE_KEY, "deriveKey"),
    (DERIVE_BITS, "deriveBits"),
    (WRAP_KEY, "wrapKey"),
    (UNWRAP_KEY, "unwrapKey"),
];

fn usages_of(v: Option<&Value>) -> Result<u8> {
    let mut mask = 0;
    if let Some(Value::Array(items)) = v {
        for item in items {
            let name = item.as_str().ok_or_else(|| type_error("A usage is not a string."))?;
            let bit = USAGES.iter().find(|(_, n)| *n == name).ok_or_else(|| type_error("A usage is not a KeyUsage."))?.0;
            mask |= bit;
        }
    }
    Ok(mask)
}

fn usages_json(mask: u8) -> String {
    let names: Vec<String> = USAGES.iter().filter(|(b, _)| mask & b != 0).map(|(_, n)| format!("\"{n}\"")).collect();
    format!("[{}]", names.join(","))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Secret,
    Public,
    Private,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Secret => "secret",
            Kind::Public => "public",
            Kind::Private => "private",
        }
    }
}

/// A key as the store keeps it. Its material: the raw bytes of a secret key, an EC key's X9.63 form (04 || X || Y,
/// then D for a private key), an RSA key's PKCS #1 DER.
#[derive(Clone)]
struct Key {
    kind: Kind,
    alg: Alg,
    hash: Option<Hash>,
    curve: Option<Curve>,
    /// AES and HMAC: the key's length in bits.
    bits: u32,
    extractable: bool,
    usages: u8,
    material: Secret,
}

impl Key {
    fn rsa(&self) -> Result<Rsa> {
        Rsa::from_pkcs1(&self.material, self.kind == Kind::Private)
    }

    fn curve(&self) -> Curve {
        self.curve.unwrap_or(Curve::P256)
    }

    fn hash(&self) -> Hash {
        self.hash.unwrap_or(Hash::Sha256)
    }

    fn algorithm_json(&self) -> String {
        let name = self.alg.name();
        match self.alg {
            Alg::AesCtr | Alg::AesCbc | Alg::AesGcm => format!("{{\"name\":\"{name}\",\"length\":{}}}", self.bits),
            Alg::Hmac => format!("{{\"name\":\"{name}\",\"hash\":{{\"name\":\"{}\"}},\"length\":{}}}", self.hash().name(), self.bits),
            Alg::Ecdsa | Alg::Ecdh => format!("{{\"name\":\"{name}\",\"namedCurve\":\"{}\"}}", self.curve().name()),
            Alg::RsassaPkcs1 | Alg::RsaPss | Alg::RsaOaep => {
                let rsa = self.rsa().unwrap_or_default();
                let e: Vec<String> = rsa.e.iter().map(|b| b.to_string()).collect();
                format!(
                    "{{\"name\":\"{name}\",\"modulusLength\":{},\"publicExponent\":[{}],\"hash\":{{\"name\":\"{}\"}}}}",
                    rsa.modulus_bits(),
                    e.join(","),
                    self.hash().name()
                )
            }
            Alg::Pbkdf2 | Alg::Hkdf => format!("{{\"name\":\"{name}\"}}"),
        }
    }

    /// What the surface makes its CryptoKey of: the handle (a string), its attributes.
    fn describe(&self, handle: u64) -> String {
        format!(
            "{{\"h\":\"{handle:016x}\",\"type\":\"{}\",\"extractable\":{},\"algorithm\":{},\"usages\":{}}}",
            self.kind.name(),
            self.extractable,
            self.algorithm_json(),
            usages_json(self.usages)
        )
    }
}

// ---- The stores: a surface's keys, by handle. ----
//
// A store belongs to one surface of one world: a window's realm (an iframe's realm has its own) or a worker's scope,
// named by a token the surface draws at start (a UUID) and passes with each call. A handle is 64 random bits: neither
// a realm nor a page can name another's keys, nor guess its own's.

/// Where a call's keys are: its world, and its surface's store.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Place {
    world: usize,
    store: String,
}

#[derive(Default)]
struct Stores {
    stores: HashMap<Place, HashMap<u64, Arc<Key>>>,
    /// Per world: (bytes of key material, keys).
    usage: HashMap<usize, (usize, usize)>,
}

/// The most key material one key holds (an HMAC key's, an RSA key's DER): 64 KiB.
pub const MAX_KEY_BYTES: usize = 65536;
/// The most a world's stores hold together: 16 MiB of key material, 100,000 keys.
pub const MAX_WORLD_KEY_BYTES: usize = 16 << 20;
pub const MAX_WORLD_KEYS: usize = 100_000;

fn with_stores<R>(f: impl FnOnce(&mut Stores) -> R) -> R {
    static STORES: Mutex<Option<Stores>> = Mutex::new(None);
    // A poisoned lock still holds consistent maps (nothing panics while holding it): go on.
    let mut guard = STORES.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Stores::default))
}

fn random_handle() -> Result<u64> {
    let mut b = [0u8; 8];
    system_random(&mut b)?;
    Ok(u64::from_le_bytes(b) | 1)
}

fn store_put(place: &Place, key: Key) -> Result<u64> {
    let size = key.material.len();
    let mut h = random_handle()?;
    with_stores(|s| {
        let (bytes, count) = s.usage.get(&place.world).copied().unwrap_or((0, 0));
        if bytes + size > MAX_WORLD_KEY_BYTES || count + 1 > MAX_WORLD_KEYS {
            return Err(operation_error("The page's Web Crypto key store is full."));
        }
        let store = s.stores.entry(place.clone()).or_default();
        while store.contains_key(&h) {
            h = h.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        }
        store.insert(h, Arc::new(key));
        s.usage.insert(place.world, (bytes + size, count + 1));
        Ok(h)
    })
}

fn store_get(place: &Place, handle: u64) -> Result<Arc<Key>> {
    with_stores(|s| s.stores.get(place).and_then(|st| st.get(&handle)).cloned())
        .ok_or_else(|| type_error("The key is not a CryptoKey of this realm."))
}

fn store_remove(place: &Place, handle: u64) {
    let key = with_stores(|s| {
        let key = s.stores.get_mut(place).and_then(|st| st.remove(&handle));
        if let Some(k) = &key {
            if let Some(u) = s.usage.get_mut(&place.world) {
                *u = (u.0.saturating_sub(k.material.len()), u.1.saturating_sub(1));
            }
        }
        key
    });
    drop(key);
}

/// Forgets (and wipes) every key of a world, and its pending jobs: called before the world is freed.
pub fn release_world(world: usize) {
    let dropped = with_stores(|s| {
        s.usage.remove(&world);
        let places: Vec<Place> = s.stores.keys().filter(|p| p.world == world).cloned().collect();
        places.into_iter().filter_map(|p| s.stores.remove(&p)).collect::<Vec<_>>()
    });
    drop(dropped);
    let jobs = with_jobs(|j| {
        let ids: Vec<u64> = j.iter().filter(|(_, job)| job.world == world).map(|(id, _)| *id).collect();
        ids.into_iter().filter_map(|id| j.remove(&id)).collect::<Vec<_>>()
    });
    // (a job's thread runs to its end; its result is dropped, and wiped)
    drop(jobs);
}

/// How many keys a world's stores hold together (the tests check a released key is gone).
pub fn stored_keys(world: usize) -> usize {
    with_stores(|s| s.stores.iter().filter(|(p, _)| p.world == world).map(|(_, st)| st.len()).sum())
}

/// Every key material of a world's stores (the tests look for it in what a page saw).
#[cfg(test)]
fn world_materials(world: usize) -> Vec<Vec<u8>> {
    with_stores(|s| s.stores.iter().filter(|(p, _)| p.world == world).flat_map(|(_, st)| st.values().map(|k| k.material.to_vec())).collect())
}

// ---- The calls. ----

struct Args<'a> {
    list: &'a [&'a [u8]],
}

impl<'a> Args<'a> {
    fn bytes(&self, i: usize) -> &'a [u8] {
        self.list.get(i).copied().unwrap_or(&[])
    }
    fn json(&self, i: usize) -> Result<Value> {
        json::parse(self.bytes(i)).map_err(|_| type_error("The parameters are not valid."))
    }
    fn text(&self, i: usize) -> &'a str {
        std::str::from_utf8(self.bytes(i)).unwrap_or("")
    }
}

fn member_str<'v>(p: &'v Value, name: &str) -> Result<&'v str> {
    p.get(name).and_then(Value::as_str).ok_or_else(|| type_error(format!("The parameter {name} is missing.")))
}

fn member_u32(p: &Value, name: &str) -> Result<Option<u32>> {
    match p.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) if *n >= 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0 => Ok(Some(*n as u32)),
        _ => Err(type_error(format!("The parameter {name} is not an unsigned long."))),
    }
}

fn member_bool(p: &Value, name: &str) -> bool {
    matches!(p.get(name), Some(Value::Bool(true)))
}

fn hash_of(p: &Value) -> Result<Hash> {
    Hash::parse(member_str(p, "hash")?)
}

/// A call's place: its world, and the store its parameters name ("store"; the default one when none, as the tests use).
fn place_of(world: usize, p: &Value) -> Place {
    Place { world, store: p.get("store").and_then(Value::as_str).unwrap_or("").to_string() }
}

/// What a call gives back: bytes (ArrayBuffers), or a text (a key's description, a JWK, a UUID, a job's id).
pub enum Reply {
    Bytes(Vec<Secret>),
    Text(Secret),
}

impl Reply {
    fn text(s: String) -> Reply {
        Reply::Text(Secret(s.into_bytes()))
    }
    fn one(b: Secret) -> Reply {
        Reply::Bytes(vec![b])
    }
}

/// The entry point, as the tests use it: `args[0]` names the operation; the outputs, or the DOMException.
pub fn call(world: usize, list: &[&[u8]]) -> Result<Vec<Secret>> {
    Ok(match dispatch(world, world, list)? {
        Reply::Bytes(v) => v,
        Reply::Text(t) => vec![t],
    })
}

/// `transit`: where keys in transit between the worlds of one page wait (its hub's id: ports.rs), a key posted to a
/// worker, which runs in a world of its own (workers.rs).
fn dispatch(world: usize, transit: usize, list: &[&[u8]]) -> Result<Reply> {
    let a = Args { list };
    let op = std::str::from_utf8(a.bytes(0)).unwrap_or("");
    match op {
        // A key into transit (parkCryptoKey: "into"), out of it (claimCryptoKey: "store"), or its transit copy
        // released: that side's store is the hub's, the other the calling world's.
        "clone" | "release" if a.json(1).ok().is_some_and(|p| p.get("transit").and_then(Value::as_str).is_some()) => {
            let p = a.json(1)?;
            let side = p.get("transit").and_then(Value::as_str).unwrap_or("");
            let at = |s: &str| if side == s && transit != 0 { transit } else { world };
            let from = Place { world: at("store"), store: p.get("store").and_then(Value::as_str).unwrap_or("").to_string() };
            if op == "release" {
                if let Some(h) = handle_number(&p, "key") {
                    store_remove(&from, h);
                }
                return Ok(Reply::Bytes(Vec::new()));
            }
            let key = handle(&from, &p, "key")?;
            let into = Place { world: at("into"), store: member_str(&p, "into")?.to_string() };
            let h = store_put(&into, (*key).clone())?;
            Ok(Reply::text(key.describe(h)))
        }
        "random" => {
            let n: usize = a.text(1).parse().map_err(|_| type_error("The length is not a number."))?;
            if n > RANDOM_QUOTA {
                return Err(("QuotaExceededError", "getRandomValues takes at most 65536 bytes at a time.".into()));
            }
            Ok(Reply::one(random_bytes(n)?))
        }
        "uuid" => Ok(Reply::text(random_uuid()?)),
        "digest" => {
            let p = a.json(1)?;
            Ok(Reply::one(Secret(os::digest(hash_of(&p)?, a.bytes(2))?)))
        }
        "start" => start_job(world, a.text(1), &a.json(2)?, a.bytes(3), a.bytes(4), a.bytes(5)),
        "poll" => poll_job(world, a.text(1)),
        _ => {
            let p = a.json(1)?;
            let place = place_of(world, &p);
            operate(&place, op, &p, a.bytes(2), a.bytes(3), a.bytes(4))
        }
    }
}

/// An operation on the keys of a place (its arguments after the parameters: b1, b2, b3).
fn operate(place: &Place, op: &str, p: &Value, b1: &[u8], b2: &[u8], b3: &[u8]) -> Result<Reply> {
    let alg = || p.get("alg").ok_or_else(|| type_error("The algorithm is missing."));
    match op {
        "generate" => generate(place, p, b1).map(Reply::text),
        "import" => {
            let key = import(p, member_str(p, "format")?, b1)?;
            store_described(place, key).map(Reply::text)
        }
        "export" => {
            let format = member_str(p, "format")?;
            let key = handle(place, p, "key")?;
            let out = export(&key, format)?;
            Ok(if format == "jwk" { Reply::Text(out) } else { Reply::one(out) })
        }
        "encrypt" | "decrypt" => {
            let encrypt = op == "encrypt";
            let alg = alg()?;
            let key = handle_for(place, p, "key", alg, if encrypt { ENCRYPT } else { DECRYPT })?;
            Ok(Reply::one(cipher(encrypt, alg, &key, b1, b2, b3)?))
        }
        "sign" => {
            let alg = alg()?;
            let key = handle_for(place, p, "key", alg, SIGN)?;
            Ok(Reply::one(sign(alg, &key, b1)?))
        }
        "verify" => {
            let alg = alg()?;
            let key = handle_for(place, p, "key", alg, VERIFY)?;
            Ok(Reply::one(Secret(vec![verify(alg, &key, b1, b2)? as u8])))
        }
        "deriveBits" => {
            let alg = alg()?;
            let key = handle_for(place, p, "key", alg, DERIVE_BITS)?;
            Ok(Reply::one(derive_bits(place, alg, &key, member_u32(p, "length")?, b1, b2)?))
        }
        "deriveKey" => {
            let alg = alg()?;
            let derived = p.get("derived").ok_or_else(|| type_error("The derived key's algorithm is missing."))?;
            let key = handle_for(place, p, "key", alg, DERIVE_KEY)?;
            let secret = derive_bits(place, alg, &key, key_length(derived)?, b1, b2)?;
            derived_key(place, p, derived, &secret).map(Reply::text)
        }
        "wrap" => {
            let alg = alg()?;
            let wrapping = handle_for(place, p, "wrappingKey", alg, WRAP_KEY)?;
            let key = handle(place, p, "key")?;
            let bytes = export(&key, member_str(p, "format")?)?;
            Ok(Reply::one(cipher(true, alg, &wrapping, &bytes, b1, b2)?))
        }
        "unwrap" => {
            let alg = alg()?;
            let unwrapping = handle_for(place, p, "unwrappingKey", alg, UNWRAP_KEY)?;
            let bytes = cipher(false, alg, &unwrapping, b1, b2, b3)?;
            let params = p.get("unwrapped").ok_or_else(|| type_error("The unwrapped key's algorithm is missing."))?;
            let key = import(params, member_str(p, "format")?, &bytes)?;
            store_described(place, key).map(Reply::text)
        }
        "release" => {
            if let Some(h) = handle_number(p, "key") {
                store_remove(place, h);
            }
            Ok(Reply::Bytes(Vec::new()))
        }
        // A structured clone: the same key in a store of the same world (the receiving realm's or worker's).
        "clone" => {
            let key = handle(place, p, "key")?;
            let into = Place { world: place.world, store: member_str(p, "into")?.to_string() };
            let h = store_put(&into, (*key).clone())?;
            Ok(Reply::text(key.describe(h)))
        }
        _ => Err(not_supported("This Web Crypto operation is not implemented.")),
    }
}

fn set_member(v: &mut Value, name: &str, value: Value) {
    if let Value::Object(members) = v {
        members.retain(|(k, _)| k != name);
        members.push((name.to_string(), value));
    }
}

/// deriveKey's key: the derived bits imported raw, as the derived key's algorithm says.
fn derived_key(place: &Place, p: &Value, derived: &Value, secret: &[u8]) -> Result<String> {
    let mut params = derived.clone();
    set_member(&mut params, "extractable", p.get("extractable").cloned().unwrap_or(Value::Bool(false)));
    set_member(&mut params, "usages", p.get("usages").cloned().unwrap_or(Value::Array(Vec::new())));
    let key = import(&params, "raw", secret)?;
    store_described(place, key)
}

/// Stores a new key and describes it, refusing a secret or private key without usages (SubtleCrypto's own check).
fn store_described(place: &Place, key: Key) -> Result<String> {
    if key.kind != Kind::Public && key.usages == 0 {
        return Err(syntax_error("A secret or private key needs at least one usage."));
    }
    let description = |h| key.describe(h);
    let h = store_put(place, key.clone())?;
    Ok(description(h))
}

/// A handle as the surface sends it: 16 hex digits (64 bits).
fn handle_number(p: &Value, member: &str) -> Option<u64> {
    let s = p.get(member)?.as_str()?;
    if s.len() != 16 {
        return None;
    }
    u64::from_str_radix(s, 16).ok()
}

fn handle(place: &Place, p: &Value, member: &str) -> Result<Arc<Key>> {
    let h = handle_number(p, member).ok_or_else(|| type_error("The key is not a CryptoKey of this realm."))?;
    store_get(place, h)
}

/// A key for an operation: of the algorithm asked for and with the usage, or an InvalidAccessError.
fn handle_for(place: &Place, p: &Value, member: &str, alg: &Value, usage: u8) -> Result<Arc<Key>> {
    let key = handle(place, p, member)?;
    if key.alg.name() != member_str(alg, "name")? {
        return Err(access_error("The key's algorithm is not the operation's."));
    }
    if key.usages & usage == 0 {
        return Err(access_error("The key's usages do not allow this operation."));
    }
    Ok(key)
}

fn random_bytes(n: usize) -> Result<Secret> {
    let mut out = Secret::try_zeroed(n)?;
    system_random(&mut out)?;
    Ok(out)
}

fn random_uuid() -> Result<String> {
    let mut b = random_bytes(16)?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]))
}

// ---- Jobs: what may take long (RSA generation, PBKDF2) runs on a thread of its own, off the JS thread and its
// budget; the surface polls it from the event loop and the promise settles in a task. What the job's result goes
// into (a store) is done when it is polled, on the JS thread. ----

/// The most jobs a world runs at once, and the process (a job's thread runs to its end even when its world goes: it
/// cannot be stopped, so they are counted until they end, and a host that makes worlds again and again cannot pile them up).
pub const MAX_WORLD_JOBS: usize = 4;
pub const MAX_PROCESS_JOBS: usize = 8;
static RUNNING_JOBS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A running job's thread, counted until it ends.
struct RunningJob;
impl Drop for RunningJob {
    fn drop(&mut self) {
        RUNNING_JOBS.fetch_sub(1, Ordering::SeqCst);
    }
}
/// PBKDF2's most work: iterations times blocks of the hash's length (SHA-256: about 40 s; SHA-1 less, SHA-512 more).
pub const MAX_PBKDF2_WORK: u64 = 100_000_000;

enum Heavy {
    Rsa(Rsa),
    Bits(Secret),
}

type Finish = Box<dyn FnOnce(Heavy) -> Result<Reply> + Send>;

struct Job {
    world: usize,
    thread: Option<std::thread::JoinHandle<Result<Heavy>>>,
    finish: Option<Finish>,
}

fn with_jobs<R>(f: impl FnOnce(&mut HashMap<u64, Job>) -> R) -> R {
    static JOBS: Mutex<Option<HashMap<u64, Job>>> = Mutex::new(None);
    let mut guard = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// How many jobs a world has (the tests check that the long operations are jobs, and that they go with their world).
#[cfg(test)]
fn world_jobs(world: usize) -> usize {
    with_jobs(|j| j.values().filter(|job| job.world == world).count())
}

/// Starts `op` (generate an RSA key pair; deriveBits or deriveKey with PBKDF2) on a thread: its job's id (a text).
fn start_job(world: usize, op: &str, p: &Value, b1: &[u8], _b2: &[u8], _b3: &[u8]) -> Result<Reply> {
    let place = place_of(world, p);
    let (work, finish): (Box<dyn FnOnce() -> Result<Heavy> + Send>, Finish) = match op {
        "generate" => {
            let plan = rsa_plan(p, b1)?;
            let (bits, e) = (plan.bits, plan.e.clone());
            (Box::new(move || os::rsa_generate(bits, &e).map(Heavy::Rsa)), Box::new(move |h| match h {
                Heavy::Rsa(rsa) => rsa_pair(&place, &plan, rsa).map(Reply::text),
                Heavy::Bits(_) => Err(operation_error("The job gave another result.")),
            }))
        }
        "deriveBits" | "deriveKey" => {
            let alg = p.get("alg").ok_or_else(|| type_error("The algorithm is missing."))?;
            let key = handle_for(&place, p, "key", alg, if op == "deriveKey" { DERIVE_KEY } else { DERIVE_BITS })?;
            if key.alg != Alg::Pbkdf2 {
                return Err(not_supported("Only PBKDF2 derives in a job."));
            }
            let length = if op == "deriveKey" {
                key_length(p.get("derived").ok_or_else(|| type_error("The derived key's algorithm is missing."))?)?
            } else {
                member_u32(p, "length")?
            };
            let (hash, iterations, bytes) = pbkdf2_plan(alg, length)?;
            let salt = Secret(b1.to_vec());
            let params = p.clone();
            let derive_key = op == "deriveKey";
            (
                Box::new(move || if bytes == 0 { Ok(Heavy::Bits(Secret::default())) } else { os::pbkdf2(hash, &key.material, &salt, iterations, bytes).map(Heavy::Bits) }),
                Box::new(move |h| match h {
                    Heavy::Bits(bits) if derive_key => {
                        let derived = params.get("derived").ok_or_else(|| type_error("The derived key's algorithm is missing."))?;
                        derived_key(&place, &params, derived, &bits).map(Reply::text)
                    }
                    Heavy::Bits(bits) => Ok(Reply::one(bits)),
                    Heavy::Rsa(_) => Err(operation_error("The job gave another result.")),
                }),
            )
        }
        _ => return Err(not_supported("This operation does not run as a job.")),
    };
    let running = with_jobs(|j| j.values().filter(|job| job.world == world).count());
    if running >= MAX_WORLD_JOBS {
        return Err(operation_error("Too many Web Crypto operations are running at once."));
    }
    if RUNNING_JOBS.fetch_add(1, Ordering::SeqCst) >= MAX_PROCESS_JOBS {
        RUNNING_JOBS.fetch_sub(1, Ordering::SeqCst);
        return Err(operation_error("Too many Web Crypto operations are running at once."));
    }
    let running = RunningJob;
    let thread = std::thread::Builder::new()
        .name("lilyframe-webcrypto".into())
        .spawn(move || {
            let _running = running;
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err(operation_error("The operation failed.")))
        })
        .map_err(|_| operation_error("The operation could not start."))?;
    let id = random_handle()?;
    with_jobs(|j| j.insert(id, Job { world, thread: Some(thread), finish: Some(finish) }));
    Ok(Reply::text(format!("{id:016x}")))
}

/// A job's result once it is done (waiting a little for it): its reply, or none yet (an empty list).
fn poll_job(world: usize, id: &str) -> Result<Reply> {
    let id = u64::from_str_radix(id, 16).map_err(|_| type_error("The job is not one of this world's."))?;
    for _ in 0..8 {
        let done = with_jobs(|j| match j.get(&id) {
            Some(job) if job.world == world => Ok(job.thread.as_ref().is_none_or(|t| t.is_finished())),
            _ => Err(type_error("The job is not one of this world's.")),
        })?;
        if done {
            let mut job = with_jobs(|j| j.remove(&id)).ok_or_else(|| type_error("The job is not one of this world's."))?;
            let result = job.thread.take().map_or_else(|| Err(operation_error("The job has no result.")), |t| {
                t.join().unwrap_or_else(|_| Err(operation_error("The operation failed.")))
            })?;
            let finish = job.finish.take().ok_or_else(|| operation_error("The job has no result."))?;
            return finish(result);
        }
        std::thread::sleep(std::time::Duration::from_micros(250));
    }
    Ok(Reply::Bytes(Vec::new()))
}

/// PBKDF2's hash, iterations and output bytes, checked (Web Crypto's rules, and the work cap).
fn pbkdf2_plan(p: &Value, length: Option<u32>) -> Result<(Hash, u32, usize)> {
    let bits = length.ok_or_else(|| operation_error("PBKDF2 needs a length."))?;
    if bits % 8 != 0 {
        return Err(operation_error("PBKDF2's length is a multiple of 8."));
    }
    let iterations = member_u32(p, "iterations")?.unwrap_or(0);
    if iterations == 0 {
        return Err(operation_error("PBKDF2's iterations cannot be zero."));
    }
    let hash = hash_of(p)?;
    let bytes = bits as usize / 8;
    if bytes > MAX_KEY_BYTES {
        return Err(operation_error("PBKDF2's output is at most 64 KiB here."));
    }
    if iterations as u64 * (bytes.div_ceil(hash.len()) as u64) > MAX_PBKDF2_WORK {
        return Err(operation_error("PBKDF2's iterations times its output blocks exceed 100,000,000."));
    }
    Ok((hash, iterations, bytes))
}

fn check_usages(usages: u8, allowed: u8) -> Result<()> {
    if usages & !allowed != 0 { Err(syntax_error("A usage is not valid for this key.")) } else { Ok(()) }
}

// ---- generateKey ----

/// An RSA key pair to make, checked before the work starts (the surface runs the work as a job).
struct RsaPlan {
    alg: Alg,
    hash: Hash,
    bits: u32,
    e: Vec<u8>,
    extractable: bool,
    public_usages: u8,
    private_usages: u8,
}

fn rsa_plan(p: &Value, public_exponent: &[u8]) -> Result<RsaPlan> {
    let alg_params = p.get("alg").ok_or_else(|| type_error("The algorithm is missing."))?;
    let alg = Alg::parse(member_str(alg_params, "name")?)?;
    if !alg.is_rsa() {
        return Err(not_supported("This operation does not run as a job."));
    }
    let usages = usages_of(p.get("usages"))?;
    let (public_usages, private_usages) = if alg == Alg::RsaOaep {
        check_usages(usages, ENCRYPT | DECRYPT | WRAP_KEY | UNWRAP_KEY)?;
        (usages & (ENCRYPT | WRAP_KEY), usages & (DECRYPT | UNWRAP_KEY))
    } else {
        check_usages(usages, SIGN | VERIFY)?;
        (usages & VERIFY, usages & SIGN)
    };
    let hash = hash_of(alg_params)?;
    let bits = member_u32(alg_params, "modulusLength")?.unwrap_or(0);
    let e = der::trim(public_exponent);
    if e.is_empty() {
        return Err(operation_error("The public exponent cannot be zero."));
    }
    if private_usages == 0 {
        return Err(syntax_error("A private key needs at least one usage."));
    }
    Ok(RsaPlan { alg, hash, bits, e, extractable: member_bool(p, "extractable"), public_usages, private_usages })
}

fn rsa_pair(place: &Place, plan: &RsaPlan, rsa: Rsa) -> Result<String> {
    let public = Rsa::public(rsa.n.clone(), rsa.e.clone());
    pair(place, plan.alg, None, Some(plan.hash), plan.extractable, public.pkcs1(), plan.public_usages, rsa.pkcs1(), plan.private_usages)
}

fn generate(place: &Place, p: &Value, public_exponent: &[u8]) -> Result<String> {
    let alg_params = p.get("alg").ok_or_else(|| type_error("The algorithm is missing."))?;
    let alg = Alg::parse(member_str(alg_params, "name")?)?;
    let extractable = member_bool(p, "extractable");
    let usages = usages_of(p.get("usages"))?;
    let secret = |alg: Alg, bits: u32, hash: Option<Hash>, material: Secret| Key {
        kind: Kind::Secret,
        alg,
        hash,
        curve: None,
        bits,
        extractable,
        usages,
        material,
    };
    let key = match alg {
        Alg::AesCtr | Alg::AesCbc | Alg::AesGcm => {
            check_usages(usages, ENCRYPT | DECRYPT | WRAP_KEY | UNWRAP_KEY)?;
            let bits = member_u32(alg_params, "length")?.unwrap_or(0);
            if !matches!(bits, 128 | 192 | 256) {
                return Err(operation_error("An AES key's length is 128, 192 or 256 bits."));
            }
            secret(alg, bits, None, random_bytes(bits as usize / 8)?)
        }
        Alg::Hmac => {
            check_usages(usages, SIGN | VERIFY)?;
            let hash = hash_of(alg_params)?;
            let bits = match member_u32(alg_params, "length")? {
                None => hash.block_bits(),
                Some(0) => return Err(operation_error("An HMAC key's length cannot be zero.")),
                Some(n) if n as usize > MAX_KEY_BYTES * 8 => return Err(operation_error("An HMAC key is at most 524,288 bits here.")),
                Some(n) => n,
            };
            let mut material = random_bytes(bits.div_ceil(8) as usize)?;
            mask_bits(&mut material, bits as usize);
            secret(alg, bits, Some(hash), material)
        }
        Alg::Ecdsa | Alg::Ecdh => {
            let (public_usages, private_usages) = if alg == Alg::Ecdsa {
                check_usages(usages, SIGN | VERIFY)?;
                (usages & VERIFY, usages & SIGN)
            } else {
                check_usages(usages, DERIVE_KEY | DERIVE_BITS)?;
                (0, usages)
            };
            let curve = Curve::parse(member_str(alg_params, "namedCurve")?)?;
            let private = os::ec_generate(curve)?;
            let public = Secret(private[..1 + 2 * curve.size()].to_vec());
            return pair(place, alg, Some(curve), None, extractable, public, public_usages, private, private_usages);
        }
        Alg::RsassaPkcs1 | Alg::RsaPss | Alg::RsaOaep => {
            let plan = rsa_plan(p, public_exponent)?;
            let rsa = os::rsa_generate(plan.bits, &plan.e)?;
            return rsa_pair(place, &plan, rsa);
        }
        Alg::Pbkdf2 | Alg::Hkdf => return Err(not_supported("This algorithm does not generate keys.")),
    };
    store_described(place, key)
}

#[allow(clippy::too_many_arguments)]
fn pair(
    place: &Place,
    alg: Alg,
    curve: Option<Curve>,
    hash: Option<Hash>,
    extractable: bool,
    public: Secret,
    public_usages: u8,
    private: Secret,
    private_usages: u8,
) -> Result<String> {
    if private_usages == 0 {
        return Err(syntax_error("A private key needs at least one usage."));
    }
    let make = |kind, usages, material, extractable| Key { kind, alg, hash, curve, bits: 0, extractable, usages, material };
    let public = make(Kind::Public, public_usages, public, true);
    let private = make(Kind::Private, private_usages, private, extractable);
    let hp = store_put(place, public.clone())?;
    let hs = match store_put(place, private.clone()) {
        Ok(h) => h,
        Err(e) => {
            store_remove(place, hp);
            return Err(e);
        }
    };
    Ok(format!("{{\"publicKey\":{},\"privateKey\":{}}}", public.describe(hp), private.describe(hs)))
}

fn mask_bits(bytes: &mut [u8], bits: usize) {
    if bits % 8 != 0 {
        if let Some(last) = bytes.last_mut() {
            *last &= 0xffu8 << (8 - bits % 8);
        }
    }
}

// ---- importKey ----

fn base64url_decode(s: &str) -> Result<Secret> {
    let mut out = Secret(Vec::with_capacity(s.len() * 3 / 4));
    let mut acc: u32 = 0;
    let mut n = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return Err(data_error("A JWK member is not base64url.")),
        };
        acc = (acc << 6) | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.0.push((acc >> n) as u8);
        }
    }
    // Leftover bits must be zero and fewer than a byte; one leftover character is not base64.
    if n >= 6 || acc & ((1 << n) - 1) != 0 {
        return Err(data_error("A JWK member is not base64url."));
    }
    Ok(out)
}

/// A JWK member's value as export writes it.
enum JwkValue {
    Text(String),
    B64(Secret),
}

impl From<Vec<u8>> for Secret {
    fn from(v: Vec<u8>) -> Secret {
        Secret(v)
    }
}

/// Base64url without padding, appended (the buffer reserved by the caller: no copy left behind by a reallocation).
fn base64url_into(out: &mut Vec<u8>, b: &[u8]) {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    for chunk in b.chunks(3) {
        let v = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..chunk.len() + 1 {
            out.push(T[(v >> (18 - 6 * i) & 63) as usize]);
        }
    }
}

pub fn base64url_encode(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for chunk in b.chunks(3) {
        let v = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(T[(v >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// A JWK as importKey reads it: an object, and the checks every algorithm makes (use, key_ops, ext). Its strings (k,
/// d, p...) are wiped when it is dropped.
struct Jwk {
    v: Value,
}

impl Drop for Jwk {
    fn drop(&mut self) {
        json::wipe_value(&mut self.v);
    }
}

impl Jwk {
    fn parse(data: &[u8]) -> Result<Jwk> {
        let v = json::parse(data).map_err(|_| data_error("The JWK is not valid JSON."))?;
        if !matches!(v, Value::Object(_)) {
            return Err(data_error("The JWK is not an object."));
        }
        Ok(Jwk { v })
    }

    fn str(&self, name: &str) -> Result<Option<&str>> {
        match self.v.get(name) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(data_error(format!("The JWK's {name} is not a string."))),
        }
    }

    fn bytes(&self, name: &str) -> Result<Option<Secret>> {
        self.str(name)?.map(base64url_decode).transpose()
    }

    fn required(&self, name: &str) -> Result<Secret> {
        self.bytes(name)?.ok_or_else(|| data_error(format!("The JWK has no {name}.")))
    }

    fn kty(&self, expected: &str) -> Result<()> {
        if self.str("kty")? != Some(expected) {
            return Err(data_error(format!("The JWK's kty is not \"{expected}\".")));
        }
        Ok(())
    }

    fn alg(&self, expected: &str) -> Result<()> {
        match self.str("alg")? {
            Some(a) if a != expected => Err(data_error("The JWK's alg is not the algorithm's.")),
            _ => Ok(()),
        }
    }

    /// `use`, `key_ops` and `ext` against what the key is imported for.
    fn common(&self, usages: u8, use_: &str, extractable: bool) -> Result<()> {
        if usages != 0 {
            if let Some(u) = self.str("use")? {
                if u != use_ {
                    return Err(data_error("The JWK's use does not allow these usages."));
                }
            }
        }
        if let Some(ops) = self.v.get("key_ops") {
            let Value::Array(items) = ops else { return Err(data_error("The JWK's key_ops is not a list.")) };
            let mut seen: Vec<&str> = Vec::new();
            for item in items {
                let s = item.as_str().ok_or_else(|| data_error("The JWK's key_ops holds a non-string."))?;
                if seen.contains(&s) {
                    return Err(data_error("The JWK's key_ops repeats a value."));
                }
                seen.push(s);
            }
            for (bit, name) in USAGES {
                if usages & bit != 0 && !seen.contains(&name) {
                    return Err(data_error("The JWK's key_ops does not allow these usages."));
                }
            }
        }
        match self.v.get("ext") {
            Some(Value::Bool(false)) if extractable => Err(data_error("The JWK is not extractable.")),
            Some(Value::Bool(_)) | None => Ok(()),
            Some(_) => Err(data_error("The JWK's ext is not a boolean.")),
        }
    }
}

/// The most bytes a key's import reads (a JWK's text, a DER): 256 KiB (an RSA key of 16,384 bits is 10 KiB).
pub const MAX_IMPORT_BYTES: usize = 256 << 10;

fn import(p: &Value, format: &str, data: &[u8]) -> Result<Key> {
    if data.len() > MAX_IMPORT_BYTES {
        return Err(data_error("The key data is longer than any key here (256 KiB)."));
    }
    let alg_params = p.get("alg").ok_or_else(|| type_error("The algorithm is missing."))?;
    let alg = Alg::parse(member_str(alg_params, "name")?)?;
    let extractable = member_bool(p, "extractable");
    let usages = usages_of(p.get("usages"))?;
    let mut key = Key { kind: Kind::Secret, alg, hash: None, curve: None, bits: 0, extractable, usages, material: Secret::default() };
    match alg {
        Alg::AesCtr | Alg::AesCbc | Alg::AesGcm => {
            check_usages(usages, ENCRYPT | DECRYPT | WRAP_KEY | UNWRAP_KEY)?;
            let material = match format {
                "raw" => Secret(data.to_vec()),
                "jwk" => {
                    let jwk = Jwk::parse(data)?;
                    jwk.kty("oct")?;
                    let k = jwk.required("k")?;
                    if !matches!(k.len(), 16 | 24 | 32) {
                        return Err(data_error("An AES key's length is 128, 192 or 256 bits."));
                    }
                    jwk.alg(&format!("A{}{}", k.len() * 8, &alg.name()[4..]))?;
                    jwk.common(usages, "enc", extractable)?;
                    k
                }
                _ => return Err(not_supported("AES keys are imported from raw or jwk.")),
            };
            if !matches!(material.len(), 16 | 24 | 32) {
                return Err(data_error("An AES key's length is 128, 192 or 256 bits."));
            }
            key.bits = material.len() as u32 * 8;
            key.material = material;
        }
        Alg::Hmac => {
            check_usages(usages, SIGN | VERIFY)?;
            let hash = hash_of(alg_params)?;
            let mut material = match format {
                "raw" => Secret(data.to_vec()),
                "jwk" => {
                    let jwk = Jwk::parse(data)?;
                    jwk.kty("oct")?;
                    let k = jwk.required("k")?;
                    jwk.alg(&format!("HS{}", hash.suffix()))?;
                    jwk.common(usages, "sig", extractable)?;
                    k
                }
                _ => return Err(not_supported("HMAC keys are imported from raw or jwk.")),
            };
            if material.len() > MAX_KEY_BYTES {
                return Err(data_error("An HMAC key is at most 64 KiB here."));
            }
            let mut bits = material.len() as u32 * 8;
            if bits == 0 {
                return Err(data_error("An HMAC key cannot be empty."));
            }
            if let Some(length) = member_u32(alg_params, "length")? {
                if length > bits || length + 8 <= bits {
                    return Err(data_error("The HMAC key's length is not the data's."));
                }
                bits = length;
            }
            mask_bits(&mut material, bits as usize);
            key.hash = Some(hash);
            key.bits = bits;
            key.material = material;
        }
        Alg::Pbkdf2 | Alg::Hkdf => {
            if format != "raw" {
                return Err(not_supported("PBKDF2 and HKDF keys are imported from raw only."));
            }
            check_usages(usages, DERIVE_KEY | DERIVE_BITS)?;
            if extractable {
                return Err(syntax_error("PBKDF2 and HKDF keys cannot be extractable."));
            }
            if data.len() > MAX_KEY_BYTES {
                return Err(data_error("A PBKDF2 or HKDF key is at most 64 KiB here."));
            }
            key.material = Secret(data.to_vec());
        }
        Alg::Ecdsa | Alg::Ecdh => import_ec(&mut key, alg_params, format, data)?,
        Alg::RsassaPkcs1 | Alg::RsaPss | Alg::RsaOaep => import_rsa(&mut key, alg_params, format, data)?,
    }
    Ok(key)
}

fn import_ec(key: &mut Key, p: &Value, format: &str, data: &[u8]) -> Result<()> {
    let ecdsa = key.alg == Alg::Ecdsa;
    let (public_ok, private_ok) = if ecdsa { (VERIFY, SIGN) } else { (0, DERIVE_KEY | DERIVE_BITS) };
    let curve = Curve::parse(member_str(p, "namedCurve")?)?;
    let size = curve.size();
    key.curve = Some(curve);
    let point_check = |point: &[u8]| -> Result<Secret> {
        if point.len() == 1 + size && matches!(point.first(), Some(2 | 3)) {
            return Err(not_supported("Compressed elliptic curve points are not supported."));
        }
        if point.len() != 1 + 2 * size || point[0] != 4 {
            return Err(data_error("The public key is not an uncompressed point of the curve."));
        }
        os::ec_check_public(curve, point)?;
        Ok(Secret(point.to_vec()))
    };
    match format {
        "spki" | "raw" => {
            check_usages(key.usages, public_ok)?;
            let point = if format == "spki" { der::ec_spki_read(data, curve, !ecdsa)? } else { data.to_vec() };
            key.kind = Kind::Public;
            key.material = point_check(&point)?;
        }
        "pkcs8" => {
            check_usages(key.usages, private_ok)?;
            let (d, public) = der::ec_pkcs8_read(data, curve, !ecdsa)?;
            let d = Secret(d);
            key.kind = Kind::Private;
            key.material = ec_private(curve, &d, public.as_deref())?;
        }
        "jwk" => {
            let jwk = Jwk::parse(data)?;
            let private = jwk.v.get("d").is_some();
            check_usages(key.usages, if private { private_ok } else { public_ok })?;
            jwk.kty("EC")?;
            if jwk.str("crv")? != Some(curve.name()) {
                return Err(data_error("The JWK's crv is not the named curve asked for."));
            }
            if ecdsa {
                let alg_curve = match jwk.str("alg")? {
                    None => None,
                    Some("ES256") => Some(Curve::P256),
                    Some("ES384") => Some(Curve::P384),
                    Some("ES512") => Some(Curve::P521),
                    Some(_) => return Err(data_error("The JWK's alg is not an ECDSA algorithm.")),
                };
                if alg_curve.is_some_and(|c| c != curve) {
                    return Err(data_error("The JWK's alg is not the named curve's."));
                }
            }
            jwk.common(key.usages, if ecdsa { "sig" } else { "enc" }, key.extractable)?;
            let x = jwk.required("x")?;
            let y = jwk.required("y")?;
            if x.len() != size || y.len() != size {
                return Err(data_error("The JWK's x or y is not the curve's length."));
            }
            let mut point = Secret(Vec::with_capacity(1 + 2 * size));
            point.0.push(4);
            point.0.extend_from_slice(&x);
            point.0.extend_from_slice(&y);
            if private {
                let d = jwk.required("d")?;
                if d.len() != size {
                    return Err(data_error("The JWK's d is not the curve's length."));
                }
                key.kind = Kind::Private;
                key.material = ec_private(curve, &d, Some(&point))?;
            } else {
                key.kind = Kind::Public;
                key.material = point_check(&point)?;
            }
        }
        _ => return Err(not_supported("Elliptic curve keys are imported from spki, pkcs8, jwk or raw.")),
    }
    Ok(())
}

/// A private key's X9.63 form from its scalar, its public point checked against the scalar (computed when absent).
/// Whether `a` is less than `b`, big-endian numbers of one length: every byte is looked at (`a` is a secret).
fn below(a: &[u8], b: &[u8]) -> bool {
    let mut borrow = 0u16;
    for (&x, &y) in a.iter().zip(b).rev() {
        borrow = (u16::from(x).wrapping_sub(u16::from(y)).wrapping_sub(borrow) >> 8) & 1;
    }
    a.len() == b.len() && borrow == 1
}

fn ec_private(curve: Curve, d: &[u8], public: Option<&[u8]>) -> Result<Secret> {
    let size = curve.size();
    if d.len() != size || d.iter().all(|&b| b == 0) || !below(d, curve.order()) {
        return Err(data_error("The private key is not a scalar of the curve."));
    }
    let computed = match os::ec_public_of(curve, d) {
        Ok(point) => point,
        // A system that cannot compute it (macOS): the point given, if it is the scalar's (the system signs with the
        // scalar and verifies with the point).
        Err(("NotSupportedError", _)) => {
            let given = public
                .filter(|p| p.len() == 1 + 2 * size && p[0] == 4)
                .ok_or_else(|| not_supported("A private key without its uncompressed public key is not supported on this system."))?;
            let mut pair = Secret(Vec::with_capacity(1 + 3 * size));
            pair.0.extend_from_slice(given);
            pair.0.extend_from_slice(d);
            os::ec_check_public(curve, given)?;
            let digest = [0x5au8; 32];
            let signature = os::ecdsa_sign(curve, &digest, &pair).map_err(|_| data_error("The private key is not valid for its curve."))?;
            if !os::ecdsa_verify(curve, &digest, given, &signature)? {
                return Err(data_error("The public key is not the private key's."));
            }
            return Ok(pair);
        }
        Err(e) => return Err(e),
    };
    if let Some(given) = public {
        if given.len() == 1 + size && matches!(given.first(), Some(2 | 3)) {
            // The computed point is checked instead: a compressed copy only says the same.
            let mut x = computed[1..1 + size].to_vec();
            x.insert(0, 2 + (computed[2 * size] & 1));
            if x != given {
                return Err(data_error("The public key is not the private key's."));
            }
        } else if given != &computed[..] {
            return Err(data_error("The public key is not the private key's."));
        }
    }
    let mut out = Secret(Vec::with_capacity(1 + 3 * size));
    out.0.extend_from_slice(&computed);
    out.0.extend_from_slice(d);
    Ok(out)
}

fn rsa_usages(alg: Alg) -> (u8, u8) {
    if alg == Alg::RsaOaep { (ENCRYPT | WRAP_KEY, DECRYPT | UNWRAP_KEY) } else { (VERIFY, SIGN) }
}

fn import_rsa(key: &mut Key, p: &Value, format: &str, data: &[u8]) -> Result<()> {
    let (public_ok, private_ok) = rsa_usages(key.alg);
    let hash = hash_of(p)?;
    key.hash = Some(hash);
    let rsa = match format {
        "spki" => {
            check_usages(key.usages, public_ok)?;
            Rsa::from_spki(data)?
        }
        "pkcs8" => {
            check_usages(key.usages, private_ok)?;
            Rsa::from_pkcs8(data)?
        }
        "jwk" => {
            let jwk = Jwk::parse(data)?;
            let private = jwk.v.get("d").is_some();
            check_usages(key.usages, if private { private_ok } else { public_ok })?;
            jwk.kty("RSA")?;
            let expected = match key.alg {
                Alg::RsassaPkcs1 => format!("RS{}", hash.suffix()),
                Alg::RsaPss => format!("PS{}", hash.suffix()),
                _ if hash == Hash::Sha1 => "RSA-OAEP".to_string(),
                _ => format!("RSA-OAEP-{}", hash.suffix()),
            };
            jwk.alg(&expected)?;
            jwk.common(key.usages, if key.alg == Alg::RsaOaep { "enc" } else { "sig" }, key.extractable)?;
            let mut rsa = Rsa::public(der::trim(&jwk.required("n")?), der::trim(&jwk.required("e")?));
            if private {
                if jwk.v.get("oth").is_some() {
                    return Err(not_supported("RSA keys of more than two primes are not supported."));
                }
                rsa.d = der::trim(&jwk.required("d")?);
                for (field, name) in [(&mut rsa.p, "p"), (&mut rsa.q, "q"), (&mut rsa.dp, "dp"), (&mut rsa.dq, "dq"), (&mut rsa.qi, "qi")] {
                    *field = der::trim(&jwk.bytes(name)?.ok_or_else(|| {
                        not_supported("An RSA private JWK without its CRT members (p, q, dp, dq, qi) is not supported.")
                    })?);
                }
                if [&rsa.d, &rsa.p, &rsa.q, &rsa.dp, &rsa.dq, &rsa.qi].iter().any(|v| v.is_empty()) {
                    return Err(data_error("The RSA private key has a zero number."));
                }
            }
            if rsa.n.is_empty() || rsa.e.is_empty() {
                return Err(data_error("The RSA key has a zero modulus or exponent."));
            }
            rsa
        }
        _ => return Err(not_supported("RSA keys are imported from spki, pkcs8 or jwk.")),
    };
    // Keys no one should take (as Chrome refuses them): an exponent below 3 or even (with e = 1 anyone forges a
    // signature), an even modulus.
    let odd = |v: &[u8]| v.last().is_some_and(|b| b & 1 == 1);
    if !odd(&rsa.e) || (rsa.e.len() == 1 && rsa.e[0] < 3) {
        return Err(data_error("The RSA public exponent is not an odd number of at least 3."));
    }
    if !odd(&rsa.n) {
        return Err(data_error("The RSA modulus is even."));
    }
    os::rsa_check(&rsa)?;
    if rsa.is_private() {
        // Besides the backend's own check (CNG: its CRT numbers computed again from e, n, p, q and compared): a signature
        // made with the key and verified with its public half (the system signs and verifies). d is not checked (the
        // systems sign by the CRT, and two valid d exist); it is exported as given.
        let digest = [0x5au8; 32];
        let public = Rsa::public(rsa.n.clone(), rsa.e.clone());
        let agrees = os::rsa_sign(Hash::Sha256, None, &digest, &rsa)
            .and_then(|signature| os::rsa_verify(Hash::Sha256, None, &digest, &public, &signature))
            .unwrap_or(false);
        if !agrees {
            return Err(data_error("The RSA private key's numbers do not agree."));
        }
    }
    key.kind = if rsa.is_private() { Kind::Private } else { Kind::Public };
    key.material = rsa.pkcs1();
    Ok(())
}

// ---- exportKey ----

fn export(key: &Key, format: &str) -> Result<Secret> {
    if matches!(key.alg, Alg::Pbkdf2 | Alg::Hkdf) {
        return Err(not_supported("PBKDF2 and HKDF keys cannot be exported."));
    }
    if !key.extractable {
        return Err(access_error("The key is not extractable."));
    }
    let not_for = || Err(not_supported("The key cannot be exported in this format."));
    let wrong_type = || Err(access_error("The key's type cannot be exported in this format."));
    // Members in lexicographic order, as a WebIDL dictionary comes out; written straight into a buffer wiped when
    // dropped (a member's value: a JSON text, or B64 and the bytes it encodes).
    let jwk = |members: Vec<(&str, JwkValue)>| -> Secret {
        let mut all = members;
        all.push(("ext", JwkValue::Text(key.extractable.to_string())));
        let ops: Vec<String> = USAGES.iter().filter(|(b, _)| key.usages & b != 0).map(|(_, n)| json::quote(n)).collect();
        all.push(("key_ops", JwkValue::Text(format!("[{}]", ops.join(",")))));
        all.sort_by(|a, b| a.0.cmp(b.0));
        let size: usize = all.iter().map(|(k, v)| k.len() + 4 + match v { JwkValue::Text(t) => t.len(), JwkValue::B64(b) => b.len() * 4 / 3 + 6 }).sum();
        let mut out = Secret(Vec::with_capacity(size + 2));
        out.0.push(b'{');
        for (i, (k, v)) in all.iter().enumerate() {
            if i > 0 {
                out.0.push(b',');
            }
            out.0.extend_from_slice(json::quote(k).as_bytes());
            out.0.push(b':');
            match v {
                JwkValue::Text(t) => out.0.extend_from_slice(t.as_bytes()),
                JwkValue::B64(b) => {
                    out.0.push(b'"');
                    base64url_into(&mut out.0, b);
                    out.0.push(b'"');
                }
            }
        }
        out.0.push(b'}');
        out
    };
    let b64 = |b: &[u8]| JwkValue::B64(b.to_vec().into());
    let text = |s: &str| JwkValue::Text(json::quote(s));
    match key.alg {
        Alg::AesCtr | Alg::AesCbc | Alg::AesGcm | Alg::Hmac => match format {
            "raw" => Ok(key.material.clone()),
            "jwk" => {
                let alg = if key.alg == Alg::Hmac {
                    format!("HS{}", key.hash().suffix())
                } else {
                    format!("A{}{}", key.bits, &key.alg.name()[4..])
                };
                Ok(jwk(vec![("alg", text(&alg)), ("k", b64(&key.material)), ("kty", text("oct"))]))
            }
            _ => not_for(),
        },
        Alg::Ecdsa | Alg::Ecdh => {
            let curve = key.curve();
            let size = curve.size();
            let point = &key.material[..1 + 2 * size];
            match (format, key.kind) {
                ("raw", Kind::Public) => Ok(Secret(point.to_vec())),
                ("spki", Kind::Public) => Ok(der::ec_spki_write(curve, point)),
                ("pkcs8", Kind::Private) => Ok(der::ec_pkcs8_write(curve, &key.material[1 + 2 * size..], point)),
                ("raw" | "spki" | "pkcs8", _) => wrong_type(),
                ("jwk", kind) => {
                    let mut m = vec![
                        ("crv", text(curve.name())),
                        ("kty", text("EC")),
                        ("x", b64(&point[1..1 + size])),
                        ("y", b64(&point[1 + size..])),
                    ];
                    if kind == Kind::Private {
                        m.push(("d", b64(&key.material[1 + 2 * size..])));
                    }
                    Ok(jwk(m))
                }
                _ => not_for(),
            }
        }
        Alg::RsassaPkcs1 | Alg::RsaPss | Alg::RsaOaep => {
            let rsa = key.rsa()?;
            match (format, key.kind) {
                ("spki", Kind::Public) => Ok(rsa.spki()),
                ("pkcs8", Kind::Private) => Ok(rsa.pkcs8()),
                ("spki" | "pkcs8", _) => wrong_type(),
                ("jwk", kind) => {
                    let hash = key.hash();
                    let alg = match key.alg {
                        Alg::RsassaPkcs1 => format!("RS{}", hash.suffix()),
                        Alg::RsaPss => format!("PS{}", hash.suffix()),
                        _ if hash == Hash::Sha1 => "RSA-OAEP".to_string(),
                        _ => format!("RSA-OAEP-{}", hash.suffix()),
                    };
                    let mut m = vec![("alg", text(&alg)), ("e", b64(&rsa.e)), ("kty", text("RSA")), ("n", b64(&rsa.n))];
                    if kind == Kind::Private {
                        for (name, v) in [("d", &rsa.d), ("p", &rsa.p), ("q", &rsa.q), ("dp", &rsa.dp), ("dq", &rsa.dq), ("qi", &rsa.qi)] {
                            m.push((name, b64(v)));
                        }
                    }
                    Ok(jwk(m))
                }
                _ => not_for(),
            }
        }
        Alg::Pbkdf2 | Alg::Hkdf => not_for(),
    }
}

// ---- encrypt, decrypt ----

fn cipher(encrypt: bool, p: &Value, key: &Key, data: &[u8], b1: &[u8], b2: &[u8]) -> Result<Secret> {
    match key.alg {
        Alg::AesCbc => {
            if b1.len() != 16 {
                return Err(operation_error("AES-CBC's iv is 16 bytes."));
            }
            if !encrypt && (data.is_empty() || data.len() % 16 != 0) {
                return Err(operation_error("The data is not a whole number of AES blocks."));
            }
            os::aes_cbc(encrypt, &key.material, b1, data)
        }
        Alg::AesCtr => {
            let length = member_u32(p, "length")?.unwrap_or(0);
            if b1.len() != 16 {
                return Err(operation_error("AES-CTR's counter is 16 bytes."));
            }
            if length == 0 || length > 128 {
                return Err(operation_error("AES-CTR's length is between 1 and 128."));
            }
            aes_ctr(&key.material, b1, length, data)
        }
        Alg::AesGcm => {
            let tag_bits = member_u32(p, "tagLength")?.unwrap_or(128);
            if !matches!(tag_bits, 32 | 64 | 96 | 104 | 112 | 120 | 128) {
                return Err(operation_error("AES-GCM's tagLength is 32, 64, 96, 104, 112, 120 or 128."));
            }
            let tag = tag_bits as usize / 8;
            if b1.is_empty() {
                return Err(operation_error("AES-GCM's iv cannot be empty."));
            }
            if b1.len() != 12 {
                return Err(not_supported("AES-GCM with an iv of other than 96 bits is not supported (the system's AES-GCM takes 96)."));
            }
            if encrypt {
                if data.len() as u64 > (1u64 << 36) - 32 {
                    return Err(operation_error("The plaintext is too long for AES-GCM."));
                }
                let mut out = os::aes_gcm_encrypt(&key.material, b1, b2, data, tag.max(12))?;
                // A 32- or 64-bit tag is the full tag's start (NIST SP 800-38D).
                let keep = data.len() + tag;
                out.truncate(keep);
                Ok(out)
            } else {
                if data.len() < tag {
                    return Err(operation_error("The data is shorter than its tag."));
                }
                let (ciphertext, given) = data.split_at(data.len() - tag);
                if tag >= 12 {
                    return os::aes_gcm_decrypt(&key.material, b1, b2, ciphertext, given);
                }
                // A short tag: the plaintext from GCM's counter (J0 + 1, inc32), then its full tag computed again and
                // its start compared in constant time.
                let mut counter = [0u8; 16];
                counter[..12].copy_from_slice(b1);
                counter[15] = 2;
                let plain = aes_ctr(&key.material, &counter, 32, ciphertext)?;
                let again = os::aes_gcm_encrypt(&key.material, b1, b2, &plain, 16)?;
                if !os::constant_time_eq(&again[plain.len()..plain.len() + tag], given) {
                    return Err(operation_error("The data is not authentic (AES-GCM tag)."));
                }
                Ok(plain)
            }
        }
        Alg::RsaOaep => {
            let hash = key.hash();
            let rsa = key.rsa()?;
            if encrypt {
                if key.kind != Kind::Public {
                    return Err(access_error("RSA-OAEP encrypts with a public key."));
                }
            } else if key.kind != Kind::Private {
                return Err(access_error("RSA-OAEP decrypts with a private key."));
            }
            os::rsa_oaep(encrypt, hash, b1, &rsa, data)
        }
        _ => Err(not_supported("The algorithm does not encrypt.")),
    }
}

/// AES-CTR as Web Crypto counts: the counter block's rightmost `length` bits count, modulo 2^length, the others stay.
fn aes_ctr(key: &[u8], counter: &[u8], length: u32, data: &[u8]) -> Result<Secret> {
    let blocks = data.len().div_ceil(16) as u128;
    if length < 128 && blocks > (1u128 << length) {
        return Err(operation_error("The data is longer than AES-CTR's counter can count."));
    }
    let start = u128::from_be_bytes(counter.try_into().map_err(|_| operation_error("AES-CTR's counter is 16 bytes."))?);
    let mask = if length == 128 { u128::MAX } else { (1u128 << length) - 1 };
    let mut stream = Secret::try_zeroed(blocks as usize * 16)?;
    stream.truncate(0);
    for i in 0..blocks {
        let c = (start & !mask) | (start.wrapping_add(i) & mask);
        stream.0.extend_from_slice(&c.to_be_bytes());
    }
    let mut out = os::aes_ecb_encrypt(key, &stream)?;
    out.truncate(data.len());
    for (o, d) in out.iter_mut().zip(data) {
        *o ^= d;
    }
    Ok(out)
}

// ---- sign, verify ----

/// The digest ECDSA signs: the hash, cut to the curve's order length (FIPS 186-4: its leftmost bits).
fn ecdsa_digest(curve: Curve, hash: Hash, data: &[u8]) -> Result<Vec<u8>> {
    let mut digest = os::digest(hash, data)?;
    if curve == Curve::P521 {
        return Ok(digest); // 521 bits: every hash is shorter
    }
    digest.truncate(curve.size());
    Ok(digest)
}

fn pss_salt(p: &Value) -> Result<u32> {
    member_u32(p, "saltLength")?.ok_or_else(|| type_error("RSA-PSS needs a saltLength."))
}

fn sign(p: &Value, key: &Key, data: &[u8]) -> Result<Secret> {
    match key.alg {
        Alg::Hmac => Ok(Secret(os::hmac(key.hash(), &key.material, data)?)),
        Alg::Ecdsa => {
            if key.kind != Kind::Private {
                return Err(access_error("ECDSA signs with a private key."));
            }
            let curve = key.curve();
            let digest = ecdsa_digest(curve, Hash::parse(member_str(p, "hash")?)?, data)?;
            Ok(Secret(os::ecdsa_sign(curve, &digest, &key.material)?))
        }
        Alg::RsassaPkcs1 | Alg::RsaPss => {
            if key.kind != Kind::Private {
                return Err(access_error("RSA signs with a private key."));
            }
            let hash = key.hash();
            let salt = if key.alg == Alg::RsaPss { Some(pss_salt(p)?) } else { None };
            let digest = os::digest(hash, data)?;
            let rsa = key.rsa()?;
            Ok(Secret(os::rsa_sign(hash, salt, &digest, &rsa)?))
        }
        _ => Err(not_supported("The algorithm does not sign.")),
    }
}

fn verify(p: &Value, key: &Key, data: &[u8], signature: &[u8]) -> Result<bool> {
    match key.alg {
        Alg::Hmac => {
            let mac = Secret(os::hmac(key.hash(), &key.material, data)?);
            Ok(os::constant_time_eq(&mac, signature))
        }
        Alg::Ecdsa => {
            if key.kind != Kind::Public {
                return Err(access_error("ECDSA verifies with a public key."));
            }
            let curve = key.curve();
            let digest = ecdsa_digest(curve, Hash::parse(member_str(p, "hash")?)?, data)?;
            if signature.len() != 2 * curve.size() {
                return Ok(false);
            }
            os::ecdsa_verify(curve, &digest, &key.material, signature)
        }
        Alg::RsassaPkcs1 | Alg::RsaPss => {
            if key.kind != Kind::Public {
                return Err(access_error("RSA verifies with a public key."));
            }
            let hash = key.hash();
            let salt = if key.alg == Alg::RsaPss { Some(pss_salt(p)?) } else { None };
            let rsa = key.rsa()?;
            // (A signature is as long as the modulus: one whose first byte is 0 is not one without it, which macOS takes.)
            if signature.len() != der::trim(&rsa.n).len() {
                return Ok(false);
            }
            let digest = os::digest(hash, data)?;
            os::rsa_verify(hash, salt, &digest, &rsa, signature)
        }
        _ => Err(not_supported("The algorithm does not verify.")),
    }
}

// ---- deriveBits, deriveKey ----

fn derive_bits(place: &Place, p: &Value, key: &Key, length: Option<u32>, b1: &[u8], b2: &[u8]) -> Result<Secret> {
    match key.alg {
        Alg::Ecdh => {
            let public = handle(place, p, "public")?;
            if public.kind != Kind::Public {
                return Err(access_error("ECDH's public member is not a public key."));
            }
            if public.alg != Alg::Ecdh {
                return Err(access_error("ECDH's public key is not an ECDH key."));
            }
            if public.curve != key.curve {
                return Err(access_error("ECDH's public key is not on the private key's curve."));
            }
            if key.kind != Kind::Private {
                return Err(access_error("ECDH derives from a private key."));
            }
            let mut secret = os::ecdh(key.curve(), &key.material, &public.material)?;
            if let Some(bits) = length {
                if bits as usize > secret.len() * 8 {
                    return Err(operation_error("The length is longer than the shared secret."));
                }
                secret.truncate((bits as usize).div_ceil(8));
                mask_bits(&mut secret, bits as usize);
            }
            Ok(secret)
        }
        Alg::Hkdf => {
            let bits = length.ok_or_else(|| operation_error("HKDF needs a length."))?;
            if bits % 8 != 0 {
                return Err(operation_error("HKDF's length is a multiple of 8."));
            }
            let hash = hash_of(p)?;
            if bits as usize / 8 > 255 * hash.len() {
                return Err(operation_error("HKDF's length is at most 255 times the hash's."));
            }
            if bits == 0 {
                return Ok(Secret::default());
            }
            os::hkdf(hash, &key.material, b1, b2, bits as usize / 8)
        }
        Alg::Pbkdf2 => {
            let (hash, iterations, bytes) = pbkdf2_plan(p, length)?;
            if bytes == 0 {
                return Ok(Secret::default());
            }
            os::pbkdf2(hash, &key.material, b1, iterations, bytes)
        }
        _ => Err(not_supported("The algorithm does not derive bits.")),
    }
}

/// HKDF as RFC 5869 builds it over HMAC (extract, then expand), the HMAC the system's: macOS has no HKDF to call, and
/// Windows before 10 2004 neither.
#[allow(dead_code)]
pub(crate) fn hkdf_over_hmac(hash: Hash, ikm: &[u8], salt: &[u8], info: &[u8], length: usize) -> Result<Secret> {
    let prk = Secret(os::hmac(hash, salt, ikm)?);
    let mut out = Secret(Vec::with_capacity(length + hash.len()));
    let mut t = Secret::default();
    let mut counter = 1u8;
    while out.len() < length {
        let mut input = Secret(Vec::with_capacity(t.len() + info.len() + 1));
        input.0.extend_from_slice(&t);
        input.0.extend_from_slice(info);
        input.0.push(counter);
        t = Secret(os::hmac(hash, &prk, &input)?);
        out.0.extend_from_slice(&t);
        counter = counter.wrapping_add(1);
    }
    out.truncate(length);
    Ok(out)
}

/// Web Crypto's "get key length" of the key deriveKey makes.
fn key_length(derived: &Value) -> Result<Option<u32>> {
    let alg_params = derived.get("alg").ok_or_else(|| type_error("The derived key's algorithm is missing."))?;
    match Alg::parse(member_str(alg_params, "name")?)? {
        a if a.is_aes() => {
            let bits = member_u32(alg_params, "length")?.unwrap_or(0);
            if !matches!(bits, 128 | 192 | 256) {
                return Err(operation_error("An AES key's length is 128, 192 or 256 bits."));
            }
            Ok(Some(bits))
        }
        Alg::Hmac => match member_u32(alg_params, "length")? {
            None => Ok(Some(hash_of(alg_params)?.block_bits())),
            Some(0) => Err(type_error("An HMAC key's length cannot be zero.")),
            Some(n) => Ok(Some(n)),
        },
        Alg::Pbkdf2 | Alg::Hkdf => Ok(None),
        a if a.is_rsa() || a.is_ec() => Err(not_supported("Only secret keys can be derived.")),
        _ => Err(not_supported("Only secret keys can be derived.")),
    }
}

// ---- The C boundary (dombind.c; v8world.rs calls `run` directly). ----

thread_local! {
    /// The last call's outputs on this thread, each with its kind (true: a text, made a string by the glue).
    static OUTPUTS: RefCell<Vec<(Secret, bool)>> = const { RefCell::new(Vec::new()) };
}

/// Runs a call: 0 with its outputs ready (`lfcrypto_output`, `lfcrypto_output_kind`), 1 with "Name:message" as the
/// only output. A panic is caught here (an OperationError), so none crosses into C.
///
/// # Safety
/// `args` and `lengths` have `count` entries; each `args[i]` has `lengths[i]` bytes (or is null with 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcrypto_call(owner: *mut std::ffi::c_void, args: *const *const u8, lengths: *const usize, count: usize, outputs: *mut usize) -> u32 {
    let list: Vec<&[u8]> = (0..count)
        .map(|i| unsafe {
            let p = *args.add(i);
            let n = *lengths.add(i);
            if p.is_null() || n == 0 { &[][..] } else { std::slice::from_raw_parts(p, n) }
        })
        .collect();
    let (status, out) = run_in(world_id(owner as usize), transit_id(owner as usize), &list);
    let n = out.len();
    OUTPUTS.with(|o| *o.borrow_mut() = out);
    if !outputs.is_null() {
        unsafe { *outputs = n };
    }
    status
}

/// The world whose engine pointer is `owner` (the glue's, either engine's), by its id (`world::World::id`): what
/// every store and job here is keyed by, never the address, which a world made later may get (the integration's
/// F3-e). 0 for none (refused by `run`).
/// Where the keys in transit between the worlds of `owner`'s page wait: its ports' hub, which its workers' worlds
/// share (ports.rs, workers.rs). 0 for none.
pub fn transit_id(owner: usize) -> usize {
    crate::world::World::of(owner as *mut crate::Lfjs).map_or(0, |w| w.slot::<crate::ports::Ports>().hub.id as usize)
}

pub fn world_id(owner: usize) -> usize {
    crate::world::World::of(owner as *mut crate::Lfjs).map_or(0, |w| w.id as usize)
}

/// A call's outputs, panics caught: (0, outputs with their kinds) or (1, ["Name:message"]). `world`: its id.
pub fn run(world: usize, list: &[&[u8]]) -> (u32, Vec<(Secret, bool)>) {
    run_in(world, world, list)
}

/// `run`, with the place of the keys in transit between the page's worlds (`transit_id`).
pub fn run_in(world: usize, transit: usize, list: &[&[u8]]) -> (u32, Vec<(Secret, bool)>) {
    if world == 0 {
        return (1, vec![(Secret(b"OperationError:The world is gone.".to_vec()), true)]);
    }
    match std::panic::catch_unwind(|| dispatch(world, transit, list)) {
        Ok(Ok(Reply::Bytes(v))) => (0, v.into_iter().map(|b| (b, false)).collect()),
        Ok(Ok(Reply::Text(t))) => (0, vec![(t, true)]),
        Ok(Err((name, message))) => (1, vec![(Secret(format!("{name}:{message}").into_bytes()), true)]),
        Err(_) => (1, vec![(Secret(b"OperationError:The operation failed.".to_vec()), true)]),
    }
}

/// Fills `length` bytes at `bytes` (a typed array's memory) from the system's CSPRNG: 0, or 1 with "Name:message" as
/// the only output (the quota, a failing generator). A panic is caught here.
///
/// # Safety
/// `bytes` has `length` writable bytes (or is null with 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcrypto_fill(bytes: *mut u8, length: usize) -> u32 {
    if bytes.is_null() && length != 0 {
        OUTPUTS.with(|o| *o.borrow_mut() = vec![(Secret(b"OperationError:The array has no memory.".to_vec()), true)]);
        return 1;
    }
    let out: &mut [u8] = if length == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(bytes, length) } };
    let message = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fill(out))) {
        Ok(Ok(())) => return 0,
        Ok(Err((name, message))) => format!("{name}:{message}"),
        Err(_) => "OperationError:The operation failed.".to_string(),
    };
    OUTPUTS.with(|o| *o.borrow_mut() = vec![(Secret(message.into_bytes()), true)]);
    1
}

/// # Safety
/// `length` is writable; the pointer is valid until the next `lfcrypto_call` or `lfcrypto_done` on this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcrypto_output(index: usize, length: *mut usize) -> *const u8 {
    OUTPUTS.with(|o| {
        let o = o.borrow();
        let (p, n) = o.get(index).map_or((std::ptr::null(), 0), |s| (s.0.as_ptr(), s.0.len()));
        unsafe { *length = n };
        p
    })
}

/// An output's kind: 1 for a text (the glue makes it a string), 0 for bytes (an ArrayBuffer).
#[unsafe(no_mangle)]
pub extern "C" fn lfcrypto_output_kind(index: usize) -> u32 {
    OUTPUTS.with(|o| o.borrow().get(index).is_some_and(|s| s.1) as u32)
}

/// Wipes the outputs once they are copied.
#[unsafe(no_mangle)]
pub extern "C" fn lfcrypto_done() {
    OUTPUTS.with(|o| o.borrow_mut().clear());
}

// The tests of crypto.subtle.
#[cfg(test)]
mod tests;
#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod audit_tests;

/// With `--cfg lfcrypto_apple_check` on another system: the macOS backend's functions have the very types of the one
/// in use (two different functions in one array must coerce to one fn pointer type), so `cargo check` there proves apple.rs fits what this module calls.
#[cfg(all(lfcrypto_apple_check, not(target_os = "macos")))]
#[allow(unused_assignments, unused_variables)]
fn _apple_backend_fits() {
    macro_rules! same {
        ($($f:ident),*) => { $( let _ = [os::$f, apple::$f]; )* };
    }
    same!(
        random, digest, hmac, constant_time_eq, pbkdf2, hkdf, aes_ecb_encrypt, aes_cbc, aes_gcm_encrypt, aes_gcm_decrypt,
        ec_generate, ec_check_public, ec_public_of, ecdsa_sign, ecdsa_verify, ecdh, rsa_check, rsa_generate, rsa_sign,
        rsa_verify, rsa_oaep
    );
}

//! Other systems, and macOS until apple.rs has run there: randomness from the system (macOS: CCRandomGenerateBytes;
//! Linux, Android: the kernel's `/dev/urandom`), and `crypto.subtle`'s operations refused with a NotSupportedError.

use super::{Curve, Hash, Result, Rsa, Secret, not_supported, operation_error};
#[cfg(not(target_os = "macos"))]
use std::io::Read;

fn none<T>() -> Result<T> {
    if cfg!(target_os = "macos") {
        return Err(not_supported("Web Crypto's subtle operations are not yet verified on macOS (build with --cfg lfcrypto_apple to try them)."));
    }
    Err(not_supported("Web Crypto's subtle operations are not implemented on this system."))
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn CCRandomGenerateBytes(bytes: *mut std::ffi::c_void, count: usize) -> i32;
}

#[cfg(target_os = "macos")]
pub fn random(out: &mut [u8]) -> Result<()> {
    if !out.is_empty() && unsafe { CCRandomGenerateBytes(out.as_mut_ptr().cast(), out.len()) } != 0 {
        return Err(operation_error("The system's random generator failed."));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn random(out: &mut [u8]) -> Result<()> {
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(out))
        .map_err(|_| operation_error("The system's random generator failed."))
}

pub fn digest(_: Hash, _: &[u8]) -> Result<Vec<u8>> {
    none()
}
pub fn hmac(_: Hash, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
    none()
}
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | std::hint::black_box(x ^ y)) == 0
}
pub fn pbkdf2(_: Hash, _: &[u8], _: &[u8], _: u32, _: usize) -> Result<Secret> {
    none()
}
pub fn hkdf(_: Hash, _: &[u8], _: &[u8], _: &[u8], _: usize) -> Result<Secret> {
    none()
}
pub fn aes_ecb_encrypt(_: &[u8], _: &[u8]) -> Result<Secret> {
    none()
}
pub fn aes_cbc(_: bool, _: &[u8], _: &[u8], _: &[u8]) -> Result<Secret> {
    none()
}
pub fn aes_gcm_encrypt(_: &[u8], _: &[u8], _: &[u8], _: &[u8], _: usize) -> Result<Secret> {
    none()
}
pub fn aes_gcm_decrypt(_: &[u8], _: &[u8], _: &[u8], _: &[u8], _: &[u8]) -> Result<Secret> {
    none()
}
pub fn ec_generate(_: Curve) -> Result<Secret> {
    none()
}
pub fn ec_check_public(_: Curve, _: &[u8]) -> Result<()> {
    none()
}
pub fn ec_public_of(_: Curve, _: &[u8]) -> Result<Secret> {
    none()
}
pub fn ecdsa_sign(_: Curve, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
    none()
}
pub fn ecdsa_verify(_: Curve, _: &[u8], _: &[u8], _: &[u8]) -> Result<bool> {
    none()
}
pub fn ecdh(_: Curve, _: &[u8], _: &[u8]) -> Result<Secret> {
    none()
}
pub fn rsa_check(_: &Rsa) -> Result<()> {
    none()
}
pub fn rsa_generate(_: u32, _: &[u8]) -> Result<Rsa> {
    none()
}
pub fn rsa_sign(_: Hash, _: Option<u32>, _: &[u8], _: &Rsa) -> Result<Vec<u8>> {
    none()
}
pub fn rsa_verify(_: Hash, _: Option<u32>, _: &[u8], _: &Rsa, _: &[u8]) -> Result<bool> {
    none()
}
pub fn rsa_oaep(_: bool, _: Hash, _: &[u8], _: &Rsa, _: &[u8]) -> Result<Secret> {
    none()
}

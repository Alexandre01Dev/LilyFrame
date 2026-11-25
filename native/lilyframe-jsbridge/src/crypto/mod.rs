//! The system's CSPRNG for `crypto.getRandomValues` and `crypto.randomUUID` (src/dom/js/07-window.js), reached through
//! `__dom.crypto(op, ...)`: Windows' `BCryptGenRandom` (CNG, the system-preferred RNG), macOS's
//! `CCRandomGenerateBytes` (CommonCrypto), elsewhere the kernel's `/dev/urandom`; declarations written by hand, no
//! crate. No other source and no fallback: `Math.random` is never used, and a generator that fails throws.
//! Both hosts (the C# host, FrogLight) have it from this library with no code of theirs.

use std::cell::RefCell;
use std::sync::atomic::Ordering;

/// A DOMException: its name, and a message (never the bytes).
pub type Error = (&'static str, String);
pub type Result<T> = std::result::Result<T, Error>;

/// Bytes wiped when dropped.
#[derive(Default)]
pub struct Secret(pub Vec<u8>);

impl Secret {
    pub fn new(v: Vec<u8>) -> Secret {
        Secret(v)
    }
    pub fn zeroed(n: usize) -> Secret {
        Secret(vec![0; n])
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
    }
}

/// Writes zeros the compiler may not remove.
pub fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // SAFETY: a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(Ordering::SeqCst);
}

/// The most getRandomValues gives at a time (Web Crypto's quota).
pub const RANDOM_QUOTA: usize = 65536;

#[cfg(windows)]
#[link(name = "bcrypt", kind = "raw-dylib")]
unsafe extern "system" {
    fn BCryptGenRandom(algorithm: *mut std::ffi::c_void, buffer: *mut u8, length: u32, flags: u32) -> i32;
}

/// The system's CSPRNG, nothing else.
#[cfg(windows)]
pub fn os_random(out: &mut [u8]) -> Result<()> {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x2;
    for chunk in out.chunks_mut(1 << 20) {
        if unsafe { BCryptGenRandom(std::ptr::null_mut(), chunk.as_mut_ptr(), chunk.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } < 0 {
            return Err(("OperationError", "The system's random generator failed.".into()));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn CCRandomGenerateBytes(bytes: *mut std::ffi::c_void, count: usize) -> i32;
}

/// The system's CSPRNG, nothing else (written for macOS, not yet run on a Mac).
#[cfg(target_os = "macos")]
pub fn os_random(out: &mut [u8]) -> Result<()> {
    if !out.is_empty() && unsafe { CCRandomGenerateBytes(out.as_mut_ptr().cast(), out.len()) } != 0 {
        return Err(("OperationError", "The system's random generator failed.".into()));
    }
    Ok(())
}

/// The kernel's CSPRNG, nothing else.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn os_random(out: &mut [u8]) -> Result<()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(out))
        .map_err(|_| ("OperationError", "The system's random generator failed.".into()))
}

#[cfg(test)]
thread_local! {
    /// Makes the system's generator fail on this thread (the tests of the failure path).
    pub static FAIL_RANDOM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The system's CSPRNG (a test may make it fail).
fn system_random(out: &mut [u8]) -> Result<()> {
    #[cfg(test)]
    if FAIL_RANDOM.with(|f| f.get()) {
        return Err(("OperationError", "The system's random generator failed.".into()));
    }
    os_random(out)
}

/// getRandomValues: the view's own bytes (the glue gives its memory, read from its internal slots), within the quota.
pub fn fill(out: &mut [u8]) -> Result<()> {
    if out.len() > RANDOM_QUOTA {
        return Err(("QuotaExceededError", "getRandomValues takes at most 65536 bytes at a time.".into()));
    }
    system_random(out)
}

fn random_uuid() -> Result<String> {
    let mut b = Secret::zeroed(16);
    system_random(&mut b)?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]))
}

/// The entry point: `args[0]` names the operation ("random" with a byte count, "uuid"); its outputs, or the error.
pub fn call(_owner: usize, list: &[&[u8]]) -> Result<Vec<Secret>> {
    let arg = |i: usize| list.get(i).copied().unwrap_or(&[]);
    match std::str::from_utf8(arg(0)).unwrap_or("") {
        "random" => {
            let n: usize = std::str::from_utf8(arg(1)).ok().and_then(|s| s.parse().ok()).ok_or(("TypeError", "The length is not a number.".to_string()))?;
            if n > RANDOM_QUOTA {
                return Err(("QuotaExceededError", "getRandomValues takes at most 65536 bytes at a time.".into()));
            }
            let mut out = Secret::zeroed(n);
            system_random(&mut out)?;
            Ok(vec![out])
        }
        "uuid" => Ok(vec![Secret(random_uuid()?.into_bytes())]),
        _ => Err(("NotSupportedError", "This Web Crypto operation is not implemented.".into())),
    }
}

/// Forgets a world's keys when it is freed (none are kept yet).
pub fn release_world(_owner: usize) {}

// ---- The C boundary (dombind.c; v8world.rs calls `run` directly). ----

thread_local! {
    static OUTPUTS: RefCell<Vec<Secret>> = const { RefCell::new(Vec::new()) };
}

/// A call's outputs, panics caught: (0, outputs) or (1, ["Name:message"]).
pub fn run(owner: usize, list: &[&[u8]]) -> (u32, Vec<Secret>) {
    match std::panic::catch_unwind(|| call(owner, list)) {
        Ok(Ok(out)) => (0, out),
        Ok(Err((name, message))) => (1, vec![Secret(format!("{name}:{message}").into_bytes())]),
        Err(_) => (1, vec![Secret(b"OperationError:The operation failed.".to_vec())]),
    }
}

/// Runs a call: 0 with its outputs ready (`lfcrypto_output`), 1 with "Name:message" as the only output. A panic is
/// caught here, so none crosses into C.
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
    let (status, out) = run(owner as usize, &list);
    let n = out.len();
    OUTPUTS.with(|o| *o.borrow_mut() = out);
    if !outputs.is_null() {
        unsafe { *outputs = n };
    }
    status
}

/// Fills `length` bytes at `bytes` (a typed array's memory) from the system's CSPRNG: 0, or 1 with "Name:message" as
/// the only output (the quota, a failing generator). A panic is caught here.
///
/// # Safety
/// `bytes` has `length` writable bytes (or is null with 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcrypto_fill(bytes: *mut u8, length: usize) -> u32 {
    if bytes.is_null() && length != 0 {
        OUTPUTS.with(|o| *o.borrow_mut() = vec![Secret(b"OperationError:The array has no memory.".to_vec())]);
        return 1;
    }
    let out: &mut [u8] = if length == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(bytes, length) } };
    let message = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fill(out))) {
        Ok(Ok(())) => return 0,
        Ok(Err((name, message))) => format!("{name}:{message}"),
        Err(_) => "OperationError:The operation failed.".to_string(),
    };
    OUTPUTS.with(|o| *o.borrow_mut() = vec![Secret(message.into_bytes())]);
    1
}

/// # Safety
/// `length` is writable; the pointer is valid until the next `lfcrypto_call` or `lfcrypto_done` on this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcrypto_output(index: usize, length: *mut usize) -> *const u8 {
    OUTPUTS.with(|o| {
        let o = o.borrow();
        let (p, n) = o.get(index).map_or((std::ptr::null(), 0), |s| (s.as_ptr(), s.len()));
        unsafe { *length = n };
        p
    })
}

/// Wipes the outputs once they are copied.
#[unsafe(no_mangle)]
pub extern "C" fn lfcrypto_done() {
    OUTPUTS.with(|o| o.borrow_mut().clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_bytes_come_from_the_system_within_the_quota() {
        let a = call(0, &[b"random", b"65536"]).unwrap().remove(0);
        let b = call(0, &[b"random", b"65536"]).unwrap().remove(0);
        assert_eq!(a.len(), 65536);
        assert_ne!(&a[..], &b[..]);
        // Each byte value about equally often (256 expected each; a bias would show far beyond 4 sigma).
        let mut counts = [0usize; 256];
        for x in a.iter() {
            counts[*x as usize] += 1;
        }
        // Chi-square over the 256 values (255 degrees of freedom: about 255 +- 23 from a uniform source; 400 is beyond 6
        // sigma, so a sound source fails it next to never and a biased one at once).
        let chi2: f64 = counts.iter().map(|&c| (c as f64 - 256.0).powi(2) / 256.0).sum();
        assert!(chi2 < 400.0 && counts.iter().all(|&c| c > 0), "chi-square {chi2}: {counts:?}");
        assert_eq!(call(0, &[b"random", b"65537"]).err().unwrap().0, "QuotaExceededError");
        assert_eq!(call(0, &[b"random", b"x"]).err().unwrap().0, "TypeError");
        assert_eq!(call(0, &[b"random", b"0"]).unwrap()[0].len(), 0);
        let u = String::from_utf8(call(0, &[b"uuid"]).unwrap().remove(0).0.clone()).unwrap();
        assert!(u.len() == 36 && u.as_bytes()[14] == b'4' && b"89ab".contains(&u.as_bytes()[19]), "{u}");
        assert_eq!(run(0, &[b"subtle"]).0, 1);
    }
}

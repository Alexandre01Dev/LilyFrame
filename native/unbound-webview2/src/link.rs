//! The app's end of the link to its windows: the same frames as unbound-electron's main process speaks
//! (`native/unbound-electron/lib/transport.cjs`), whose window end is lilyframe-host's `electron.rs`.
//!
//! One server per app: loopback TCP, on every platform (unbound-electron uses a Unix socket on macOS and Linux; the
//! window end takes both). Each FrogLight window connects and says who it is first (HELLO: the one-time token given in
//! its environment, its window id); a connection that does not is closed. Frames: u32 little-endian length of what
//! follows, one byte of kind, the body.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::Duration;

/// Frame kinds, app to window.
pub const TO_PAGE: u8 = 1;
pub const COMMAND: u8 = 2;
pub const REPLY: u8 = 3;
pub const INIT: u8 = 4;
/// Frame kinds, window to app.
pub const HELLO: u8 = 0;
pub const FROM_PAGE: u8 = 1;
pub const EVENT: u8 = 2;
pub const REQUEST: u8 = 3;

pub const MAX_FRAME: usize = 512 * 1024 * 1024;
/// How long a window has to say who it is.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(15);

pub fn write_frame(out: &mut dyn Write, kind: u8, body: &[u8]) -> io::Result<()> {
    let len = u32::try_from(body.len() + 1).map_err(|_| io::Error::other("frame too long"))?;
    let mut head = [0u8; 5];
    head[..4].copy_from_slice(&len.to_le_bytes());
    head[4] = kind;
    out.write_all(&head)?;
    out.write_all(body)?;
    out.flush()
}

/// One frame, None at the end of the stream.
pub fn read_frame(input: &mut dyn Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut len = [0u8; 4];
    match input.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(io::Error::other(format!("unbound-webview2: a frame of {len} bytes")));
    }
    let mut body = vec![0u8; len];
    input.read_exact(&mut body)?;
    let kind = body.remove(0);
    Ok(Some((kind, body)))
}

/// A window's connection, once it said who it is: frames out through `send`.
pub struct Link {
    writer: Mutex<TcpStream>,
}

impl Link {
    pub fn new(stream: TcpStream) -> Link {
        Link { writer: Mutex::new(stream) }
    }

    pub fn send(&self, kind: u8, body: &[u8]) -> bool {
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        write_frame(&mut *w, kind, body).is_ok()
    }

    /// The answer to a window's request (`id` its u64, as the 8 bytes it came with).
    pub fn reply(&self, id: u64, text: &str) -> bool {
        let mut body = Vec::with_capacity(8 + text.len());
        body.extend_from_slice(&id.to_le_bytes());
        body.extend_from_slice(text.as_bytes());
        self.send(REPLY, &body)
    }

    pub fn close(&self) {
        let w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let _ = w.shutdown(std::net::Shutdown::Both);
    }
}

/// The listening end and its token.
pub struct Server {
    pub listener: TcpListener,
    pub endpoint: String,
    pub token: String,
}

impl Server {
    pub fn bind() -> io::Result<Server> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let endpoint = format!("tcp:{}", listener.local_addr()?);
        Ok(Server { listener, endpoint, token: token() })
    }
}

/// 32 bytes of the system's randomness, as hex: what a window must say first.
fn token() -> String {
    let mut bytes = [0u8; 32];
    if fill_random(&mut bytes).is_err() {
        // (No system source: the hasher's random keys, seeded per process by the OS, twice over.)
        use std::hash::{BuildHasher, Hasher};
        for chunk in bytes.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(std::process::id() as u64);
            chunk.copy_from_slice(&h.finish().to_le_bytes()[..chunk.len()]);
        }
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(windows)]
fn fill_random(out: &mut [u8]) -> Result<(), ()> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(alg: *mut core::ffi::c_void, buf: *mut u8, len: u32, flags: u32) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), out.as_mut_ptr(), out.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status == 0 { Ok(()) } else { Err(()) }
}

#[cfg(not(windows))]
fn fill_random(out: &mut [u8]) -> Result<(), ()> {
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).map_err(|_| ())
}

/// Equal tokens, compared in a time that does not depend on where they differ.
pub fn same_token(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let mut buf = Vec::new();
        write_frame(&mut buf, REQUEST, b"{\"t\":\"protocol\"}").unwrap();
        write_frame(&mut buf, EVENT, b"").unwrap();
        let mut r = &buf[..];
        assert_eq!(read_frame(&mut r).unwrap(), Some((REQUEST, b"{\"t\":\"protocol\"}".to_vec())));
        assert_eq!(read_frame(&mut r).unwrap(), Some((EVENT, vec![])));
        assert_eq!(read_frame(&mut r).unwrap(), None);
    }

    #[test]
    fn a_frame_of_no_length_is_refused() {
        let mut r = &[0u8, 0, 0, 0][..];
        assert!(read_frame(&mut r).is_err());
    }

    #[test]
    fn base64_as_the_rfc_says() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn tokens_differ_and_compare() {
        let (a, b) = (token(), token());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(same_token(&a, &a.clone()));
        assert!(!same_token(&a, &b));
        assert!(!same_token(&a, &a[..63]));
    }
}

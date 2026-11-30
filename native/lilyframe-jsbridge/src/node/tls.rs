//! TLS for the node runtime: the system's engine, driven with buffers in memory on the isolate's thread, as Node drives
//! OpenSSL (its TLSWrap): the bytes the transport received go in, the bytes to send and the plaintext come out, and the
//! JavaScript TLSSocket (js/041-tls.js) moves them between its transport and its readers. No thread, no socket here.
//!
//! On macOS that engine is Security.framework's SecureTransport: deprecated, but what the system has with I/O callbacks
//! (Network.framework owns its sockets). Its handshake stops when the peer's certificates are there
//! (kSSLSessionOptionBreakOnServerAuth): they are evaluated here against the system's roots or the program's `ca`,
//! without the host name (Node's checkServerIdentity, in JavaScript, does that), and the handshake goes on whatever the
//! result. As Node's: the JavaScript side fails the connection when `rejectUnauthorized` asks it to.
//!
//! Elsewhere there is none yet: `create` fails, and tls.connect with it (docs/node-isolate.md).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub struct Options {
    pub server: bool,
    /// SNI and the name the client asks for.
    pub servername: Option<String>,
    pub alpn: Vec<String>,
    /// SSLProtocol values (kTLSProtocol12 = 8, kTLSProtocol13 = 10); 0 for the engine's default.
    pub min: u32,
    pub max: u32,
    /// The certificate this end presents and its intermediates, DER, leaf first; empty for none.
    pub chain: Vec<Vec<u8>>,
    /// Its private key in the form SecKeyCreateWithData takes: (true, PKCS#1 DER) for RSA, (false, 04||X||Y||D) for EC.
    pub key: Option<(bool, Vec<u8>)>,
    /// The roots the peer's chain is evaluated against (DER); None for the system's.
    pub ca: Option<Vec<Vec<u8>>>,
    /// With `ca`: those roots only (Node's `ca` option) or added to the system's (SecureContext.addCACert).
    pub ca_only: bool,
    /// A server that asks its clients for a certificate.
    pub request_cert: bool,
}

/// What a `feed` did. `state`: 0 still in the handshake, 1 the handshake completed now, 2 open, 3 the peer closed
/// (close_notify, or the transport ended), -1 failed (`error`).
pub struct Fed {
    pub state: i32,
    pub out: Vec<u8>,
    pub plain: Vec<u8>,
    pub error: Option<(i32, String)>,
}

pub struct Info {
    pub protocol: u32,
    pub cipher: u32,
    pub alpn: Option<String>,
    /// The peer's chain as evaluated, DER, leaf first.
    pub peer: Vec<Vec<u8>>,
    /// Why the peer's chain was not trusted (an OSStatus and the system's words); None when it was, or when there was
    /// no chain to evaluate (`peer` empty).
    pub verify: Option<(i32, String)>,
    /// The name a client asked a server for (SNI).
    pub servername: Option<String>,
}

thread_local! {
    static SESSIONS: RefCell<HashMap<u32, imp::Session>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

pub fn create(o: Options) -> Result<u32, String> {
    let session = imp::Session::new(o)?;
    let id = NEXT.with(|n| {
        let id = n.get();
        n.set(id.wrapping_add(1).max(1));
        id
    });
    SESSIONS.with(|s| s.borrow_mut().insert(id, session));
    Ok(id)
}

fn with<R>(id: u32, f: impl FnOnce(&mut imp::Session) -> R) -> Option<R> {
    // The session is taken out while the engine runs: its callbacks reach their buffers by pointer, not through the map.
    let mut s = SESSIONS.with(|m| m.borrow_mut().remove(&id))?;
    let r = f(&mut s);
    SESSIONS.with(|m| m.borrow_mut().insert(id, s));
    Some(r)
}

/// The bytes the transport received (None: it ended).
pub fn feed(id: u32, input: Option<&[u8]>) -> Fed {
    with(id, |s| s.feed(input)).unwrap_or(Fed { state: -1, out: Vec::new(), plain: Vec::new(), error: Some((-1, "no such TLS session".into())) })
}

/// Plaintext to send: the records to write to the transport.
pub fn write(id: u32, plain: &[u8]) -> Result<Vec<u8>, (i32, String)> {
    with(id, |s| s.write(plain)).unwrap_or_else(|| Err((-1, "no such TLS session".into())))
}

/// close_notify: the bytes that say it.
pub fn close(id: u32) -> Vec<u8> {
    with(id, |s| s.close()).unwrap_or_default()
}

pub fn info(id: u32) -> Option<Info> {
    with(id, |s| s.info())
}

pub fn free(id: u32) {
    SESSIONS.with(|m| m.borrow_mut().remove(&id));
}

/// The system's trusted roots, DER (tls.rootCertificates).
pub fn roots() -> Vec<Vec<u8>> {
    imp::roots()
}

#[cfg(target_os = "macos")]
#[allow(non_upper_case_globals, non_snake_case)]
mod imp {
    use super::{Fed, Info, Options};
    use std::ffi::c_void;
    use std::os::raw::c_char;
    use std::ptr::null;

    type CFTypeRef = *const c_void;
    type CFIndex = isize;
    type OSStatus = i32;
    type SSLContextRef = *mut c_void;

    #[repr(C)]
    struct Opaque {
        _p: [u8; 0],
    }
    #[repr(C)]
    struct CFRange {
        location: CFIndex,
        length: CFIndex,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeArrayCallBacks: Opaque;
        static kCFTypeDictionaryKeyCallBacks: Opaque;
        static kCFTypeDictionaryValueCallBacks: Opaque;
        fn CFArrayCreate(alloc: CFTypeRef, values: *const CFTypeRef, n: CFIndex, callbacks: *const Opaque) -> CFTypeRef;
        fn CFArrayGetCount(a: CFTypeRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(a: CFTypeRef, i: CFIndex) -> CFTypeRef;
        fn CFDataCreate(alloc: CFTypeRef, bytes: *const u8, len: CFIndex) -> CFTypeRef;
        fn CFDataGetLength(d: CFTypeRef) -> CFIndex;
        fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
        fn CFStringCreateWithBytes(alloc: CFTypeRef, bytes: *const u8, n: CFIndex, encoding: u32, external: u8) -> CFTypeRef;
        fn CFStringGetLength(s: CFTypeRef) -> CFIndex;
        fn CFStringGetBytes(
            s: CFTypeRef,
            range: CFRange,
            encoding: u32,
            loss: u8,
            external: u8,
            buffer: *mut u8,
            max: CFIndex,
            used: *mut CFIndex,
        ) -> CFIndex;
        fn CFDictionaryCreate(
            alloc: CFTypeRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            n: CFIndex,
            key_callbacks: *const Opaque,
            value_callbacks: *const Opaque,
        ) -> CFTypeRef;
        fn CFErrorGetCode(e: CFTypeRef) -> CFIndex;
        fn CFErrorCopyDescription(e: CFTypeRef) -> CFTypeRef;
        fn CFRelease(t: CFTypeRef);
    }

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        static kSecAttrKeyType: CFTypeRef;
        static kSecAttrKeyTypeRSA: CFTypeRef;
        static kSecAttrKeyTypeECSECPrimeRandom: CFTypeRef;
        static kSecAttrKeyClass: CFTypeRef;
        static kSecAttrKeyClassPrivate: CFTypeRef;
        fn SecKeyCreateWithData(data: CFTypeRef, attributes: CFTypeRef, error: *mut CFTypeRef) -> CFTypeRef;
        fn SecCertificateCreateWithData(alloc: CFTypeRef, data: CFTypeRef) -> CFTypeRef;
        fn SecCertificateCopyData(c: CFTypeRef) -> CFTypeRef;
        // Not in the public headers, but exported (and what the open-source Security sources use to pair a key with
        // its certificate without a keychain).
        fn SecIdentityCreate(alloc: CFTypeRef, certificate: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn SecPolicyCreateSSL(server: u8, hostname: CFTypeRef) -> CFTypeRef;
        fn SecTrustSetPolicies(t: CFTypeRef, policies: CFTypeRef) -> OSStatus;
        fn SecTrustSetAnchorCertificates(t: CFTypeRef, anchors: CFTypeRef) -> OSStatus;
        fn SecTrustSetAnchorCertificatesOnly(t: CFTypeRef, only: u8) -> OSStatus;
        fn SecTrustSetNetworkFetchAllowed(t: CFTypeRef, allow: u8) -> OSStatus;
        fn SecTrustEvaluateWithError(t: CFTypeRef, error: *mut CFTypeRef) -> bool;
        fn SecTrustCopyCertificateChain(t: CFTypeRef) -> CFTypeRef;
        fn SecTrustCopyAnchorCertificates(anchors: *mut CFTypeRef) -> OSStatus;
        fn SecCopyErrorMessageString(status: OSStatus, reserved: *const c_void) -> CFTypeRef;

        fn SSLCreateContext(alloc: CFTypeRef, side: u32, kind: u32) -> SSLContextRef;
        fn SSLSetIOFuncs(
            ctx: SSLContextRef,
            read: extern "C" fn(*const c_void, *mut c_void, *mut usize) -> OSStatus,
            write: extern "C" fn(*const c_void, *const c_void, *mut usize) -> OSStatus,
        ) -> OSStatus;
        fn SSLSetConnection(ctx: SSLContextRef, connection: *const c_void) -> OSStatus;
        fn SSLSetPeerDomainName(ctx: SSLContextRef, name: *const c_char, len: usize) -> OSStatus;
        fn SSLSetSessionOption(ctx: SSLContextRef, option: u32, value: u8) -> OSStatus;
        fn SSLSetProtocolVersionMin(ctx: SSLContextRef, v: u32) -> OSStatus;
        fn SSLSetProtocolVersionMax(ctx: SSLContextRef, v: u32) -> OSStatus;
        fn SSLSetCertificate(ctx: SSLContextRef, certificates: CFTypeRef) -> OSStatus;
        fn SSLSetClientSideAuthenticate(ctx: SSLContextRef, auth: i32) -> OSStatus;
        fn SSLSetALPNProtocols(ctx: SSLContextRef, protocols: CFTypeRef) -> OSStatus;
        fn SSLCopyALPNProtocols(ctx: SSLContextRef, protocols: *mut CFTypeRef) -> OSStatus;
        fn SSLHandshake(ctx: SSLContextRef) -> OSStatus;
        fn SSLRead(ctx: SSLContextRef, data: *mut c_void, len: usize, processed: *mut usize) -> OSStatus;
        fn SSLWrite(ctx: SSLContextRef, data: *const c_void, len: usize, processed: *mut usize) -> OSStatus;
        fn SSLClose(ctx: SSLContextRef) -> OSStatus;
        fn SSLCopyPeerTrust(ctx: SSLContextRef, trust: *mut CFTypeRef) -> OSStatus;
        fn SSLGetNegotiatedProtocolVersion(ctx: SSLContextRef, v: *mut u32) -> OSStatus;
        fn SSLGetNegotiatedCipher(ctx: SSLContextRef, c: *mut u16) -> OSStatus;
        fn SSLCopyRequestedPeerNameLength(ctx: SSLContextRef, len: *mut usize) -> OSStatus;
        fn SSLCopyRequestedPeerName(ctx: SSLContextRef, name: *mut c_char, len: *mut usize) -> OSStatus;
    }

    const UTF8: u32 = 0x0800_0100;
    const errSSLWouldBlock: OSStatus = -9803;
    const errSSLClosedGraceful: OSStatus = -9805;
    const errSSLClosedAbort: OSStatus = -9806;
    const errSSLClosedNoNotify: OSStatus = -9816;
    const errSSLPeerAuthCompleted: OSStatus = -9841;
    const errSSLClientCertRequested: OSStatus = -9842;
    const kSSLServerSide: u32 = 0;
    const kSSLClientSide: u32 = 1;
    const kSSLStreamType: u32 = 0;
    const kSSLSessionOptionBreakOnServerAuth: u32 = 0;
    const kSSLSessionOptionBreakOnClientAuth: u32 = 2;
    const kTryAuthenticate: i32 = 2;
    const kTLSProtocol12: u32 = 8;

    /// A CF object this owns.
    struct Cf(CFTypeRef);
    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }

    fn data(b: &[u8]) -> Cf {
        Cf(unsafe { CFDataCreate(null(), b.as_ptr(), b.len() as CFIndex) })
    }
    fn data_bytes(d: CFTypeRef) -> Vec<u8> {
        if d.is_null() {
            return Vec::new();
        }
        unsafe {
            let n = CFDataGetLength(d) as usize;
            let p = CFDataGetBytePtr(d);
            if p.is_null() { Vec::new() } else { std::slice::from_raw_parts(p, n).to_vec() }
        }
    }
    fn string(text: &str) -> Cf {
        Cf(unsafe { CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as CFIndex, UTF8, 0) })
    }
    fn text(s: CFTypeRef) -> String {
        if s.is_null() {
            return String::new();
        }
        unsafe {
            let n = CFStringGetLength(s);
            let range = CFRange { location: 0, length: n };
            let mut used: CFIndex = 0;
            CFStringGetBytes(s, CFRange { location: 0, length: n }, UTF8, b'?', 0, std::ptr::null_mut(), 0, &mut used);
            let mut buf = vec![0u8; used as usize];
            CFStringGetBytes(s, range, UTF8, b'?', 0, buf.as_mut_ptr(), used, &mut used);
            String::from_utf8_lossy(&buf).into_owned()
        }
    }
    /// An array of the given objects (retained by it).
    fn array(items: &[CFTypeRef]) -> Cf {
        Cf(unsafe { CFArrayCreate(null(), items.as_ptr(), items.len() as CFIndex, &kCFTypeArrayCallBacks) })
    }
    fn items(a: CFTypeRef) -> Vec<CFTypeRef> {
        if a.is_null() {
            return Vec::new();
        }
        unsafe { (0..CFArrayGetCount(a)).map(|i| CFArrayGetValueAtIndex(a, i)).collect() }
    }
    fn message(status: OSStatus) -> String {
        let m = Cf(unsafe { SecCopyErrorMessageString(status, null()) });
        let t = text(m.0);
        if t.is_empty() { format!("TLS error {status}") } else { t }
    }
    fn certificates(ders: &[Vec<u8>]) -> Result<Vec<Cf>, String> {
        ders.iter()
            .map(|d| {
                let c = Cf(unsafe { SecCertificateCreateWithData(null(), data(d).0) });
                if c.0.is_null() { Err("a certificate could not be read (DER)".to_string()) } else { Ok(c) }
            })
            .collect()
    }

    /// The buffers the engine's callbacks read and write: what came from the transport, what goes to it.
    struct Io {
        inbound: Vec<u8>,
        at: usize,
        eof: bool,
        outbound: Vec<u8>,
    }

    extern "C" fn read_cb(connection: *const c_void, out: *mut c_void, len: *mut usize) -> OSStatus {
        // SAFETY: `connection` is the session's boxed Io, alive while its context is (SSLSetConnection), and only the
        // engine, on this thread, uses it while the call runs.
        let io = unsafe { &mut *(connection as *mut Io) };
        let want = unsafe { *len };
        let n = want.min(io.inbound.len() - io.at);
        unsafe {
            std::ptr::copy_nonoverlapping(io.inbound.as_ptr().add(io.at), out as *mut u8, n);
            *len = n;
        }
        io.at += n;
        if io.at == io.inbound.len() {
            io.inbound.clear();
            io.at = 0;
        }
        if n < want {
            if io.eof { errSSLClosedNoNotify } else { errSSLWouldBlock }
        } else {
            0
        }
    }

    extern "C" fn write_cb(connection: *const c_void, bytes: *const c_void, len: *mut usize) -> OSStatus {
        // SAFETY: as in read_cb.
        let io = unsafe { &mut *(connection as *mut Io) };
        let n = unsafe { *len };
        io.outbound.extend_from_slice(unsafe { std::slice::from_raw_parts(bytes as *const u8, n) });
        0
    }

    pub struct Session {
        ctx: SSLContextRef,
        io: Box<Io>,
        server: bool,
        established: bool,
        closed: bool,
        ca: Option<Cf>,
        ca_only: bool,
        peer: Vec<Vec<u8>>,
        verify: Option<(i32, String)>,
    }

    impl Drop for Session {
        fn drop(&mut self) {
            unsafe { CFRelease(self.ctx as CFTypeRef) }
        }
    }

    impl Session {
        pub fn new(o: Options) -> Result<Session, String> {
            let ctx = unsafe { SSLCreateContext(null(), if o.server { kSSLServerSide } else { kSSLClientSide }, kSSLStreamType) };
            if ctx.is_null() {
                return Err("the system's TLS engine could not be started".into());
            }
            let mut s = Session {
                ctx,
                io: Box::new(Io { inbound: Vec::new(), at: 0, eof: false, outbound: Vec::new() }),
                server: o.server,
                established: false,
                closed: false,
                ca: None,
                ca_only: o.ca_only,
                peer: Vec::new(),
                verify: None,
            };
            let check = |r: OSStatus, what: &str| if r == 0 { Ok(()) } else { Err(format!("{what}: {}", message(r))) };
            unsafe {
                check(SSLSetIOFuncs(ctx, read_cb, write_cb), "the TLS engine's I/O")?;
                check(SSLSetConnection(ctx, &*s.io as *const Io as *const c_void), "the TLS engine's I/O")?;
                if o.server {
                    if o.request_cert {
                        SSLSetClientSideAuthenticate(ctx, kTryAuthenticate);
                        SSLSetSessionOption(ctx, kSSLSessionOptionBreakOnClientAuth, 1);
                    }
                } else {
                    check(SSLSetSessionOption(ctx, kSSLSessionOptionBreakOnServerAuth, 1), "the TLS engine's options")?;
                    if let Some(name) = o.servername.as_deref().filter(|n| !n.is_empty()) {
                        check(SSLSetPeerDomainName(ctx, name.as_ptr() as *const c_char, name.len()), "servername")?;
                    }
                }
                if o.min != 0 {
                    check(SSLSetProtocolVersionMin(ctx, o.min), "minVersion")?;
                }
                if o.max != 0 && SSLSetProtocolVersionMax(ctx, o.max) != 0 && o.max > kTLSProtocol12 {
                    // A version the engine does not have: its highest.
                    SSLSetProtocolVersionMax(ctx, kTLSProtocol12);
                }
                // A client's protocols. SecureTransport's server side answers none (SSLCopyALPNProtocols gives it no
                // client list either: paramErr): a server's clients get no protocol, and speak their default.
                if !o.server && !o.alpn.is_empty() {
                    let names: Vec<Cf> = o.alpn.iter().map(|p| string(p)).collect();
                    let refs: Vec<CFTypeRef> = names.iter().map(|c| c.0).collect();
                    check(SSLSetALPNProtocols(ctx, array(&refs).0), "ALPNProtocols")?;
                }
                if !o.chain.is_empty() {
                    let Some((rsa, key)) = &o.key else { return Err("a certificate needs its private key".into()) };
                    let certs = certificates(&o.chain)?;
                    let attrs_k = [kSecAttrKeyType, kSecAttrKeyClass];
                    let attrs_v = [if *rsa { kSecAttrKeyTypeRSA } else { kSecAttrKeyTypeECSECPrimeRandom }, kSecAttrKeyClassPrivate];
                    let attrs = Cf(CFDictionaryCreate(
                        null(),
                        attrs_k.as_ptr(),
                        attrs_v.as_ptr(),
                        2,
                        &kCFTypeDictionaryKeyCallBacks,
                        &kCFTypeDictionaryValueCallBacks,
                    ));
                    let mut err: CFTypeRef = null();
                    let k = Cf(SecKeyCreateWithData(data(key).0, attrs.0, &mut err));
                    if k.0.is_null() {
                        let why = if err.is_null() { String::new() } else { text(Cf(CFErrorCopyDescription(err)).0) };
                        drop(Cf(err));
                        return Err(format!("the private key could not be read: {why}"));
                    }
                    let identity = Cf(SecIdentityCreate(null(), certs[0].0, k.0));
                    if identity.0.is_null() {
                        return Err("the private key does not go with the certificate".into());
                    }
                    let mut chain: Vec<CFTypeRef> = vec![identity.0];
                    chain.extend(certs[1..].iter().map(|c| c.0));
                    check(SSLSetCertificate(ctx, array(&chain).0), "the certificate")?;
                }
                if let Some(ca) = &o.ca {
                    let certs = certificates(ca)?;
                    let refs: Vec<CFTypeRef> = certs.iter().map(|c| c.0).collect();
                    s.ca = Some(array(&refs));
                }
            }
            Ok(s)
        }

        /// The peer's chain, against the roots: the handshake stopped for it (BreakOnServerAuth / BreakOnClientAuth).
        fn evaluate(&mut self) {
            unsafe {
                let mut t: CFTypeRef = null();
                if SSLCopyPeerTrust(self.ctx, &mut t) != 0 || t.is_null() {
                    return;
                }
                let trust = Cf(t);
                // The client's chain is evaluated as one (server = false), the server's as one; the name is not.
                let policy = Cf(SecPolicyCreateSSL(if self.server { 0 } else { 1 }, null()));
                SecTrustSetPolicies(trust.0, policy.0);
                if let Some(ca) = &self.ca {
                    SecTrustSetAnchorCertificates(trust.0, ca.0);
                    SecTrustSetAnchorCertificatesOnly(trust.0, if self.ca_only { 1 } else { 0 });
                }
                // No fetching of missing intermediates on the isolate's thread (OpenSSL does none either).
                SecTrustSetNetworkFetchAllowed(trust.0, 0);
                let mut err: CFTypeRef = null();
                let ok = SecTrustEvaluateWithError(trust.0, &mut err);
                self.verify = if ok {
                    None
                } else if err.is_null() {
                    Some((-1, "the certificate is not trusted".into()))
                } else {
                    let e = Cf(err);
                    Some((CFErrorGetCode(e.0) as i32, text(Cf(CFErrorCopyDescription(e.0)).0)))
                };
                let chain = Cf(SecTrustCopyCertificateChain(trust.0));
                self.peer = items(chain.0).into_iter().map(|c| data_bytes(Cf(SecCertificateCopyData(c)).0)).collect();
            }
        }

        pub fn feed(&mut self, input: Option<&[u8]>) -> Fed {
            match input {
                Some(b) => self.io.inbound.extend_from_slice(b),
                None => self.io.eof = true,
            }
            let mut fed = Fed { state: if self.established { 2 } else { 0 }, out: Vec::new(), plain: Vec::new(), error: None };
            if !self.established {
                loop {
                    let r = unsafe { SSLHandshake(self.ctx) };
                    match r {
                        0 => {
                            self.established = true;
                            fed.state = 1;
                            break;
                        }
                        errSSLWouldBlock | errSSLClosedNoNotify => break,
                        errSSLPeerAuthCompleted => self.evaluate(),
                        errSSLClientCertRequested => {}
                        e => {
                            fed.state = -1;
                            fed.error = Some((e, message(e)));
                            break;
                        }
                    }
                }
            }
            if self.established && !self.closed {
                let mut buf = vec![0u8; 16384];
                loop {
                    let mut n = 0usize;
                    let r = unsafe { SSLRead(self.ctx, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut n) };
                    fed.plain.extend_from_slice(&buf[..n]);
                    match r {
                        0 if n > 0 => continue,
                        0 | errSSLWouldBlock => break,
                        errSSLClosedGraceful | errSSLClosedNoNotify | errSSLClosedAbort => {
                            self.closed = true;
                            fed.state = 3;
                            break;
                        }
                        e => {
                            fed.state = -1;
                            fed.error = Some((e, message(e)));
                            break;
                        }
                    }
                }
            }
            if self.closed && fed.state != -1 {
                fed.state = 3;
            }
            fed.out = std::mem::take(&mut self.io.outbound);
            fed
        }

        pub fn write(&mut self, plain: &[u8]) -> Result<Vec<u8>, (i32, String)> {
            let mut at = 0;
            while at < plain.len() {
                let mut n = 0usize;
                let r = unsafe { SSLWrite(self.ctx, plain[at..].as_ptr() as *const c_void, plain.len() - at, &mut n) };
                at += n;
                // Our write callback takes everything: a short write only comes with an error.
                if r != 0 && r != errSSLWouldBlock {
                    self.io.outbound.clear();
                    return Err((r, message(r)));
                }
                if n == 0 && r != 0 {
                    break;
                }
            }
            Ok(std::mem::take(&mut self.io.outbound))
        }

        pub fn close(&mut self) -> Vec<u8> {
            unsafe { SSLClose(self.ctx) };
            std::mem::take(&mut self.io.outbound)
        }

        pub fn info(&mut self) -> Info {
            let mut protocol = 0u32;
            let mut cipher = 0u16;
            let mut alpn = None;
            let mut servername = None;
            unsafe {
                SSLGetNegotiatedProtocolVersion(self.ctx, &mut protocol);
                SSLGetNegotiatedCipher(self.ctx, &mut cipher);
                let mut a: CFTypeRef = null();
                if SSLCopyALPNProtocols(self.ctx, &mut a) == 0 && !a.is_null() {
                    let a = Cf(a);
                    alpn = items(a.0).first().map(|s| text(*s)).filter(|s| !s.is_empty());
                }
                if self.server {
                    let mut len = 0usize;
                    if SSLCopyRequestedPeerNameLength(self.ctx, &mut len) == 0 && len > 0 {
                        let mut name = vec![0u8; len + 1];
                        let mut n = name.len();
                        if SSLCopyRequestedPeerName(self.ctx, name.as_mut_ptr() as *mut c_char, &mut n) == 0 {
                            name.truncate(n.min(len));
                            while name.last() == Some(&0) {
                                name.pop();
                            }
                            servername = Some(String::from_utf8_lossy(&name).into_owned());
                        }
                    }
                }
            }
            Info { protocol, cipher: cipher as u32, alpn, peer: self.peer.clone(), verify: self.verify.clone(), servername }
        }
    }

    pub fn roots() -> Vec<Vec<u8>> {
        let mut a: CFTypeRef = null();
        if unsafe { SecTrustCopyAnchorCertificates(&mut a) } != 0 || a.is_null() {
            return Vec::new();
        }
        let a = Cf(a);
        items(a.0).into_iter().map(|c| data_bytes(Cf(unsafe { SecCertificateCopyData(c) }).0)).collect()
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{Fed, Info, Options};

    pub struct Session;

    impl Session {
        pub fn new(_: Options) -> Result<Session, String> {
            Err("TLS is not supported by LilyFrame's node runtime on this system yet".into())
        }
        pub fn feed(&mut self, _: Option<&[u8]>) -> Fed {
            Fed { state: -1, out: Vec::new(), plain: Vec::new(), error: None }
        }
        pub fn write(&mut self, _: &[u8]) -> Result<Vec<u8>, (i32, String)> {
            Err((-1, "no TLS".into()))
        }
        pub fn close(&mut self) -> Vec<u8> {
            Vec::new()
        }
        pub fn info(&mut self) -> Info {
            Info { protocol: 0, cipher: 0, alpn: None, peer: Vec::new(), verify: None, servername: None }
        }
    }

    pub fn roots() -> Vec<Vec<u8>> {
        Vec::new()
    }
}

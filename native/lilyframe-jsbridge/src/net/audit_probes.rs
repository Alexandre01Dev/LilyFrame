//! The independent audit's probes (2026-11-25, `audit-net-2026-11-25.md`), replayed as tests: loopback servers only,
//! bounded sizes and times. Each probe asserts what the fixes made true (E1 to E3, M1 to M5, F1 to F9); the ones that
//! probe WinHTTP itself (P7, P7b, P8c) keep printing what the system does, the reason for the bridge's own checks.

use super::*;
use std::sync::{Arc, Mutex as StdMutex};

fn net_of(js: *mut Lfjs) -> &'static super::super::Net {
    crate::world::World::of(js).unwrap().slot::<super::super::Net>()
}

/// Bytes of payload waiting in the inbox (all realms), and the number of events.
fn inbox_bytes(js: *mut Lfjs) -> (usize, usize) {
    let net = net_of(js);
    let inbox = net.shared.inbox.lock().unwrap();
    let total = inbox.events.iter().map(|ev| ev.payload.len()).sum();
    (total, inbox.events.len())
}

fn has_event(js: *mut Lfjs, id: u64, kind: &str) -> bool {
    net_of(js).shared.inbox.lock().unwrap().events.iter().any(|e| e.id == id && e.kind == kind)
}

/// A server that captures each request's raw head and answers 200 with an empty body.
fn capture_server() -> (u16, Arc<StdMutex<Vec<Vec<u8>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(StdMutex::new(Vec::new()));
    let s2 = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let seen = s2.clone();
            thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && head.len() < 65536 {
                    match s.read(&mut b) {
                        Ok(1) => head.push(b[0]),
                        _ => break,
                    }
                }
                seen.lock().unwrap().push(head);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
            });
        }
    });
    (port, seen)
}

fn hex_line(head: &[u8], name: &[u8]) -> String {
    let Some(at) = head.windows(name.len()).position(|w| w.eq_ignore_ascii_case(name)) else { return "(header absent)".into() };
    let rest = &head[at..];
    let end = rest.len().min(48);
    rest[..end].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// P1: the bridge grants what a host declares, the local network included when it says so. Where the declaration comes
/// from (C1: never a manifest found beside the content) is the hosts' to fix (lily/trust-capabilities).
#[test]
fn probe_p1_a_manifest_line_grants_the_local_network() {
    let s = server();
    let manifest = "dependency lilyframe_jsbridge 1\ncapability net * localNetwork=true maxResponseBytes=17179869184 maxRequests=1024\n";
    let p = Page::new(Some(manifest), "file:///C:/Users/x/Downloads/site/index.html");
    let r = p.run(&format!(
        "const a = await (await fetch('http://127.0.0.1:{0}/text')).text(); const b = await (await fetch('http://localhost:{0}/text')).text(); return [a, b];",
        s.port
    ));
    eprintln!("P1 manifest-granted loopback reads: {r}");
    eprintln!("P1 caps as the page reads them: {}", p.eval("JSON.stringify(Object.keys({}))"));
    assert_eq!(r, r#"["hello","hello"]"#);
}

/// P2: header values above U+00FF reach WinHTTP (the check is on UTF-8 bytes, not on code points): what goes on the wire.
#[test]
fn probe_p2_non_latin1_header_values_on_the_wire() {
    let (port, seen) = capture_server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"]}}}}"#));
    let cases = [
        ("X-A", "a\u{010D}\u{010A}X-Injected: yes"),
        ("X-B", "\u{00E9}t\u{00E9}"),
        ("X-C", "\u{0130}\u{263A}"),
        ("X-D", "\u{FF0D}\u{FF0A}"),
    ];
    let mut results = Vec::new();
    for (name, value) in cases {
        let before = seen.lock().unwrap().len();
        let head = format!(r#"{{"url":"http://127.0.0.1:{port}/h","method":"GET","headers":[[{},{}]]}}"#, crate::json::quote(name), crate::json::quote(value));
        let r = raw.op("net.fetch", &format!("{head}\n"));
        let ev = raw.events("\"e\":\"end\"");
        let got = seen.lock().unwrap().get(before).cloned().unwrap_or_default();
        let line = hex_line(&got, format!("{name}:").as_bytes());
        let injected = got.windows(14).any(|w| w.eq_ignore_ascii_case(b"\r\nX-Injected: "));
        eprintln!("P2 {name} {value:?}: op={r:?} ended={} wire=[{line}] injected_line={injected}", ev.contains("\"e\":\"end\""));
        // F1: a value above U+00FF is refused natively (é, U+00E9, is a byte and goes).
        assert!(!injected);
        assert_eq!(r.is_ok(), name == "X-B", "{name}: {r:?}");
        results.push((name, injected));
    }
    // Also through the DOM's own fetch (its Headers object): does it refuse a value above U+00FF?
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"]}}}}"#)), "file:///site/index.html");
    let before = seen.lock().unwrap().len();
    let r = p.run(&format!(
        "try {{ const r = await fetch('http://127.0.0.1:{port}/dom', {{ headers: {{ 'X-A': 'a\\u010d\\u010aX-Injected: yes' }} }}); return r.status; }} catch (e) {{ return 'threw ' + e.name + ': ' + e.message; }}"
    ));
    let got = seen.lock().unwrap().get(before).cloned().unwrap_or_default();
    eprintln!("P2 DOM fetch: {r} wire=[{}] injected={}", hex_line(&got, b"X-A:"), got.windows(14).any(|w| w.eq_ignore_ascii_case(b"\r\nX-Injected: ")));
    eprintln!("P2 results: {results:?}");
    // The DOM's Headers refuses it too, as Fetch's do.
    assert!(r.contains("threw TypeError"), "{r}");
}

/// P3: Authorization on a redirection to another origin (307, POST, body), and on one to the same origin.
#[test]
fn probe_p3_authorization_across_a_redirection() {
    let a = server();
    let b = server();
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}","http://127.0.0.1:{}"]}}}}"#, a.port, b.port)), "file:///site/index.html");
    let r = p.run(&format!(
        "const h = {{ Authorization: 'Bearer SECRET', 'X-Api-Key': 'K' }};
         const cross = await (await fetch('http://127.0.0.1:{a}/redirect?code=307&to=' + encodeURIComponent('http://127.0.0.1:{b}/echo'), {{ method: 'POST', body: 'payload', headers: h }})).json();
         const same = await (await fetch('http://127.0.0.1:{a}/redirect?code=307&to=/echo', {{ method: 'POST', body: 'payload', headers: h }})).json();
         return [cross.headers.authorization || null, cross.headers['x-api-key'] || null, cross.text, same.headers.authorization || null];",
        a = a.port,
        b = b.port
    ));
    eprintln!("P3 [cross auth, cross x-api-key, cross body, same auth]: {r}");
    // Authorization dropped toward another origin, kept toward the same; other headers follow, as Fetch has it.
    assert_eq!(r, r#"[null,"K","payload","Bearer SECRET"]"#);
}

/// P4: IPv6 zones, address classes the local check may miss, a name that does not resolve.
#[test]
fn probe_p4_addresses() {
    use super::super::url::Url;
    for u in ["http://[fe80::1%25eth0]/", "http://[fe80::1%eth0]/", "http://[fe80::1%251]/", "http://[::1%251]/"] {
        eprintln!("P4 parse {u}: {:?}", Url::parse(u).map(|x| x.href()));
        assert!(Url::parse(u).is_err(), "{u}");
    }
    for u in [
        "http://[fec0::1]/",
        "http://[::ffff:0:7f00:1]/",
        "http://[64:ff9b:1::7f00:1]/",
        "http://[2002:7f00:1::1]/",
        "http://[2002:c0a8:101::1]/",
        "http://[2001:0:4136:e378:8000:63bf:80ff:fffe]/",
        "http://[100::1]/",
        "http://192.88.99.1/",
        "http://[::]/",
    ] {
        let local = Url::parse(u).map(|x| x.is_local()).unwrap_or(false);
        eprintln!("P4 is_local {u}: {local}");
        // F2: every class that is not the internet's (192.88.99.1, the old 6to4 relay, is a public address).
        assert_eq!(local, u != "http://192.88.99.1/", "{u}");
    }
    let policy = super::super::Policy::of(&crate::caps::Capabilities::parse("capability net *").unwrap()).unwrap();
    let u = Url::parse("http://does-not-resolve.invalid/").unwrap();
    eprintln!("P4 check_resolved on a name that does not resolve: {:?}", policy.check_resolved(&u));
    // E3: a name that does not resolve here is refused (the system would resolve it again).
    assert!(policy.check_resolved(&u).is_err());
    let u = Url::parse("ws://127.0.0.1:1/").unwrap();
    eprintln!("P4 scheme ws in net.fetch's url parse: {:?}", u.scheme);
}

/// P5: what waits in the inbox for a realm nobody polls, outside the JS heap's limit (16 MB here).
#[test]
fn probe_p5_inbox_for_a_forged_realm_is_unbounded_by_the_heap() {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"],"maxBufferedBytes":8388608}}}}"#, s.port));
    // M2: a realm the world did not issue is refused.
    let head = format!(r#"{{"realm":77,"url":"http://127.0.0.1:{}/big?n=40000000","method":"GET"}}"#, s.port);
    assert!(raw.op("net.fetch", &format!("{head}\n")).unwrap_err().contains("no such realm"));
    // Nobody polls realm 0 here: the inbox stays within the world's budget, the requests' threads wait for room.
    let mut ids = Vec::new();
    for _ in 0..5 {
        let head = format!(r#"{{"realm":0,"url":"http://127.0.0.1:{}/big?n=40000000","method":"GET"}}"#, s.port);
        ids.push(raw.op("net.fetch", &format!("{head}\n")).unwrap());
    }
    let start = Instant::now();
    thread::sleep(Duration::from_millis(1500));
    let (bytes, events) = inbox_bytes(raw.0);
    eprintln!("P5 inbox after 5 x 40 MB to realm 0, budget 8 MB: {} MB in {events} events, {:?}", bytes >> 20, start.elapsed());
    assert!(bytes <= (8 << 20) + (1 << 20), "{bytes}");
    assert!(!ids.iter().any(|id| has_event(raw.0, id.parse().unwrap(), "end")));
    // Polled, it drains and the requests go on to their ends.
    let mut got = 0usize;
    let start = Instant::now();
    while got < 5 * 40_000_000 && start.elapsed() < Duration::from_secs(60) {
        got += parse_events(&raw.op("net.poll", "0").unwrap()).iter().filter(|e| e.1 == "data").map(|e| e.2).sum::<usize>();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(got, 5 * 40_000_000);
}

/// P6: sockets closed but never polled keep their sender thread, beyond maxRequests.
#[test]
fn probe_p6_sender_threads_beyond_max_requests() {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"],"maxRequests":2}}}}"#, s.port));
    let mut opened = 0;
    for _ in 0..8 {
        let r = raw.op("net.ws.open", &format!(r#"{{"realm":0,"url":"ws://127.0.0.1:{}/ws","protocols":[]}}"#, s.port));
        let Ok(id) = r else {
            eprintln!("P6 open refused: {r:?}");
            thread::sleep(Duration::from_millis(200));
            continue;
        };
        let id: u64 = id.parse().unwrap();
        opened += 1;
        raw.op("net.ws.send", &format!("{id} t\nclose-me")).unwrap();
        let start = Instant::now();
        while !has_event(raw.0, id, "close") && start.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(20));
        }
        // Let the receiving thread end (its Running count drops).
        thread::sleep(Duration::from_millis(100));
    }
    let net = net_of(raw.0);
    thread::sleep(Duration::from_millis(300));
    let threads = net.shared.threads.load(std::sync::atomic::Ordering::SeqCst);
    eprintln!("P6 opened {opened} sockets with maxRequests=2: counted threads now {threads}, sender channels {}", net.sockets.borrow().len());
    // M2: each closed socket's sender ends with it, counted with it: all eight open in turn, none left running, no
    // sender thread left either (the counter of their ends, not only of the sockets).
    assert_eq!((opened, threads, net.shared.senders.load(std::sync::atomic::Ordering::SeqCst)), (8, 0, 0));
}

/// P7: WinHTTP's handle values once closed: given again to the next handle?
#[test]
fn probe_p7_winhttp_handle_values_are_reused() {
    #[link(name = "winhttp", kind = "raw-dylib")]
    unsafe extern "system" {
        fn WinHttpOpen(agent: *const u16, access_type: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
        fn WinHttpConnect(session: *mut c_void, server: *const u16, port: u16, reserved: u32) -> *mut c_void;
        fn WinHttpOpenRequest(connect: *mut c_void, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> *mut c_void;
        fn WinHttpSendRequest(h: *mut c_void, headers: *const u16, headers_length: u32, optional: *const c_void, optional_length: u32, total: u32, context: usize) -> i32;
        fn WinHttpReceiveResponse(h: *mut c_void, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(h: *mut c_void, level: u32, name: *const u16, buffer: *mut c_void, length: *mut u32, index: *mut u32) -> i32;
        fn WinHttpCloseHandle(h: *mut c_void) -> i32;
    }
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let s = server();
    unsafe {
        let session = WinHttpOpen(w("probe").as_ptr(), 1, std::ptr::null(), std::ptr::null(), 0);
        let host = w("127.0.0.1");
        let connect = WinHttpConnect(session, host.as_ptr(), s.port, 0);
        let verb = w("GET");
        let (mut same, n) = (0, 200);
        for _ in 0..n {
            let a = WinHttpOpenRequest(connect, verb.as_ptr(), w("/text").as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
            WinHttpCloseHandle(a);
            let b = WinHttpOpenRequest(connect, verb.as_ptr(), w("/status?code=418").as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
            if a == b {
                same += 1;
            }
            WinHttpCloseHandle(b);
        }
        eprintln!("P7 a request handle closed then a new one opened: same value {same} times of {n}");
        // A stale value used after its close, as a request's thread does after a cancel closed its handle: does it reach
        // the request that now holds the value?
        let a = WinHttpOpenRequest(connect, verb.as_ptr(), w("/text").as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
        let stale = a;
        WinHttpCloseHandle(a);
        let b = WinHttpOpenRequest(connect, verb.as_ptr(), w("/status?code=418").as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
        let reused = stale == b;
        let sent = WinHttpSendRequest(stale, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0);
        let got = WinHttpReceiveResponse(stale, std::ptr::null_mut());
        let mut code = 0u32;
        let mut len = 4u32;
        let q = WinHttpQueryHeaders(stale, 19 | 0x2000_0000, std::ptr::null(), (&mut code as *mut u32).cast(), &mut len, std::ptr::null_mut());
        eprintln!("P7 stale value == new request's: {reused}; through the stale value: send={sent} receive={got} query={q} status={code} (418 = the other request's)");
        WinHttpCloseHandle(b);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
    }
}

/// P8: no automatic Windows logon: a 401 asking for Negotiate and NTLM is the page's, and nothing is sent.
#[test]
fn probe_p8_no_automatic_ntlm_or_negotiate() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(StdMutex::new(Vec::<String>::new()));
    let l2 = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let log = l2.clone();
            thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                while let Some(req) = read_request(&mut s) {
                    log.lock().unwrap().push(format!("{} {} auth={:?}", req.method, req.path, req.header("authorization")));
                    let _ = s.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Negotiate\r\nWWW-Authenticate: NTLM\r\nContent-Length: 0\r\n\r\n");
                }
            });
        }
    });
    for host in ["127.0.0.1", "localhost"] {
        let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://{host}:{port}"]}}}}"#)), "file:///site/index.html");
        let r = p.run(&format!("const r = await fetch('http://{host}:{port}/private'); return [r.status, r.headers.get('www-authenticate')];"));
        eprintln!("P8 {host}: page sees {r}");
        assert!(r.starts_with("[401,"), "{host}: {r}");
    }
    thread::sleep(Duration::from_millis(200));
    let seen = log.lock().unwrap().clone();
    eprintln!("P8 server saw: {seen:?}");
    // E1: nothing of the user's Windows identity: no Authorization at all.
    assert!(!seen.is_empty() && seen.iter().all(|l| l.ends_with("auth=None")), "{seen:?}");
}

/// P9: what the environment's override does to a host's `capability net off` (run alone, with LFJS_CAPABILITIES set).
#[test]
#[ignore]
fn probe_p9_environment_override() {
    let js = unsafe { lfjs_new(None, std::ptr::null_mut(), 16 << 20, 0, 0) };
    let declared = "capability net off";
    let status = unsafe { lfjs_set_capabilities(js, declared.as_ptr().cast(), declared.len()) };
    let code = "__lily_host('lily.capabilities')\0";
    unsafe { lfjs_eval(js, code.as_ptr().cast(), code.len() - 1, c"p9.js".as_ptr(), 0) };
    let mut n = 0usize;
    let p = unsafe { lfjs_text(js, &mut n) };
    let text = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned() };
    eprintln!("P9 LFJS_CAPABILITIES={:?}; host declared {declared:?} (status {status}); the world has {text}", std::env::var("LFJS_CAPABILITIES").ok());
    unsafe { lfjs_free(js) };
    // M1: whatever the environment says, a host's off stands (run alone with LFJS_CAPABILITIES set to a wide grant).
    assert_eq!(text, "{}");
}

/// P10: a close reason of 62 'é' (124 bytes) through the forged operation, and a reserved close code.
#[test]
fn probe_p10_close_reason_cut_and_reserved_code() {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"]}}}}"#, s.port));
    let id = raw.op("net.ws.open", &format!(r#"{{"url":"ws://127.0.0.1:{}/ws","protocols":[]}}"#, s.port)).unwrap();
    let opened = raw.events("\"e\":\"open\"");
    let reason: String = std::iter::repeat_n('\u{e9}', 62).collect();
    // F5: checked natively: a reason over 123 bytes, a reserved code, are refused at once (no 10 s wait, no 1006).
    assert!(raw.op("net.ws.close", &format!("{id} 4000 {reason}")).unwrap_err().contains("123 bytes"));
    assert!(raw.op("net.ws.close", &format!("{id} 1005 x")).unwrap_err().contains("InvalidAccessError"));
    eprintln!("P10 opened={}", opened.contains("open"));
    // A reason of 61 'é' (122 bytes) is whole: a clean close with it.
    let t = Instant::now();
    let reason: String = std::iter::repeat_n('\u{e9}', 61).collect();
    raw.op("net.ws.close", &format!("{id} 4000 {reason}")).unwrap();
    let events = raw.events("\"e\":\"close\"");
    eprintln!("P10 close event: {:?} after {:?}", events.lines().filter(|l| l.contains("close")).collect::<Vec<_>>(), t.elapsed());
    assert!(events.contains("\"code\":4000") && events.contains("\"clean\":true") && t.elapsed() < Duration::from_secs(5), "{events}");
}

/// P11: net.fetch takes a ws: URL (sent as plain HTTP).
#[test]
fn probe_p11_fetch_with_a_ws_url() {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"]}}}}"#, s.port));
    let r = raw.op("net.fetch", &format!("{{\"url\":\"ws://127.0.0.1:{}/text\",\"method\":\"GET\"}}\n", s.port));
    eprintln!("P11 op={r:?}");
    // F6: refused.
    assert!(r.unwrap_err().contains("http: and https:"));
}

fn b64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    };
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in s.bytes().filter_map(val) {
        acc = (acc << 6) | c;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

fn ntlm_type2() -> Vec<u8> {
    let utf16 = |s: &str| s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>();
    let target = utf16("LFAUDIT");
    let mut info = Vec::new();
    for (id, v) in [(2u16, utf16("LFAUDIT")), (1u16, utf16("LFSRV")), (0u16, Vec::new())] {
        info.extend(id.to_le_bytes());
        info.extend((v.len() as u16).to_le_bytes());
        info.extend(v);
    }
    let header = 56u32;
    let mut m = b"NTLMSSP\0".to_vec();
    m.extend(2u32.to_le_bytes());
    m.extend((target.len() as u16).to_le_bytes());
    m.extend((target.len() as u16).to_le_bytes());
    m.extend(header.to_le_bytes());
    m.extend(0xE289_8215u32.to_le_bytes());
    m.extend([1u8, 2, 3, 4, 5, 6, 7, 8]);
    m.extend([0u8; 8]);
    m.extend((info.len() as u16).to_le_bytes());
    m.extend((info.len() as u16).to_le_bytes());
    m.extend((header + target.len() as u32).to_le_bytes());
    m.extend([10u8, 0, 0x61, 0x4a, 0, 0, 0, 0x0f]);
    m.extend(target);
    m.extend(info);
    m
}

/// What an NTLM message in a header holds, without its values: its type and the lengths of its fields.
fn ntlm_summary(header: &str) -> String {
    let token = header.split_once(' ').map_or(header, |(_, t)| t);
    let bytes = b64_decode(token);
    let Some(at) = bytes.windows(8).position(|w| w == b"NTLMSSP\0") else { return format!("not NTLM ({} bytes, SPNEGO or Kerberos?)", bytes.len()) };
    let m = &bytes[at..];
    let u16_at = |o: usize| m.get(o..o + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let kind = m.get(8).copied().unwrap_or(0);
    if kind == 3 {
        format!("type 3: lm {} nt {} domain {} user {} workstation {} (lengths only)", u16_at(12), u16_at(20), u16_at(28), u16_at(36), u16_at(44))
    } else {
        format!("type {kind}")
    }
}

/// P8b: the same 401, then a challenge (NTLM type 2) on the connection: does WinHTTP answer with credentials (type 3)?
#[test]
fn probe_p8b_ntlm_challenge_answered() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(StdMutex::new(Vec::<String>::new()));
    let l2 = log.clone();
    let challenge = format!("{}", base64(&ntlm_type2()));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (log, challenge) = (l2.clone(), challenge.clone());
            thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                while let Some(req) = read_request(&mut s) {
                    let auth = req.header("authorization").map(str::to_owned);
                    let scheme = auth.as_deref().and_then(|a| a.split(' ').next()).unwrap_or("").to_string();
                    log.lock().unwrap().push(match &auth { Some(a) => format!("{} {}", scheme, ntlm_summary(a)), None => "no authorization".into() });
                    let answer = match &auth {
                        Some(a) if ntlm_summary(a).starts_with("type 1") => format!("HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: {scheme} {challenge}\r\nContent-Length: 0\r\n\r\n"),
                        Some(_) => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nin".to_string(),
                        None => "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Negotiate\r\nWWW-Authenticate: NTLM\r\nContent-Length: 0\r\n\r\n".to_string(),
                    };
                    let _ = s.write_all(answer.as_bytes());
                }
            });
        }
    });
    for host in ["127.0.0.1", "localhost"] {
        let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://{host}:{port}"]}}}}"#)), "file:///site/index.html");
        let r = p.run(&format!("const r = await fetch('http://{host}:{port}/private'); return [r.status, await r.text()];"));
        thread::sleep(Duration::from_millis(100));
        let seen = std::mem::take(&mut *log.lock().unwrap());
        eprintln!("P8b {host}: page sees {r}; server saw {seen:?}");
        // E1: no NTLM message of any type (no machine name, no user, no NTLMv2 answer): the page gets the 401.
        assert_eq!(r, r#"[401,""]"#, "{host}");
        assert!(!seen.is_empty() && seen.iter().all(|l| l == "no authorization"), "{host}: {seen:?}");
        // The page's own header still goes; a WebSocket's handshake asks no credentials either.
        let r = p.run(&format!("const r = await fetch('http://{host}:{port}/private', {{ headers: {{ Authorization: 'Bearer page' }} }}); return r.status;"));
        thread::sleep(Duration::from_millis(100));
        let seen = std::mem::take(&mut *log.lock().unwrap());
        assert!(r == "200" && seen.iter().any(|l| l.starts_with("Bearer")), "{host}: {r} {seen:?}");
        let r = p.run(&format!(
            "return await new Promise((resolve) => {{ const ws = new WebSocket('ws://{host}:{port}/ws'); const ev = []; ws.onopen = () => ev.push('open'); ws.onerror = () => ev.push('error'); ws.onclose = (e) => resolve([...ev, e.code]); }});"
        ));
        thread::sleep(Duration::from_millis(100));
        let seen = std::mem::take(&mut *log.lock().unwrap());
        assert_eq!(r, r#"["error",1006]"#, "{host}");
        assert!(seen.iter().all(|l| l == "no authorization"), "{host}: {seen:?}");
    }
}

/// P7b: a stale request handle's value, once WinHTTP gives it to a new request, reaches that request.
#[test]
fn probe_p7b_a_stale_handle_reaches_the_request_that_reuses_its_value() {
    #[link(name = "winhttp", kind = "raw-dylib")]
    unsafe extern "system" {
        fn WinHttpOpen(agent: *const u16, access_type: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
        fn WinHttpConnect(session: *mut c_void, server: *const u16, port: u16, reserved: u32) -> *mut c_void;
        fn WinHttpOpenRequest(connect: *mut c_void, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> *mut c_void;
        fn WinHttpSendRequest(h: *mut c_void, headers: *const u16, headers_length: u32, optional: *const c_void, optional_length: u32, total: u32, context: usize) -> i32;
        fn WinHttpReceiveResponse(h: *mut c_void, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(h: *mut c_void, level: u32, name: *const u16, buffer: *mut c_void, length: *mut u32, index: *mut u32) -> i32;
        fn WinHttpCloseHandle(h: *mut c_void) -> i32;
    }
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let s = server();
    unsafe {
        let session = WinHttpOpen(w("probe").as_ptr(), 1, std::ptr::null(), std::ptr::null(), 0);
        let host = w("127.0.0.1");
        let connect = WinHttpConnect(session, host.as_ptr(), s.port, 0);
        let verb = w("GET");
        for attempt in 0..2000 {
            let a = WinHttpOpenRequest(connect, verb.as_ptr(), w("/text").as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
            let stale = a;
            WinHttpCloseHandle(a);
            let b = WinHttpOpenRequest(connect, verb.as_ptr(), w("/status?code=418").as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
            if stale != b {
                WinHttpCloseHandle(b);
                continue;
            }
            let sent = WinHttpSendRequest(stale, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0);
            let got = WinHttpReceiveResponse(stale, std::ptr::null_mut());
            let mut code = 0u32;
            let mut len = 4u32;
            let q = WinHttpQueryHeaders(stale, 19 | 0x2000_0000, std::ptr::null(), (&mut code as *mut u32).cast(), &mut len, std::ptr::null_mut());
            eprintln!("P7b attempt {attempt}: the closed handle's value is the new request's; through it: send={sent} receive={got} query={q} status={code} (418: the new request's response, read through the stale value)");
            WinHttpCloseHandle(b);
            break;
        }
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
    }
}

/// P8c: WinHTTP alone against the same NTLM server (127.0.0.1): which settings send the user's credentials.
#[test]
fn probe_p8c_winhttp_autologon_matrix() {
    #[link(name = "winhttp", kind = "raw-dylib")]
    unsafe extern "system" {
        fn WinHttpOpen(agent: *const u16, access_type: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
        fn WinHttpConnect(session: *mut c_void, server: *const u16, port: u16, reserved: u32) -> *mut c_void;
        fn WinHttpOpenRequest(connect: *mut c_void, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> *mut c_void;
        fn WinHttpSetOption(h: *mut c_void, option: u32, buffer: *const c_void, length: u32) -> i32;
        fn WinHttpAddRequestHeaders(h: *mut c_void, headers: *const u16, length: u32, modifiers: u32) -> i32;
        fn WinHttpSendRequest(h: *mut c_void, headers: *const u16, headers_length: u32, optional: *const c_void, optional_length: u32, total: u32, context: usize) -> i32;
        fn WinHttpReceiveResponse(h: *mut c_void, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(h: *mut c_void, level: u32, name: *const u16, buffer: *mut c_void, length: *mut u32, index: *mut u32) -> i32;
        fn WinHttpCloseHandle(h: *mut c_void) -> i32;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(StdMutex::new(Vec::<String>::new()));
    let l2 = log.clone();
    let challenge = base64(&ntlm_type2());
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (log, challenge) = (l2.clone(), challenge.clone());
            thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                while let Some(req) = read_request(&mut s) {
                    let auth = req.header("authorization").map(str::to_owned);
                    let scheme = auth.as_deref().and_then(|a| a.split(' ').next()).unwrap_or("").to_string();
                    log.lock().unwrap().push(match &auth { Some(a) if scheme == "Bearer" => "Bearer (the page's own header)".into(), Some(a) => format!("{} {}", scheme, ntlm_summary(a)), None => "no authorization".into() });
                    let answer = match &auth {
                        Some(a) if ntlm_summary(a).starts_with("type 1") => format!("HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: {scheme} {challenge}\r\nContent-Length: 0\r\n\r\n"),
                        Some(_) => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nin".to_string(),
                        None => "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Negotiate\r\nWWW-Authenticate: NTLM\r\nContent-Length: 0\r\n\r\n".to_string(),
                    };
                    let _ = s.write_all(answer.as_bytes());
                }
            });
        }
    });
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    // (name, autologon level on the request or None, disable-feature flags, a header of the page's own)
    let cases: [(&str, Option<u32>, u32, Option<&str>); 6] = [
        ("nothing set", None, 0, None),
        ("LOW", Some(1), 0, None),
        ("HIGH (the bridge: cookies|redirects off)", Some(2), 0x1 | 0x2, None),
        ("HIGH + DISABLE_AUTHENTICATION", Some(2), 0x1 | 0x2 | 0x4, None),
        ("HIGH + DISABLE_AUTHENTICATION + the page's Bearer", Some(2), 0x1 | 0x2 | 0x4, Some("Authorization: Bearer x\r\n")),
        ("DISABLE_AUTHENTICATION alone", None, 0x4, None),
    ];
    unsafe {
        let session = WinHttpOpen(w("probe").as_ptr(), 4, std::ptr::null(), std::ptr::null(), 0);
        for (name, level, disable, header) in cases {
            let host = w("127.0.0.1");
            let connect = WinHttpConnect(session, host.as_ptr(), port, 0);
            let r = WinHttpOpenRequest(connect, w("GET").as_ptr(), w("/private").as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
            let mut ok = true;
            if disable != 0 {
                ok &= WinHttpSetOption(r, 63, (&disable as *const u32).cast(), 4) != 0;
            }
            if let Some(l) = level {
                ok &= WinHttpSetOption(r, 77, (&l as *const u32).cast(), 4) != 0;
            }
            if let Some(h) = header {
                let wh = w(h);
                ok &= WinHttpAddRequestHeaders(r, wh.as_ptr(), (wh.len() - 1) as u32, 0x2000_0000) != 0;
            }
            let sent = WinHttpSendRequest(r, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(r, std::ptr::null_mut()) != 0;
            let mut code = 0u32;
            let mut len = 4u32;
            WinHttpQueryHeaders(r, 19 | 0x2000_0000, std::ptr::null(), (&mut code as *mut u32).cast(), &mut len, std::ptr::null_mut());
            WinHttpCloseHandle(r);
            WinHttpCloseHandle(connect);
            thread::sleep(Duration::from_millis(100));
            let seen = std::mem::take(&mut *log.lock().unwrap());
            eprintln!("P8c {name}: options set={ok} sent={sent} status={code}; server saw {seen:?}");
            // What the bridge sets (DISABLE_AUTHENTICATION): nothing of WinHTTP's own, the page's header alone.
            if disable & 0x4 != 0 {
                let expected = if header.is_some() { "Bearer (the page's own header)" } else { "no authorization" };
                assert!(seen.iter().all(|l| l == expected), "{name}: {seen:?}");
            }
        }
        WinHttpCloseHandle(session);
    }
}

/// Each event of a poll's text: (id, kind, payload length, the JSON line).
fn parse_events(text: &str) -> Vec<(u64, String, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let Some(nl) = chars[at..].iter().position(|&c| c == '\n') else { break };
        let line: String = chars[at..at + nl].iter().collect();
        let j = crate::json::Json::parse(&line).unwrap();
        let n = j.get("n").and_then(|v| v.num()).unwrap_or(0.0) as usize;
        let id = j.get("id").and_then(|v| v.num()).unwrap_or(0.0) as u64;
        let kind = j.get("e").and_then(|v| v.str()).unwrap_or("").to_string();
        out.push((id, kind, n, line));
        at += nl + 1 + n;
    }
    out
}

/// P12: the interleaving that makes an aborted request's thread use its closed handle: the aborted thread paused between
/// two WinHTTP calls (here by holding the inbox's lock, as a page's poll of a large inbox does), the abort's closer
/// closing its handle, a new request opened meanwhile. Does the new request lose its body to the aborted thread?
#[test]
fn probe_p12_an_aborted_requests_thread_reads_the_next_requests_body() {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"]}}}}"#, s.port));
    let net = net_of(raw.0);
    let (mut ok, mut short, mut failed, mut tries) = (0, 0, 0, 0);
    let mut examples = Vec::new();
    let started = Instant::now();
    while tries < 120 && started.elapsed() < Duration::from_secs(90) {
        tries += 1;
        let a: u64 = raw.op("net.fetch", &format!("{{\"url\":\"http://127.0.0.1:{}/big?n=4000000\",\"method\":\"GET\"}}\n", s.port)).unwrap().parse().unwrap();
        let t = Instant::now();
        while !has_event(raw.0, a, "data") && t.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(1));
        }
        let guard = net.shared.inbox.lock().unwrap();
        raw.op("net.abort", &a.to_string()).unwrap();
        thread::sleep(Duration::from_millis(20));
        let b: u64 = raw.op("net.fetch", &format!("{{\"url\":\"http://127.0.0.1:{}/big?n=300000\",\"method\":\"GET\"}}\n", s.port)).unwrap().parse().unwrap();
        thread::sleep(Duration::from_millis(80));
        drop(guard);
        let (mut bytes, mut end, mut error) = (0usize, false, None);
        let t = Instant::now();
        while !end && error.is_none() && t.elapsed() < Duration::from_secs(5) {
            for (id, kind, n, line) in parse_events(&raw.op("net.poll", "0").unwrap()) {
                if id != b {
                    continue;
                }
                match kind.as_str() {
                    "data" => bytes += n,
                    "end" => end = true,
                    "error" => error = Some(line),
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(2));
        }
        match (&error, end, bytes) {
            (None, true, 300000) => ok += 1,
            (None, _, _) => {
                short += 1;
                if examples.len() < 3 {
                    examples.push(format!("try {tries}: B got {bytes} of 300000, end={end}"));
                }
            }
            (Some(e), _, _) => {
                failed += 1;
                if examples.len() < 3 {
                    examples.push(format!("try {tries}: B got {bytes} then {e}"));
                }
            }
        }
    }
    eprintln!("P12 {tries} tries in {:?}: B whole {ok}, B short without error {short}, B failed {failed}; {examples:?}", started.elapsed());
    // E2: the aborted request's thread never touches B's handle: B always whole.
    assert_eq!((ok, short, failed), (tries, 0, 0), "{examples:?}");
}

/// P13: what a request and a WebSocket handshake carry (no Origin? which agent?).
#[test]
fn probe_p13_what_goes_on_the_wire() {
    let (port, seen) = capture_server();
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"]}}}}"#)), "file:///site/index.html");
    let _ = p.run(&format!("try {{ await fetch('http://127.0.0.1:{port}/a?x=1', {{ method: 'POST', body: 'b', credentials: 'include', referrer: 'https://ref.test/', mode: 'cors' }}); }} catch (e) {{}} return 1;"));
    let _ = p.run(&format!("await new Promise((r) => {{ const ws = new WebSocket('ws://127.0.0.1:{port}/ws', ['chat']); ws.onclose = r; }}); return 1;"));
    let heads = seen.lock().unwrap().clone();
    assert_eq!(heads.len(), 2);
    for head in heads.iter() {
        let text = String::from_utf8_lossy(head).to_ascii_lowercase();
        eprintln!("P13 wire:\n{}", text.replace("\r\n", " | "));
        // No Origin, Referer, Cookie, nor credentials of WinHTTP's own, on a request nor on a handshake.
        for name in ["\r\norigin:", "\r\nreferer:", "\r\ncookie:", "\r\nauthorization:"] {
            assert!(!text.contains(name), "{name} in {text}");
        }
    }
}

/// A client's frame as a server reads it: (FIN, opcode, the client's mask bit, the payload unmasked).
fn read_client_frame(s: &mut TcpStream) -> Option<(bool, u8, bool, Vec<u8>)> {
    let mut h = [0u8; 2];
    s.read_exact(&mut h).ok()?;
    let (masked, mut n) = (h[1] & 0x80 != 0, (h[1] & 0x7f) as u64);
    if n == 126 {
        let mut b = [0u8; 2];
        s.read_exact(&mut b).ok()?;
        n = u16::from_be_bytes(b) as u64;
    } else if n == 127 {
        let mut b = [0u8; 8];
        s.read_exact(&mut b).ok()?;
        n = u64::from_be_bytes(b);
    }
    let mut mask = [0u8; 4];
    if masked {
        s.read_exact(&mut mask).ok()?;
    }
    let mut payload = vec![0u8; n.min(1 << 20) as usize];
    s.read_exact(&mut payload).ok()?;
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    Some((h[0] & 0x80 != 0, h[0] & 0x0f, masked, payload))
}

/// P14: WebSocket framing as WinHTTP does it: the client's mask, fragments, a server frame masked, RSV1, a long ping.
/// Each step waits on the other side's frame, not on a timer: the same events whatever the machine's load. (Made so,
/// it found that an empty message or a close without a reason failed the socket: WinHTTP's ERROR_INVALID_PARAMETER for
/// a non-null empty buffer.)
#[test]
fn probe_p14_websocket_framing() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let masked = Arc::new(StdMutex::new(None::<bool>));
    let got = Arc::new(StdMutex::new(Vec::<(String, u8, Vec<u8>)>::new()));
    let (m2, g2) = (masked.clone(), got.clone());
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (masked, got) = (m2.clone(), g2.clone());
            thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                let Some(req) = read_request(&mut s) else { return };
                let key = req.header("sec-websocket-key").unwrap_or("").to_string();
                let accept = base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
                let _ = s.write_all(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").as_bytes());
                let raw = |s: &mut TcpStream, bytes: &[u8]| { let _ = s.write_all(bytes); let _ = s.flush(); };
                // The page's "x", sent once open (its mask bit noted).
                let Some((_, _, m, _)) = read_client_frame(&mut s) else { return };
                *masked.lock().unwrap() = Some(m);
                match req.path.as_str() {
                    "/m1" => {
                        raw(&mut s, &[0x01, 2, b'a', b'b']);
                        raw(&mut s, &[0x80, 2, b'c', b'd']);
                        raw(&mut s, &[0x88, 2, 0x03, 0xe8]);
                    }
                    "/m2" => raw(&mut s, &[0x81, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2]),
                    "/m3" => raw(&mut s, &[0xC1, 2, b'h', b'i']),
                    "/m4" => {
                        let mut f = vec![0x89, 126, 0, 200];
                        f.extend(vec![0u8; 200]);
                        raw(&mut s, &f);
                    }
                    "/m5" => {
                        raw(&mut s, &[0x01, 2, b'a', b'b']);
                        raw(&mut s, &[0x89, 1, b'p']);
                        raw(&mut s, &[0x80, 2, b'c', b'd']);
                    }
                    _ => {}
                }
                // Then what the client sends (noted), until its close (answered, unless the server closed first) or
                // the connection's end.
                let closed_first = req.path == "/m1";
                while let Some((_, op, _, payload)) = read_client_frame(&mut s) {
                    got.lock().unwrap().push((req.path.clone(), op, payload.clone()));
                    match op {
                        0x8 if closed_first => break,
                        0x8 => {
                            let mut f = vec![0x88, payload.len() as u8];
                            f.extend_from_slice(&payload);
                            raw(&mut s, &f);
                            break;
                        }
                        _ => {}
                    }
                }
                // Until the client is gone.
                let mut sink = [0u8; 256];
                while matches!(s.read(&mut sink), Ok(n) if n > 0) {}
            });
        }
    });
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"]}}}}"#)), "file:///site/index.html");
    for path in ["/m1", "/m2", "/m3", "/m4", "/m5"] {
        // The page closes /m5 once it has its message (after an empty one, its close without code nor reason); a timer
        // only for a socket that would never end.
        let r = p.run(&format!(
            "return await new Promise((resolve) => {{ const ev = []; const ws = new WebSocket('ws://127.0.0.1:{port}{path}');
               ws.onopen = () => {{ ev.push('open'); ws.send('x'); }}; ws.onerror = () => ev.push('error');
               ws.onmessage = (e) => {{ ev.push('msg:' + e.data); if ('{path}' === '/m5') {{ ws.send(''); ws.close(); }} }};
               ws.onclose = (e) => {{ ev.push('close:' + e.code + ':' + e.wasClean); resolve(ev); }};
               setTimeout(() => {{ ev.push('still open after 10 s'); ws.close(); }}, 10000); }});"
        ));
        eprintln!("P14 {path}: {r}");
        // Fragments joined, a ping between them answered (the connection stays up, closes cleanly when the page says);
        // a masked frame from the server, RSV1 without an extension, a ping over 125 bytes: the connection fails.
        let expected = match path {
            "/m1" | "/m5" => r#"["open","msg:abcd","close:1000:true"]"#,
            _ => r#"["open","error","close:1006:false"]"#,
        };
        assert_eq!(r, expected, "{path}");
    }
    let got = got.lock().unwrap().clone();
    eprintln!("P14 the client's frames masked: {:?}; what it sent after its first: {got:?}", masked.lock().unwrap());
    assert_eq!(*masked.lock().unwrap(), Some(true));
    let of = |path: &str| got.iter().filter(|g| g.0 == path).map(|g| (g.1, g.2.clone())).collect::<Vec<_>>();
    // The server's close echoed (1000); in /m5 the ping answered, the empty message, the page's close (1000, no reason).
    assert_eq!(of("/m1"), vec![(0x8, vec![0x03, 0xe8])]);
    assert_eq!(of("/m5"), vec![(0xA, b"p".to_vec()), (0x1, vec![]), (0x8, vec![0x03, 0xe8])]);
}

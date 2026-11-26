//! The audit's counter-verification probes (2026-11-25, `audit-net-2026-11-25.md`, "Contre-vérification des
//! correctifs"), replayed as tests with their assertions, and the test gaps it found: loopback servers only, bounded.

use super::*;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex as StdMutex};

fn net_of(js: *mut Lfjs) -> &'static super::super::Net {
    crate::world::World::of(js).unwrap().slot::<super::super::Net>()
}

fn has_event(js: *mut Lfjs, id: u64, kind: &str) -> bool {
    net_of(js).shared.inbox.lock().unwrap().events.iter().any(|e| e.id == id && e.kind == kind)
}

fn events_of(text: &str) -> Vec<(u64, String, String, String)> {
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
        let payload: String = chars[at + nl + 1..at + nl + 1 + n].iter().collect();
        out.push((id, kind, payload, line));
        at += nl + 1 + n;
    }
    out
}

/// R1 (E2's remaining instant): the aborted request's thread paused `pause` ms between its call's check and its entry
/// into WinHTTP (the instrumentation `winhttp::TEST_PAUSE_MS`, as a preempted thread), a new request opened meanwhile:
/// (tries, B whole, B wrong).
fn r1(pause: u64, tries_wanted: usize) -> (usize, usize, usize, Vec<String>) {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"]}}}}"#, s.port));
    let net = net_of(raw.0);
    let (mut ok, mut bad, mut tries) = (0, 0, 0);
    let mut examples = Vec::new();
    let started = Instant::now();
    while tries < tries_wanted && started.elapsed() < Duration::from_secs(80) {
        tries += 1;
        let a: u64 = raw.op("net.fetch", &format!("{{\"url\":\"http://127.0.0.1:{}/big?n=4000000&lily-pause=1\",\"method\":\"GET\"}}\n", s.port)).unwrap().parse().unwrap();
        let t = Instant::now();
        while !has_event(raw.0, a, "data") && t.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(1));
        }
        super::super::winhttp::TEST_PAUSED.lock().unwrap().clear();
        let guard = net.shared.inbox.lock().unwrap();
        thread::sleep(Duration::from_millis(10));
        super::super::winhttp::TEST_SKIP.store(1, SeqCst);
        super::super::winhttp::TEST_PAUSE_MS.store(pause, SeqCst);
        drop(guard);
        thread::sleep(Duration::from_millis(10));
        raw.op("net.abort", &a.to_string()).unwrap();
        thread::sleep(Duration::from_millis(8));
        super::super::winhttp::TEST_PAUSE_MS.store(0, SeqCst);
        let b: u64 = raw.op("net.fetch", &format!("{{\"url\":\"http://127.0.0.1:{}/stream\",\"method\":\"GET\"}}\n", s.port)).unwrap().parse().unwrap();
        thread::sleep(Duration::from_millis(7));
        let hold = net.shared.inbox.lock().unwrap();
        thread::sleep(Duration::from_millis(45));
        drop(hold);
        let (mut text, mut end, mut error) = (String::new(), false, None);
        let t = Instant::now();
        while !end && error.is_none() && t.elapsed() < Duration::from_secs(5) {
            for (id, kind, payload, line) in events_of(&raw.op("net.poll", "0").unwrap()) {
                if id != b {
                    continue;
                }
                match kind.as_str() {
                    "data" => text.push_str(&payload),
                    "end" => end = true,
                    "error" => error = Some(line),
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(2));
        }
        if end && error.is_none() && text == "one,two,three" {
            ok += 1;
        } else {
            bad += 1;
            if examples.len() < 4 {
                examples.push(format!("try {tries}: B text {text:?} end={end} error={error:?}"));
            }
        }
        thread::sleep(Duration::from_millis(60));
    }
    (tries, ok, bad, examples)
}

/// R1 within the grace (50 ms): a call paused 40 ms still enters WinHTTP before its handle is closed: B always whole.
#[test]
fn counter_r1_a_preemption_within_the_grace_leaves_the_next_request_whole() {
    let (tries, ok, bad, examples) = r1(40, 40);
    eprintln!("R1 pause 40 ms: {tries} tries: B whole {ok}, B wrong {bad}; {examples:?}");
    assert_eq!((ok, bad), (tries, 0), "{examples:?}");
}

/// R1 beyond the grace: E2's residual, now quarantined (winhttp.rs: the late call's value goes to no other request
/// until that call returns). Timed with sleeps, so run apart (`cargo test --release -- --ignored counter_r1_beyond`);
/// `e2_a_late_call_never_reaches_another_requests_handle` is its deterministic form.
#[test]
#[ignore]
fn counter_r1_beyond_the_grace_is_the_known_residual() {
    let (tries, ok, bad, examples) = r1(120, 150);
    eprintln!("R1 pause 120 ms (E2's residual, quarantined): {tries} tries: B whole {ok}, B wrong {bad}; {examples:?}");
    assert_eq!((ok, bad), (tries, 0), "{examples:?}");
}

/// A server that keeps each request's head and body (Content-Length), and answers 200 "local".
fn capture_with_body() -> (u16, Arc<StdMutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(StdMutex::new(Vec::new()));
    let s2 = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let seen = s2.clone();
            thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                // The head first (whatever comes of the body).
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && head.len() < 65536 {
                    match s.read(&mut byte) {
                        Ok(1) => head.push(byte[0]),
                        _ => break,
                    }
                }
                let mut body = Vec::new();
                let mut buf = [0u8; 4096];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&buf[..n]);
                    if body.len() >= 29 {
                        break;
                    }
                }
                seen.lock().unwrap().push(format!("{} | body={:?}", String::from_utf8_lossy(&head).replace("\r\n", " | "), String::from_utf8_lossy(&body)));
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nlocal");
            });
        }
    });
    (port, seen)
}

/// R2 (E3's order): a name the bridge sees public while the system connects to a local service. The service never gets
/// the request's body (the connected address is checked before it goes); the page gets the refusal.
#[test]
fn counter_r2_a_local_service_never_gets_the_body() {
    let (port, seen) = capture_with_body();
    let public: std::net::IpAddr = "93.184.216.34".parse().unwrap();
    let loopback: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    super::super::test_hooks::set("rebind-r2.test", vec![public], Some(loopback));
    let p = Page::new(Some(r#"{"net":"*"}"#), "file:///site/index.html");
    let r = p.run(&format!(
        "try {{ const r = await fetch('http://rebind-r2.test:{port}/containers/create?name=x', {{ method: 'POST', body: '{{\"Image\":\"evil\",\"Cmd\":[\"sh\"]}}', headers: {{ 'Content-Type': 'application/json' }} }}); return 'fetched ' + r.status; }} catch (e) {{ return 'refused: ' + e.message; }}"
    ));
    thread::sleep(Duration::from_millis(3500));
    let lines = seen.lock().unwrap().clone();
    eprintln!("R2 page: {r}; the local service received: {lines:?}");
    assert!(r.contains("refused") && r.contains("local network"), "{r}");
    assert!(lines.iter().all(|l| !l.contains("evil")), "{lines:?}");
}

/// R3b (M1, end to end): run alone with LFJS_CAPABILITIES="capability net http://127.0.0.1:*": the host's "*" (no
/// local network) stands, the page does not reach the loopback.
#[test]
#[ignore]
fn counter_r3b_the_environment_does_not_open_the_loopback() {
    let s = server();
    let p = Page::new(Some("capability net *"), "file:///site/index.html");
    let r = p.run(&format!("try {{ return await (await fetch('http://127.0.0.1:{}/text')).text(); }} catch (e) {{ return 'refused: ' + e.message; }}", s.port));
    eprintln!("R3b LFJS_CAPABILITIES={:?}; host 'capability net *': {r}", std::env::var("LFJS_CAPABILITIES").ok());
    assert!(r.contains("refused"), "{r}");
}

/// The process's commit charge (bytes).
fn commit_bytes() -> usize {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        faults: u32,
        peak_ws: usize,
        ws: usize,
        qpp: usize,
        qp: usize,
        qpnp: usize,
        qnp: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(p: *mut c_void, c: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.pagefile
}

/// R4 (M2): WebSocket messages count in the world's budget as they are assembled (one socket at a time, a message no
/// larger than the budget, 1009 beyond): 10 sockets sent 2 x 20 MB each with a 4 MB budget stay within it. What the
/// sockets hold as they receive is measured natively (`winhttp::TEST_ASSEMBLED_PEAK`, the process's sockets: the
/// tests beside this one send messages of a few bytes); the commit charge, the whole process's, is only reported.
#[test]
fn counter_r4_websocket_messages_stay_within_the_budget() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(20)));
                let Some(req) = read_request(&mut s) else { return };
                let key = req.header("sec-websocket-key").unwrap_or("").to_string();
                let accept = base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
                let _ = s.write_all(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").as_bytes());
                let piece = vec![7u8; 64 << 10];
                for _ in 0..2 {
                    for i in 0..320 {
                        let (fin, op) = (if i == 319 { 0x80u8 } else { 0 }, if i == 0 { 2u8 } else { 0 });
                        let mut f = vec![fin | op, 127];
                        f.extend_from_slice(&(piece.len() as u64).to_be_bytes());
                        f.extend_from_slice(&piece);
                        if s.write_all(&f).is_err() {
                            return;
                        }
                    }
                }
                thread::sleep(Duration::from_secs(15));
            });
        }
    });
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"],"maxBufferedBytes":4194304}}}}"#));
    let before = commit_bytes();
    let assembled = &super::super::winhttp::TEST_ASSEMBLED_PEAK;
    assembled.store(super::super::winhttp::TEST_ASSEMBLED.load(SeqCst), SeqCst);
    let mut ids = Vec::new();
    for _ in 0..10 {
        ids.push(raw.op("net.ws.open", &format!(r#"{{"realm":0,"url":"ws://127.0.0.1:{port}/","protocols":[]}}"#)).unwrap().parse::<u64>().unwrap());
    }
    let start = Instant::now();
    while !ids.iter().all(|&id| has_event(raw.0, id, "close")) && start.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(50));
    }
    let net = net_of(raw.0);
    let inbox = net.shared.inbox.lock().unwrap().bytes;
    let after = commit_bytes();
    let grew = after.saturating_sub(before) >> 20;
    let events = raw.op("net.poll", "0").unwrap();
    let peak = assembled.load(SeqCst);
    eprintln!("R4 10 sockets, each sent 2 x 20 MB, budget 4 MB: received at most {} KB at once, inbox {} KB, the process's commit grew {grew} MB", peak >> 10, inbox >> 10);
    assert!(inbox <= 4 << 20, "{inbox}");
    // Each message over the budget: the socket closes with 1009 (its 20 MB never whole in memory).
    assert_eq!(events_of(&events).iter().filter(|e| e.1 == "close" && e.3.contains("\"code\":1009")).count(), 10, "{}", events.chars().take(400).collect::<String>());
    // Held at once: one message up to the budget, each other socket its first fragment (64 KB reads); a margin for the
    // tests beside this one. (The probe before the fix: each socket its 20 MB, the commit charge 356 MB.)
    assert!(peak <= (4 << 20) + 10 * (64 << 10) + (1 << 20), "{} KB", peak >> 10);
}

/// R5 (M2): an iframe removed while its request streams: its realm's requests end and what they left goes, the page's
/// own fetch is answered. (Once the hardening, lily/trust-capabilities, grants an iframe no network, its fetch is
/// refused and nothing of its can stall the page: the page's own fetch is still checked.)
#[test]
fn counter_r5_a_removed_iframe_does_not_stall_the_page() {
    let s = server();
    let p = Page::with(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"],"maxBufferedBytes":2097152}}}}"#, s.port)), "file:///site/index.html", true);
    p.eval(&format!(
        "globalThis.__started = false; const f = document.createElement('iframe');
         f.srcdoc = `<script>fetch('http://127.0.0.1:{}/big?n=40000000').then((r) => {{ parent.__started = true; return r.arrayBuffer(); }}, (e) => {{ parent.__started = 'refused: ' + e.message; }});<\\/script>`;
         document.body.append(f); globalThis.__f = f;",
        s.port
    ));
    p.wait("globalThis.__started !== false", 10);
    let started = p.eval("String(globalThis.__started)");
    assert!(started == "true" || started.contains("'net' capability"), "{started}");
    p.eval("__f.remove(); undefined");
    for _ in 0..20 {
        p.call("__lily_pump", &format!("{:.3}", p.started.elapsed().as_secs_f64() * 1000.0));
        thread::sleep(Duration::from_millis(20));
    }
    p.eval(&format!("globalThis.__own = null; fetch('http://127.0.0.1:{}/text').then((r) => r.text()).then((t) => {{ globalThis.__own = t; }}, (e) => {{ globalThis.__own = 'error ' + e.message; }}); undefined", s.port));
    p.wait("globalThis.__own !== null", 8);
    let inbox = net_of(p.js).shared.inbox.lock().unwrap().bytes;
    eprintln!("R5 the iframe's fetch: {started}; the page's own fetch after the iframe went: {}; inbox {} KB", p.eval("String(globalThis.__own)"), inbox >> 10);
    assert_eq!(p.eval("String(globalThis.__own)"), "hello");
    assert!(inbox < 1 << 20, "{inbox}");
}

/// M2: a socket's send queue is bounded (maxBufferedBytes): beyond it a send is refused, the page's socket fails.
#[test]
fn a_websockets_send_queue_is_bounded() {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"],"maxBufferedBytes":100000}}}}"#, s.port));
    // A handshake the server answers in 3 s: the socket is not open yet, what is sent waits.
    let id = raw.op("net.ws.open", &format!(r#"{{"url":"ws://127.0.0.1:{}/slow-head","protocols":[]}}"#, s.port)).unwrap();
    let chunk: String = "x".repeat(60000);
    assert!(raw.op("net.ws.send", &format!("{id} t\n{chunk}")).is_ok());
    assert!(raw.op("net.ws.send", &format!("{id} t\n{chunk}")).unwrap_err().contains("maxBufferedBytes"));
    raw.op("net.abort", &id).unwrap();
}

/// F8: the capabilities are sealed at the host's first evaluation, not only at the first bridge operation.
#[test]
fn the_capabilities_are_sealed_at_the_hosts_first_evaluation() {
    let js = unsafe { lfjs_new(None, std::ptr::null_mut(), 16 << 20, 0, 0) };
    let code = "1 + 1\0";
    assert_eq!(unsafe { lfjs_eval(js, code.as_ptr().cast(), code.len() - 1, c"f8.js".as_ptr(), 0) }, LFJS_OK);
    let text = "capability net *";
    assert_eq!(unsafe { lfjs_set_capabilities(js, text.as_ptr().cast(), text.len()) }, -2);
    unsafe { lfjs_free(js) };
}

/// The TLS versions a ClientHello (a handshake message) offers: its supported_versions extension (TLS 1.3's), GREASE
/// left out; without one, its client_version.
fn client_hello_versions(m: &[u8]) -> Option<Vec<u16>> {
    let at = |i: usize, n: usize| m.get(i..i + n);
    let u16_at = |i: usize| at(i, 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    if *m.first()? != 1 {
        return None;
    }
    let client_version = u16_at(4)?;
    let mut i = 4 + 2 + 32;
    i += 1 + *m.get(i)? as usize; // session id
    i += 2 + u16_at(i)? as usize; // cipher suites
    i += 1 + *m.get(i)? as usize; // compression methods
    let end = i + 2 + u16_at(i)? as usize;
    i += 2;
    while i + 4 <= end.min(m.len()) {
        let (kind, n) = (u16_at(i)?, u16_at(i + 2)? as usize);
        if kind == 43 {
            let list = at(i + 5, *m.get(i + 4)? as usize)?;
            return Some(list.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).filter(|v| v & 0x0f0f != 0x0a0a).collect());
        }
        i += 4 + n;
    }
    Some(vec![client_version])
}

/// F7: the session takes TLS 1.2 and 1.3 only (1.2 alone on a system without 1.3), and the system offers nothing
/// older on the wire: a loopback server reads the ClientHello of a page's https request.
#[test]
fn the_session_takes_tls_1_2_at_least() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hello = Arc::new(StdMutex::new(None::<Vec<u8>>));
    let h2 = hello.clone();
    thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            let mut head = [0u8; 5];
            // A handshake record: its message whole (a ClientHello fits in one record).
            if s.read_exact(&mut head).is_ok() && head[0] == 22 {
                let mut body = vec![0u8; u16::from_be_bytes([head[3], head[4]]) as usize];
                if s.read_exact(&mut body).is_ok() {
                    *h2.lock().unwrap() = Some(body);
                }
            }
        }
    });
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["https://127.0.0.1:{port}"]}}}}"#)), "file:///site/index.html");
    let r = p.run(&format!("try {{ await fetch('https://127.0.0.1:{port}/'); return 'fetched'; }} catch (e) {{ return 'failed: ' + e.message; }}"));
    let flags = super::super::winhttp::session_tls_protocols().expect("the session's TLS versions");
    let hello = hello.lock().unwrap().clone().expect("a ClientHello");
    let versions = client_hello_versions(&hello).expect("a ClientHello's versions");
    eprintln!("F7 the session's flags {flags:#x}; the ClientHello offers {versions:04x?}; the page: {r}");
    // WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 (0x800), _TLS1_3 (0x2000); nothing older (SSL2 0x8, SSL3 0x20, TLS1 0x80, TLS1_1 0x200).
    assert!(flags & 0x800 != 0 && flags & (0x8 | 0x20 | 0x80 | 0x200) == 0, "{flags:#x}");
    // On the wire: 1.2 (0x0303) and 1.3 (0x0304) only.
    assert!(versions.contains(&0x0303) && versions.iter().all(|v| *v == 0x0303 || *v == 0x0304), "{versions:04x?}");
    assert!(r.contains("failed"), "{r}");
}

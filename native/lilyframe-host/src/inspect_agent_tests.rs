use super::*;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn sha1_gives_the_standard_digests() {
    assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(
        hex(&sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
    );
    // A message whose padding needs a second block.
    assert_eq!(hex(&sha1(&[b'a'; 64])), "0098ba824b5c16427bd7a1122a5a442a25ec644d");
}

#[test]
fn base64_pads_as_rfc_4648_shows() {
    for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
        assert_eq!(base64(plain.as_bytes()), coded);
    }
    assert_eq!(base64_decoded_len("dGhlIHNhbXBsZSBub25jZQ=="), Some(16));
    assert_eq!(base64_decoded_len("not base64!"), None);
    assert_eq!(base64_decoded_len(""), None);
}

#[test]
fn the_accept_key_is_rfc_6455_s_example() {
    assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
}

#[test]
fn frames_round_trip_at_every_length_form() {
    for len in [0usize, 1, 125, 126, 127, 65535, 65536, 70000] {
        let payload: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
        // A client's frame, masked.
        let bytes = encode_frame(OP_TEXT, &payload, Some([1, 2, 3, 4]));
        let (frame, used) = decode_frame(&bytes, true).unwrap().unwrap();
        assert_eq!(used, bytes.len(), "length {len}");
        assert_eq!(frame, Frame { fin: true, opcode: OP_TEXT, payload: payload.clone() });
        // Cut anywhere, it is incomplete, not broken.
        for cut in [0, 1, bytes.len() / 2, bytes.len() - 1] {
            if cut < bytes.len() {
                assert_eq!(decode_frame(&bytes[..cut], true), Ok(None), "length {len} cut at {cut}");
            }
        }
        // The server's, plain.
        let bytes = encode_frame(OP_TEXT, &payload, None);
        assert_eq!(decode_frame(&bytes, false).unwrap().unwrap().0.payload, payload);
    }
}

#[test]
fn broken_frames_earn_their_close_codes() {
    // A client's frame must be masked.
    assert_eq!(decode_frame(&encode_frame(OP_TEXT, b"hi", None), true), Err(1002));
    // Reserved bits, an unknown opcode, a fragmented or long control frame.
    assert_eq!(decode_frame(&[0xC1, 0x80, 0, 0, 0, 0], true), Err(1002));
    assert_eq!(decode_frame(&[0x83, 0x80, 0, 0, 0, 0], true), Err(1002));
    assert_eq!(decode_frame(&[0x09, 0x80, 0, 0, 0, 0], true), Err(1002));
    assert_eq!(decode_frame(&[0x89, 0xFE, 0, 200, 0, 0, 0, 0], true), Err(1002));
    // Larger than a message may be.
    let mut big = vec![0x81, 0xFF];
    big.extend_from_slice(&((MAX_MESSAGE as u64) + 1).to_be_bytes());
    assert_eq!(decode_frame(&big, true), Err(1009));
}

fn head(target: &str, extra: &str) -> String {
    format!(
        "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:4100\r\nUpgrade: websocket\r\nConnection: keep-alive, Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n{extra}"
    )
    .trim_end_matches("\r\n")
    .to_string()
}

#[test]
fn a_handshake_needs_the_path_the_token_and_no_origin() {
    let ok = parse_handshake(&head("/inspector?token=t0k&name=Claude%20Code", ""), "t0k", 4100).unwrap();
    assert_eq!(ok, Handshake { key: "dGhlIHNhbXBsZSBub25jZQ==".into(), name: "Claude Code".into() });
    // The token as a bearer.
    assert!(parse_handshake(&head("/inspector", "Authorization: Bearer t0k\r\n"), "t0k", 4100).is_ok());
    // A name is cleaned, and given when absent.
    assert_eq!(parse_handshake(&head("/inspector?token=t0k&name=%3Cscript%3E", ""), "t0k", 4100).unwrap().name, "script");
    assert_eq!(parse_handshake(&head("/inspector?token=t0k", ""), "t0k", 4100).unwrap().name, "agent");

    assert_eq!(parse_handshake(&head("/inspector?token=bad", ""), "t0k", 4100), Err((401, "Unauthorized")));
    assert_eq!(parse_handshake(&head("/inspector", ""), "t0k", 4100), Err((401, "Unauthorized")));
    assert_eq!(parse_handshake(&head("/inspector?token=t0", ""), "t0k", 4100), Err((401, "Unauthorized")));
    assert_eq!(parse_handshake(&head("/other?token=t0k", ""), "t0k", 4100), Err((404, "Not Found")));
    assert_eq!(parse_handshake(&head("/inspector?token=t0k", "Origin: https://example.com\r\n"), "t0k", 4100), Err((403, "Forbidden")));
    assert_eq!(parse_handshake(&head("/inspector?token=t0k", ""), "t0k", 4101), Err((403, "Forbidden")));
    let rebound = head("/inspector?token=t0k", "").replace("Host: 127.0.0.1:4100", "Host: evil.example:4100");
    assert_eq!(parse_handshake(&rebound, "t0k", 4100), Err((403, "Forbidden")));
    let no_key = head("/inspector?token=t0k", "").replace("Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==", "Sec-WebSocket-Key: short");
    assert_eq!(parse_handshake(&no_key, "t0k", 4100), Err((400, "Bad Request")));
    let post = head("/inspector?token=t0k", "").replacen("GET", "POST", 1);
    assert_eq!(parse_handshake(&post, "t0k", 4100), Err((400, "Bad Request")));
    assert!(loopback_host("[::1]:4100", 4100) && loopback_host("localhost", 4100) && !loopback_host("[::1", 4100));
}

#[test]
fn new_tokens_are_long_and_differ() {
    let (a, b) = (new_token(), new_token());
    assert_eq!(a.len(), 32);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
}

/// A seeded generator, so a failure can be replayed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn random_bytes_never_break_the_frame_decoder_or_the_handshake_parser() {
    let mut rng = Rng(0x5EED_1A5F_0000_0001);
    let valid = encode_frame(OP_TEXT, b"{\"id\":1,\"op\":\"hello\"}", Some([9, 8, 7, 6]));
    let good_head = head("/inspector?token=t0k&name=x", "");
    for round in 0..20_000 {
        // Random bytes, or a valid frame or head with a few bytes changed.
        let mut bytes: Vec<u8> = match round % 3 {
            0 => (0..rng.below(64)).map(|_| rng.next() as u8).collect(),
            1 => valid.clone(),
            _ => good_head.as_bytes().to_vec(),
        };
        for _ in 0..rng.below(4) {
            if !bytes.is_empty() {
                let i = rng.below(bytes.len());
                bytes[i] = rng.next() as u8;
            }
        }
        if let Ok(Some((frame, used))) = decode_frame(&bytes, true) {
            assert!(used <= bytes.len(), "seed round {round}");
            assert!(frame.payload.len() <= used);
        }
        let _ = parse_handshake(&String::from_utf8_lossy(&bytes), "t0k", 4100);
    }
}

// A real exchange over the loopback interface.

fn poll_until(server: &mut AgentServer, what: impl Fn(&AgentEvent) -> bool) -> Vec<AgentEvent> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        let events = server.poll();
        let done = events.iter().any(&what);
        seen.extend(events);
        if done {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("not seen; saw {seen:?}");
}

/// Connects and reads the handshake's answer; the events the server gave meanwhile are returned too.
fn connect(server: &mut AgentServer, query: &str) -> (TcpStream, String, Vec<AgentEvent>) {
    let mut client = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let request = format!(
        "GET /inspector{query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        server.port()
    );
    client.write_all(request.as_bytes()).unwrap();
    // The answer comes once the server polls.
    let mut answer = Vec::new();
    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    client.set_nonblocking(true).unwrap();
    while !answer.ends_with(b"\r\n\r\n") && Instant::now() < deadline {
        seen.extend(server.poll());
        let mut b = [0u8; 1];
        match client.read(&mut b) {
            Ok(1) => answer.push(b[0]),
            Ok(_) => break,
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    client.set_nonblocking(false).unwrap();
    (client, String::from_utf8_lossy(&answer).into_owned(), seen)
}

fn read_frame(server: &mut AgentServer, client: &mut TcpStream) -> Frame {
    let mut got = Vec::new();
    client.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(Some((f, _))) = decode_frame(&got, false) {
            client.set_nonblocking(false).unwrap();
            return f;
        }
        assert!(Instant::now() < deadline, "no frame; got {got:?}");
        server.poll();
        let mut b = [0u8; 4096];
        match client.read(&mut b) {
            Ok(0) => panic!("closed"),
            Ok(k) => got.extend_from_slice(&b[..k]),
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
}

#[test]
fn an_agent_connects_asks_and_hears_the_events() {
    let mut server = AgentServer::bind_with_token(0, "secret").unwrap();
    let (mut client, answer, events) = connect(&mut server, "?token=secret&name=tester");
    assert!(answer.starts_with("HTTP/1.1 101"), "{answer}");
    assert!(answer.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
    let AgentEvent::Connected { id, name } = events.iter().find(|e| matches!(e, AgentEvent::Connected { .. })).unwrap().clone() else {
        unreachable!()
    };
    assert_eq!(name, "tester");
    assert_eq!(server.connected(), 1);
    assert_eq!(server.name_of(id), Some("tester"));

    // A request, in two fragments.
    let mut first = encode_frame(OP_TEXT, b"{\"id\":1,", Some([1, 1, 1, 1]));
    first[0] &= 0x7F; // Not the last.
    let mut rest = encode_frame(OP_CONTINUATION, b"\"op\":\"hello\"}", Some([2, 2, 2, 2]));
    rest[0] = 0x80;
    client.write_all(&first).unwrap();
    // A ping between the fragments is answered at once.
    client.write_all(&encode_frame(OP_PING, b"p", Some([3, 3, 3, 3]))).unwrap();
    client.write_all(&rest).unwrap();
    let events = poll_until(&mut server, |e| matches!(e, AgentEvent::Request { .. }));
    assert!(events.contains(&AgentEvent::Request { id, text: "{\"id\":1,\"op\":\"hello\"}".into() }));
    let pong = read_frame(&mut server, &mut client);
    assert_eq!((pong.opcode, pong.payload.as_slice()), (OP_PONG, &b"p"[..]));

    // Its answer, then an event to all.
    assert!(server.send(id, "{\"id\":1,\"result\":{}}"));
    assert_eq!(read_frame(&mut server, &mut client).payload, b"{\"id\":1,\"result\":{}}");
    server.broadcast("{\"event\":\"picked\",\"node\":\"e4\"}");
    assert_eq!(read_frame(&mut server, &mut client).payload, b"{\"event\":\"picked\",\"node\":\"e4\"}");

    // It closes: the server answers the close and says it left.
    client.write_all(&encode_frame(OP_CLOSE, &1000u16.to_be_bytes(), Some([4, 4, 4, 4]))).unwrap();
    let events = poll_until(&mut server, |e| matches!(e, AgentEvent::Left { .. }));
    assert!(events.contains(&AgentEvent::Left { id, name: "tester".into() }));
    assert_eq!(server.connected(), 0);
    assert!(!server.send(id, "late"));
}

#[test]
fn a_wrong_token_is_refused_before_anything_is_read() {
    let mut server = AgentServer::bind_with_token(0, "secret").unwrap();
    let (_client, answer, events) = connect(&mut server, "?token=guess");
    assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");
    assert!(events.is_empty(), "{events:?}");
    for _ in 0..20 {
        assert!(server.poll().iter().all(|e| !matches!(e, AgentEvent::Connected { .. })));
    }
    assert_eq!(server.connected(), 0);
}

#[test]
fn an_unmasked_frame_closes_the_connection_with_1002() {
    let mut server = AgentServer::bind_with_token(0, "s").unwrap();
    let (mut client, answer, events) = connect(&mut server, "?token=s");
    assert!(answer.starts_with("HTTP/1.1 101"));
    assert!(events.iter().any(|e| matches!(e, AgentEvent::Connected { .. })));
    client.write_all(&encode_frame(OP_TEXT, b"plain", None)).unwrap();
    let close = read_frame(&mut server, &mut client);
    assert_eq!((close.opcode, close.payload.as_slice()), (OP_CLOSE, &1002u16.to_be_bytes()[..]));
    // (Its leaving may have been seen while the close was read.)
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.connected() > 0 && Instant::now() < deadline {
        server.poll();
    }
    assert_eq!(server.connected(), 0);
}

#[test]
fn the_info_file_is_private_and_goes_with_the_server() {
    let dir = std::env::temp_dir().join(format!("lily-agent-info-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = {
        let mut server = AgentServer::bind_with_token(0, "abc").unwrap();
        let path = server.write_info(&dir).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let info = crate::json::parse(&text).unwrap();
        assert_eq!(info.get("token").and_then(crate::json::Json::str), Some("abc"));
        assert_eq!(info.get("port").and_then(crate::json::Json::int), Some(server.port() as i64));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        path
    };
    assert!(!path.exists(), "removed with the server");
    let _ = std::fs::remove_dir(&dir);
}

// The client (a detached inspector window's end), against the server.

/// Connects a client on its own thread (its handshake waits for the server, which answers only when polled), its
/// messages into a channel; returns it with the connection's id.
fn client(server: &mut AgentServer, url: String) -> (AgentClient, u64, std::sync::mpsc::Receiver<Option<String>>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let t = std::thread::spawn(move || AgentClient::connect(&url, move |m| drop(tx.send(m))));
    let seen = poll_until(server, |e| matches!(e, AgentEvent::Connected { .. }));
    let id = seen.iter().find_map(|e| if let AgentEvent::Connected { id, .. } = e { Some(*id) } else { None }).unwrap();
    (t.join().unwrap().expect("connected"), id, rx)
}

/// What the client hears next, the server polled meanwhile (it writes only then).
fn hear(server: &mut AgentServer, rx: &std::sync::mpsc::Receiver<Option<String>>) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        server.poll();
        if let Ok(m) = rx.recv_timeout(Duration::from_millis(5)) {
            return m;
        }
    }
    panic!("the client heard nothing");
}

#[test]
fn a_client_and_the_server_talk_both_ways_until_one_closes() {
    let mut server = AgentServer::bind(0).unwrap();
    let url = format!("{}&name=window", server.url());
    let (c, id, rx) = client(&mut server, url);
    assert_eq!(server.name_of(id), Some("window"));
    // The client's requests reach the server whole, short and long (a 64-bit length).
    c.send(r#"[{"id":1,"op":"hello"}]"#).unwrap();
    let seen = poll_until(&mut server, |e| matches!(e, AgentEvent::Request { .. }));
    assert!(seen.contains(&AgentEvent::Request { id, text: r#"[{"id":1,"op":"hello"}]"#.into() }));
    let big = "é".repeat(100_000);
    c.send(&big).unwrap();
    let seen = poll_until(&mut server, |e| matches!(e, AgentEvent::Request { .. }));
    assert!(seen.iter().any(|e| matches!(e, AgentEvent::Request { text, .. } if *text == big)));
    // The server's answers and events reach the client.
    assert!(server.send(id, "[{\"id\":1,\"result\":{}}]"));
    assert_eq!(hear(&mut server, &rx).as_deref(), Some("[{\"id\":1,\"result\":{}}]"));
    server.broadcast(&big);
    assert_eq!(hear(&mut server, &rx).as_deref(), Some(big.as_str()));
    // The server gone: the client hears the end and sends no more.
    drop(server);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(None) => break,
            Ok(Some(_)) => {}
            Err(_) => assert!(Instant::now() < deadline, "the end was not heard"),
        }
    }
    assert!(c.is_closed());
    assert!(c.send("late").is_err());
}

#[test]
fn a_client_that_closes_leaves_the_server() {
    let mut server = AgentServer::bind(0).unwrap();
    let url = server.url();
    let (c, id, _rx) = client(&mut server, url);
    c.close();
    let seen = poll_until(&mut server, |e| matches!(e, AgentEvent::Left { .. }));
    assert!(seen.iter().any(|e| matches!(e, AgentEvent::Left { id: left, .. } if *left == id)));
    assert_eq!(server.connected(), 0);
}

#[test]
fn the_server_closes_one_client_and_keeps_the_others() {
    let mut server = AgentServer::bind(0).unwrap();
    let url = format!("{}&name=window", server.url());
    let (a, a_id, a_rx) = client(&mut server, url);
    let url = server.url();
    let (b, b_id, b_rx) = client(&mut server, url);
    server.close(a_id);
    let seen = poll_until(&mut server, |e| matches!(e, AgentEvent::Left { .. }));
    assert!(seen.iter().any(|e| matches!(e, AgentEvent::Left { id, .. } if *id == a_id)));
    assert_eq!(hear(&mut server, &a_rx), None, "the closed one hears the end");
    assert!(a.is_closed() && !b.is_closed());
    assert!(server.send(b_id, "still here"));
    assert_eq!(hear(&mut server, &b_rx).as_deref(), Some("still here"));
}

#[test]
fn a_client_needs_the_token_and_the_loopback_interface() {
    let mut server = AgentServer::bind(0).unwrap();
    let url = format!("ws://127.0.0.1:{}{PATH}?token=wrong", server.port());
    let t = std::thread::spawn(move || AgentClient::connect(&url, |_| {}).err().map(|e| e.kind()));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !t.is_finished() && Instant::now() < deadline {
        server.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(t.join().unwrap(), Some(io::ErrorKind::PermissionDenied));
    for url in ["http://127.0.0.1:1/inspector", "ws://10.0.0.1:80/inspector", "ws://127.0.0.1/inspector", "ws://127.0.0.1:80"] {
        assert_eq!(AgentClient::connect(url, |_| {}).err().map(|e| e.kind()), Some(io::ErrorKind::InvalidInput), "{url}");
    }
}

//! The binding over `testing`'s stand-in of `lfnet.h`, against a local server. One test, its scenarios in sequence,
//! so that the requests alive at the end can be counted: every request the binding started is destroyed.

mod common;

use std::time::{Duration, Instant};

use common::{closed_port, ok, pattern, serve, Answer};
use lilyframe_cronet::{testing, Engine, Request};

fn get(url: &str) -> Request {
    Request { url: url.to_string(), method: "GET".to_string(), headers: Vec::new(), body: Vec::new() }
}

fn read_all(call: &mut lilyframe_cronet::Call) -> Result<Vec<u8>, lilyframe_cronet::Error> {
    let mut all = Vec::new();
    let mut buf = vec![0; 10_000];
    loop {
        let n = call.read(&mut buf)?;
        if n == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&buf[..n]);
    }
}

fn no_progress(_: u64, _: u64) {}

#[test]
fn the_binding_over_lfnet() {
    let engine = testing::engine();
    let before = testing::live();
    let scenarios: &[(&str, fn(&'static Engine))] = &[
        ("the engine starts as the design says", engine_parameters),
        ("a GET: head, headers as sent, body", a_get),
        ("no header the caller did not give", only_the_callers_headers),
        ("a POST's body goes through the provider", a_post),
        ("a redirect is a head, not followed", a_redirect),
        ("a refused connection is Chromium's -102", connection_refused),
        ("an empty header value goes out; a broken header is refused before anything is sent", header_values),
        ("the address connected to is checked before anything is sent", the_connection_is_checked),
        ("a large body, read late, is held within bounds", back_pressure),
        ("cancelling while the body arrives", cancel_mid_body),
        ("dropping a call while the body arrives", drop_mid_body),
        ("cancelling before the head", cancel_before_head),
        ("calls in parallel", in_parallel),
    ];
    for (name, scenario) in scenarios {
        eprintln!("scenario: {name}");
        scenario(engine);
    }
    // Every request is destroyed.
    let deadline = Instant::now() + Duration::from_secs(5);
    while testing::live() != before && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(testing::live(), before, "requests leaked");
}

fn engine_parameters(engine: &'static Engine) {
    assert_eq!(engine.version(), testing::VERSION);
    // Every default: Chromium's protocols and encodings on, the system's proxy, no cache.
    let options = testing::created_with().expect("the engine started");
    assert_eq!(
        options,
        testing::EngineOptions { size: size_of::<lilyframe_cronet::api::lfnet_engine_options>() as u32, flags: 0, proxy_mode: 0, cache_mode: 0 }
    );
}

fn a_get(engine: &'static Engine) {
    let server = serve(|_| ok(b"hello", "X-Test: a\r\nSet-Cookie: s=1\r\nX-Bytes: caf\u{e9}\r\n"));
    let mut call = engine.start(get(&server.url("/hello?x=1"))).unwrap();
    let head = call.head(&mut no_progress).unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(head.status_text, "OK");
    assert_eq!(head.url, server.url("/hello?x=1"));
    assert_eq!(head.protocol, "http/1.1");
    assert_eq!(head.location, None);
    let from = lilyframe_cronet::Connected { address: format!("127.0.0.1:{}", server.port).parse().unwrap(), via: lilyframe_cronet::Via::Direct };
    assert_eq!(head.remote, Some(from), "where it came from");
    // Names in their case, Set-Cookie kept: what a consumer shows or hides is its own business.
    assert!(head.headers.contains(&("X-Test".to_string(), "a".to_string())), "{:?}", head.headers);
    assert!(head.headers.contains(&("Set-Cookie".to_string(), "s=1".to_string())));
    // The server's bytes C3 A9 (UTF-8 for é) come back as two byte-string characters, as in fetch.
    assert!(head.headers.contains(&("X-Bytes".to_string(), "caf\u{c3}\u{a9}".to_string())), "{:?}", head.headers);
    assert_eq!(read_all(&mut call).unwrap(), b"hello");
    assert_eq!(call.read(&mut [0; 8]).unwrap(), 0, "the end stays the end");
    let seen = server.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "GET");
    assert_eq!(seen[0].path, "/hello?x=1");
}

fn only_the_callers_headers(engine: &'static Engine) {
    let server = serve(|_| ok(b"", ""));
    let mut req = get(&server.url("/"));
    req.headers = vec![("Accept".into(), "text/html".into()), ("X-Latin".into(), "caf\u{e9}".into())];
    let mut call = engine.start(req).unwrap();
    call.head(&mut no_progress).unwrap();
    read_all(&mut call).unwrap();
    let seen = &server.seen()[0];
    assert_eq!(seen.header("accept"), Some("text/html"));
    // No user agent from the binding (Chromium adds its own transport headers, the stand-in Host and Connection).
    assert_eq!(seen.header("user-agent"), None);
    let mut ua = get(&server.url("/"));
    ua.headers = vec![("User-Agent".into(), "the caller's own".into())];
    let mut call = engine.start(ua).unwrap();
    call.head(&mut no_progress).unwrap();
    read_all(&mut call).unwrap();
    assert_eq!(server.seen()[1].header("user-agent"), Some("the caller's own"));
}

fn a_post(engine: &'static Engine) {
    let server = serve(|seen| ok(format!("{}", seen.body.len()).as_bytes(), ""));
    let body: Vec<u8> = (0..100_000).map(pattern).collect();
    let req = Request { url: server.url("/upload"), method: "POST".into(), headers: vec![("Content-Type".into(), "application/octet-stream".into())], body: body.clone() };
    let mut call = engine.start(req).unwrap();
    let mut reports = Vec::new();
    let head = call.head(&mut |sent, total| reports.push((sent, total))).unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(read_all(&mut call).unwrap(), b"100000");
    assert_eq!(server.seen()[0].body, body);
    assert_eq!(reports.last(), Some(&(100_000, 100_000)), "{reports:?}");
    assert!(reports.windows(2).all(|w| w[0].0 <= w[1].0), "progress only grows: {reports:?}");
}

fn a_redirect(engine: &'static Engine) {
    let server = serve(|seen| match seen.path.as_str() {
        "/from" => Answer::Bytes(b"HTTP/1.1 302 Found\r\nLocation: /to\r\nContent-Length: 4\r\n\r\nmove".to_vec()),
        _ => ok(b"arrived", ""),
    });
    let mut call = engine.start(get(&server.url("/from"))).unwrap();
    let head = call.head(&mut no_progress).unwrap();
    assert_eq!(head.status, 302);
    assert_eq!(head.location.as_deref(), Some(server.url("/to").as_str()));
    assert_eq!(read_all(&mut call).unwrap(), b"", "a redirect's body is not read");
    drop(call);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(server.seen().len(), 1, "the redirect is the caller's to follow");
}

fn connection_refused(engine: &'static Engine) {
    let mut call = engine.start(get(&format!("http://127.0.0.1:{}/", closed_port()))).unwrap();
    let e = call.head(&mut no_progress).unwrap_err();
    assert_eq!(e.net, -102);
    assert_eq!(e.name(), "ERR_CONNECTION_REFUSED");
    assert_eq!(e.message, "net::ERR_CONNECTION_REFUSED");
    assert_eq!(call.read(&mut [0; 8]).unwrap_err().net, -102);
}

fn header_values(engine: &'static Engine) {
    let server = serve(|_| ok(b"", ""));
    // HTTP allows an empty value (Cronet's C API did not): it goes out as given.
    let mut req = get(&server.url("/"));
    req.headers = vec![("X-Empty".into(), String::new()), ("X-After".into(), "1".into())];
    let mut call = engine.start(req).unwrap();
    call.head(&mut no_progress).unwrap();
    read_all(&mut call).unwrap();
    assert_eq!(server.seen()[0].header("x-empty"), Some(""));
    assert_eq!(server.seen()[0].header("x-after"), Some("1"));
    // A NUL cannot cross the C ABI in a URL: the binding refuses it.
    assert!(engine.start(get("http://127.0.0.1:1/\0")).err().unwrap().message.contains("NUL"));
    // What the library refuses, with Chromium's number and the reason.
    let mut bad = get("http://127.0.0.1:1/");
    bad.headers = vec![("Bad Name".into(), "x".into())];
    let e = engine.start(bad).err().expect("refused");
    assert_eq!(e.net, -4);
    assert!(e.message.contains("Bad Name"), "{}", e.message);
    let mut split = get("http://127.0.0.1:1/");
    split.headers = vec![("X-Split".into(), "a\r\nX-Injected: 1".into())];
    assert_eq!(engine.start(split).err().expect("refused").net, -4);
    assert_eq!(engine.start(get("ftp://127.0.0.1/")).err().expect("refused").net, -301);
    assert_eq!(engine.start(get("not a url")).err().expect("refused").net, -300);
    let mut method = get("http://127.0.0.1:1/");
    method.method = "GET /x".into();
    assert_eq!(engine.start(method).err().expect("refused").net, -4);
}

fn the_connection_is_checked(engine: &'static Engine) {
    let server = serve(|_| ok(b"reached", ""));
    let mut asked = Vec::new();
    let mut call = engine.start(get(&server.url("/no"))).unwrap();
    let e = call
        .head_checked(&mut no_progress, &mut |c| {
            asked.push(c);
            false
        })
        .unwrap_err();
    assert_eq!(e.net, lilyframe_cronet::ERR_BLOCKED_BY_CLIENT);
    assert_eq!(e.message, "net::ERR_BLOCKED_BY_CLIENT");
    let at: std::net::SocketAddr = format!("127.0.0.1:{}", server.port).parse().unwrap();
    let direct = lilyframe_cronet::Connected { address: at, via: lilyframe_cronet::Via::Direct };
    assert_eq!(asked, vec![direct]);
    drop(call);
    std::thread::sleep(Duration::from_millis(50));
    assert!(server.seen().is_empty(), "nothing was sent to a refused address");

    let mut call = engine.start(get(&server.url("/yes"))).unwrap();
    let head = call.head_checked(&mut no_progress, &mut |c| c.server() == Some(at)).unwrap();
    assert_eq!(head.remote, Some(direct));
    assert_eq!(read_all(&mut call).unwrap(), b"reached");
}

fn back_pressure(engine: &'static Engine) {
    let total = 8 << 20;
    let server = serve(move |_| Answer::Stream {
        head: format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n\r\n"),
        total,
        piece: 64 << 10,
        pause_ms: 0,
    });
    let mut call = engine.start(get(&server.url("/big"))).unwrap();
    call.head(&mut no_progress).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    // The reader is behind: the library stops reading the network past its high water mark (1 MiB, plus the chunk
    // in flight).
    assert!(call.buffered() <= (1 << 20) + (64 << 10), "{} bytes held", call.buffered());
    let all = read_all(&mut call).unwrap();
    assert_eq!(all.len(), total);
    assert!(all.iter().enumerate().all(|(i, &b)| b == pattern(i)), "the body arrives whole and in order");
}

fn cancel_mid_body(engine: &'static Engine) {
    let server = serve(|_| Answer::Stream { head: "HTTP/1.1 200 OK\r\nContent-Length: 10000000\r\n\r\n".into(), total: 10_000_000, piece: 1000, pause_ms: 5 });
    let mut call = engine.start(get(&server.url("/slow"))).unwrap();
    call.head(&mut no_progress).unwrap();
    let mut buf = [0u8; 100];
    assert!(call.read(&mut buf).unwrap() > 0);
    let canceller = call.canceller();
    std::thread::spawn(move || canceller.cancel()).join().unwrap();
    let e = loop {
        match call.read(&mut [0u8; 100_000]) {
            Ok(n) => assert!(n > 0, "a cancelled call does not end cleanly"),
            Err(e) => break e,
        }
    };
    assert!(e.is_aborted(), "{e}");
}

fn drop_mid_body(engine: &'static Engine) {
    let server = serve(|_| Answer::Stream { head: "HTTP/1.1 200 OK\r\nContent-Length: 10000000\r\n\r\n".into(), total: 10_000_000, piece: 1000, pause_ms: 5 });
    let mut call = engine.start(get(&server.url("/slow"))).unwrap();
    call.head(&mut no_progress).unwrap();
    assert!(call.read(&mut [0u8; 100]).unwrap() > 0);
    drop(call);
}

fn cancel_before_head(engine: &'static Engine) {
    let server = serve(|_| {
        std::thread::sleep(Duration::from_millis(300));
        ok(b"late", "")
    });
    let mut call = engine.start(get(&server.url("/late"))).unwrap();
    call.cancel();
    assert!(call.head(&mut no_progress).unwrap_err().is_aborted());
    call.cancel();
}

fn in_parallel(engine: &'static Engine) {
    let server = serve(|seen| ok(seen.path.as_bytes(), ""));
    let threads: Vec<_> = (0..8)
        .map(|i| {
            let url = server.url(&format!("/p{i}"));
            std::thread::spawn(move || {
                let mut call = engine.start(get(&url)).unwrap();
                call.head(&mut no_progress).unwrap();
                read_all(&mut call).unwrap()
            })
        })
        .collect();
    for (i, t) in threads.into_iter().enumerate() {
        assert_eq!(t.join().unwrap(), format!("/p{i}").into_bytes());
    }
}

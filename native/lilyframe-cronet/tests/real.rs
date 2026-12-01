//! Chromium's real library, when `LILYFRAME_CRONET` names one (skipped otherwise): the same hop as over the
//! stand-in, and what Chromium itself adds.

mod common;

use std::path::Path;

use common::{closed_port, ok, serve, Answer};
use lilyframe_cronet::{Engine, Request};

fn get(url: &str) -> Request {
    Request { url: url.to_string(), method: "GET".to_string(), headers: Vec::new(), body: Vec::new() }
}

#[test]
fn a_hop_through_chromium() {
    let Some(path) = std::env::var_os("LILYFRAME_CRONET").filter(|p| !p.is_empty()) else {
        eprintln!("skipped: LILYFRAME_CRONET names no Chromium library");
        return;
    };
    let engine = Engine::open(Path::new(&path)).expect("Chromium's library loads and starts");
    eprintln!("Chromium {}", engine.version());
    assert!(engine.version().starts_with(|c: char| c.is_ascii_digit()), "{}", engine.version());

    let server = serve(|seen| match seen.path.as_str() {
        "/moved" => Answer::Bytes(b"HTTP/1.1 302 Found\r\nLocation: /\r\nContent-Length: 0\r\n\r\n".to_vec()),
        _ => ok(b"from chromium", "X-Test: a\r\n"),
    });
    let mut call = engine.start(get(&server.url("/"))).unwrap();
    let head = call.head(&mut |_, _| {}).unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(head.protocol, "http/1.1");
    let from = lilyframe_cronet::Connected { address: format!("127.0.0.1:{}", server.port).parse().unwrap(), via: lilyframe_cronet::Via::Direct };
    assert_eq!(head.remote, Some(from), "the connection's TransportInfo");
    assert!(head.headers.iter().any(|(n, v)| n.eq_ignore_ascii_case("x-test") && v == "a"), "{:?}", head.headers);
    let mut body = vec![0; 100];
    let n = call.read(&mut body).unwrap();
    assert_eq!(&body[..n], b"from chromium");
    let seen = &server.seen()[0];
    eprintln!("Chromium sent: {:?}", seen.headers);
    assert_eq!(seen.header("user-agent"), None, "the engine sets no user agent");
    assert!(seen.header("accept-encoding").is_some_and(|v| v.contains("gzip")), "Chromium writes Accept-Encoding");

    let mut call = engine.start(get(&server.url("/moved"))).unwrap();
    let head = call.head(&mut |_, _| {}).unwrap();
    assert_eq!(head.status, 302);
    assert_eq!(head.location.as_deref(), Some(server.url("/").as_str()));
    assert_eq!(call.read(&mut body).unwrap(), 0);

    let mut call = engine.start(get(&format!("http://127.0.0.1:{}/", closed_port()))).unwrap();
    assert_eq!(call.head(&mut |_, _| {}).unwrap_err().net, -102);

    // OnConnected: refused before anything is sent.
    let before = server.seen().len();
    let mut call = engine.start(get(&server.url("/refused"))).unwrap();
    assert_eq!(call.head_checked(&mut |_, _| {}, &mut |_| false).unwrap_err().net, lilyframe_cronet::ERR_BLOCKED_BY_CLIENT);
    drop(call);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(server.seen().len(), before, "nothing reached the refused address");
}

/// A server's challenges, Basic's realm in Latin-1 and Digest's: lfnet's requests carry no credentials
/// (`set_disallow_credentials`), so the 401 is the head, with the challenges as the server sent them. (A proxy's
/// challenge is parsed all the same: tests/abi.rs, `chromiums_proxy_settings`.)
#[test]
fn an_authentication_challenge_is_the_head() {
    let Some(path) = std::env::var_os("LILYFRAME_CRONET").filter(|p| !p.is_empty()) else {
        eprintln!("skipped: LILYFRAME_CRONET names no Chromium library");
        return;
    };
    let engine = Engine::open(Path::new(&path)).expect("Chromium's library loads and starts");
    let server = serve(|_| {
        Answer::Bytes(
            b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"caf\xe9\"\r\n\
              WWW-Authenticate: Digest realm=\"lfnet\", nonce=\"abc\", qop=\"auth\"\r\nContent-Length: 4\r\n\r\nnope"
                .to_vec(),
        )
    });
    let mut call = engine.start(get(&server.url("/"))).unwrap();
    let head = call.head(&mut |_, _| {}).unwrap();
    assert_eq!(head.status, 401);
    let challenges: Vec<&str> = head.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("www-authenticate")).map(|(_, v)| v.as_str()).collect();
    assert_eq!(challenges, ["Basic realm=\"caf\u{e9}\"", "Digest realm=\"lfnet\", nonce=\"abc\", qop=\"auth\""]);
    let mut body = vec![0; 16];
    let n = call.read(&mut body).unwrap();
    assert_eq!(&body[..n], b"nope");
}

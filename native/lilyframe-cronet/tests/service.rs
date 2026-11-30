//! `lilyframe-cronet-service`'s protocol over `testing`'s stand-in, in this process (pipes for its input and
//! output), and the executable's refusal of a library it cannot use.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use common::{closed_port, ok, pattern, serve, Answer};
use lilyframe_cronet::testing;

/// One message from the service: its JSON line, as text, and its payload.
struct Message {
    line: String,
    payload: Vec<u8>,
}

impl Message {
    fn has(&self, field: &str) -> bool {
        self.line.contains(field)
    }
}

/// A service in this process; its messages arrive on a channel.
fn start() -> (std::io::PipeWriter, Receiver<Message>) {
    let (input, to_service) = std::io::pipe().unwrap();
    let (from_service, output) = std::io::pipe().unwrap();
    std::thread::spawn(move || lilyframe_cronet::service::serve(testing::engine(), BufReader::new(input), Box::new(output)));
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(from_service);
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let n = line.split("\"n\":").last().and_then(|t| t.trim_end().trim_end_matches('}').parse::<usize>().ok()).unwrap_or(0);
            let mut payload = vec![0; n];
            reader.read_exact(&mut payload).unwrap();
            if tx.send(Message { line, payload }).is_err() {
                return;
            }
        }
    });
    (to_service, rx)
}

fn next(rx: &Receiver<Message>) -> Message {
    rx.recv_timeout(Duration::from_secs(10)).expect("the service answers")
}

/// The messages of request `id` up to its `end` or `error`, and its body.
fn until_done(rx: &Receiver<Message>, id: u64) -> (Vec<Message>, Vec<u8>) {
    let (mut messages, mut body) = (Vec::new(), Vec::new());
    loop {
        let m = next(rx);
        if !m.has(&format!("\"id\":{id},")) {
            continue;
        }
        let done = m.has("\"op\":\"end\"") || m.has("\"op\":\"error\"");
        if m.has("\"op\":\"data\"") {
            body.extend_from_slice(&m.payload);
        }
        messages.push(m);
        if done {
            return (messages, body);
        }
    }
}

#[test]
fn the_service_speaks_its_protocol() {
    let server = serve(|seen| match seen.path.as_str() {
        "/echo" => ok(&seen.body, "X-Method: POST\r\n"),
        "/moved" => Answer::Bytes(b"HTTP/1.1 301 Moved Permanently\r\nLocation: /echo\r\nContent-Length: 0\r\n\r\n".to_vec()),
        "/slow" => Answer::Stream { head: "HTTP/1.1 200 OK\r\nContent-Length: 50000000\r\n\r\n".into(), total: 50_000_000, piece: 1000, pause_ms: 5 },
        _ => ok(b"hello", ""),
    });
    let (mut input, rx) = start();
    let ready = next(&rx);
    assert!(ready.has("\"op\":\"ready\"") && ready.has(testing::VERSION), "{}", ready.line);

    // A GET.
    write!(input, "{{\"id\":1,\"op\":\"send\",\"url\":{:?},\"method\":\"GET\",\"headers\":[[\"Accept\",\"*/*\"]],\"n\":0}}\n", server.url("/")).unwrap();
    let (messages, body) = until_done(&rx, 1);
    assert!(messages[0].has("\"op\":\"head\"") && messages[0].has("\"status\":200") && messages[0].has("\"location\":null"), "{}", messages[0].line);
    assert!(messages[0].has(&format!("\"remote\":\"127.0.0.1:{}\"", server.port)), "the address it came from: {}", messages[0].line);
    assert!(messages[0].has("\"via\":\"direct\""), "and whose address it is: {}", messages[0].line);
    assert!(messages.last().unwrap().has("\"op\":\"end\""));
    assert_eq!(body, b"hello");

    // A POST: the body follows its line.
    let payload: Vec<u8> = (0..70_000).map(pattern).collect();
    write!(input, "{{\"id\":2,\"op\":\"send\",\"url\":{:?},\"method\":\"POST\",\"headers\":[],\"n\":{}}}\n", server.url("/echo"), payload.len()).unwrap();
    input.write_all(&payload).unwrap();
    let (messages, body) = until_done(&rx, 2);
    assert!(messages[0].has("[\"X-Method\",\"POST\"]"), "{}", messages[0].line);
    assert_eq!(body, payload);

    // A redirect: its head says where, then the end; nothing is followed.
    write!(input, "{{\"id\":3,\"op\":\"send\",\"url\":{:?},\"n\":0}}\n", server.url("/moved")).unwrap();
    let (messages, body) = until_done(&rx, 3);
    assert!(messages[0].has("\"status\":301") && messages[0].has(&format!("\"location\":{:?}", server.url("/echo"))), "{}", messages[0].line);
    assert_eq!(messages.len(), 2);
    assert!(body.is_empty());

    // An error: Chromium's number and name.
    write!(input, "{{\"id\":4,\"op\":\"send\",\"url\":\"http://127.0.0.1:{}/\",\"n\":0}}\n", closed_port()).unwrap();
    let (messages, _) = until_done(&rx, 4);
    assert!(messages[0].has("\"net\":-102") && messages[0].has("ERR_CONNECTION_REFUSED"), "{}", messages[0].line);

    // A request refused before anything is sent: a header name that is not one.
    write!(input, "{{\"id\":5,\"op\":\"send\",\"url\":\"http://127.0.0.1:1/\",\"headers\":[[\"Bad Name\",\"x\"]],\"n\":0}}\n").unwrap();
    let (messages, _) = until_done(&rx, 5);
    assert!(messages[0].has("\"op\":\"error\"") && messages[0].has("\"net\":-4") && messages[0].has("Bad Name"), "{}", messages[0].line);

    // A cancellation while the body arrives.
    write!(input, "{{\"id\":6,\"op\":\"send\",\"url\":{:?},\"n\":0}}\n", server.url("/slow")).unwrap();
    loop {
        let m = next(&rx);
        if m.has("\"id\":6,") && m.has("\"op\":\"data\"") {
            break;
        }
    }
    write!(input, "{{\"id\":6,\"op\":\"cancel\",\"n\":0}}\n").unwrap();
    let (messages, _) = until_done(&rx, 6);
    assert!(messages.last().unwrap().has("ERR_ABORTED"), "{}", messages.last().unwrap().line);

    // An unknown op is an error for its id, and the service goes on.
    write!(input, "{{\"id\":7,\"op\":\"sing\",\"n\":0}}\n").unwrap();
    let (messages, _) = until_done(&rx, 7);
    assert!(messages[0].has("unknown op"));

    // Two at once, answered by id.
    write!(input, "{{\"id\":8,\"op\":\"send\",\"url\":{:?},\"n\":0}}\n{{\"id\":9,\"op\":\"send\",\"url\":{:?},\"n\":0}}\n", server.url("/a"), server.url("/b")).unwrap();
    let mut ended = 0;
    while ended < 2 {
        let m = next(&rx);
        if m.has("\"op\":\"end\"") {
            ended += 1;
        }
    }
    drop(input);
}

#[test]
fn the_executable_refuses_a_library_it_cannot_use() {
    let service = env!("CARGO_BIN_EXE_lilyframe-cronet-service");
    for args in [vec!["/nonexistent/libcronet.dylib"], vec![]] {
        let out = Command::new(service).args(&args).env_remove("LILYFRAME_CRONET").stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        let line = String::from_utf8(out.stdout).unwrap();
        assert!(line.starts_with("{\"op\":\"fatal\",\"message\":") && line.ends_with(",\"n\":0}\n"), "{line}");
        if args.is_empty() {
            assert!(line.contains("LILYFRAME_CRONET"), "{line}");
        } else {
            assert!(line.contains("/nonexistent/libcronet.dylib"), "{line}");
        }
    }
}

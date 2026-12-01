//! A local HTTP/1.1 server for the tests: each connection, one request, answered by a handler, then closed.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    /// Names lowercased.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

pub enum Answer {
    /// Written whole, then the connection closes.
    Bytes(Vec<u8>),
    /// A head, then `total` bytes of a pattern written in pieces, slowly (for cancellations and back-pressure).
    Stream { head: String, total: usize, piece: usize, pause_ms: u64 },
}

pub struct Server {
    pub port: u16,
    pub seen: Arc<Mutex<Vec<Seen>>>,
}

impl Server {
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

/// The byte at `i` of the pattern streamed bodies carry.
pub fn pattern(i: usize) -> u8 {
    (i % 251) as u8
}

pub fn serve(handler: impl Fn(&Seen) -> Answer + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let handler = Arc::new(handler);
    let s = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let (handler, seen) = (handler.clone(), s.clone());
            std::thread::spawn(move || answer(stream, &*handler, &seen));
        }
    });
    Server { port, seen }
}

fn answer(mut stream: TcpStream, handler: &(dyn Fn(&Seen) -> Answer + Send + Sync), seen: &Mutex<Vec<Seen>>) {
    let mut got = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => got.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&got[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let length = headers.iter().find(|(n, _)| n == "content-length").and_then(|(_, v)| v.parse::<usize>().ok()).unwrap_or(0);
    let mut body = got[end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    let request = Seen { method, path, headers, body };
    seen.lock().unwrap().push(request.clone());
    match handler(&request) {
        Answer::Bytes(b) => {
            let _ = stream.write_all(&b);
        }
        Answer::Stream { head, total, piece, pause_ms } => {
            if stream.write_all(head.as_bytes()).is_err() {
                return;
            }
            let mut sent = 0;
            while sent < total {
                let n = piece.min(total - sent);
                let data: Vec<u8> = (sent..sent + n).map(pattern).collect();
                if stream.write_all(&data).is_err() {
                    return;
                }
                sent += n;
                if pause_ms > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(pause_ms));
                }
            }
        }
    }
}

pub fn ok(body: &[u8], extra: &str) -> Answer {
    let mut b = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{extra}\r\n", body.len()).into_bytes();
    b.extend_from_slice(body);
    Answer::Bytes(b)
}

/// A port nothing listens on.
pub fn closed_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

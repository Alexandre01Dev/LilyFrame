//! `lilyframe-cronet-service`'s protocol: the network as a process of its own, spoken to over its standard input and
//! output, as Chromium's network service is a process beside the browser.
//!
//! Every message, both ways, is one line of JSON with `n`, then `n` bytes of payload (a body), then the next message.
//!
//! The host sends:
//! - `{"id":1,"op":"send","url":"…","method":"GET","headers":[["name","value"],…],"n":<body's length>}` then the body;
//! - `{"id":1,"op":"cancel","n":0}`.
//!
//! The service answers:
//! - first, once: `{"op":"ready","version":"<Chromium's>","n":0}`, or `{"op":"fatal","message":"…","n":0}` and exits;
//! - per request, in order: `head` `{status, statusText, url, protocol, cached, location, remote, via, headers}`
//!   (location: a redirect's absolute target, or null; remote: the address the response came from, `ip:port` or
//!   `[ip]:port`, or null; via: whose address that is, `direct`, `proxy`, `cache` or `cache-from-proxy`, or null),
//!   then `data` with `n` bytes, as many as there are, then `end`; or `error`
//!   `{net, name, message}` at any point. Nothing follows `end` or `error`.
//!
//! Header names and values are byte strings both ways: each character up to U+00FF is one byte.
//! Closing the service's input cancels what is in flight and ends it.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

use crate::json::Json;
pub use crate::json::quote;
use crate::{Canceller, Engine, Error, Request};

type Output = Arc<Mutex<Box<dyn Write + Send>>>;
type Calls = Arc<Mutex<HashMap<u64, Option<Canceller>>>>;

/// Serves requests read from `input` until it ends, answering on `output`. Starts with `ready`.
pub fn serve(engine: &'static Engine, mut input: impl BufRead, output: Box<dyn Write + Send>) {
    let output: Output = Arc::new(Mutex::new(output));
    send(&output, format!("{{\"op\":\"ready\",\"version\":{},\"n\":0}}", quote(engine.version())), &[]);
    // A request's entry exists from its "send" (None until the library has it) to its last message; a "cancel" that finds
    // None removes the entry, and the request, once started, sees it gone and cancels itself.
    let calls: Calls = Arc::new(Mutex::new(HashMap::new()));
    let mut threads = Vec::new();
    loop {
        let (message, body) = match read_message(&mut input) {
            Ok(Some(m)) => m,
            Ok(None) => break,
            Err(e) => {
                send(&output, format!("{{\"op\":\"fatal\",\"message\":{},\"n\":0}}", quote(&e)), &[]);
                break;
            }
        };
        let id = message.get("id").and_then(Json::num).map_or(0, |n| n as u64);
        match message.get("op").and_then(Json::str) {
            Some("send") => {
                let request = match request_of(&message, body) {
                    Ok(r) => r,
                    Err(e) => {
                        send_error(&output, id, &Error::invalid(e));
                        continue;
                    }
                };
                calls.lock().unwrap_or_else(|e| e.into_inner()).insert(id, None);
                let (output, calls) = (output.clone(), calls.clone());
                threads.push(std::thread::spawn(move || run(engine, id, request, &output, &calls)));
                threads.retain(|t| !t.is_finished());
            }
            Some("cancel") => {
                let mut calls = calls.lock().unwrap_or_else(|e| e.into_inner());
                match calls.get(&id) {
                    Some(Some(c)) => c.cancel(),
                    Some(None) => {
                        calls.remove(&id);
                    }
                    None => {}
                }
            }
            other => send_error(&output, id, &Error::invalid(format!("unknown op {:?}", other.unwrap_or("")))),
        }
    }
    // The input ended: nothing in flight has anyone to answer to.
    for c in calls.lock().unwrap_or_else(|e| e.into_inner()).drain() {
        if let (_, Some(c)) = c {
            c.cancel();
        }
    }
    for t in threads {
        let _ = t.join();
    }
}

/// One message: its JSON line and its payload. `None` at the input's end.
pub fn read_message(input: &mut impl BufRead) -> Result<Option<(Json, Vec<u8>)>, String> {
    let mut line = Vec::new();
    if input.read_until(b'\n', &mut line).map_err(|e| format!("reading a message: {e}"))? == 0 {
        return Ok(None);
    }
    let text = std::str::from_utf8(&line).map_err(|_| "a message is not UTF-8".to_string())?;
    let message = Json::parse(text.trim_end()).map_err(|e| format!("a message is not JSON: {e}"))?;
    let n = message.get("n").and_then(Json::num).unwrap_or(0.0);
    if !(0.0..=(u32::MAX as f64)).contains(&n) || n.fract() != 0.0 {
        return Err(format!("a message's n is not a length: {n}"));
    }
    let mut payload = vec![0; n as usize];
    input.read_exact(&mut payload).map_err(|e| format!("reading a message's {n} bytes: {e}"))?;
    Ok(Some((message, payload)))
}

fn request_of(message: &Json, body: Vec<u8>) -> Result<Request, String> {
    let url = message.get("url").and_then(Json::str).ok_or("a request without a url")?.to_string();
    let method = message.get("method").and_then(Json::str).unwrap_or("GET").to_string();
    let mut headers = Vec::new();
    for pair in message.get("headers").map(Json::array).unwrap_or(&[]) {
        match pair.array() {
            [Json::Str(name), Json::Str(value)] => headers.push((name.clone(), value.clone())),
            _ => return Err("headers are pairs of strings".to_string()),
        }
    }
    Ok(Request { url, method, headers, body })
}

fn run(engine: &Engine, id: u64, request: Request, output: &Output, calls: &Calls) {
    let mut call = match engine.start(request) {
        Ok(c) => c,
        Err(e) => {
            calls.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            return send_error(output, id, &e);
        }
    };
    {
        let mut calls = calls.lock().unwrap_or_else(|e| e.into_inner());
        match calls.get_mut(&id) {
            Some(entry) => *entry = Some(call.canceller()),
            // Cancelled before it started (or the input ended).
            None => call.cancel(),
        }
    }
    let result = (|| {
        let head = call.head(&mut |_, _| {})?;
        send(output, head_message(id, &head), &[]);
        let mut buf = vec![0; 64 << 10];
        loop {
            let n = call.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            send(output, format!("{{\"id\":{id},\"op\":\"data\",\"n\":{n}}}"), &buf[..n]);
        }
    })();
    calls.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    match result {
        Ok(()) => send(output, format!("{{\"id\":{id},\"op\":\"end\",\"n\":0}}"), &[]),
        Err(e) => send_error(output, id, &e),
    }
}

pub fn head_message(id: u64, head: &crate::Head) -> String {
    let mut m = format!(
        "{{\"id\":{id},\"op\":\"head\",\"status\":{},\"statusText\":{},\"url\":{},\"protocol\":{},\"cached\":{},\"location\":{},\"remote\":{},\"via\":{},\"headers\":[",
        head.status,
        quote(&head.status_text),
        quote(&head.url),
        quote(&head.protocol),
        head.cached,
        head.location.as_deref().map_or("null".to_string(), quote),
        head.remote.map_or("null".to_string(), |r| quote(&r.address.to_string())),
        head.remote.map_or("null".to_string(), |r| quote(r.via.as_str())),
    );
    for (i, (name, value)) in head.headers.iter().enumerate() {
        if i > 0 {
            m.push(',');
        }
        m.push_str(&format!("[{},{}]", quote(name), quote(value)));
    }
    m.push_str("],\"n\":0}");
    m
}

fn send_error(output: &Output, id: u64, e: &Error) {
    send(output, format!("{{\"id\":{id},\"op\":\"error\",\"net\":{},\"name\":{},\"message\":{},\"n\":0}}", e.net, quote(&e.name()), quote(&e.message)), &[]);
}

/// One message, whole: no other thread's message comes between its line and its payload.
fn send(output: &Output, line: String, payload: &[u8]) {
    let mut out = output.lock().unwrap_or_else(|e| e.into_inner());
    let _ = out.write_all(line.as_bytes());
    let _ = out.write_all(b"\n");
    let _ = out.write_all(payload);
    let _ = out.flush();
}

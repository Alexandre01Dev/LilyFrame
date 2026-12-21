//! Chromium's network (the `lilyframe_cronet` package, docs/cronet.md), when the process chose it at start-up:
//! `LILYFRAME_CRONET` names Chromium's library (FrogLight sets it from the project's package), and naming it requires
//! it; `LILYFRAME_NETWORK` may require it or refuse it. Without a library named, the system's transport serves, as
//! before.
//!
//! One hop per call, as the other transports: a redirect comes back as its head and the bridge follows it after its
//! policy's check. Chromium writes its own transport headers (`Accept-Encoding`, `Connection`…) and decodes what it
//! announced; it sets no user agent: a request carries the page's own, or none.
//!
//! The address connected to (audit E3) is checked before anything is sent: the library pauses after connecting
//! (`lfnet.h`'s `LFNET_REQUEST_PAUSE_ON_CONNECT`) and the bridge's `connected` answers, as it does over WinHTTP. The
//! head says where it came from, for the second check. WebSocket is not in lfnet's first version: the system's
//! transport keeps serving `WebSocket`.

use std::sync::Arc;

use lilyframe_cronet::{Call, Engine, Error};

use super::{policy, BodyReader, Cancel, Head, Kind, NetError, Request};

/// The engine the process chose, None for the system's transport, or why Chromium's was asked for and cannot be used.
pub fn chosen() -> Result<Option<&'static Engine>, String> {
    match lilyframe_cronet::select::network() {
        lilyframe_cronet::select::Network::System => Ok(None),
        lilyframe_cronet::select::Network::Cronet(engine) => Ok(Some(engine)),
        lilyframe_cronet::select::Network::Unavailable(why) => Err(why.clone()),
    }
}

/// A request refused because Chromium's network was asked for (a library named, or `LILYFRAME_NETWORK=cronet`) and
/// cannot be used: it never goes out through another stack.
pub fn unavailable(req_origin: &str, why: &str) -> NetError {
    NetError::new(Kind::Network, format!("NetworkError: {req_origin}: Chromium's network is required and cannot be used ({why})"))
}

pub fn send(
    engine: &Engine,
    req: &Request,
    cancel: &Arc<Cancel>,
    progress: &mut dyn FnMut(u64, u64),
    connected: &dyn Fn(Option<std::net::IpAddr>) -> Result<(), NetError>,
) -> Result<(Head, Box<dyn BodyReader>), NetError> {
    let origin = req.url.origin();
    let request = lilyframe_cronet::Request {
        url: req.url.href(),
        method: req.method.clone(),
        headers: req.headers.clone(),
        body: req.body.to_vec(),
    };
    let mut call = engine.start(request).map_err(|e| net_error(&origin, &e, cancel))?;
    let canceller = call.canceller();
    if !cancel.set_closer(Box::new(move || canceller.cancel())) {
        return Err(NetError::new(Kind::Aborted, format!("AbortError: {origin}: the request was aborted")));
    }
    cancel.arm(req.connect_timeout_ms.saturating_add(req.idle_timeout_ms));
    // The policy's refusal of the address connected to, kept to be returned as the policy worded it.
    let mut refused = None;
    let head = call
        .head_checked(
            &mut |sent, total| {
                cancel.arm(req.idle_timeout_ms.saturating_add(req.connect_timeout_ms));
                progress(sent, total);
            },
            // Through a proxy, the proxy's address, as the other transports check it (mod.rs, "Known limits").
            &mut |at| match connected(Some(at.address.ip())) {
                Ok(()) => true,
                Err(e) => {
                    refused = Some(e);
                    false
                }
            },
        )
        .map_err(|e| refused.take().unwrap_or_else(|| net_error(&origin, &e, cancel)))?;
    if !(100..=599).contains(&head.status) {
        return Err(NetError::new(Kind::Network, format!("NetworkError: {origin}: the server's status is out of range")));
    }
    Ok((bridge_head(&head), Box::new(CronetBody { call, origin, cancel: cancel.clone() })))
}

/// The head as the bridge's transports give it: names lowercased, `Set-Cookie` never shown (policy's rule), the
/// status text as the server sent it.
fn bridge_head(head: &lilyframe_cronet::Head) -> Head {
    let mut raw = String::from("HTTP/1.1 0\r\n");
    for (name, value) in &head.headers {
        raw.push_str(name);
        raw.push_str(": ");
        raw.push_str(value);
        raw.push_str("\r\n");
    }
    Head {
        status: head.status,
        status_text: head.status_text.clone(),
        headers: policy::parse_response_headers(&raw),
        remote: head.remote.map(|r| r.address.ip()),
    }
}

fn net_error(origin: &str, e: &Error, cancel: &Cancel) -> NetError {
    let kind = if cancel.timed_out() || e.is_timeout() {
        Kind::Timeout
    } else if e.is_aborted() {
        Kind::Aborted
    } else if e.is_tls() {
        Kind::Tls
    } else {
        Kind::Network
    };
    let what = if kind == Kind::Aborted { "AbortError" } else { "NetworkError" };
    // Chromium's message names its error ("net::ERR_CONNECTION_REFUSED"); the binding's own do not.
    let name = e.name();
    if !e.message.contains(&name) {
        NetError::new(kind, format!("{what}: {origin}: {} ({name})", e.message))
    } else if let Some(said) = words(kind, e.net) {
        NetError::new(kind, format!("{what}: {origin}: {said} ({})", e.message))
    } else {
        NetError::new(kind, format!("{what}: {origin}: {}", e.message))
    }
}

/// The system transports' words for the same failures (apple.rs, winhttp.rs), so a page or a log reads the same
/// whichever network the process chose; Chromium's name follows them ("could not connect
/// (net::ERR_CONNECTION_REFUSED)"). None: Chromium's name alone.
fn words(kind: Kind, net: i32) -> Option<&'static str> {
    Some(match (kind, net) {
        (Kind::Timeout, _) => "timed out",
        (Kind::Aborted, _) => "the request was aborted",
        (Kind::Tls, _) => "TLS failed (the server's certificate is not trusted, or the handshake failed)",
        // ERR_NAME_NOT_RESOLVED, ERR_NAME_RESOLUTION_FAILED.
        (_, -105 | -137) => "the name does not resolve",
        // ERR_CONNECTION_REFUSED, ERR_CONNECTION_FAILED, ERR_INTERNET_DISCONNECTED, ERR_ADDRESS_UNREACHABLE.
        (_, -102 | -104 | -106 | -109) => "could not connect",
        // ERR_CONNECTION_CLOSED, ERR_CONNECTION_RESET, ERR_EMPTY_RESPONSE.
        (_, -100 | -101 | -324) => "the connection was closed",
        _ => return None,
    })
}

/// Whether the process chose Chromium's real library. lilyframe_cronet loads one library per process, so the
/// stand-in's tests (here and in tests.rs) give way to it: asking makes the choice, so the real library is in before a
/// stand-in could be.
#[cfg(test)]
pub fn chromium_chosen() -> bool {
    matches!(chosen(), Ok(Some(_)))
}

struct CronetBody {
    call: Call,
    origin: String,
    cancel: Arc<Cancel>,
}

impl BodyReader for CronetBody {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, NetError> {
        self.call.read(buf).map_err(|e| net_error(&self.origin, &e, &self.cancel))
    }
}

#[cfg(test)]
mod tests {
    //! The transport over lilyframe_cronet's stand-in of `lfnet.h` (no Chromium here), against a local server. Each
    //! test gives way when the process chose Chromium's real library (`chromium_chosen`).

    use super::*;
    use crate::net::Url;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A server answering each connection with `answer`, once; what it received comes back on the channel.
    fn server(answer: &'static [u8]) -> (u16, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut got = Vec::new();
                let mut chunk = [0u8; 4096];
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got.extend_from_slice(&chunk[..n]),
                    }
                }
                let _ = tx.send(String::from_utf8_lossy(&got).into_owned());
                let _ = stream.write_all(answer);
            }
        });
        (port, rx)
    }

    fn request(url: &str) -> Request {
        Request {
            url: Url::parse(url).unwrap(),
            method: "GET".to_string(),
            headers: vec![("accept".to_string(), "*/*".to_string())],
            body: crate::net::Body::default(),
            connect_timeout_ms: 5000,
            idle_timeout_ms: 5000,
        }
    }

    fn read_all(body: &mut Box<dyn BodyReader>) -> Vec<u8> {
        let mut all = Vec::new();
        let mut buf = [0u8; 1000];
        loop {
            let n = body.read(&mut buf).unwrap();
            if n == 0 {
                return all;
            }
            all.extend_from_slice(&buf[..n]);
        }
    }

    #[test]
    fn a_get_through_the_cronet_transport() {
        if chromium_chosen() {
            return;
        }
        let (port, seen) = server(b"HTTP/1.1 200 Fine\r\nContent-Length: 2\r\nX-Test: a\r\nSet-Cookie: s=1\r\n\r\nok");
        let engine = lilyframe_cronet::testing::engine();
        let cancel = Arc::new(Cancel::default());
        let mut reports = 0;
        let asked = std::sync::Mutex::new(Vec::new());
        let result = send(engine, &request(&format!("http://127.0.0.1:{port}/x")), &cancel, &mut |_, _| reports += 1, &|remote| {
            asked.lock().unwrap().push(remote);
            Ok(())
        });
        let (head, mut body) = result.unwrap();
        let localhost: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(*asked.lock().unwrap(), vec![Some(localhost)], "asked once, with the address connected to");
        assert_eq!(head.status, 200);
        assert_eq!(head.status_text, "Fine");
        assert_eq!(head.remote, Some(localhost), "where the response came from, for the second check");
        assert_eq!(head.header("x-test"), Some("a"), "names lowercased as the other transports give them");
        assert_eq!(head.header("set-cookie"), None, "a page never sees Set-Cookie");
        assert_eq!(read_all(&mut body), b"ok");
        assert_eq!(reports, 0);
        let sent = seen.recv().unwrap();
        assert!(sent.starts_with("GET /x HTTP/1.1\r\n"), "{sent}");
        assert!(!sent.to_ascii_lowercase().contains("user-agent"), "no user agent the page did not give: {sent}");
    }

    #[test]
    fn a_redirect_is_the_bridges_to_follow() {
        if chromium_chosen() {
            return;
        }
        let (port, _seen) = server(b"HTTP/1.1 307 Temporary Redirect\r\nLocation: /next\r\nContent-Length: 0\r\n\r\n");
        let engine = lilyframe_cronet::testing::engine();
        let cancel = Arc::new(Cancel::default());
        let (head, mut body) = send(engine, &request(&format!("http://127.0.0.1:{port}/")), &cancel, &mut |_, _| {}, &|_| Ok(())).unwrap();
        assert_eq!(head.status, 307);
        assert_eq!(head.header("location"), Some("/next"), "as the server sent it: the bridge resolves and checks it");
        assert_eq!(read_all(&mut body), b"");
    }

    #[test]
    fn errors_say_chromiums_name() {
        if chromium_chosen() {
            return;
        }
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let engine = lilyframe_cronet::testing::engine();
        let cancel = Arc::new(Cancel::default());
        let e = send(engine, &request(&format!("http://127.0.0.1:{closed}/")), &cancel, &mut |_, _| {}, &|_| Ok(())).err().unwrap();
        assert_eq!(e.kind, Kind::Network);
        assert_eq!(e.message, format!("NetworkError: http://127.0.0.1:{closed}: could not connect (net::ERR_CONNECTION_REFUSED)"));
    }

    #[test]
    fn chromiums_failures_in_the_system_transports_words() {
        let said = |net: i32| {
            let e = Error::new(net, format!("net::{}", Error::new(net, "").name()));
            net_error("https://a.test", &e, &Cancel::default()).message
        };
        assert_eq!(said(-202), "NetworkError: https://a.test: TLS failed (the server's certificate is not trusted, or the handshake failed) (net::ERR_CERT_AUTHORITY_INVALID)");
        assert_eq!(said(-159), "NetworkError: https://a.test: TLS failed (the server's certificate is not trusted, or the handshake failed) (net::ERR_SSL_UNRECOGNIZED_NAME_ALERT)");
        assert_eq!(said(-105), "NetworkError: https://a.test: the name does not resolve (net::ERR_NAME_NOT_RESOLVED)");
        assert_eq!(said(-137), "NetworkError: https://a.test: the name does not resolve (net::ERR_NAME_RESOLUTION_FAILED)");
        assert_eq!(said(-118), "NetworkError: https://a.test: timed out (net::ERR_CONNECTION_TIMED_OUT)");
        assert_eq!(said(-324), "NetworkError: https://a.test: the connection was closed (net::ERR_EMPTY_RESPONSE)");
        assert_eq!(said(-3), "AbortError: https://a.test: the request was aborted (net::ERR_ABORTED)");
        // Others keep Chromium's name alone; the binding's own words keep theirs, with the name after.
        assert_eq!(said(-310), "NetworkError: https://a.test: net::ERR_TOO_MANY_REDIRECTS");
        let own = Error::new(-4, "the method contains a space");
        assert_eq!(net_error("https://a.test", &own, &Cancel::default()).message, "NetworkError: https://a.test: the method contains a space (ERR_INVALID_ARGUMENT)");
    }

    #[test]
    fn the_local_network_check_comes_before_anything_is_sent() {
        if chromium_chosen() {
            return;
        }
        let (port, seen) = server(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        let engine = lilyframe_cronet::testing::engine();
        let cancel = Arc::new(Cancel::default());
        let refused = |remote: Option<std::net::IpAddr>| {
            assert_eq!(remote, Some("127.0.0.1".parse().unwrap()));
            Err(NetError::new(Kind::Network, "refused before anything went out"))
        };
        let e = send(engine, &request(&format!("http://127.0.0.1:{port}/")), &cancel, &mut |_, _| {}, &refused).err().unwrap();
        assert_eq!(e.message, "refused before anything went out", "the policy's words, not Chromium's");
        // The server accepted a connection and received nothing.
        assert_eq!(seen.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), "");
    }

    #[test]
    fn a_cancelled_request_is_aborted() {
        if chromium_chosen() {
            return;
        }
        let engine = lilyframe_cronet::testing::engine();
        let cancel = Arc::new(Cancel::default());
        cancel.cancel();
        let e = send(engine, &request("http://127.0.0.1:1/"), &cancel, &mut |_, _| {}, &|_| Ok(())).err().unwrap();
        assert_eq!(e.kind, Kind::Aborted);
    }
}

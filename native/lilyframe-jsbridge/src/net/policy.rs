//! The host's network policy, applied to every request, every redirection hop and every WebSocket: the `net`
//! capability's origins, the local network refused unless named, Fetch's bad ports, mixed content, the forbidden request
//! headers and methods, the limits. All of it here, natively: what the DOM's JavaScript passes is not trusted (it shares
//! its realm with the page's scripts, which may have replaced the built-ins it uses).

use std::net::ToSocketAddrs;

use super::url::{bad_port, is_local_ip, Host, Url};
use crate::caps::{pattern_matches, Capabilities};
use crate::json::Json;

/// An override's word on the network (`Capabilities::restrict`): a second policy that must allow too.
#[derive(Clone, Debug)]
struct Narrow {
    allow: Option<Vec<String>>,
    local_network: Option<bool>,
    loopback_ports: Option<Vec<u16>>,
}

/// `loopbackPorts`: a port (`8770`), several in a string (`"8770,8771"`, as a manifest line's `loopbackPorts=8770,8771`
/// reads), or an array of either. None when absent; a word that is not a port is left out.
fn ports_of(value: Option<&Json>) -> Option<Vec<u16>> {
    let value = value?;
    let mut out = Vec::new();
    let mut add = |v: &Json| match v {
        Json::Num(n) if n.fract() == 0.0 && (1.0..=65535.0).contains(n) => out.push(*n as u16),
        Json::Str(s) => out.extend(s.split([',', ' ']).filter_map(|p| p.trim().parse::<u16>().ok()).filter(|&p| p > 0)),
        _ => {}
    };
    match value {
        Json::Arr(items) => items.iter().for_each(&mut add),
        v => add(v),
    }
    Some(out)
}

/// The loopback addresses: 127.0.0.0/8 and ::1 (and ::ffff:127.x.y.z, the same written as IPv6).
pub fn is_loopback_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(a) => a.is_loopback(),
        std::net::IpAddr::V6(a) => a.is_loopback() || a.to_ipv4_mapped().is_some_and(|v| v.is_loopback()),
    }
}

/// A URL whose host is the loopback as written: a loopback literal, or `localhost` (whose addresses are then checked,
/// `check_resolved`, and the one connected to, `check_connected`).
fn loopback_host(url: &Url) -> bool {
    match &url.host {
        Host::Domain(d) => d == "localhost",
        h => h.ip().is_some_and(is_loopback_ip),
    }
}

impl Narrow {
    /// Whether it lets the loopback grant reach this URL: its own `loopbackPorts` holds the port, or (without one) it
    /// allows the origin and the local network as it would otherwise.
    fn loopback_allowed(&self, url: &Url) -> bool {
        match &self.loopback_ports {
            Some(ports) => ports.contains(&url.port),
            None => self.allow.as_ref().is_none_or(|a| a.iter().any(|p| pattern_matches(p, &url.scheme, &url.host.text(), url.port))) && self.local_allowed(url),
        }
    }

    /// Whether it lets the local network be reached for this URL: it names the origin, or says localNetwork; with
    /// neither an allow list nor a word on the local network, it leaves the host's decision alone.
    fn local_allowed(&self, url: &Url) -> bool {
        if self.local_network == Some(true) {
            return true;
        }
        match &self.allow {
            Some(allow) => names_host(allow.iter().map(String::as_str), url),
            None => self.local_network != Some(false),
        }
    }
}

/// Whether one of these patterns names this very host (no wildcard): the explicit grant the local network needs.
fn names_host<'a>(patterns: impl Iterator<Item = &'a str>, url: &Url) -> bool {
    patterns.into_iter().any(|p| {
        let host_part = p.split_once("://").map_or(p, |(_, r)| r);
        !host_part.trim().starts_with('*') && pattern_matches(p, &url.scheme, &url.host.text(), url.port)
    })
}

/// The `net` capability as a request reads it.
#[derive(Clone, Debug)]
pub struct Policy {
    caps: Capabilities,
    /// The overrides' narrowing (audit M1): each must allow as well, the local network included.
    narrow: Vec<Narrow>,
    pub connect_timeout_ms: u32,
    pub idle_timeout_ms: u32,
    pub max_response_bytes: u64,
    pub max_message_bytes: u64,
    /// Requests and sockets of a world under way at once (their threads, those still ending after an abort included).
    pub max_requests: usize,
    /// Bytes waiting for the page in a world (its inbox; a request's thread waits beyond), and in a socket's send queue.
    pub max_buffered_bytes: usize,
    /// What the page's own Content-Security-Policy lets it connect to (csp.rs), asked at each hop: `op`'s to give.
    pub connects: super::csp::Connects,
    /// `localNetwork: true`: the user's machine and local network for every allowed origin, not only those named.
    pub local_network: bool,
    /// `loopbackPorts`: this machine's loopback (127.0.0.1, ::1, `localhost` when it resolves and connects to the
    /// loopback only) on these ports, whatever the allow list; no other address of the machine or the local network,
    /// no other port (FrogLight's `--net-local <port>[,<port>…]`).
    pub loopback_ports: Vec<u16>,
}

pub const DEFAULT_CONNECT_TIMEOUT_MS: u32 = 30_000;
pub const DEFAULT_IDLE_TIMEOUT_MS: u32 = 120_000;
pub const DEFAULT_MAX_RESPONSE_BYTES: u64 = 64 << 20;
pub const DEFAULT_MAX_BUFFERED_BYTES: usize = 64 << 20;
pub const DEFAULT_MAX_MESSAGE_BYTES: u64 = 64 << 20;
pub const DEFAULT_MAX_REQUESTS: usize = 256;

impl Policy {
    /// None: the capability is not granted.
    pub fn of(caps: &Capabilities) -> Option<Policy> {
        caps.get("net")?;
        let narrowers = caps.narrowers("net");
        // A limit: the host's (its default when it gives none, or none that is a positive number), lowered by each
        // override's positive, finite value; nothing else an override says changes it (audit M1).
        let n = |member: &str, default: f64, max: f64| {
            let positive = |v: f64| v.is_finite() && v > 0.0;
            let mut v = caps.number("net", member).filter(|v| positive(*v)).unwrap_or(default).min(max);
            for o in &narrowers {
                if let Some(x) = o.get(member).and_then(|x| x.num()).filter(|x| positive(*x)) {
                    v = v.min(x);
                }
            }
            v
        };
        let narrow: Vec<Narrow> = narrowers
            .iter()
            .map(|o| Narrow {
                allow: o.get("allow").map(|a| a.array().iter().filter_map(|p| p.str().map(str::to_owned)).collect()),
                local_network: o.get("localNetwork").and_then(|v| v.bool()),
                loopback_ports: ports_of(o.get("loopbackPorts")),
            })
            .collect();
        Some(Policy {
            caps: caps.clone(),
            narrow,
            connects: Default::default(),
            connect_timeout_ms: n("connectTimeoutMs", DEFAULT_CONNECT_TIMEOUT_MS as f64, 600_000.0) as u32,
            idle_timeout_ms: n("idleTimeoutMs", DEFAULT_IDLE_TIMEOUT_MS as f64, 3_600_000.0) as u32,
            max_response_bytes: n("maxResponseBytes", DEFAULT_MAX_RESPONSE_BYTES as f64, (16u64 << 30) as f64) as u64,
            max_message_bytes: n("maxMessageBytes", DEFAULT_MAX_MESSAGE_BYTES as f64, (1u64 << 30) as f64) as u64,
            max_requests: n("maxRequests", DEFAULT_MAX_REQUESTS as f64, 1024.0) as usize,
            max_buffered_bytes: n("maxBufferedBytes", DEFAULT_MAX_BUFFERED_BYTES as f64, (1u64 << 30) as f64) as usize,
            local_network: caps.get("net").and_then(|v| v.get("localNetwork")).and_then(|v| v.bool()) == Some(true),
            loopback_ports: ports_of(caps.get("net").and_then(|v| v.get("loopbackPorts"))).unwrap_or_default(),
        })
    }

    /// Whether the loopback grant (`loopbackPorts`) reaches this URL: an http or ws address of the loopback as written
    /// (`loopback_host`), on a port granted, which every override allows too. Its name's addresses and the address
    /// connected to are checked apart (`check_resolved`, `check_connected`).
    fn loopback_granted(&self, url: &Url) -> bool {
        matches!(url.scheme.as_str(), "http" | "https" | "ws" | "wss")
            && loopback_host(url)
            && self.loopback_ports.contains(&url.port)
            && self.narrow.iter().all(|n| n.loopback_allowed(url))
    }

    /// Whether a URL is reached through the loopback grant and nothing else: what it resolves to and connects to must
    /// then be the loopback.
    fn loopback_only(&self, url: &Url) -> bool {
        self.loopback_granted(url) && self.check_origin(url).is_err()
    }

    /// The loopback's ports granted, for a refusal that names how to grant one.
    fn loopback_hint(&self, url: &Url) -> String {
        if !loopback_host(url) {
            return String::new();
        }
        let ports: Vec<String> = self.loopback_ports.iter().map(u16::to_string).collect();
        format!(
            " (the loopback's ports granted: {}; FrogLight's --net-local {} grants this one)",
            if ports.is_empty() { "none".to_string() } else { ports.join(", ") },
            url.port
        )
    }

    /// Whether the host's allow list names this very host (no wildcard): the explicit grant the local network needs.
    fn names_host(&self, url: &Url) -> bool {
        let Some(allow) = self.caps.get("net").and_then(|v| v.get("allow")) else { return false };
        names_host(allow.array().iter().filter_map(|p| p.str()), url)
    }

    /// Whether a request to `url` may be made from a page (`secure_page`: an https page, which may not reach http).
    /// Checks the address as written; `check_resolved` then checks what its name resolves to.
    pub fn check(&self, url: &Url, secure_page: bool) -> Result<(), String> {
        let origin = url.origin();
        if bad_port(url.port) {
            return Err(format!("NetworkError: {origin}: the port {} is one no request may reach (Fetch's bad ports)", url.port));
        }
        if secure_page && !url.secure() {
            return Err(format!("NetworkError: {origin}: mixed content, an https page may not reach http or ws"));
        }
        // The loopback on a port granted (`loopbackPorts`), whatever the allow list.
        if self.loopback_granted(url) {
            return Ok(());
        }
        self.check_origin(url).map_err(|e| format!("{e}{}", self.loopback_hint(url)))
    }

    /// `check`'s allow list and local network, the loopback grant apart.
    fn check_origin(&self, url: &Url) -> Result<(), String> {
        let origin = url.origin();
        if self.caps.get("net").and_then(|v| v.get("allow")).is_none_or(|a| a.array().is_empty()) {
            // (Audit M3: an allow list left out, or empty, grants no origin; "*" is written out.)
            return Err(format!("NotAllowedError: {origin}: the 'net' capability lists no origin (write \"*\" for every one)"));
        }
        if !self.caps.allows_origin("net", &url.scheme, &url.host.text(), url.port) {
            return Err(crate::caps::refusal("net", &origin));
        }
        // An override's allow list must allow it too.
        for n in &self.narrow {
            if let Some(allow) = &n.allow
                && !allow.iter().any(|p| pattern_matches(p, &url.scheme, &url.host.text(), url.port))
            {
                return Err(crate::caps::refusal("net", &origin));
            }
        }
        if url.is_local() && !self.local_allowed(url) {
            return Err(format!(
                "NotAllowedError: {origin}: the user's machine or local network, which the 'net' capability reaches only for an origin it names (or with localNetwork)"
            ));
        }
        Ok(())
    }

    /// Whether the policy reaches the local network for this URL: `localNetwork`, or an origin it names.
    fn local_allowed(&self, url: &Url) -> bool {
        (self.local_network || self.names_host(url)) && self.narrow.iter().all(|n| n.local_allowed(url))
    }

    /// A name's addresses, checked as its literal would be: a public name that resolves to the local network (an internal
    /// name, a DNS rebinding) is refused unless the policy names it, and so is a name that does not resolve here (audit
    /// E3: the system would resolve it again as it connects). The address really connected to is checked again
    /// (`check_connected`), before the page sees anything.
    pub fn check_resolved(&self, url: &Url) -> Result<(), String> {
        let Host::Domain(name) = &url.host else { return Ok(()) };
        // `localhost` reached through the loopback grant alone: every address it resolves to must be the loopback (a
        // hosts file or a resolver that sends it elsewhere reaches nothing).
        let loopback_only = self.loopback_only(url);
        if !loopback_only && self.local_allowed(url) {
            return Ok(());
        }
        #[cfg(test)]
        let hooked = super::test_hooks::resolve(name);
        #[cfg(not(test))]
        let hooked: Option<Vec<std::net::IpAddr>> = None;
        let addresses: Vec<std::net::IpAddr> = match hooked {
            Some(a) => a,
            None => match (name.as_str(), url.port).to_socket_addrs() {
                Ok(a) => a.map(|a| a.ip()).collect(),
                Err(_) => Vec::new(),
            },
        };
        if addresses.is_empty() {
            return Err(format!("NetworkError: {}: the name does not resolve", url.origin()));
        }
        if loopback_only {
            if let Some(other) = addresses.iter().find(|ip| !is_loopback_ip(**ip)) {
                return Err(format!(
                    "NotAllowedError: {}: its name resolves to {other}, not the loopback, which is all --net-local (the 'net' capability's loopbackPorts) reaches",
                    url.origin()
                ));
            }
            return Ok(());
        }
        if addresses.into_iter().any(is_local_ip) {
            return Err(format!(
                "NotAllowedError: {}: its name resolves to the user's machine or local network, which the 'net' capability reaches only for an origin it names",
                url.origin()
            ));
        }
        Ok(())
    }

    /// The address a connection really reached (the system's resolution, a proxy's address), checked as a literal one
    /// would be (audit E3). Behind a proxy on the local network, a wildcard grant reaches nothing: name the origins.
    pub fn check_connected(&self, url: &Url, ip: std::net::IpAddr) -> Result<(), String> {
        // Reached through the loopback grant alone: the loopback and nothing else (DNS rebinding, a proxy).
        if self.loopback_only(url) {
            if !is_loopback_ip(ip) {
                return Err(format!(
                    "NotAllowedError: {}: the connection reached {ip}, not the loopback, which is all --net-local (the 'net' capability's loopbackPorts) reaches",
                    url.origin()
                ));
            }
            return Ok(());
        }
        if is_local_ip(ip) && !self.local_allowed(url) {
            return Err(format!(
                "NotAllowedError: {}: the connection reached the user's machine or local network, which the 'net' capability reaches only for an origin it names",
                url.origin()
            ));
        }
        Ok(())
    }
}

/// HTTP's token (a method, a header's name, a WebSocket protocol).
pub fn is_token(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// A header's value as HTTP and Fetch allow it: a byte string (no character above U+00FF: audit F1), no CR, LF or NUL
/// (no other line can be smuggled in), no other control but tab.
pub fn is_header_value(s: &str) -> bool {
    s.chars().all(|c| c == '\t' || (c >= ' ' && c != '\u{7f}' && (c as u32) <= 0xFF))
}

/// Fetch's forbidden request headers: the transport's own, or the browser's to set. Dropped, as a browser's Headers
/// object drops them.
pub fn forbidden_request_header(name: &str, value: &str) -> bool {
    let n = name.to_ascii_lowercase();
    const FORBIDDEN: &[&str] = &[
        "accept-charset", "accept-encoding", "access-control-request-headers", "access-control-request-method", "connection",
        "content-length", "cookie", "cookie2", "date", "dnt", "expect", "host", "keep-alive", "origin", "referer",
        "set-cookie", "te", "trailer", "transfer-encoding", "upgrade", "via",
    ];
    if FORBIDDEN.contains(&n.as_str()) || n.starts_with("proxy-") || n.starts_with("sec-") {
        return true;
    }
    matches!(n.as_str(), "x-http-method" | "x-http-method-override" | "x-method-override")
        && value.split(',').any(|m| matches!(m.trim().to_ascii_uppercase().as_str(), "CONNECT" | "TRACE" | "TRACK"))
}

/// A request's method: a token, not one Fetch forbids; the usual ones in upper case.
pub fn method(m: &str) -> Result<String, String> {
    if !is_token(m) {
        return Err(format!("TypeError: '{}' is not a valid HTTP method", m.escape_debug()));
    }
    let upper = m.to_ascii_uppercase();
    if matches!(upper.as_str(), "CONNECT" | "TRACE" | "TRACK") {
        return Err(format!("TypeError: the method {upper} is forbidden"));
    }
    Ok(if matches!(upper.as_str(), "DELETE" | "GET" | "HEAD" | "OPTIONS" | "POST" | "PUT" | "PATCH") { upper } else { m.to_string() })
}

/// A request's headers as sent: each checked (a CR or LF anywhere is an error, not a header dropped), the forbidden
/// ones dropped.
pub fn request_headers(headers: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (name, value) in headers {
        if !is_token(name) {
            return Err(format!("TypeError: '{}' is not a valid header name", name.escape_debug()));
        }
        let value = value.trim_matches([' ', '\t']);
        if !is_header_value(value) {
            return Err(format!("TypeError: the header {name} has a character no header may have (CR, LF, NUL, or one above U+00FF)"));
        }
        if !forbidden_request_header(name, value) {
            out.push((name.to_string(), value.to_string()));
        }
    }
    Ok(out)
}

/// A response's headers from the system's raw block (`Name: value` lines after the status line), as the page may read
/// them: Set-Cookie dropped (no cookies here, and a page never reads them), malformed lines skipped. Never panics.
pub fn parse_response_headers(raw: &str) -> Vec<(String, String)> {
    let clean = |v: &str| -> String { v.trim().chars().filter(|&c| c == '\t' || (c >= ' ' && c != '\u{7f}')).collect() };
    let mut out: Vec<(String, String)> = Vec::new();
    for line in raw.split("\r\n").skip(1) {
        // A folded line (obsolete) continues the previous header.
        if (line.starts_with(' ') || line.starts_with('\t'))
            && let Some(last) = out.last_mut()
        {
            last.1.push(' ');
            last.1.push_str(&clean(line));
            continue;
        }
        let Some((name, value)) = line.split_once(':') else { continue };
        let name = name.trim();
        if !is_token(name) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower == "set-cookie" || lower == "set-cookie2" {
            continue;
        }
        let value: String = value.trim().chars().filter(|&c| c == '\t' || (c >= ' ' && c != '\u{7f}')).collect();
        out.push((lower, value));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(text: &str) -> Policy {
        Policy::of(&Capabilities::parse(text).unwrap()).unwrap()
    }

    #[test]
    fn the_policy_checks_origins_ports_mixed_content_and_the_local_network() {
        let p = policy(r#"{"net":{"allow":["https://*.vsassets.io","https://marketplace.visualstudio.com","http://127.0.0.1:*","*"]}}"#);
        let u = |s: &str| Url::parse(s).unwrap();
        assert!(p.check(&u("https://marketplace.visualstudio.com/x"), false).is_ok());
        assert!(p.check(&u("http://127.0.0.1:8123/"), false).is_ok(), "named: allowed");
        assert!(p.check(&u("http://127.0.0.2:8123/"), false).is_err(), "local, only through '*'");
        assert!(p.check(&u("http://2130706433:8123/"), false).is_ok(), "the same address, another spelling");
        assert!(p.check(&u("http://0x7f000002/"), false).is_err());
        for local in ["http://localhost/", "http://[::1]/", "http://0.0.0.0/", "http://10.1.2.3/", "http://192.168.1.1/", "http://169.254.169.254/latest/meta-data", "http://printer/", "http://[::ffff:10.0.0.1]/"] {
            assert!(p.check(&u(local), false).unwrap_err().contains("local network"), "{local}");
        }
        assert!(p.check(&u("http://example.com:25/"), false).unwrap_err().contains("bad ports"));
        assert!(p.check(&u("http://example.com/"), true).unwrap_err().contains("mixed content"));
        assert!(p.check(&u("https://example.com/"), true).is_ok());

        let strict = policy("capability net https://marketplace.visualstudio.com");
        assert!(strict.check(&u("https://evil.test/"), false).unwrap_err().contains("'net' capability"));
        assert!(strict.check(&u("http://marketplace.visualstudio.com/"), false).is_err());
        assert!(strict.check(&u("https://marketplace.visualstudio.com:8443/"), false).is_err());
        let local = policy("capability net * localNetwork=true");
        assert!(local.check(&u("http://192.168.1.1:8080/"), false).is_ok());
        // A name that resolves to the machine (here: localhost by its hosts file) without being named.
        assert!(policy(r#"{"net":"*"}"#).check_resolved(&Url { scheme: "http".into(), host: Host::Domain("localhost".into()), port: 80, path: "/".into() }).is_err());
    }

    /// `loopbackPorts` (FrogLight's `--net-local`): the loopback on the ports listed, nothing else of the machine or the
    /// local network; `localhost` only while it resolves and connects to the loopback.
    #[test]
    fn the_loopback_grant_reaches_the_loopback_on_its_ports_only() {
        use std::net::IpAddr;
        let u = |s: &str| Url::parse(s).unwrap();
        let p = policy("capability net loopbackPorts=8770,8771");
        assert_eq!(p.loopback_ports, vec![8770, 8771]);
        // Allowed: the loopback as written, on a port listed.
        for ok in ["http://127.0.0.1:8770/message", "http://[::1]:8770/", "ws://127.0.0.1:8771/", "http://localhost:8770/"] {
            assert!(p.check(&u(ok), false).is_ok(), "{ok}");
        }
        // Another port, refused, the refusal naming the option that grants it.
        let e = p.check(&u("http://127.0.0.1:8772/"), false).unwrap_err();
        assert!(e.contains("--net-local 8772") && e.contains("8770, 8771"), "{e}");
        assert!(p.check(&u("http://localhost:9000/"), false).is_err());
        // The rest of the machine and the local network, refused, on a port listed or not.
        for refused in ["http://192.168.1.20:8770/", "http://10.0.0.1:8770/", "http://0.0.0.0:8770/", "http://printer:8770/", "http://my.localhost:8770/", "https://example.com/"] {
            assert!(p.check(&u(refused), false).is_err(), "{refused}");
        }
        // The address a literal connects to: the loopback, nothing else (a proxy on the local network).
        let lit = u("http://127.0.0.1:8770/");
        assert!(p.check_connected(&lit, IpAddr::from([127, 0, 0, 1])).is_ok());
        assert!(p.check_connected(&lit, IpAddr::from([192, 168, 1, 20])).is_err());
        assert!(p.check_connected(&lit, IpAddr::from([93, 184, 216, 34])).is_err());
        // `localhost` resolving to the loopback: allowed on a port listed only (the other port is refused by `check`).
        super::super::test_hooks::set("localhost", vec![IpAddr::from([127, 0, 0, 1]), "::1".parse().unwrap()], None);
        let local = u("http://localhost:8770/");
        assert!(p.check_resolved(&local).is_ok());
        assert!(p.check_connected(&local, "::1".parse().unwrap()).is_ok());
        assert!(p.check_connected(&local, IpAddr::from([192, 168, 1, 20])).is_err(), "rebound at connect time");
        assert!(p.check(&u("http://localhost:8773/"), false).is_err());
        // A name of the loopback grant that resolves elsewhere: refused, even on a port listed.
        super::super::test_hooks::set("localhost", vec![IpAddr::from([192, 168, 1, 20])], None);
        let e = p.check_resolved(&local).unwrap_err();
        assert!(e.contains("192.168.1.20") && e.contains("--net-local"), "{e}");
        super::super::test_hooks::set("localhost", vec![IpAddr::from([127, 0, 0, 1]), IpAddr::from([93, 184, 216, 34])], None);
        assert!(p.check_resolved(&local).is_err(), "one address that is not the loopback is enough to refuse");
        super::super::test_hooks::set("localhost", vec![IpAddr::from([127, 0, 0, 1])], None);
        // With other origins granted: both hold, and the loopback grant opens nothing else of the machine.
        let both = policy("capability net https://api.test loopbackPorts=8770");
        assert!(both.check(&u("https://api.test/"), false).is_ok());
        assert!(both.check(&u("http://127.0.0.1:8770/"), false).is_ok());
        assert!(both.check(&u("http://127.0.0.1:8000/"), false).is_err());
        // Without the grant (or with an override that does not list the port), the loopback stays refused.
        assert!(policy("capability net *").check(&u("http://127.0.0.1:8770/"), false).is_err());
        let mut narrowed = Capabilities::parse("capability net loopbackPorts=8770,8771").unwrap();
        narrowed.restrict(&Capabilities::parse("capability net loopbackPorts=8771").unwrap());
        let n = Policy::of(&narrowed).unwrap();
        assert!(n.check(&u("http://127.0.0.1:8770/"), false).is_err());
        assert!(n.check(&u("http://127.0.0.1:8771/"), false).is_ok());
    }

    #[test]
    fn request_headers_and_methods_are_checked_and_the_forbidden_ones_dropped() {
        let h = |pairs: &[(&str, &str)]| request_headers(&pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>());
        assert_eq!(
            h(&[("Accept", "*/*"), ("Host", "evil"), ("Cookie", "a=b"), ("Content-Length", "1"), ("Connection", "close"), ("Sec-Fetch-Mode", "x"), ("Proxy-Authorization", "x"), ("X-HTTP-Method-Override", "TRACE"), ("X-Token", " t ")]).unwrap(),
            vec![("Accept".to_string(), "*/*".to_string()), ("X-Token".to_string(), "t".to_string())]
        );
        assert!(h(&[("X-A", "1\r\nHost: evil")]).is_err());
        assert!(h(&[("X-A", "1\n")]).is_err());
        assert!(h(&[("X-A", "a\0b")]).is_err());
        assert!(h(&[("X-A\r\nHost", "evil")]).is_err());
        assert!(h(&[("", "x")]).is_err());
        assert_eq!(method("post").unwrap(), "POST");
        assert_eq!(method("PROPFIND").unwrap(), "PROPFIND");
        assert!(method("GET /evil HTTP/1.1\r\n").is_err());
        assert!(method("TRACE").is_err() && method("connect").is_err());
    }

    #[test]
    fn response_headers_are_read_from_the_raw_block_without_cookies() {
        let raw = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nSet-Cookie: s=1\r\nX-Folded: a\r\n  b\r\nbad line\r\n: empty\r\nX-Ctl: a\u{1}b\r\n\r\n";
        assert_eq!(
            parse_response_headers(raw),
            vec![("content-type".into(), "text/plain".into()), ("x-folded".into(), "a b".into()), ("x-ctl".into(), "ab".into())]
        );
    }
}

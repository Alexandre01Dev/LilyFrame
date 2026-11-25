//! The bridge's own reading of a network address, strict on purpose: what is checked against the host's policy and
//! what is connected to come from this one parse (the transport is given a host, a port and a path, never a URL to read
//! again). Refused rather than repaired: credentials (`user@`), raw backslashes, `%` or non-ASCII in the host, control
//! characters, spaces or non-ASCII in the path. Hosts are lower case, a trailing dot dropped; a host that ends in a
//! number is read as IPv4 the way WHATWG's URL parser reads it (`2130706433`, `0177.1`, `0x7f.0.0.1` are 127.0.0.1), so
//! no spelling of an address escapes the local-network check.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    Domain(String),
    V4(Ipv4Addr),
    V6(Ipv6Addr),
}

impl Host {
    /// As written in an origin or a URL (IPv6 in brackets).
    pub fn text(&self) -> String {
        match self {
            Host::Domain(d) => d.clone(),
            Host::V4(a) => a.to_string(),
            Host::V6(a) => format!("[{a}]"),
        }
    }

    /// As given to the system to connect to (IPv6 without brackets).
    pub fn connect_text(&self) -> String {
        match self {
            Host::V6(a) => a.to_string(),
            h => h.text(),
        }
    }

    pub fn ip(&self) -> Option<IpAddr> {
        match self {
            Host::V4(a) => Some(IpAddr::V4(*a)),
            Host::V6(a) => Some(IpAddr::V6(*a)),
            Host::Domain(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    /// http, https, ws or wss.
    pub scheme: String,
    pub host: Host,
    pub port: u16,
    /// The path and query, starting with `/` (no fragment).
    pub path: String,
}

pub fn default_port(scheme: &str) -> u16 {
    if scheme == "https" || scheme == "wss" { 443 } else { 80 }
}

impl Url {
    pub fn parse(text: &str) -> Result<Url, String> {
        let text = text.trim_matches(|c: char| c <= ' ');
        let Some((scheme, rest)) = text.split_once("://") else { return Err("not an absolute http(s) or ws(s) URL".into()) };
        let scheme = scheme.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https" | "ws" | "wss") {
            return Err(format!("the scheme '{scheme}:' is not a network one (http, https, ws, wss)"));
        }
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        if authority.contains('@') {
            return Err("a URL with credentials (user@host) is refused".into());
        }
        if authority.contains('\\') || tail.contains('\\') {
            return Err("a URL with a backslash is refused".into());
        }
        let (host_text, port_text) = split_host_port(authority)?;
        let host = parse_host(host_text)?;
        let port = match port_text {
            None | Some("") => default_port(&scheme),
            Some(p) if p.bytes().all(|b| b.is_ascii_digit()) && p.len() <= 5 => {
                p.parse::<u32>().ok().filter(|&n| n <= 65535).ok_or("the port is out of range")? as u16
            }
            Some(_) => return Err("the port is not a number".into()),
        };
        let path = tail.split('#').next().unwrap_or("");
        let path = if path.is_empty() || path.starts_with('?') { format!("/{path}") } else { path.to_string() };
        check_path(&path)?;
        Ok(Url { scheme, host, port, path })
    }

    /// The origin, as patterns and messages name it (`https://host`, the port when it is not the scheme's own).
    pub fn origin(&self) -> String {
        if self.port == default_port(&self.scheme) {
            format!("{}://{}", self.scheme, self.host.text())
        } else {
            format!("{}://{}:{}", self.scheme, self.host.text(), self.port)
        }
    }

    pub fn href(&self) -> String {
        format!("{}{}", self.origin(), self.path)
    }

    pub fn secure(&self) -> bool {
        self.scheme == "https" || self.scheme == "wss"
    }

    /// A redirection's `Location` resolved against this URL (absolute, scheme-relative, absolute path, relative).
    pub fn join(&self, location: &str) -> Result<Url, String> {
        // A server's raw bytes: non-ASCII and spaces percent-encoded, controls refused.
        let mut loc = String::new();
        for c in location.trim_matches(|c: char| c == ' ' || c == '\t').chars() {
            match c {
                c if (c as u32) < 0x20 || c == '\u{7f}' => return Err("a redirection's Location has control characters".into()),
                ' ' => loc.push_str("%20"),
                c if !c.is_ascii() => {
                    let mut buf = [0u8; 4];
                    for b in c.encode_utf8(&mut buf).bytes() {
                        loc.push_str(&format!("%{b:02X}"));
                    }
                }
                c => loc.push(c),
            }
        }
        let loc = loc.split('#').next().unwrap_or("").to_string();
        if let Some(colon) = loc.find(':')
            && loc[..colon].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.')
            && loc[..colon].bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        {
            return Url::parse(&loc);
        }
        if let Some(rest) = loc.strip_prefix("//") {
            return Url::parse(&format!("{}://{rest}", self.scheme));
        }
        let base = format!("{}://{}:{}", self.scheme, self.host.text(), self.port);
        let path = if loc.starts_with('/') {
            loc
        } else if loc.starts_with('?') {
            format!("{}{loc}", self.path.split('?').next().unwrap_or("/"))
        } else if loc.is_empty() {
            self.path.clone()
        } else {
            let dir = self.path.split('?').next().unwrap_or("/");
            format!("{}{loc}", &dir[..dir.rfind('/').map_or(0, |i| i + 1)])
        };
        Url::parse(&format!("{base}{}", remove_dot_segments(&path)))
    }
}

fn split_host_port(authority: &str) -> Result<(&str, Option<&str>), String> {
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']').ok_or("an unclosed IPv6 address")?;
        let after = &rest[end + 1..];
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p),
            None if after.is_empty() => None,
            None => return Err("text after an IPv6 address".into()),
        };
        return Ok((&authority[..end + 2], port));
    }
    Ok(match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    })
}

fn parse_host(text: &str) -> Result<Host, String> {
    if text.is_empty() {
        return Err("the URL has no host".into());
    }
    if let Some(inner) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        return inner.parse::<Ipv6Addr>().map(Host::V6).map_err(|_| "a malformed IPv6 address".into());
    }
    if !text.is_ascii() {
        return Err("a host that is not ASCII (an international name must come in its punycode form)".into());
    }
    if text.bytes().any(|b| b <= b' ' || b"#%/:<>?@[\\]^|\x7f".contains(&b)) {
        return Err("the host has a forbidden character".into());
    }
    let lower = text.to_ascii_lowercase();
    let host = lower.strip_suffix('.').unwrap_or(&lower);
    if host.is_empty() || host.contains("..") || host.starts_with('.') || host.ends_with('.') {
        return Err("the host has an empty label".into());
    }
    // WHATWG: a host whose last label is a number is an IPv4 address (or a failure).
    let last = host.rsplit('.').next().unwrap_or("");
    let numeric = !last.is_empty()
        && (last.bytes().all(|b| b.is_ascii_digit())
            || ((last.starts_with("0x") || last.starts_with("0X")) && last[2..].bytes().all(|b| b.is_ascii_hexdigit())));
    if numeric {
        return parse_ipv4(host).map(Host::V4).ok_or_else(|| "a malformed IPv4 address".into());
    }
    if host.len() > 253 || host.split('.').any(|l| l.len() > 63) {
        return Err("the host name is too long".into());
    }
    Ok(Host::Domain(host.to_string()))
}

/// WHATWG's IPv4 parser: one to four parts, each decimal, octal (a leading 0) or hexadecimal (0x).
pub fn parse_ipv4(host: &str) -> Option<Ipv4Addr> {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut numbers = Vec::with_capacity(4);
    for p in &parts {
        if p.is_empty() {
            return None;
        }
        let (digits, radix) = if let Some(h) = p.strip_prefix("0x").or_else(|| p.strip_prefix("0X")) {
            (h, 16)
        } else if p.len() > 1 && p.starts_with('0') {
            (&p[1..], 8)
        } else {
            (*p, 10)
        };
        let n = if digits.is_empty() { 0 } else { u64::from_str_radix(digits, radix).ok()? };
        if n > u32::MAX as u64 {
            return None;
        }
        numbers.push(n);
    }
    let last = numbers.pop()?;
    if numbers.iter().any(|&n| n > 255) || last >= 256u64.pow(5 - parts.len() as u32) {
        return None;
    }
    let mut value = last;
    for (i, n) in numbers.iter().enumerate() {
        value += n << (8 * (3 - i));
    }
    Some(Ipv4Addr::from(value as u32))
}

fn check_path(path: &str) -> Result<(), String> {
    if path.bytes().any(|b| b <= b' ' || b >= 0x7f) {
        return Err("the URL's path has spaces, control or non-ASCII characters (they must be percent-encoded)".into());
    }
    Ok(())
}

fn remove_dot_segments(path: &str) -> String {
    let (p, query) = match path.find('?') {
        Some(i) => (&path[..i], &path[i..]),
        None => (path, ""),
    };
    let mut out: Vec<&str> = Vec::new();
    let segments: Vec<&str> = p.split('/').collect();
    for (i, s) in segments.iter().enumerate() {
        let last = i + 1 == segments.len();
        match *s {
            "." => {
                if last {
                    out.push("");
                }
            }
            ".." => {
                if out.len() > 1 {
                    out.pop();
                }
                if last {
                    out.push("");
                }
            }
            s => out.push(s),
        }
    }
    let mut joined = out.join("/");
    if !joined.starts_with('/') {
        joined.insert(0, '/');
    }
    joined + query
}

/// Whether an address is of the user's machine or local network (or not routable on the internet): loopback, private,
/// link-local, carrier-grade NAT, unspecified, multicast, reserved; IPv6's own and IPv4's inside IPv6.
pub fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [b0, b1, b2, _] = a.octets();
            b0 == 0
                || b0 == 10
                || b0 == 127
                || (b0 == 100 && (64..128).contains(&b1))
                || (b0 == 169 && b1 == 254)
                || (b0 == 172 && (16..32).contains(&b1))
                || (b0 == 192 && b1 == 168)
                || (b0 == 192 && b1 == 0 && b2 == 0)
                || (b0 == 198 && (b1 == 18 || b1 == 19))
                || b0 >= 224
        }
        IpAddr::V6(a) => {
            let s = a.segments();
            if let Some(v4) = a.to_ipv4_mapped() {
                return is_local_ip(IpAddr::V4(v4));
            }
            let v4 = |hi: u16, lo: u16| Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
            // ::a.b.c.d (IPv4-compatible) and 64:ff9b::/96 (NAT64) carry an IPv4 address; so does ::ffff:0:a.b.c.d
            // (IPv4-translated).
            if s[..6] == [0, 0, 0, 0, 0, 0] || s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] || s[..6] == [0, 0, 0, 0, 0xffff, 0] {
                return s[..6] == [0, 0, 0, 0, 0, 0] || is_local_ip(IpAddr::V4(v4(s[6], s[7])));
            }
            // 6to4 (2002::/16) carries one in its second and third groups; Teredo (2001::/32) its client's, inverted.
            if s[0] == 0x2002 {
                return is_local_ip(IpAddr::V4(v4(s[1], s[2])));
            }
            if s[0] == 0x2001 && s[1] == 0 {
                return is_local_ip(IpAddr::V4(v4(!s[6], !s[7])));
            }
            // Unique local, link-local, site-local (deprecated), multicast, NAT64 for local use (64:ff9b:1::/48), discard
            // (100::/64).
            (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] & 0xffc0) == 0xfec0
                || (s[0] & 0xff00) == 0xff00
                || (s[0] == 0x64 && s[1] == 0xff9b && s[2] == 1)
                || (s[0] == 0x100 && s[1..4] == [0, 0, 0])
        }
    }
}

/// Whether a name is one of the local machine or network by its form: `localhost` and its subdomains, mDNS and private
/// suffixes, a single label (resolved by the local network: a printer, a NAS).
pub fn is_local_name(name: &str) -> bool {
    name == "localhost"
        || !name.contains('.')
        || [".localhost", ".local", ".internal", ".home.arpa", ".lan", ".intranet", ".corp"].iter().any(|s| name.ends_with(s))
}

impl Url {
    /// Local by its address or by its name's form (before any resolution).
    pub fn is_local(&self) -> bool {
        match &self.host {
            Host::Domain(d) => is_local_name(d),
            h => h.ip().is_some_and(is_local_ip),
        }
    }
}

/// Fetch's bad ports: services a request must never reach (mail, shells, file shares…), whatever the policy.
pub fn bad_port(port: u16) -> bool {
    const BAD: &[u16] = &[
        0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102, 103, 104, 109, 110,
        111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465, 512, 513, 514, 515, 526, 530, 531, 532, 540,
        548, 554, 556, 563, 587, 601, 636, 989, 990, 993, 995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566,
        6665, 6666, 6667, 6668, 6669, 6679, 6697, 10080,
    ];
    BAD.contains(&port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_read_strictly_and_every_spelling_of_an_address_is_one() {
        let u = Url::parse("HTTPS://Example.COM./a/b?x=1#frag").unwrap();
        assert_eq!((u.scheme.as_str(), u.host.text(), u.port, u.path.as_str()), ("https", "example.com".into(), 443, "/a/b?x=1"));
        assert_eq!(u.origin(), "https://example.com");
        for (text, ip) in [
            ("http://2130706433/", "127.0.0.1"),
            ("http://0177.0.0.1/", "127.0.0.1"),
            ("http://0x7f.1/", "127.0.0.1"),
            ("http://127.1/", "127.0.0.1"),
            ("http://0/", "0.0.0.0"),
            ("http://0x0a.0.0.1/", "10.0.0.1"),
            ("http://192.168.0.1./", "192.168.0.1"),
        ] {
            let u = Url::parse(text).unwrap();
            assert_eq!(u.host, Host::V4(ip.parse().unwrap()), "{text}");
            assert!(u.is_local(), "{text}");
        }
        assert!(Url::parse("http://[::1]:8080/").unwrap().is_local());
        assert!(Url::parse("http://[::ffff:127.0.0.1]/").unwrap().is_local());
        assert!(Url::parse("http://[fe80::1]/").unwrap().is_local());
        assert!(!Url::parse("http://[2001:db8::1]/").unwrap().is_local());
        assert!(!Url::parse("http://8.8.8.8/").unwrap().is_local());
        for local in ["http://localhost/", "http://LOCALHOST./", "http://a.localhost/", "http://printer/", "http://nas.local/"] {
            assert!(Url::parse(local).unwrap().is_local(), "{local}");
        }
        for bad in [
            "http://allowed.test@evil.test/",
            "http://user:pw@allowed.test/",
            "http://allowed.test\\@evil.test/",
            "http://ex%61mple.com/",
            "http://exаmple.com/",
            "http://a b.com/",
            "http://256.256.256.256/",
            "http://1.2.3.4.5/",
            "http://0x100000000/",
            "http://example.com/a b",
            "http://example.com/\r\nHost: evil",
            "http://example.com:99999/",
            "http://example.com:8o/",
            "file:///C:/Windows/win.ini",
            "data:text/plain,x",
            "javascript:alert(1)",
            "http:///path",
            "http://[::1/",
        ] {
            assert!(Url::parse(bad).is_err(), "{bad}");
        }
        assert!(bad_port(25) && bad_port(6000) && !bad_port(8080) && !bad_port(443));
    }

    #[test]
    fn redirections_resolve_against_the_url_they_come_from() {
        let base = Url::parse("https://a.test/dir/page?q").unwrap();
        assert_eq!(base.join("/x").unwrap().href(), "https://a.test/x");
        assert_eq!(base.join("y/z").unwrap().href(), "https://a.test/dir/y/z");
        assert_eq!(base.join("../up").unwrap().href(), "https://a.test/up");
        assert_eq!(base.join("?r").unwrap().href(), "https://a.test/dir/page?r");
        assert_eq!(base.join("//b.test/p").unwrap().href(), "https://b.test/p");
        assert_eq!(base.join("http://c.test:8080/").unwrap().href(), "http://c.test:8080/");
        assert_eq!(base.join("/caf\u{e9} x").unwrap().path, "/caf%C3%A9%20x");
        assert!(base.join("file:///etc/passwd").is_err());
        assert!(base.join("/a\r\nb").is_err());
    }
}

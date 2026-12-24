//! An address of the web as `new URL(address)` writes it (WHATWG URL, §4.4), without its fragment: the one name a picture
//! has, whoever asks for it. A page's markup names it as it was written, its script as the bridge's URL parser made it, and
//! the two are one request only when they are one name.

use std::borrow::Cow;

/// What an address in its own form has after its host: what is escaped nowhere, and starts no `.` nor `..`.
fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'~' | b'/' | b'?' | b'&' | b'=' | b'+' | b',' | b';' | b':' | b'@' | b'!' | b'$' | b'*' | b'(' | b')' | b'.')
}

/// `address` in its own form. As it is when it is no address of the web, or its host is not of letters, digits, `-`, `_` and
/// `.` (one to be written in Punycode, an IPv6 one, a user's name before it): asked for by the name it was given.
pub(crate) fn own_form(address: &str) -> Cow<'_, str> {
    if in_own_form(address) {
        return address.into();
    }
    written(address).map_or(address.into(), Cow::Owned)
}

/// Whether `address` is surely so already: nearly all are, and nothing is written for them.
fn in_own_form(address: &str) -> bool {
    let Some(rest) = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")) else { return false };
    let Some(slash) = rest.find('/') else { return false };
    let (host, path) = rest.split_at(slash);
    host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.')) && path.bytes().all(plain) && !path.contains("/.")
}

fn written(address: &str) -> Option<String> {
    let given: String = address.trim_matches(|c: char| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let (scheme, rest) = given.split_once(':')?;
    let scheme = scheme.to_ascii_lowercase();
    let own_port = match scheme.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return None,
    };
    let slash = |c: char| matches!(c, '/' | '\\');
    let authority = rest.strip_prefix(slash)?.strip_prefix(slash)?.trim_start_matches(slash);
    let (authority, rest) = authority.split_at(authority.find(['/', '\\', '?', '#']).unwrap_or(authority.len()));
    let (host, port) = authority.split_once(':').map_or((authority, None), |(h, p)| (h, Some(p)));
    if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')) {
        return None;
    }
    let port = match port {
        None | Some("") => None,
        Some(p) if p.bytes().all(|b| b.is_ascii_digit()) => Some(p.parse::<u16>().ok()?).filter(|&p| p != own_port),
        Some(_) => return None,
    };
    let rest = rest.split('#').next().unwrap_or("");
    let (path, query) = rest.split_once('?').map_or((rest, None), |(p, q)| (p, Some(q)));
    let mut out = format!("{scheme}://{}", host.to_ascii_lowercase());
    if let Some(port) = port {
        out.push_str(&format!(":{port}"));
    }
    let mut segments: Vec<&str> = Vec::new();
    let mut parts = path.strip_prefix(slash).unwrap_or(path).split(slash).peekable();
    while let Some(part) = parts.next() {
        let last = parts.peek().is_none();
        let dots = match part.len() {
            1..=6 => part.to_ascii_lowercase().replace("%2e", "."),
            _ => String::new(),
        };
        match dots.as_str() {
            ".." => {
                segments.pop();
            }
            "." => {}
            _ => {
                segments.push(part);
                continue;
            }
        }
        // (One that ends the path leaves its slash: `/a/..` is `/`.)
        if last {
            segments.push("");
        }
    }
    for segment in segments {
        out.push('/');
        escaped(&mut out, segment, b"\"#<>?^`{|}");
    }
    if let Some(query) = query {
        out.push('?');
        escaped(&mut out, query, b"\"#<>'");
    }
    Some(out)
}

/// `text` with its spaces, what is not ASCII, and `also` written `%XX`.
fn escaped(out: &mut String, text: &str, also: &[u8]) {
    for &b in text.as_bytes() {
        if b <= b' ' || b >= 0x7F || also.contains(&b) {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(b as char);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chromium 152: `u = new URL(address), u.hash = "", u.href`.
    const CHROMIUM: &[(&str, &str)] = &[
        ("https://cdn.test/a.png", "https://cdn.test/a.png"),
        ("https://cdn.test/a b.png", "https://cdn.test/a%20b.png"),
        (" https://cdn.test/a.png ", "https://cdn.test/a.png"),
        ("HTTPS://CDN.Test/A.png", "https://cdn.test/A.png"),
        ("https://cdn.test", "https://cdn.test/"),
        ("https://cdn.test?q", "https://cdn.test/?q"),
        ("https://cdn.test:443/a.png", "https://cdn.test/a.png"),
        ("http://cdn.test:80/a.png", "http://cdn.test/a.png"),
        ("https://cdn.test:80/a.png", "https://cdn.test:80/a.png"),
        ("https://cdn.test:/a.png", "https://cdn.test/a.png"),
        ("https://cdn.test:0443/a.png", "https://cdn.test/a.png"),
        ("https://cdn.test/x/../a.png", "https://cdn.test/a.png"),
        ("https://cdn.test/x/./a.png", "https://cdn.test/x/a.png"),
        ("https://cdn.test/../../a.png", "https://cdn.test/a.png"),
        ("https://cdn.test/x/..", "https://cdn.test/"),
        ("https://cdn.test/x/.", "https://cdn.test/x/"),
        ("https://cdn.test/x/%2E%2e/a.png", "https://cdn.test/a.png"),
        ("https://cdn.test/x/.%2e/a.png", "https://cdn.test/a.png"),
        ("https://cdn.test/x/%2e/a.png", "https://cdn.test/x/a.png"),
        ("https://cdn.test/x/...png", "https://cdn.test/x/...png"),
        ("https://cdn.test/x//../a.png", "https://cdn.test/x/a.png"),
        ("https://cdn.test/a.png#there", "https://cdn.test/a.png"),
        ("https://cdn.test/a.png?x#there?y", "https://cdn.test/a.png?x"),
        ("https://cdn.test/a.png?a b\"c\"<d>'e'", "https://cdn.test/a.png?a%20b%22c%22%3Cd%3E%27e%27"),
        ("https://cdn.test/a\"b\"<c>'d'.png", "https://cdn.test/a%22b%22%3Cc%3E'd'.png"),
        ("https://cdn.test/a{b}|c^d`e.png", "https://cdn.test/a%7Bb%7D%7Cc%5Ed%60e.png"),
        ("https://cdn.test/a.png?{b}|c^d`e\\f", "https://cdn.test/a.png?{b}|c^d`e\\f"),
        ("https://cdn.test\\a\\b.png", "https://cdn.test/a/b.png"),
        ("https:\\\\cdn.test\\a.png", "https://cdn.test/a.png"),
        ("https://cdn.test/é/a.png?é=ü", "https://cdn.test/%C3%A9/a.png?%C3%A9=%C3%BC"),
        ("https://cdn.test/a%20b%zz%.png", "https://cdn.test/a%20b%zz%.png"),
        ("https://cdn.test/a.png?x=../y/./z", "https://cdn.test/a.png?x=../y/./z"),
        ("https://cdn.test/😀.png", "https://cdn.test/%F0%9F%98%80.png"),
        ("https://127.0.0.1:8080/x/../a.png", "https://127.0.0.1:8080/a.png"),
        ("https://cdn.test/a.png?", "https://cdn.test/a.png?"),
        ("https://cdn.test/a.png?#", "https://cdn.test/a.png?"),
        ("https://cdn.test/a.png#", "https://cdn.test/a.png"),
        ("https://cdn.test/a\tb.png", "https://cdn.test/ab.png"),
        ("https://cdn\n.test/a.png", "https://cdn.test/a.png"),
        ("\thttps://cdn.test/a.png\n", "https://cdn.test/a.png"),
        ("ht\ntps://cdn.test/a.png", "https://cdn.test/a.png"),
    ];

    #[test]
    fn an_address_is_written_as_chromium_writes_it() {
        for (address, form) in CHROMIUM {
            assert_eq!(own_form(address), *form, "{address:?}");
            assert_eq!(own_form(form), *form, "written again");
        }
    }

    /// What is left to the name it was given, and what costs nothing: an address so written already.
    #[test]
    fn an_address_it_does_not_know_is_left_alone() {
        for address in ["", "a.png", "https:/cdn.test/a b.png", "https://", "https:// /a", "app-x://host/a b.png", "https://é.test/a b.png", "https://[::1]/a b.png", "https://a:b@cdn.test/a b.png", "https://cdn.test:99999/a b.png", "https://cdn.test:x/a b.png"] {
            assert!(matches!(own_form(address), Cow::Borrowed(same) if same == address), "{address:?}");
        }
        let already = "https://cdn.test/w_300,q_80/a.png?x=1&y=(2)";
        assert!(in_own_form(already) && matches!(own_form(already), Cow::Borrowed(_)));
    }
}

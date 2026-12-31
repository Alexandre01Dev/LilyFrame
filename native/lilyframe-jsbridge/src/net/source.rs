//! Which addresses a word of a Content-Security-Policy's list stands for (CSP3, "Does url match source list"), as Chromium reads
//! it: unbound-electron's lib/electron/csp.cjs has the same rules, and all are held to one table of what it does
//! (test/fixtures/csp/chromium.json). For the bridge (csp.rs), and for lilyframe-embed, which asks the web for its pages.

use super::url::{default_port, Url};

/// One source of a list, each part '' when not said.
struct Source<'a> {
    scheme: String,
    /// Every host that ends so (`*`, `*.a.test`).
    any: bool,
    host: String,
    /// `*`: every one.
    port: String,
    path: &'a str,
    /// A scheme alone (`https:`).
    whole: bool,
}

/// None for what is no address: a keyword, a nonce, what cannot be read.
fn source_of(word: &str) -> Option<Source<'_>> {
    let named = |s: &str| s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
    if let Some(scheme) = word.strip_suffix(':').filter(|s| named(s)) {
        return Some(Source { scheme: scheme.to_ascii_lowercase(), any: false, host: String::new(), port: String::new(), path: "", whole: true });
    }
    let (scheme, rest) = word.split_once("://").filter(|(s, _)| named(s)).unwrap_or(("", word));
    let (at, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port) = at.split_once(':').map_or((at, None), |(host, port)| (host, Some(port)));
    let labels = host.strip_prefix("*.").unwrap_or(host);
    let whole_label = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if host != "*" && !labels.strip_suffix('.').unwrap_or(labels).split('.').all(whole_label) {
        return None;
    }
    let port = match port {
        None => String::new(),
        Some("*") => "*".into(),
        Some(p) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => Some(p.trim_start_matches('0')).filter(|p| !p.is_empty()).unwrap_or("0").into(),
        Some(_) => return None,
    };
    let any = host.starts_with('*');
    Some(Source { scheme: scheme.to_ascii_lowercase(), any, host: host.strip_prefix('*').unwrap_or(host).to_ascii_lowercase(), port, path, whole: false })
}

/// A path without its percent signs; as it is written when they do not read.
fn decoded(path: &str) -> String {
    let (bytes, mut out, mut at) = (path.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        if bytes[at] != b'%' {
            out.push(bytes[at]);
            at += 1;
            continue;
        }
        let digit = |i: usize| bytes.get(i).and_then(|b| (*b as char).to_digit(16));
        let (Some(high), Some(low)) = (digit(at + 1), digit(at + 2)) else { return path.to_owned() };
        out.push((high * 16 + low) as u8);
        at += 3;
    }
    String::from_utf8(out).unwrap_or_else(|_| path.to_owned())
}

/// A path without its query.
fn path_of(path: &str) -> &str {
    path.find(['?', '#']).map_or(path, |at| &path[..at])
}

impl Source<'_> {
    /// Whether it stands for `url`, asked for by the document at `own`. `sent`: sent on there, where a path does not count
    /// (it would tell the page where to). `strict`: as Chromium's own process reads it, not its page's (`lets`).
    fn stands(&self, url: &Url, own: Option<&Url>, sent: bool, strict: bool) -> bool {
        let scheme = if self.scheme.is_empty() { own.map_or("", |o| o.scheme.as_str()) } else { &self.scheme };
        let safer = matches!((scheme, url.scheme.as_str()), ("http", "https") | ("ws", "wss"));
        if scheme != url.scheme && !safer {
            return false;
        }
        if self.whole {
            return true;
        }
        let usual = url.port == default_port(&url.scheme);
        let ports = match self.port.as_str() {
            "*" => true,
            "" if usual => true,
            port if port == url.port.to_string() && !usual => !safer,
            port if url.port == 443
                && (port == "80" || (port.is_empty() && matches!(scheme, "http" | "ws")) || (port == "443" && scheme == "http" && !strict)) =>
            {
                safer
            }
            "" => false,
            port => port == url.port.to_string() && !(strict && safer),
        };
        let host = url.host.text();
        ports && (if self.any { host.ends_with(&self.host) } else { host == self.host }) && (sent || self.leads_to(&url.path))
    }

    fn leads_to(&self, asked: &str) -> bool {
        let path = decoded(path_of(self.path));
        let asked = decoded(path_of(asked));
        path.is_empty() || path == "/" || if path.ends_with('/') { asked.starts_with(&path) } else { asked == path }
    }
}

/// Whether `url` is the document's own origin's, or a safer way to it.
fn is_own(url: &Url, own: Option<&Url>, strict: bool) -> bool {
    let Some(own) = own.filter(|own| own.host == url.host) else { return false };
    let usual = |u: &Url| u.port == default_port(&u.scheme);
    if strict {
        let port = if usual(own) { String::new() } else { own.port.to_string() };
        let source = Source { scheme: own.scheme.clone(), any: false, host: own.host.text(), port, path: "", whole: false };
        return source.stands(url, Some(own), true, true);
    }
    if own.scheme == url.scheme {
        return own.port == url.port;
    }
    (own.port == url.port || (usual(own) && usual(url))) && (matches!(url.scheme.as_str(), "https" | "wss") || own.scheme == "http")
}

/// Whether one word of a list lets the document at `own` ask for `url`. `strict`: what Chromium's own process judges and not the
/// page's (where an iframe and a form go), whose matcher lets two things less through: a source of http on 443 does not stand for
/// https, nor 'self' for https on http's own port.
pub fn lets(word: &str, url: &Url, own: Option<&Url>, sent: bool, strict: bool) -> bool {
    match word {
        "*" => true,
        w if w.eq_ignore_ascii_case("'self'") => is_own(url, own, strict),
        w => source_of(w).is_some_and(|source| source.stands(url, own, sent, strict)),
    }
}

//! What a page's Content-Security-Policy lets its scripts ask for over the bridge's own network (`connect-src`: fetch,
//! XMLHttpRequest, WebSocket), as the host says it with the page (`__lily_load`): what the app's main process asks for is judged
//! there, by the same rules (unbound-electron's lib/electron/csp.cjs), held to the same table of what Chromium does
//! (test/fixtures/csp/chromium.json). Natively, at each redirection: who gets round a policy is a script that runs already.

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
    /// (it would tell the page where to).
    fn stands(&self, url: &Url, own: Option<&Url>, sent: bool) -> bool {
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
            port if url.port == 443 && (port == "80" || (matches!(port, "" | "443") && scheme == "http") || (port.is_empty() && scheme == "ws")) => safer,
            "" => false,
            port => port == url.port.to_string(),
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
fn is_own(url: &Url, own: Option<&Url>) -> bool {
    let Some(own) = own.filter(|own| own.host == url.host) else { return false };
    let usual = |u: &Url| u.port == default_port(&u.scheme);
    if own.scheme == url.scheme {
        return own.port == url.port;
    }
    (own.port == url.port || (usual(own) && usual(url))) && (matches!(url.scheme.as_str(), "https" | "wss") || own.scheme == "http")
}

/// The lists that judge a page's connections, one for each of its policies that has one.
#[derive(Clone, Debug, Default)]
pub struct Connects {
    own: Option<Url>,
    /// Each by its directive's name, `connect-src` or the `default-src` that stands for it.
    lists: Vec<(&'static str, Vec<String>)>,
}

impl Connects {
    /// From the policies' text (a header's value, several joined by commas) and the address of the document they came with.
    pub fn of(said: &str, own: &str) -> Connects {
        let mut lists = Vec::new();
        for policy in said.split(',') {
            let find = |name: &'static str| {
                policy.split(';').filter(|part| part.chars().all(|c| matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' '..='~'))).find_map(|part| {
                    let mut words = part.split_ascii_whitespace();
                    words.next().is_some_and(|n| n.eq_ignore_ascii_case(name)).then(|| (name, words.map(str::to_owned).collect::<Vec<_>>()))
                })
            };
            lists.extend(find("connect-src").or_else(|| find("default-src")));
        }
        Connects { own: Url::parse(own).ok(), lists }
    }

    /// Why the page may not connect to `url` (`sent`: sent on there), as Chromium 159's console says it; None when it may.
    pub fn refusal(&self, url: &Url, sent: bool) -> Option<String> {
        let own = self.own.as_ref();
        let lets = |word: &String| match word.as_str() {
            "*" => true,
            w if w.eq_ignore_ascii_case("'self'") => is_own(url, own),
            w => source_of(w).is_some_and(|source| source.stands(url, own, sent)),
        };
        let (name, words) = self.lists.iter().find(|(_, words)| !words.iter().any(lets))?;
        let said: String = words.iter().map(|w| format!(" {w}")).collect();
        let instead = if *name == "connect-src" { "" } else { " Note that 'connect-src' was not explicitly set, so 'default-src' is used as a fallback." };
        Some(format!("Connecting to '{}' violates the following Content Security Policy directive: \"{name}{said}\".{instead} The action has been blocked.", url.href()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;

    /// Each list on each address as Chromium 152 has it, by the table that holds the main process's reader too: its rows of
    /// `connect-src`, those of a page of another origin (`selves`) and of a header's reading (`read`).
    #[test]
    fn each_list_lets_through_what_it_does_in_chromium() {
        let table = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../unbound-electron/test/fixtures/csp/chromium.json")).unwrap();
        let table = Json::parse(&table).unwrap();
        let urls: Vec<&str> = table.get("urls").unwrap().array().iter().filter_map(|u| u.str()).collect();
        let (mut wrong, mut judged) = (Vec::new(), 0);
        let mut row = |header: &str, own: &str, bits: &str| {
            let connects = Connects::of(header, &format!("{own}/dir/page"));
            // (A host with a dot at its end is the same without it here, the one connected to (url.rs): not Chromium's reading.)
            for (url, bit) in urls.iter().zip(bits.chars()).filter(|(url, bit)| *bit != '-' && !url.contains(".test./")) {
                // (An address `a/to?b` is sent on from a to b.)
                let (first, then) = url.split_once("/to?").map_or((url.to_string(), None), |(first, then)| (format!("{first}/to"), Some(then)));
                let (Ok(first), then) = (Url::parse(&first), then.map(Url::parse)) else { continue };
                if matches!(then, Some(Err(_))) {
                    continue;
                }
                judged += 1;
                let lets = connects.refusal(&first, false).is_none() && then.is_none_or(|then| connects.refusal(&then.unwrap(), true).is_none());
                if lets != (bit == '1') {
                    wrong.push(format!("{own} {header} | {url}: Chromium {bit}"));
                }
            }
        };
        let each = |name: &str| match table.get(name) {
            Some(Json::Obj(rows)) => rows.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<Vec<_>>(),
            _ => panic!("no table {name}"),
        };
        for (list, bits) in each("connect-src") {
            row(&format!("connect-src {list}"), "http://page.test", bits.str().unwrap());
        }
        for (key, bits) in each("selves") {
            let (own, list) = key.split_once(' ').unwrap();
            row(&format!("connect-src {list}"), own, bits.str().unwrap());
        }
        let headers = each("headers");
        for (key, bits) in each("read") {
            let lines = &headers.iter().find(|(k, _)| *k == key).unwrap().1;
            let said: Vec<&str> = lines.array().iter().filter_map(|l| l.str()).collect();
            row(&said.join(", "), "http://page.test", bits.str().unwrap());
        }
        assert!(judged > 5000, "only {judged} judged");
        assert_eq!(wrong, Vec::<String>::new());
    }
}

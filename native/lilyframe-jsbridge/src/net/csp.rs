//! What a page's Content-Security-Policy lets it do that the bridge alone sees, as the host says it with the page
//! (`__lily_load`). What its scripts ask for over the bridge's own network (`connect-src`: fetch, XMLHttpRequest, WebSocket): what
//! the app's main process asks for is judged there, by the same rules (unbound-electron's lib/electron/csp.cjs), held to the same
//! table of what Chromium does (test/fixtures/csp/chromium.json). Natively, at each redirection: who gets round a policy is a
//! script that runs already. And the texts of its markup that are scripts (`Text`; test/fixtures/policy-text).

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

/// One policy: its directives by their names in small letters, the first of a name alone.
type Policy = Vec<(String, Vec<String>)>;

/// The first of `names` that `policy` has, with its words.
fn judge<'a>(policy: &'a Policy, names: &[&str]) -> Option<(&'a str, &'a [String])> {
    names.iter().find_map(|name| policy.iter().find(|(n, _)| n == name)).map(|(n, words)| (n.as_str(), words.as_slice()))
}

/// A text of a page's markup that is a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text<'a> {
    /// A script element's: its nonce ('' for none), and whether a script put it in the page.
    Script { nonce: &'a str, put_in: bool },
    /// An `on…` attribute's.
    Attribute,
    /// A `javascript:` address's.
    Address,
}

/// A page's policies, all of which must let it.
#[derive(Clone, Debug, Default)]
pub struct Policies {
    own: Option<Url>,
    each: Vec<Policy>,
}

impl Policies {
    /// From the policies' text (a header's value, several joined by commas) and the address of the document they came with.
    pub fn of(said: &str, own: &str) -> Policies {
        let read = |policy: &str| {
            let mut directives: Policy = Vec::new();
            for part in policy.split(';').filter(|part| part.chars().all(|c| matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' '..='~'))) {
                let mut words = part.split_ascii_whitespace();
                let Some(name) = words.next().map(str::to_ascii_lowercase) else { continue };
                if directives.iter().all(|(n, _)| *n != name) {
                    directives.push((name, words.map(str::to_owned).collect()));
                }
            }
            directives
        };
        Policies { own: Url::parse(own).ok(), each: said.split(',').map(read).filter(|p| !p.is_empty()).collect() }
    }

    /// Why the page may not connect to `url` (`sent`: sent on there), as Chromium 159's console says it; None when it may.
    pub fn refuses_to_connect(&self, url: &Url, sent: bool) -> Option<String> {
        let own = self.own.as_ref();
        let lets = |word: &String| match word.as_str() {
            "*" => true,
            w if w.eq_ignore_ascii_case("'self'") => is_own(url, own),
            w => source_of(w).is_some_and(|source| source.stands(url, own, sent)),
        };
        let (name, words) = self.each.iter().filter_map(|p| judge(p, &["connect-src", "default-src"])).find(|(_, words)| !words.iter().any(lets))?;
        let said: String = words.iter().map(|w| format!(" {w}")).collect();
        let instead = if name == "connect-src" { "" } else { " Note that 'connect-src' was not explicitly set, so 'default-src' is used as a fallback." };
        Some(format!("Connecting to '{}' violates the following Content Security Policy directive: \"{name}{said}\".{instead} The action has been blocked.", url.href()))
    }

    /// Why `text`, a script of the page's markup, is not run, as Chromium 159's console says it; None when it is.
    pub fn refuses_text(&self, what: Text, text: &str) -> Option<String> {
        // (A `javascript:` address is judged as a script element, but has no nonce and no hash of its own.)
        let names = match what {
            Text::Attribute => ["script-src-attr", "script-src", "default-src"],
            _ => ["script-src-elem", "script-src", "default-src"],
        };
        let (name, words) = self.each.iter().filter_map(|p| judge(p, &names)).find(|(_, words)| !lets_text(words, what, text))?;
        let list: String = words.iter().map(|w| format!(" {w}")).collect();
        let (doing, hash, hashes) = match what {
            Text::Script { .. } => ("Executing inline script", hash_of(crate::crypto::Hash::Sha256, text).unwrap_or_default(), false),
            Text::Attribute => ("Executing inline event handler", "...".to_owned(), true),
            Text::Address => ("Running the JavaScript URL", "...".to_owned(), true),
        };
        let hashes = if hashes { " Note that hashes do not apply to event handlers, style attributes and javascript: navigations unless the 'unsafe-hashes' keyword is present." } else { "" };
        let instead = if name == "default-src" { " Note also that 'script-src' was not explicitly set, so 'default-src' is used as a fallback." } else { "" };
        Some(format!(
            "{doing} violates the following Content Security Policy directive '{name}{list}'. Either the 'unsafe-inline' keyword, a hash ('sha256-{hash}'), or a nonce ('nonce-...') is required to enable inline execution.{hashes}{instead} The action has been blocked."
        ))
    }
}

/// A text's hash as a source says it.
fn hash_of(hash: crate::crypto::Hash, text: &str) -> Option<String> {
    crate::crypto::digest(hash, text.as_bytes()).map(|bytes| crate::image::base64(&bytes))
}

/// Whether the words of a directive let `text` run (CSP3, "Does element match source list for type and source?").
fn lets_text(words: &[String], what: Text, text: &str) -> bool {
    use crate::crypto::Hash;
    let said = |keyword: &str| words.iter().any(|w| w.eq_ignore_ascii_case(keyword));
    // The value of a source `'<kind>-…'`, its kind in any letters.
    let value = |word: &str, kind: &str| word.get(..kind.len()).filter(|k| k.eq_ignore_ascii_case(kind)).and_then(|_| word[kind.len()..].strip_suffix('\'')).map(str::to_owned);
    let hashes: Vec<(Hash, String)> = words
        .iter()
        .filter_map(|w| [("'sha256-", Hash::Sha256), ("'sha384-", Hash::Sha384), ("'sha512-", Hash::Sha512)].into_iter().find_map(|(kind, hash)| Some((hash, value(w, kind)?))))
        .collect();
    let mut nonces = words.iter().filter_map(|w| value(w, "'nonce-")).peekable();
    let dynamic = said("'strict-dynamic'");
    if said("'unsafe-inline'") && hashes.is_empty() && nonces.peek().is_none() && !dynamic {
        return true;
    }
    match what {
        Text::Script { nonce, put_in } if (!nonce.is_empty() && nonces.any(|n| n == nonce)) || (dynamic && put_in) => return true,
        Text::Attribute if !said("'unsafe-hashes'") => return false,
        Text::Address => return false,
        _ => {}
    }
    // (Either way to write base64.)
    hashes.iter().any(|(hash, wanted)| hash_of(*hash, text).is_some_and(|own| own == wanted.replace('-', "+").replace('_', "/")))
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
            let policies = Policies::of(header, &format!("{own}/dir/page"));
            // (A host with a dot at its end is the same without it here, the one connected to (url.rs): not Chromium's reading.)
            for (url, bit) in urls.iter().zip(bits.chars()).filter(|(url, bit)| *bit != '-' && !url.contains(".test./")) {
                // (An address `a/to?b` is sent on from a to b.)
                let (first, then) = url.split_once("/to?").map_or((url.to_string(), None), |(first, then)| (format!("{first}/to"), Some(then)));
                let (Ok(first), then) = (Url::parse(&first), then.map(Url::parse)) else { continue };
                if matches!(then, Some(Err(_))) {
                    continue;
                }
                judged += 1;
                let lets = policies.refuses_to_connect(&first, false).is_none() && then.is_none_or(|then| policies.refuses_to_connect(&then.unwrap(), true).is_none());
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

    /// Which texts of a page run under each list, and what the console says of the others, as Chromium 159 has them
    /// (unbound-electron's test/fixtures/policy-text, whose pages are the texts here).
    #[test]
    fn each_list_runs_the_texts_it_does_in_chromium() {
        let ran = |name: &str| format!("(self.ran = self.ran || []).push('{name}')");
        let (hashed, attribute) = (hash_of(crate::crypto::Hash::Sha256, &ran("hashed")).unwrap(), hash_of(crate::crypto::Hash::Sha256, &ran("attribute, hashed")).unwrap());
        let script = |nonce, put_in| Text::Script { nonce, put_in };
        let cases = [
            ("text", script("", false)),
            ("nonce", script("good", false)),
            ("another nonce", script("bad", false)),
            ("hashed", script("", false)),
            ("made", script("", true)),
            ("attribute", Text::Attribute),
            ("attribute, hashed", Text::Attribute),
            ("javascript:", Text::Address),
        ];
        // (A row of its page's `text` in chromium.json each: what ran of these.)
        let rows: [(String, &[&str]); 14] = [
            ("img-src *".into(), &["text", "nonce", "another nonce", "hashed", "made", "attribute", "attribute, hashed", "javascript:"]),
            ("script-src 'none'".into(), &[]),
            ("script-src 'self'".into(), &[]),
            ("script-src 'unsafe-inline'".into(), &["text", "nonce", "another nonce", "hashed", "made", "attribute", "attribute, hashed", "javascript:"]),
            ("script-src 'nonce-good'".into(), &["nonce"]),
            ("script-src 'nonce-good' 'unsafe-inline'".into(), &["nonce"]),
            ("script-src 'nonce-good' 'strict-dynamic' 'self'".into(), &["nonce", "made"]),
            (format!("script-src 'sha256-{hashed}'"), &["hashed"]),
            (format!("script-src 'sha256-{hashed}' 'unsafe-inline'"), &["hashed"]),
            (format!("script-src 'sha256-{attribute}'"), &[]),
            (format!("script-src 'sha256-{attribute}' 'unsafe-hashes'"), &["attribute, hashed"]),
            ("script-src-elem 'self'; script-src-attr 'unsafe-inline'".into(), &["attribute", "attribute, hashed"]),
            ("script-src 'self'; script-src-elem 'unsafe-inline'".into(), &["text", "nonce", "another nonce", "hashed", "made", "javascript:"]),
            ("script-src 'self' 'unsafe-inline', script-src 'self' 'nonce-good'".into(), &["nonce"]),
        ];
        for (header, runs) in rows {
            let policies = Policies::of(&header, "http://page.test/");
            let found: Vec<&str> = cases.iter().filter(|(name, what)| policies.refuses_text(*what, &ran(name)).is_none()).map(|c| c.0).collect();
            assert_eq!(found, runs, "{header}");
        }
        let recorded = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../unbound-electron/test/fixtures/policy-text/chromium.json")).unwrap();
        let recorded = Json::parse(&recorded).unwrap();
        for (page, header) in [("self (header)", "script-src 'self'"), ("default-src (header)", "default-src 'self'"), ("nonce (header)", "script-src 'nonce-good'")] {
            let said: Vec<&str> = recorded.get("saysOfText").and_then(|s| s.get(page)).unwrap().array().iter().filter_map(|l| l.str()).collect();
            for (name, what) in [("text", script("", false)), ("attribute", Text::Attribute), ("javascript:", Text::Address)] {
                let why = Policies::of(header, "http://page.test/").refuses_text(what, &ran(name)).unwrap();
                assert!(said.contains(&why.as_str()), "{page}: {why}");
            }
        }
    }
}

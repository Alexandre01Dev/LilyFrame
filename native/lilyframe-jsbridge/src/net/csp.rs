//! What a page's Content-Security-Policy lets it do that the bridge alone sees, as the host says it with the page
//! (`__lily_load`). What its scripts ask for over the bridge's own network (`connect-src`: fetch, XMLHttpRequest, WebSocket): what
//! the app's main process asks for is judged there, by the same rules (unbound-electron's lib/electron/csp.cjs), held to the same
//! table of what Chromium does (test/fixtures/csp/chromium.json). Natively, at each redirection: who gets round a policy is a
//! script that runs already. And the texts of its markup that are scripts (`Text`; test/fixtures/policy-text).

use super::source::lets;
use super::url::Url;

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
        let (name, words) = self.each.iter().filter_map(|p| judge(p, &["connect-src", "default-src"])).find(|(_, words)| !words.iter().any(|word| lets(word, url, own, sent, false)))?;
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

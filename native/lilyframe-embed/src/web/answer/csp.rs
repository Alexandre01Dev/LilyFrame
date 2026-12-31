//! What a document's Content-Security-Policy lets it ask for: each request, at every address it is sent on to, by the
//! directive of what it is for. The matcher is the bridge's (its net/source.rs); the lists and
//! their order are those of unbound-electron's lib/electron/csp.cjs, and all three are held to one table of what Chromium does.
//!
//! Not judged here, for only the page knows: an inline script, and what a nonce, a hash or 'strict-dynamic' may let through.
//! Nor a policy that is written in the document itself (`<meta http-equiv>`).

use super::super::net::source::lets;
use super::super::net::{Head, Url};
use super::fetch::Destination;

#[derive(Debug, Default)]
pub struct Policies {
    /// The address they came with, which 'self' is, in a sandbox too.
    own: Option<Url>,
    /// The directives of each: a name, in small letters, and its words.
    all: Vec<Vec<(String, Vec<String>)>>,
}

/// What a directive that is not there leaves the word to, in turn (CSP3, "Get fetch directive fallback list").
fn after(name: &str) -> &'static [&'static str] {
    match name {
        "script-src-elem" => &["script-src", "default-src"],
        "style-src-elem" => &["style-src", "default-src"],
        "worker-src" => &["child-src", "script-src", "default-src"],
        "frame-src" => &["child-src", "default-src"],
        "form-action" => &[],
        _ => &["default-src"],
    }
}

/// The directive that judges what is asked for, and what Chromium's console calls it. None: nothing says what it is for, or
/// it is a page the view goes to, which no policy holds (`form-action` apart).
fn judged(destination: Destination, form: bool) -> Option<(&'static str, &'static str)> {
    Some(match destination {
        Destination::Script => ("script-src-elem", "Loading the script"),
        Destination::Worker => ("worker-src", "Creating a worker from"),
        Destination::Style => ("style-src-elem", "Loading the stylesheet"),
        Destination::Image => ("img-src", "Loading the image"),
        Destination::Font => ("font-src", "Loading the font"),
        Destination::Media => ("media-src", "Loading media from"),
        Destination::Empty => ("connect-src", "Connecting to"),
        Destination::Frame => ("frame-src", "Framing"),
        Destination::Document if form => ("form-action", "Sending form data to"),
        Destination::Document | Destination::Unsaid => return None,
    })
}

/// A nonce, a hash or 'strict-dynamic': what may let a script or a sheet through whatever its address is.
fn of_the_page(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    ["'nonce-", "'sha256-", "'sha384-", "'sha512-"].iter().any(|start| word.starts_with(start)) || word == "'strict-dynamic'"
}

/// The policies of an answer as one text.
pub fn text(head: &Head) -> String {
    let all: Vec<&str> = head.headers.iter().filter(|(name, _)| name == "content-security-policy").map(|(_, v)| v.as_str()).collect();
    all.join(", ")
}

impl Policies {
    pub fn of(head: &Head, own: &Url) -> Policies {
        let values = head.headers.iter().filter(|(name, _)| name == "content-security-policy").map(|(_, value)| value.as_str());
        Policies::read(values, own)
    }

    fn read<'a>(values: impl Iterator<Item = &'a str>, own: &Url) -> Policies {
        let mut all = Vec::new();
        for text in values.flat_map(|value| value.split(',')) {
            let mut policy: Vec<(String, Vec<String>)> = Vec::new();
            for part in text.split(';') {
                let mut words = part.split_ascii_whitespace().map(str::to_owned);
                let Some(name) = words.next().map(|name| name.to_ascii_lowercase()) else { continue };
                // (The first of a name counts; one with letters that are not ASCII is left out.)
                let plain = part.chars().all(|c| matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' '..='~'));
                if plain && !policy.iter().any(|(there, _)| *there == name) {
                    policy.push((name, words.collect()));
                }
            }
            if !policy.is_empty() {
                all.push(policy);
            }
        }
        Policies { own: Some(own.clone()), all }
    }

    /// Why the document may not ask for `url`; None when it may. `sent`: another address sent it on there, and the path a
    /// source says does not count (the page would learn from it where to). `form`: what a form sends.
    pub fn refusal(&self, destination: Destination, form: bool, url: &Url, sent: bool) -> Option<String> {
        let (name, doing) = judged(destination, form)?;
        // (Judged by the browser's own process in Chromium, whose matcher is the stricter of its two.)
        let strict = matches!(name, "frame-src" | "form-action");
        for policy in &self.all {
            let find = |name: &str| policy.iter().find(|(there, _)| there == name);
            let Some((by, words)) = find(name).or_else(|| after(name).iter().find_map(|name| find(name))) else { continue };
            if matches!(name, "script-src-elem" | "style-src-elem" | "worker-src") && words.iter().any(|word| of_the_page(word)) {
                continue;
            }
            if !words.iter().any(|word| lets(word, url, self.own.as_ref(), sent, strict)) {
                let said: String = words.iter().map(|word| format!(" {word}")).collect();
                let instead =
                    if by == name { String::new() } else { format!(" Note that '{name}' was not explicitly set, so '{by}' is used as a fallback.") };
                // (A frame's page tells its own secrets by where it goes: no more than the origin.)
                let at = if strict { format!("{}/", url.origin()) } else { url.href() };
                return Some(format!(
                    "{doing} '{at}' violates the following Content Security Policy directive: \"{by}{said}\".{instead} The action has been blocked."
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use lilyframe_host::json::{self, Json};

    use super::*;

    fn of(policy: &str, own: &str) -> Policies {
        Policies::read([policy].into_iter(), &Url::parse(own).unwrap())
    }

    /// Each list on each address, for what the page's process and for what the browser's own judges, as Chromium 152 has it.
    #[test]
    fn each_list_lets_through_what_it_does_in_chromium() {
        let table = include_str!("../../../../unbound-electron/test/fixtures/csp/chromium.json");
        let table = json::parse(table).unwrap();
        let urls: Vec<&str> = table.get("urls").unwrap().array().iter().filter_map(Json::str).collect();
        let (mut wrong, mut judged) = (Vec::new(), 0);
        for (name, destination, form) in [
            ("connect-src", Destination::Empty, false),
            ("frame-src", Destination::Frame, false),
            ("form-action", Destination::Document, true),
        ] {
            let Some(Json::Object(rows)) = table.get(name) else { panic!("no table {name}") };
            for (list, bits) in rows {
                let policies = of(&format!("{name} {list}"), "http://page.test/dir/page");
                // (A host with a dot at its end is the same without it here: not Chromium's reading.)
                let row = urls.iter().zip(bits.str().unwrap().chars());
                for (url, bit) in row.filter(|(url, bit)| *bit != '-' && !url.contains(".test./")) {
                    // (An address `a/to?b` is sent on from a to b.)
                    let (first, then) = url.split_once("/to?").map_or((url.to_string(), None), |(a, b)| (format!("{a}/to"), Some(b)));
                    let (Ok(first), then) = (Url::parse(&first), then.map(Url::parse)) else { continue };
                    if matches!(then, Some(Err(_))) {
                        continue;
                    }
                    judged += 1;
                    let refused = |url: &Url, sent| policies.refusal(destination, form, url, sent).is_some();
                    if (refused(&first, false) || then.is_some_and(|then| refused(&then.unwrap(), true))) != (bit == '0') {
                        wrong.push(format!("{name} {list} | {url}: Chromium {bit}"));
                    }
                }
            }
        }
        assert!(judged > 8000, "only {judged} judged");
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn what_a_request_is_for_finds_its_directive() {
        let there = Url::parse("https://cdn.test/a").unwrap();
        let refused = |policy: &str, what| of(policy, "https://page.test/").refusal(what, false, &there, false).is_some();
        for (policy, what, is) in [
            ("default-src 'self'", Destination::Script, true),
            ("default-src 'self'", Destination::Style, true),
            ("default-src 'self'", Destination::Image, true),
            ("default-src 'self'", Destination::Worker, true),
            ("default-src 'self'", Destination::Frame, true),
            ("default-src 'self'; img-src *", Destination::Image, false),
            ("script-src 'self'", Destination::Worker, true),
            ("script-src 'self'; child-src cdn.test", Destination::Worker, false),
            ("script-src 'self' 'nonce-a'", Destination::Script, false),
            ("img-src 'nonce-a'", Destination::Image, true),
            ("script-src 'self', script-src *", Destination::Script, true),
            ("script-src *; script-src 'self'", Destination::Script, false),
            ("IMG-SRC 'NONE'", Destination::Image, true),
            // What nobody says the use of, and a page the view goes to.
            ("default-src 'none'", Destination::Unsaid, false),
            ("default-src 'none'", Destination::Document, false),
            ("", Destination::Script, false),
        ] {
            assert_eq!(refused(policy, what), is, "{policy} for {what:?}");
        }
        let form = |policy: &str| of(policy, "https://page.test/").refusal(Destination::Document, true, &there, false);
        assert!(form("default-src 'none'").is_none(), "form-action has nobody to stand for it");
        let why = form("form-action 'self'").unwrap();
        assert_eq!(why, "Sending form data to 'https://cdn.test/' violates the following Content Security Policy directive: \"form-action 'self'\". The action has been blocked.");
    }
}

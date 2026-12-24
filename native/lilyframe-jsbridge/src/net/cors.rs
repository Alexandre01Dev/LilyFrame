//! CORS (Fetch §3.3) for a page from the web (`World::web_origin`): what of another origin its scripts may read over the
//! bridge's own network. The page's origin is the host's word (`lfjs_call`'s `__lily_load`), never the page's; every
//! check is made here, on the answer as it came, before any of it reaches the page.
//!
//! Such a request carries no credentials (`net` has none): `*` lets it through. One that needs them, and an opaque one
//! (`no-cors`), is the host's to make (its fetch: an Electron app's main process, its session's cookies).
//!
//! Another page (an app's own, a file) has the host's allow list instead (mod.rs).
use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::{Head, Url};

/// Fetch's default for a preflight without Access-Control-Max-Age, and Chromium's longest.
const DEFAULT_AGE: u64 = 5;
const LONGEST_AGE: u64 = 7200;
const MOST_KEPT: usize = 256;

/// A request's way through the origins, hop after hop.
pub struct Crossing {
    /// The page's origin (`null`: an opaque one).
    page: String,
    /// The origin the request says it is from: the page's, until a redirection from another origin to a third one.
    pub origin: String,
    /// Whether a hop was another origin's: every answer is checked from there on.
    pub crossed: bool,
    last: Option<String>,
    /// What it says of where it comes from: the page's address, or what the hop before let be said of it. None: nothing.
    from: Option<String>,
    /// How much of it goes on: the page's policy, or that of the answer that sent the request on.
    policy: String,
}

impl Crossing {
    /// `from`: the page's address, or the one its script says instead, of its own origin alone; `policy`: the host's word for
    /// the request (its own, its page's, its page's answer's).
    pub fn new(page: String, from: &str, policy: &str) -> Crossing {
        let from = plain(from).filter(|u| page != "null" && u.origin() == page).map(|_| from.to_string());
        Crossing { origin: page.clone(), page, crossed: false, last: None, from, policy: policy.to_string() }
    }

    /// The request goes to `url` now.
    pub fn hop(&mut self, url: &Url) {
        let to = url.origin();
        if self.last.as_ref().is_some_and(|from| *from != to && *from != self.page) {
            self.origin = "null".into();
        }
        self.crossed |= self.page == "null" || to != self.page;
        self.last = Some(to);
        // (What was said is what the next hop goes on saying, or less, as in Chromium: never the page's address again.)
        self.from = self.from.take().and_then(|from| referrer(&from, url, &self.policy));
    }

    /// The request is sent on by `head`, whose Referrer-Policy holds from there on.
    pub fn sent_on(&mut self, head: &Head) {
        let words = joined(head, "referrer-policy").to_ascii_lowercase();
        if let Some(policy) = words.split(',').map(str::trim).rfind(|word| POLICIES.contains(word)) {
            self.policy = policy.to_string();
        }
    }

    /// The headers the browser itself puts on a hop: its origin, and what it says of the page (`Referer`).
    pub fn headers(&self) -> Vec<(String, String)> {
        let mut out = vec![("Origin".to_string(), self.origin.clone())];
        out.extend(self.from.iter().map(|from| ("Referer".to_string(), from.clone())));
        out
    }

    fn blocked(&self, url: &Url, why: &str) -> String {
        format!("Access to fetch at '{}' from origin '{}' has been blocked by CORS policy: {why}", url.href(), self.origin)
    }

    /// The CORS check of an answer: nothing, or what the console says.
    pub fn check(&self, url: &Url, head: &Head) -> Result<(), String> {
        let allowed = joined(head, "access-control-allow-origin");
        match allowed.trim() {
            "" => Err(self.blocked(url, "No 'Access-Control-Allow-Origin' header is present on the requested resource.")),
            "*" => Ok(()),
            o if o == self.origin => Ok(()),
            o => Err(self.blocked(url, &format!("The 'Access-Control-Allow-Origin' header has a value '{o}' that is not equal to the supplied origin."))),
        }
    }

    /// The check of a preflight's answer for `method` and these headers: how long it holds, or what the console says.
    pub fn check_preflight(&self, url: &Url, head: &Head, method: &str, names: &[String]) -> Result<Duration, String> {
        const NOT_PASSED: &str = "Response to preflight request doesn't pass access control check: ";
        self.check(url, head).map_err(|e| e.replacen("CORS policy: ", &format!("CORS policy: {NOT_PASSED}"), 1))?;
        if !(200..300).contains(&head.status) {
            return Err(self.blocked(url, &format!("{NOT_PASSED}It does not have HTTP ok status.")));
        }
        let methods = list(head, "access-control-allow-methods");
        if !simple_method(method) && !methods.iter().any(|m| m == method || m == "*") {
            return Err(self.blocked(url, &format!("Method {method} is not allowed by Access-Control-Allow-Methods in preflight response.")));
        }
        let headers = list(head, "access-control-allow-headers");
        for n in names {
            // (`*` is every header but Authorization, which is to be named.)
            if !headers.iter().any(|h| h.eq_ignore_ascii_case(n) || (h == "*" && n != "authorization")) {
                return Err(self.blocked(url, &format!("Request header field {n} is not allowed by Access-Control-Allow-Headers in preflight response.")));
            }
        }
        let age = match head.header("access-control-max-age") {
            Some(text) => text.trim().parse::<i64>().map_or(DEFAULT_AGE, |n| n.max(0) as u64),
            None => DEFAULT_AGE,
        };
        Ok(Duration::from_secs(age.min(LONGEST_AGE)))
    }
}

const POLICIES: [&str; 8] =
    ["no-referrer", "no-referrer-when-downgrade", "same-origin", "origin", "strict-origin", "origin-when-cross-origin", "strict-origin-when-cross-origin", "unsafe-url"];

/// Chromium's longest Referer: the page's origin alone in place of a longer one.
const LONGEST_REFERRER: usize = 4096;

/// A page's address as it may be said: http(s), without its user's name and its fragment.
fn plain(address: &str) -> Option<Url> {
    let (scheme, rest) = address.split_once("://")?;
    let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let tail = tail.split_once('#').map_or(tail, |(before, _)| before);
    Url::parse(&format!("{scheme}://{host}{tail}")).ok().filter(|u| matches!(u.scheme.as_str(), "http" | "https"))
}

/// The Referer of a request of `to` from a page at `from` (Referrer Policy, "determine request's referrer"), None for none.
/// `policy`: strict-origin-when-cross-origin, a browser's own, unless it is one. The rule of the main process's requests
/// (unbound-electron's network.cjs, `referrerFor`), tested with the same lines.
fn referrer(from: &str, to: &Url, policy: &str) -> Option<String> {
    let page = plain(from)?;
    let same = page.origin() == to.origin();
    // (From a secure page to an insecure address: nothing, but by the policies that say so.)
    let lower = page.scheme == "https" && to.scheme == "http";
    if policy == "no-referrer" || (policy == "same-origin" && !same) || (lower && !matches!(policy, "origin" | "origin-when-cross-origin" | "unsafe-url")) {
        return None;
    }
    let whole = matches!(policy, "unsafe-url" | "no-referrer-when-downgrade") || (same && !matches!(policy, "origin" | "strict-origin"));
    let href = page.href();
    Some(if whole && href.chars().count() <= LONGEST_REFERRER { href } else { format!("{}/", page.origin()) })
}

/// A header's values, one after the other as one list (a server may send the header twice).
fn joined(head: &Head, name: &str) -> String {
    head.headers.iter().filter(|(k, _)| k == name).map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(", ")
}

fn list(head: &Head, name: &str) -> Vec<String> {
    joined(head, name).split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn simple_method(method: &str) -> bool {
    matches!(method, "GET" | "HEAD" | "POST")
}

/// Fetch's CORS-safelisted request header: one a form or a plain element could have sent.
fn safelisted(name: &str, value: &str) -> bool {
    if value.len() > 128 {
        return false;
    }
    // (Fetch's CORS-unsafe request-header bytes.)
    let plain = !value.bytes().any(|b| (b < 0x20 && b != b'\t') || b"\"():<>?@[\\]{}\x7f".contains(&b));
    let language = value.bytes().all(|b| b.is_ascii_alphanumeric() || b" *,-.;=".contains(&b));
    match name {
        "accept" => plain,
        "accept-language" | "content-language" => language,
        "content-type" => {
            let kind = value.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
            plain && matches!(kind.as_str(), "application/x-www-form-urlencoded" | "multipart/form-data" | "text/plain")
        }
        "range" => value.strip_prefix("bytes=").and_then(|r| r.split_once('-')).is_some_and(|(from, to)| {
            !from.is_empty() && from.bytes().chain(to.bytes()).all(|b| b.is_ascii_digit())
        }),
        _ => false,
    }
}

/// What a request must ask before it is sent: the names of its headers no form could send, sorted; None when it needs
/// no preflight. (`User-Agent`: the bridge's script adds it to every request, so it is not asked for.)
pub fn preflight_needs(method: &str, headers: &[(String, String)]) -> Option<Vec<String>> {
    let mut names: Vec<String> = headers
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .filter(|(k, v)| k != "user-agent" && !safelisted(k, v))
        .map(|(k, _)| k)
        .collect();
    names.sort();
    names.dedup();
    (!simple_method(method) || !names.is_empty()).then_some(names)
}

/// The headers of another origin's answer its page reads: the safelisted ones, and those the answer exposes.
pub fn exposed(head: &Head) -> Vec<(String, String)> {
    const SAFE: &[&str] = &["cache-control", "content-language", "content-length", "content-type", "expires", "last-modified", "pragma"];
    let named = list(head, "access-control-expose-headers");
    let all = named.iter().any(|n| n == "*");
    head.headers
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "set-cookie" | "set-cookie2") && (all || SAFE.contains(&k.as_str()) || named.iter().any(|n| n.eq_ignore_ascii_case(k))))
        .cloned()
        .collect()
}

/// The preflights a world passed, while each holds (Access-Control-Max-Age).
#[derive(Default)]
pub struct Passed(HashMap<String, Instant>);

impl Passed {
    /// What a preflight is kept by: the very request it let through.
    pub fn key(origin: &str, url: &Url, method: &str, names: &[String]) -> String {
        format!("{origin} {method} {} {}", names.join(","), url.href())
    }

    pub fn holds(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(|until| Instant::now() < *until)
    }

    pub fn keep(&mut self, key: String, age: Duration) {
        if age.is_zero() {
            return;
        }
        let now = Instant::now();
        if self.0.len() >= MOST_KEPT {
            self.0.retain(|_, until| now < *until);
            if self.0.len() >= MOST_KEPT {
                self.0.clear();
            }
        }
        self.0.insert(key, now + age);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn head(status: u16, headers: &[(&str, &str)]) -> Head {
        Head { status, status_text: String::new(), headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), remote: None }
    }

    #[test]
    fn an_answer_is_read_only_where_it_names_the_page_or_everyone() {
        let mut c = Crossing::new("https://page.test".into(), "https://page.test/a", "");
        let u = url("https://api.test/x");
        c.hop(&u);
        assert!(c.crossed);
        let answer = |allow: &[(&str, &str)]| c.check(&u, &head(200, allow)).is_ok();
        assert!(!answer(&[]));
        assert!(answer(&[("access-control-allow-origin", "*")]));
        assert!(answer(&[("access-control-allow-origin", "https://page.test")]));
        for other in ["https://page.test/", "http://page.test", "https://page.test.evil.test", "https://page.test, *", "null", "HTTPS://PAGE.TEST", ""] {
            assert!(!answer(&[("access-control-allow-origin", other)]), "{other}");
        }
        assert!(!answer(&[("access-control-allow-origin", "*"), ("access-control-allow-origin", "*")]), "said twice");
    }

    #[test]
    fn a_redirection_from_another_origin_to_a_third_one_is_from_nowhere() {
        let mut c = Crossing::new("https://page.test".into(), "https://page.test/a", "");
        c.hop(&url("https://page.test/a"));
        assert!(!c.crossed);
        c.hop(&url("https://api.test/a"));
        assert_eq!((c.crossed, c.origin.as_str()), (true, "https://page.test"));
        c.hop(&url("https://api.test/b"));
        assert_eq!(c.origin, "https://page.test");
        c.hop(&url("https://page.test/back"));
        assert_eq!((c.crossed, c.origin.as_str()), (true, "null"), "the page's own address, reached through another's");
        assert_eq!(c.headers()[0].1, "null");
        // An opaque page's every address is another origin's.
        let mut c = Crossing::new("null".into(), "https://page.test/a", "unsafe-url");
        c.hop(&url("https://api.test/a"));
        assert!(c.crossed && c.headers() == [("Origin".to_string(), "null".to_string())]);
    }

    #[test]
    fn a_policy_says_what_the_main_processs_does() {
        let mut lines = 0;
        for line in include_str!("../../../unbound-electron/test/fixtures/referrer-policies/rule.txt").lines().filter(|l| !l.starts_with('#')) {
            let [policy, from, to, said] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
            assert_eq!(referrer(from, &url(to), policy).as_deref().unwrap_or("-"), said, "{line}");
            lines += 1;
        }
        assert_eq!(lines, 34);
        // (A long address is its origin's alone.)
        assert_eq!(referrer(&format!("https://a.test/{}", "x".repeat(5000)), &url("https://a.test/x"), "unsafe-url").as_deref(), Some("https://a.test/"));
    }

    #[test]
    fn a_request_sent_on_says_what_it_said_or_less() {
        let said = |c: &Crossing| c.headers().into_iter().find(|(k, _)| k == "Referer").map(|(_, v)| v);
        let page = "https://page.test/secret?q=1";
        let mut c = Crossing::new("https://page.test".into(), page, "unsafe-url");
        c.hop(&url("https://api.test/a"));
        assert_eq!(said(&c).as_deref(), Some(page));
        c.sent_on(&head(302, &[("referrer-policy", "unsafe-url, Origin, whatever")]));
        c.hop(&url("https://api.test/b"));
        assert_eq!(said(&c).as_deref(), Some("https://page.test/"));
        // (An answer that lets more be said has no more to say.)
        c.sent_on(&head(302, &[("referrer-policy", "unsafe-url")]));
        c.hop(&url("https://api.test/c"));
        assert_eq!(said(&c).as_deref(), Some("https://page.test/"));
        c.sent_on(&head(302, &[("referrer-policy", "no-referrer")]));
        c.hop(&url("https://api.test/d"));
        c.sent_on(&head(302, &[("referrer-policy", "unsafe-url")]));
        c.hop(&url("https://page.test/back"));
        assert_eq!(said(&c), None);
        // An address of another origin than the page's is not one it may say it comes from.
        for (page, from) in [("https://page.test", "https://bank.test/"), ("https://page.test", "http://page.test/"), ("https://page.test", ""), ("null", page)] {
            let mut c = Crossing::new(page.into(), from, "unsafe-url");
            c.hop(&url("https://api.test/a"));
            assert_eq!(said(&c), None, "{page} {from}");
        }
    }

    #[test]
    fn a_request_no_form_could_send_asks_first() {
        let needs = |method: &str, headers: &[(&str, &str)]| {
            preflight_needs(method, &headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>())
        };
        for method in ["GET", "HEAD", "POST"] {
            assert_eq!(needs(method, &[("accept", "*/*"), ("User-Agent", "x"), ("Content-Type", "text/plain;charset=UTF-8")]), None);
        }
        for method in ["PUT", "DELETE", "PATCH", "OPTIONS", "post"] {
            assert_eq!(needs(method, &[]), Some(vec![]), "{method}");
        }
        assert_eq!(needs("POST", &[("Content-Type", "application/json"), ("X-B", "1"), ("Authorization", "t"), ("x-b", "2")]), Some(vec!["authorization".into(), "content-type".into(), "x-b".into()]));
        assert_eq!(needs("GET", &[("accept", &"a".repeat(129))]), Some(vec!["accept".into()]));
        assert_eq!(needs("GET", &[("accept", "a(b)")]), Some(vec!["accept".into()]));
        assert_eq!(needs("GET", &[("Range", "bytes=0-9")]), None);
        assert_eq!(needs("GET", &[("Range", "bytes=-9")]), Some(vec!["range".into()]));
    }

    #[test]
    fn a_preflight_lets_through_what_it_names() {
        let mut c = Crossing::new("https://page.test".into(), "https://page.test/a", "");
        let u = url("https://api.test/x");
        c.hop(&u);
        let ask = |status: u16, headers: &[(&str, &str)], method: &str, names: &[&str]| {
            let mut all = vec![("access-control-allow-origin", "*")];
            all.extend_from_slice(headers);
            c.check_preflight(&u, &head(status, &all), method, &names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(ask(204, &[], "POST", &[]), Ok(Duration::from_secs(5)));
        assert!(ask(404, &[], "POST", &[]).unwrap_err().contains("HTTP ok status"));
        assert!(ask(301, &[("location", "/")], "POST", &[]).is_err());
        assert!(ask(200, &[], "PUT", &[]).unwrap_err().contains("Method PUT is not allowed"));
        assert!(ask(200, &[("access-control-allow-methods", "GET, PUT")], "PUT", &[]).is_ok());
        assert!(ask(200, &[("access-control-allow-methods", "put")], "PUT", &[]).is_err(), "a method is as it is written");
        assert!(ask(200, &[("access-control-allow-headers", "X-A")], "GET", &["x-a"]).is_ok());
        assert!(ask(200, &[("access-control-allow-headers", "X-A")], "GET", &["x-a", "x-b"]).unwrap_err().contains("x-b"));
        assert!(ask(200, &[("access-control-allow-headers", "*")], "GET", &["x-a"]).is_ok());
        assert!(ask(200, &[("access-control-allow-headers", "*")], "GET", &["authorization"]).is_err());
        for (age, seconds) in [("60", 60), ("999999", 7200), ("-1", 0), ("soon", 5)] {
            assert_eq!(ask(200, &[("access-control-max-age", age)], "GET", &[]), Ok(Duration::from_secs(seconds)));
        }
        assert!(c.check_preflight(&u, &head(200, &[]), "GET", &[]).unwrap_err().contains("doesn't pass access control check: No 'Access-Control-Allow-Origin'"));
    }

    #[test]
    fn a_page_reads_the_headers_exposed_to_it() {
        let names = |headers: &[(&str, &str)]| exposed(&head(200, headers)).into_iter().map(|(k, _)| k).collect::<Vec<_>>().join(" ");
        let sent = [("content-type", "a"), ("x-one", "1"), ("x-two", "2"), ("set-cookie", "s=1")];
        assert_eq!(names(&sent), "content-type");
        assert_eq!(names(&[&sent[..], &[("access-control-expose-headers", "X-Two")]].concat()), "content-type x-two");
        assert_eq!(names(&[&sent[..], &[("access-control-expose-headers", "*")]].concat()), "content-type x-one x-two access-control-expose-headers");
    }

    #[test]
    fn a_preflight_is_kept_for_the_very_request_it_let_through() {
        let mut p = Passed::default();
        let key = |url_: &str, method: &str| Passed::key("https://page.test", &url(url_), method, &["x-a".into()]);
        p.keep(key("https://api.test/x", "PUT"), Duration::from_secs(5));
        p.keep(key("https://api.test/none", "PUT"), Duration::ZERO);
        assert!(p.holds(&key("https://api.test/x", "PUT")));
        for (u, m) in [("https://api.test/x", "DELETE"), ("https://api.test/y", "PUT"), ("https://api.test/none", "PUT")] {
            assert!(!p.holds(&key(u, m)), "{u} {m}");
        }
        for i in 0..2 * MOST_KEPT {
            p.keep(key(&format!("https://api.test/{i}"), "PUT"), Duration::from_secs(5));
        }
        assert!(p.0.len() <= MOST_KEPT);
    }
}

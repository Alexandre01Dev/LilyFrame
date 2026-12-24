//! Which sites the application bound to its view (`lfe_view_allow`), and what each is given. An origin is a scheme, a host and
//! a port, compared whole: both sides are written by the parser the requests go by (`url`).

use std::collections::BTreeSet;
use std::sync::Arc;

use super::url::{Host, Url};

pub const MOST_SITES: usize = 256;

/// A site as the application names it.
#[derive(Debug, Clone, PartialEq)]
pub enum Named {
    /// Its origin.
    One(String),
    /// `https://*.example.com`: every host under a name, whose dot is kept, then its port when it has one: ".example.com".
    Under(String),
}

impl Named {
    pub fn read(text: &str) -> Result<Named, String> {
        let wrong = |why: &str| {
            let shown: String = text.chars().take(120).collect();
            format!("{shown}: {why} (a site is https://docs.example.com, https://*.example.com or http://localhost:5173)")
        };
        let (scheme, rest) = text.split_once("://").ok_or_else(|| wrong("not an origin"))?;
        if rest.contains(['/', '?', '#', '@', '\\']) || text.contains(|c: char| c <= ' ' || c.is_control()) {
            return Err(wrong("an origin ends with its port: no user, no path, no space"));
        }
        // (The parser takes a star for a letter: it is taken off before.)
        let under = rest.strip_prefix("*.");
        let host = under.unwrap_or(rest);
        if host.contains('*') {
            return Err(wrong("a star stands for what comes before a name, once"));
        }
        let url = Url::parse(&format!("{scheme}://{host}")).map_err(|why| wrong(&why))?;
        let (origin, secure) = (url.origin(), url.scheme == "https");
        let here = match &url.host {
            Host::Domain(name) => name == "localhost",
            Host::V4(a) => a.octets() == [127, 0, 0, 1],
            Host::V6(a) => a.is_loopback(),
        };
        match under {
            _ if !secure && url.scheme != "http" => Err(wrong("not an address of the web")),
            None if secure || here => Ok(Named::One(origin)),
            None => Err(wrong("http is for localhost, 127.0.0.1 and [::1] only: anybody on the way could speak for another")),
            Some(_) if !secure => Err(wrong("a star goes with https only")),
            Some(_) if !matches!(&url.host, Host::Domain(name) if name.contains('.')) => {
                Err(wrong("a star needs a name of two parts or more behind it"))
            }
            Some(_) => Ok(Named::Under(origin.replacen("https://", ".", 1))),
        }
    }

    /// Whether an origin, as `Url::origin` writes it, is of this site.
    pub fn has(&self, origin: &str) -> bool {
        match self {
            Named::One(one) => one == origin,
            Named::Under(end) => {
                origin.strip_prefix("https://").is_some_and(|host| host.len() > end.len() && host.ends_with(end))
            }
        }
    }
}

/// What a site is given, by the names of `lfe_view_define` and `lfe_view_set`.
#[derive(Debug, Default)]
pub struct Given {
    pub functions: BTreeSet<String>,
    pub values: BTreeSet<String>,
}

#[derive(Default)]
pub struct Allowed(Vec<(Named, Arc<Given>)>);

impl Allowed {
    /// In place of what the site had; None: nothing any more. False: there are too many.
    pub fn set(&mut self, site: Named, given: Option<Given>) -> bool {
        let at = self.0.iter().position(|(named, _)| *named == site);
        match (at, given.map(Arc::new)) {
            (Some(at), Some(given)) => self.0[at].1 = given,
            (Some(at), None) => drop(self.0.remove(at)),
            (None, Some(_)) if self.0.len() >= MOST_SITES => return false,
            (None, Some(given)) => self.0.push((site, given)),
            (None, None) => {}
        }
        true
    }

    /// What an origin has: by its own name, else by the longest one it is under.
    pub fn of(&self, origin: &str) -> Option<Arc<Given>> {
        let exact = |named: &Named| match named {
            Named::One(_) => usize::MAX,
            Named::Under(end) => end.len(),
        };
        self.0.iter().filter(|(named, _)| named.has(origin)).max_by_key(|(named, _)| exact(named)).map(|(_, given)| given.clone())
    }
}

/// The origin of an address the application opens; None: the address is none.
pub fn origin(address: &str) -> Option<String> {
    let address = address.trim_matches(|c: char| c <= ' ');
    let host = address.find("://")? + 3;
    let end = address[host..].find(['/', '?', '#']).map_or(address.len(), |i| host + i);
    Url::parse(&address[..end]).ok().map(|url| url.origin())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<Named> {
        Named::read(text).ok()
    }

    #[test]
    fn an_origin_is_read_whole_or_not_at_all() {
        let one = |t: &str| Some(Named::One(t.to_owned()));
        assert_eq!(read("https://docs.example.com"), one("https://docs.example.com"));
        assert_eq!(read("HTTPS://Docs.Example.com.:443"), one("https://docs.example.com"));
        assert_eq!(read("https://docs.example.com:8443"), one("https://docs.example.com:8443"));
        assert_eq!(read("https://192.168.1.7"), one("https://192.168.1.7"));
        for here in ["http://localhost:5173", "http://127.0.0.1", "http://[::1]:80"] {
            assert!(read(here).is_some(), "{here}");
        }
        for wrong in [
            "",
            "*",
            "docs.example.com",
            "https://",
            "https://*",
            "https://*.",
            "https://*.com",
            "https://*.com.",
            "https://*.localhost",
            "https://*.1.2.3.4",
            "https://*.4",
            "https://*.[::1]",
            "https://*.*.example.com",
            "https://a.*.example.com",
            "https://*example.com",
            "https://**.example.com",
            "https://example.com/",
            "https://example.com/docs",
            "https://example.com?a",
            "https://example.com#a",
            "https://ada@example.com",
            "https://example.com\\.evil.com",
            "https://example.com:port",
            "https://example.com:99999",
            " https://example.com",
            "https://exa mple.com",
            "https://exemplé.com",
            "http://example.com",
            "http://*.example.com",
            "http://*.localhost",
            "http://app.localhost",
            "http://127.0.0.2",
            "http://192.168.1.7",
            "http://localhost.evil.com",
            "ws://localhost",
            "wss://example.com",
            "file:///etc",
            "https://example.com\n",
        ] {
            let why = Named::read(wrong).expect_err(wrong);
            assert!(why.contains("https://docs.example.com"), "{why}");
        }
    }

    #[test]
    fn a_star_is_what_comes_before_a_dot() {
        let all = read("https://*.Example.com").unwrap();
        assert_eq!(all, Named::Under(".example.com".into()));
        for (origin, has) in [
            ("https://docs.example.com", true),
            ("https://a.b.example.com", true),
            ("https://example.com", false),
            ("https://.example.com", false),
            ("https://evilexample.com", false),
            ("https://docs.example.com.evil.com", false),
            ("https://docs.example.com:8443", false),
            ("http://docs.example.com", false),
            ("null", false),
        ] {
            assert_eq!(all.has(origin), has, "{origin}");
        }
        let at_a_port = read("https://*.example.com:8443").unwrap();
        assert!(at_a_port.has("https://docs.example.com:8443") && !at_a_port.has("https://docs.example.com"));
    }

    #[test]
    fn the_nearest_name_counts() {
        let given = |f: &str| Some(Given { functions: [f.to_owned()].into(), values: BTreeSet::new() });
        let mut allowed = Allowed::default();
        let mut allow = |site: &str, given| allowed.set(read(site).unwrap(), given);
        assert!(allow("https://*.example.com", given("all")) && allow("https://*.docs.example.com", given("docs")));
        assert!(allow("https://a.docs.example.com", given("one")) && allow("https://a.docs.example.com", given("two")));
        let of =
            |allowed: &Allowed, origin: &str| allowed.of(origin).and_then(|g| g.functions.first().cloned()).unwrap_or_default();
        assert_eq!(of(&allowed, "https://a.docs.example.com"), "two");
        assert_eq!(of(&allowed, "https://b.docs.example.com"), "docs");
        assert_eq!(of(&allowed, "https://docs.example.com"), "all");
        assert_eq!(of(&allowed, "https://example.com"), "");
        // Taken back by the name it was given by.
        assert!(allowed.set(read("https://a.docs.example.com").unwrap(), None));
        assert_eq!(of(&allowed, "https://a.docs.example.com"), "docs");
        for i in 0..MOST_SITES - 2 {
            assert!(allowed.set(read(&format!("https://s{i}.org")).unwrap(), given("f")));
        }
        assert!(!allowed.set(read("https://one.more").unwrap(), given("f")));
        assert!(allowed.set(read("https://s0.org").unwrap(), given("g")) && allowed.set(read("https://no.org").unwrap(), None));
    }

    #[test]
    fn the_origin_of_an_address() {
        assert_eq!(origin("HTTP://LocalHost:80/a?b#c").as_deref(), Some("http://localhost"));
        assert_eq!(origin(" https://Example.com?é").as_deref(), Some("https://example.com"));
        assert_eq!(origin("https://ada@example.com/"), None);
        assert_eq!(origin("http://"), None);
        assert_eq!(origin("a"), None);
    }
}

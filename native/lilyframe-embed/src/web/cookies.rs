//! A view's cookies, in memory: RFC 6265 as browsers apply it today (6265bis). Who asks, and how they stand to the site, is
//! `answer`'s to say.
//!
//! There is no list of public suffixes here, so a cookie for a whole domain (`Domain=example.com`) is kept for the host that
//! set it alone: else `a.github.io` could set one for `b.github.io`.

use std::collections::HashMap;

use super::net::{self, Host, Url};

const MOST_BYTES: usize = 4096;
const MOST_ATTRIBUTE: usize = 1024;
const MOST_OF_A_HOST: usize = 180;
const MOST: usize = 3000;
/// A cookie lives 400 days at most, in seconds.
const LONGEST_LIFE: u64 = 400 * 24 * 3600;
/// For so long after it was set, a cookie that says no SameSite goes with a form posted from another site too (a payment
/// that comes back).
const YOUNG: u64 = 120;

/// How a request, or a script, stands to the site of the address it is for: the nearest last.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum Near {
    /// Of another site.
    Cross,
    /// The view is taken there from another site by a method that changes something.
    LaxUnsafe,
    /// The view is taken there from another site.
    Lax,
    Strict,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum SameSite {
    Unsaid,
    None,
    Lax,
    Strict,
}

#[derive(Debug)]
struct Cookie {
    name: String,
    value: String,
    host: Host,
    path: String,
    secure: bool,
    http_only: bool,
    same_site: SameSite,
    /// In seconds since 1970; None: until the view goes.
    expires: Option<u64>,
    created: u64,
    /// The order they came in.
    number: u64,
}

#[derive(Default)]
pub struct Jar {
    cookies: Vec<Cookie>,
    came: u64,
}

/// Whether a Secure cookie may go there: https, or this very machine.
fn safe(url: &Url) -> bool {
    url.secure() || net::is_loopback(url)
}

fn path_of(url: &Url) -> &str {
    url.path.split('?').next().unwrap_or("/")
}

fn path_matches(asked: &str, path: &str) -> bool {
    asked.strip_prefix(path).is_some_and(|rest| rest.is_empty() || path.ends_with('/') || rest.starts_with('/'))
}

fn starts_as(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

impl Jar {
    /// The cookies sent to an address, as one header, or as `document.cookie` (`script`: without the HttpOnly ones).
    pub fn header(&self, to: &Url, near: Near, script: bool, now: u64) -> String {
        let (path, safe) = (path_of(to), safe(to));
        let mut found: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| {
                c.host == to.host
                    && c.expires.is_none_or(|at| at > now)
                    && path_matches(path, &c.path)
                    && (safe || !c.secure)
                    && !(script && c.http_only)
                    && match c.same_site {
                        SameSite::None => true,
                        SameSite::Strict => near == Near::Strict,
                        SameSite::Unsaid if now.saturating_sub(c.created) <= YOUNG => near >= Near::LaxUnsafe,
                        SameSite::Lax | SameSite::Unsaid => near >= Near::Lax,
                    }
            })
            .collect();
        found.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then(a.number.cmp(&b.number)));
        let mut out = String::new();
        for cookie in found {
            if !out.is_empty() {
                out.push_str("; ");
            }
            if !cookie.name.is_empty() {
                out.push_str(&cookie.name);
                out.push('=');
            }
            out.push_str(&cookie.value);
        }
        out
    }

    /// One line of Set-Cookie, or what a script gives `document.cookie`, from the address `at`. What breaks a rule is
    /// dropped without a word, as browsers do.
    pub fn set(&mut self, at: &Url, near: Near, line: &str, script: bool, now: u64) {
        let Some(mut new) = read(at, line, script, now) else { return };
        // (A request of another site's page sets only a cookie that says it is meant for that.)
        if new.same_site != SameSite::None && near < Near::Lax {
            return;
        }
        self.cookies.retain(|c| c.expires.is_none_or(|at| at > now));
        // (http does not write over, nor hide, what https set.)
        let hides = |c: &Cookie| c.secure && c.name == new.name && c.host == new.host && path_matches(&new.path, &c.path);
        if !safe(at) && self.cookies.iter().any(hides) {
            return;
        }
        let same = |c: &Cookie| c.name == new.name && c.host == new.host && c.path == new.path;
        if let Some(i) = self.cookies.iter().position(same) {
            if script && self.cookies[i].http_only {
                return;
            }
            let old = self.cookies.remove(i);
            new.number = old.number;
            if old.value == new.value {
                new.created = old.created;
            }
        } else {
            self.came += 1;
            new.number = self.came;
        }
        // (A date that is past takes the cookie away.)
        if new.expires.is_some_and(|at| at <= now) {
            return;
        }
        let host = new.host.clone();
        self.cookies.push(new);
        if self.cookies.iter().filter(|c| c.host == host).count() > MOST_OF_A_HOST {
            self.drop_oldest(|c| c.host == host);
        }
        // (Of the site that has the most: one that sets thousands, a name before its own each time, empties itself alone.)
        if self.cookies.len() > MOST {
            let mut sites: HashMap<String, usize> = HashMap::new();
            self.cookies.iter().for_each(|c| *sites.entry(site(&c.host)).or_default() += 1);
            let most = sites.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0))).map(|(site, _)| site);
            self.drop_oldest(|c| most.as_ref().is_some_and(|most| site(&c.host) == *most));
        }
    }

    fn drop_oldest(&mut self, of: impl Fn(&Cookie) -> bool) {
        let oldest = self.cookies.iter().enumerate().filter(|(_, c)| of(c)).min_by_key(|(_, c)| c.number);
        if let Some(i) = oldest.map(|(i, _)| i) {
            self.cookies.remove(i);
        }
    }
}

/// The site of a host, for counting: the last two parts of its name. (`co.uk`'s are one so, without a list of public suffixes:
/// they make room among themselves, sooner than others.)
fn site(host: &Host) -> String {
    match host {
        Host::Domain(name) => {
            let dots: Vec<usize> = name.match_indices('.').map(|(i, _)| i).collect();
            name[dots.len().checked_sub(2).map_or(0, |i| dots[i] + 1)..].to_owned()
        }
        address => address.text(),
    }
}

fn read(at: &Url, line: &str, script: bool, now: u64) -> Option<Cookie> {
    if line.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7F) {
        return None;
    }
    let mut parts = line.split(';');
    let pair = parts.next()?;
    let (name, value) = pair.split_once('=').map_or(("", pair.trim()), |(name, value)| (name.trim(), value.trim()));
    if (name.is_empty() && value.is_empty()) || name.len() + value.len() > MOST_BYTES {
        return None;
    }
    let (mut path, mut domain, mut age, mut date) = (None, None, None, None);
    let (mut secure, mut http_only, mut same_site) = (false, false, SameSite::Unsaid);
    for part in parts {
        let (key, value) = part.split_once('=').map_or((part.trim(), ""), |(key, value)| (key.trim(), value.trim()));
        if value.len() > MOST_ATTRIBUTE {
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "path" => path = Some(value).filter(|p| p.starts_with('/')),
            "domain" => domain = Some(value.strip_prefix('.').unwrap_or(value)).filter(|d| !d.is_empty()),
            "max-age" => {
                let digits = value.strip_prefix('-').unwrap_or(value);
                if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                    age = Some(if value.starts_with('-') { 0 } else { digits.parse().unwrap_or(LONGEST_LIFE) });
                }
            }
            "expires" => date = seconds_of(value).or(date),
            "secure" => secure = true,
            "httponly" => http_only = true,
            "samesite" => {
                same_site = match value.to_ascii_lowercase().as_str() {
                    "strict" => SameSite::Strict,
                    "lax" => SameSite::Lax,
                    "none" => SameSite::None,
                    _ => SameSite::Unsaid,
                }
            }
            _ => {}
        }
    }
    if (script && http_only) || (secure && !safe(at)) || (same_site == SameSite::None && !secure) {
        return None;
    }
    let not_whole_host = !secure || domain.is_some() || path != Some("/");
    if (starts_as(name, "__Host-") && not_whole_host) || (starts_as(name, "__Secure-") && !secure) {
        return None;
    }
    // (One without a name must not look like one of these: the header it goes in has its text only.)
    if name.is_empty() && (starts_as(value, "__Host-") || starts_as(value, "__Secure-")) {
        return None;
    }
    if let Some(domain) = domain {
        let (host, domain) = (at.host.connect_text(), domain.to_ascii_lowercase());
        let under = matches!(at.host, Host::Domain(_)) && host.strip_suffix(&domain).is_some_and(|rest| rest.ends_with('.'));
        if host != domain && !under {
            return None;
        }
    }
    let path = path.map(str::to_owned).unwrap_or_else(|| {
        let asked = path_of(at);
        asked[..asked.rfind('/').unwrap_or(0).max(1)].to_owned()
    });
    let life = |seconds: u64| now.saturating_add(seconds.min(LONGEST_LIFE));
    let expires = age.map(|a| if a == 0 { 0 } else { life(a) }).or(date.map(|d: u64| d.min(life(LONGEST_LIFE))));
    let (name, value, host) = (name.to_owned(), value.to_owned(), at.host.clone());
    Some(Cookie { name, value, host, path, secure, http_only, same_site, expires, created: now, number: 0 })
}

/// A cookie's date as RFC 6265 reads it (5.1.1): its pieces wherever they are, in seconds since 1970; before it, 0.
fn seconds_of(text: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let (mut time, mut day, mut month, mut year) = (None, None, None, None);
    let apart = |c: char| !(c.is_ascii_alphanumeric() || c == ':' || !c.is_ascii());
    for word in text.split(apart).filter(|w| !w.is_empty()) {
        let digits = word.bytes().take_while(u8::is_ascii_digit).count();
        if time.is_none() && word.contains(':') {
            let mut parts = word.splitn(3, ':').map(|p| {
                let digits = p.bytes().take_while(u8::is_ascii_digit).count();
                p[..digits].parse::<u64>().ok().filter(|_| (1..=2).contains(&digits))
            });
            if let (Some(Some(h)), Some(Some(m)), Some(Some(s))) = (parts.next(), parts.next(), parts.next()) {
                time = Some((h, m, s));
                continue;
            }
        }
        if day.is_none() && (1..=2).contains(&digits) {
            day = word[..digits].parse::<u64>().ok();
        } else if let Some(found) = word.get(..3).filter(|_| month.is_none()).map(str::to_ascii_lowercase)
            && let Some(at) = MONTHS.iter().position(|m| *m == found)
        {
            month = Some(at as u64 + 1);
        } else if year.is_none() && (2..=4).contains(&digits) {
            year = word[..digits].parse::<u64>().ok();
        }
    }
    let ((h, m, s), day, month, year) = (time?, day?, month?, year?);
    let year = match year {
        70..=99 => year + 1900,
        0..=69 => year + 2000,
        _ => year,
    };
    if !(1..=31).contains(&day) || year < 1601 || h > 23 || m > 59 || s > 59 {
        return None;
    }
    // The days since 1970 (a year that begins in March has its odd day last).
    let (y, shifted) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * shifted + 2) / 5 + day - 1;
    Some(days.checked_sub(719_468).map_or(0, |days| days * 86_400 + h * 3600 + m * 60 + s))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn jar(at: &str, lines: &[&str]) -> Jar {
        let mut jar = Jar::default();
        lines.iter().for_each(|line| jar.set(&url(at), Near::Strict, line, false, NOW));
        jar
    }

    fn sent(jar: &Jar, to: &str, near: Near) -> String {
        jar.header(&url(to), near, false, NOW)
    }

    #[test]
    fn a_cookie_goes_to_its_host_and_its_path() {
        let jar = jar(
            "https://a.example.com/shop/cart?x=/y/",
            &["one=1", "two=2; Path=/", "three=3; Path=/shop/cart", "four=4; path=here"],
        );
        assert_eq!(sent(&jar, "https://a.example.com/shop/cart", Near::Strict), "three=3; one=1; four=4; two=2");
        assert_eq!(sent(&jar, "https://a.example.com:8443/shop", Near::Strict), "one=1; four=4; two=2");
        assert_eq!(sent(&jar, "https://a.example.com/shopping", Near::Strict), "two=2");
        for other in [
            "https://example.com/shop/",
            "https://b.a.example.com/shop/",
            "https://b.example.com/",
            "https://evil-a.example.com/",
        ] {
            assert_eq!(sent(&jar, other, Near::Strict), "", "{other}");
        }
    }

    #[test]
    fn a_domain_is_its_hosts_alone_or_refused() {
        let jar = jar(
            "https://a.example.com/",
            &[
                "up=1; Domain=.example.com",
                "own=2; Domain=a.example.com",
                "no=3; Domain=b.example.com",
                "no=4; Domain=ple.com",
                "no=5; Domain=x.a.example.com",
            ],
        );
        assert_eq!(sent(&jar, "https://a.example.com/", Near::Strict), "up=1; own=2");
        assert_eq!(sent(&jar, "https://example.com/", Near::Strict), "", "no list of public suffixes: not for the whole domain");
        let ip = super::tests::jar("http://10.0.0.1/", &["a=1; Domain=0.0.1", "b=2; Domain=10.0.0.1"]);
        assert_eq!(sent(&ip, "http://10.0.0.1/", Near::Strict), "b=2");
    }

    #[test]
    fn secure_and_the_names_that_promise_something() {
        let mut jar = jar("https://a.test/", &["s=1; Secure", "p=2"]);
        assert_eq!(sent(&jar, "http://a.test/", Near::Strict), "p=2");
        jar.set(&url("http://a.test/x/y"), Near::Strict, "s=stolen; Path=/x", false, NOW);
        jar.set(&url("http://a.test/"), Near::Strict, "s=stolen", false, NOW);
        jar.set(&url("http://a.test/"), Near::Strict, "t=3; Secure", false, NOW);
        assert_eq!(sent(&jar, "https://a.test/x/", Near::Strict), "s=1; p=2");
        assert_eq!(
            sent(&super::tests::jar("http://localhost:3000/", &["s=1; Secure"]), "http://localhost/", Near::Strict),
            "s=1"
        );
        for refused in [
            "__Host-a=1; Path=/",
            "__Host-a=1; Secure",
            "__Host-a=1; Secure; Path=/x",
            "__Host-a=1; Secure; Path=/; Domain=a.test",
            "__host-a=1; Path=/",
            "__Secure-a=1",
            "=__Host-a=1; Secure; Path=/",
            "__Secure-a; Secure",
            "a=1; SameSite=None",
        ] {
            assert_eq!(sent(&super::tests::jar("https://a.test/", &[refused]), "https://a.test/", Near::Strict), "", "{refused}");
        }
        assert_eq!(
            sent(&super::tests::jar("https://a.test/", &["__Host-a=1; Secure; Path=/"]), "https://a.test/", Near::Strict),
            "__Host-a=1"
        );
    }

    #[test]
    fn a_script_neither_reads_nor_writes_an_http_only_one() {
        let mut jar = jar("https://a.test/", &["secret=1; HttpOnly", "seen=2"]);
        let at = url("https://a.test/");
        jar.set(&at, Near::Strict, "secret=forged", true, NOW);
        jar.set(&at, Near::Strict, "secret=; Max-Age=0", true, NOW);
        jar.set(&at, Near::Strict, "mine=3; HttpOnly", true, NOW);
        assert_eq!(jar.header(&at, Near::Strict, true, NOW), "seen=2");
        assert_eq!(jar.header(&at, Near::Strict, false, NOW), "secret=1; seen=2");
    }

    #[test]
    fn same_site_says_with_which_requests_it_goes() {
        let mut jar = jar(
            "https://a.test/",
            &["s=1; SameSite=Strict", "l=2; SameSite=Lax", "u=3", "n=4; SameSite=None; Secure", "w=5; SameSite=what"],
        );
        assert_eq!(sent(&jar, "https://a.test/", Near::Strict), "s=1; l=2; u=3; n=4; w=5");
        assert_eq!(sent(&jar, "https://a.test/", Near::Lax), "l=2; u=3; n=4; w=5");
        assert_eq!(sent(&jar, "https://a.test/", Near::LaxUnsafe), "u=3; n=4; w=5");
        assert_eq!(jar.header(&url("https://a.test/"), Near::LaxUnsafe, false, NOW + YOUNG + 1), "n=4");
        assert_eq!(sent(&jar, "https://a.test/", Near::Cross), "n=4");
        for line in ["s=x; SameSite=Strict", "l=x; SameSite=Lax", "u=x", "new=x"] {
            jar.set(&url("https://a.test/"), Near::Cross, line, false, NOW);
        }
        jar.set(&url("https://a.test/"), Near::Cross, "n=6; SameSite=None; Secure", false, NOW);
        assert_eq!(sent(&jar, "https://a.test/", Near::Strict), "s=1; l=2; u=3; n=6; w=5");
    }

    #[test]
    fn it_ends_when_it_says_and_after_400_days() {
        let mut jar = jar(
            "https://a.test/",
            &[
                "a=1; Max-Age=10",
                "b=2; Expires=Wed, 21 Oct 2037 07:28:00 GMT",
                "c=3; Max-Age=0",
                "d=4; Max-Age=5; Expires=Wed, 21 Oct 2037 07:28:00 GMT",
                "e=5",
            ],
        );
        let at = |jar: &Jar, when| jar.header(&url("https://a.test/"), Near::Strict, false, when);
        assert_eq!(at(&jar, NOW + 4), "a=1; b=2; d=4; e=5");
        assert_eq!(at(&jar, NOW + 5), "a=1; b=2; e=5");
        assert_eq!(at(&jar, NOW + LONGEST_LIFE - 1), "b=2; e=5");
        assert_eq!(at(&jar, NOW + LONGEST_LIFE), "e=5");
        jar.set(&url("https://a.test/"), Near::Strict, "e=; Expires=Thu, 01 Jan 1970 00:00:00 GMT", false, NOW);
        jar.set(&url("https://a.test/"), Near::Strict, "a=9; Max-Age=99999999999999999999999", false, NOW);
        assert_eq!(at(&jar, NOW + 100), "a=9; b=2");
    }

    #[test]
    fn dates_as_servers_write_them() {
        for text in [
            "Wed, 21 Oct 2037 07:28:00 GMT",
            "Wed, 21-Oct-2037 07:28:00 GMT",
            "Wednesday, 21-Oct-37 07:28:00 GMT",
            "Wed Oct 21 07:28:00 2037",
            "21 October 2037 7:28:0",
        ] {
            assert_eq!(seconds_of(text), Some(2_139_722_880), "{text}");
        }
        assert_eq!(seconds_of("Thu, 01 Jan 1970 00:00:01 GMT"), Some(1));
        assert_eq!(seconds_of("Mon, 01 Jan 1900 00:00:00 GMT"), Some(0));
        assert_eq!(seconds_of("Tue, 29 Feb 2028 12:00:00 GMT"), Some(1_835_438_400));
        for none in [
            "",
            "0",
            "yesterday",
            "Wed, 21 Oct 2037",
            "32 Oct 2037 07:28:00",
            "21 Oct 2037 25:00:00",
            "é: 21 Oct 2037",
            "21 Oct 2037 1:2",
        ] {
            assert_eq!(seconds_of(none), None, "{none}");
        }
    }

    #[test]
    fn what_a_site_may_keep_has_an_end() {
        let mut jar = Jar::default();
        let host = |h: usize| url(&format!("https://h{h}.test/"));
        (0..400).for_each(|i| jar.set(&host(0), Near::Strict, &format!("c{i}=1"), false, NOW));
        assert_eq!(jar.cookies.len(), MOST_OF_A_HOST);
        assert!(jar.cookies.iter().any(|c| c.name == "c399") && !jar.cookies.iter().any(|c| c.name == "c0"));
        (0..40).for_each(|h| (0..100).for_each(|i| jar.set(&host(h), Near::Strict, &format!("c{i}=1"), false, NOW)));
        assert_eq!(jar.cookies.len(), MOST);
        // A site with a name for each of its cookies makes room by itself: another one's, older than all of them, stay.
        let mut jar = Jar::default();
        jar.set(&host(0), Near::Strict, "mine=1", false, NOW);
        let many = |n: usize| url(&format!("https://n{n}.evil.example/"));
        (0..MOST + 50).for_each(|n| jar.set(&many(n), Near::Strict, "a=1", false, NOW));
        assert_eq!((jar.cookies.len(), jar.header(&host(0), Near::Strict, false, NOW).as_str()), (MOST, "mine=1"));
        assert_eq!(jar.header(&many(0), Near::Strict, false, NOW), "");
        assert_eq!(["a.b.c.d", "c.d", "d", "a.co.uk"].map(|name| site(&Host::Domain(name.into()))), ["c.d", "c.d", "d", "co.uk"]);
        let mut jar = Jar::default();
        let big = format!("big={}", "x".repeat(MOST_BYTES));
        jar.set(&host(50), Near::Strict, &big, false, NOW);
        jar.set(&host(50), Near::Strict, "bad=a\r\nX: y", false, NOW);
        assert_eq!(jar.header(&host(50), Near::Strict, false, NOW), "");
    }
}

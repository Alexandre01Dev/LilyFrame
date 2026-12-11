//! The web views' cookies: one jar for the process, as WebView2 keeps one per user data folder. Filled by the app's
//! answers (`Set-Cookie`), by the pages' scripts (`document.cookie`) and by the app (`ICoreWebView2CookieManager`);
//! read back by the pages' scripts, put on the requests the app is asked (`Cookie`) and listed for the app. Kept in
//! the user data folder the app named (`unbound-webview2-cookies.json`), its session cookies left out, as a browser
//! keeps them; none kept without a folder.
//!
//! RFC 6265's rules, those a browser applies on a page's own requests: a host-only cookie for its host alone, a
//! domain's for it and its subdomains, a path's for it and below it, a secure one for https (and http://localhost) only,
//! an HttpOnly one neither read nor set by scripts, an expired one dropped. Not done: the public suffix list (a domain
//! cookie for `com` is refused only as a name without a dot), SameSite's checks across sites (a web view's requests all
//! come from its own page), and the limits of count and size.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// The domain, lower case, without a leading dot.
    pub domain: String,
    pub host_only: bool,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    /// Seconds since 1970, None for a session cookie.
    pub expires: Option<f64>,
    /// 0 None, 1 Lax, 2 Strict (WebView2's COREWEBVIEW2_COOKIE_SAME_SITE_KIND).
    pub same_site: i32,
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

impl Cookie {
    fn expired(&self, at: f64) -> bool {
        self.expires.is_some_and(|e| e <= at)
    }

    /// Whether the cookie goes with a request of `url`.
    pub fn matches(&self, url: &url::Url) -> bool {
        let Some(host) = url.host_str().map(str::to_ascii_lowercase) else { return false };
        let domain_ok = if self.host_only { host == self.domain } else { domain_match(&host, &self.domain) };
        let secure_ok = !self.secure || url.scheme() == "https" || host == "localhost" || host == "127.0.0.1";
        domain_ok && secure_ok && path_match(url.path(), &self.path)
    }

    /// As the app reads it: the domain with its leading dot for a domain cookie, as Chromium says it.
    pub fn shown_domain(&self) -> String {
        if self.host_only { self.domain.clone() } else { format!(".{}", self.domain) }
    }
}

/// RFC 6265 5.1.3.
fn domain_match(host: &str, domain: &str) -> bool {
    host == domain || (host.ends_with(domain) && host[..host.len() - domain.len()].ends_with('.') && host.parse::<std::net::IpAddr>().is_err())
}

/// RFC 6265 5.1.4.
fn path_match(request: &str, path: &str) -> bool {
    let request = if request.is_empty() { "/" } else { request };
    request == path || (request.starts_with(path) && (path.ends_with('/') || request[path.len()..].starts_with('/')))
}

/// RFC 6265 5.1.4's default path: the request's path up to its last `/`.
fn default_path(url: &url::Url) -> String {
    let p = url.path();
    match p.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => p[..i].into(),
    }
}

#[derive(Default)]
pub struct Jar {
    cookies: Vec<Cookie>,
    file: Option<PathBuf>,
}

impl Jar {
    /// A `Set-Cookie` line from `url`'s answer (`script` false) or a script's `document.cookie = line` (`script`
    /// true). Whether it was taken.
    pub fn set_line(&mut self, url: &url::Url, line: &str, script: bool, at: f64) -> bool {
        let Some(cookie) = parse(url, line, at) else { return false };
        if script && cookie.http_only {
            return false;
        }
        self.put(cookie, script, at)
    }

    /// A cookie stored (replacing the one of its name, domain and path; an expired one only removes it). A script never
    /// replaces an HttpOnly cookie.
    pub fn put(&mut self, cookie: Cookie, script: bool, at: f64) -> bool {
        let same = |c: &Cookie| c.name == cookie.name && c.domain == cookie.domain && c.path == cookie.path;
        if script && self.cookies.iter().any(|c| same(c) && c.http_only) {
            return false;
        }
        self.cookies.retain(|c| !same(c));
        if !cookie.expired(at) {
            self.cookies.push(cookie);
        }
        true
    }

    /// The cookies that go with a request of `url`, longest path first then oldest (RFC 6265 5.4), expired ones dropped;
    /// HttpOnly ones left out for a script.
    pub fn for_url(&mut self, url: &url::Url, script: bool, at: f64) -> Vec<Cookie> {
        self.cookies.retain(|c| !c.expired(at));
        let mut found: Vec<(usize, Cookie)> =
            self.cookies.iter().enumerate().filter(|(_, c)| c.matches(url) && !(script && c.http_only)).map(|(i, c)| (i, c.clone())).collect();
        found.sort_by(|(ia, a), (ib, b)| b.path.len().cmp(&a.path.len()).then(ia.cmp(ib)));
        found.into_iter().map(|(_, c)| c).collect()
    }

    /// `name=value; …` for a request of `url` (a `Cookie` header, or `document.cookie` for a script).
    pub fn header(&mut self, url: &url::Url, script: bool, at: f64) -> String {
        self.for_url(url, script, at).iter().map(|c| format!("{}={}", c.name, c.value)).collect::<Vec<_>>().join("; ")
    }

    pub fn all(&mut self, at: f64) -> Vec<Cookie> {
        self.cookies.retain(|c| !c.expired(at));
        self.cookies.clone()
    }

    pub fn remove_where(&mut self, gone: impl Fn(&Cookie) -> bool) {
        self.cookies.retain(|c| !gone(c));
    }

    /// The file the jar is kept in, and what it held.
    pub fn keep_in(&mut self, file: PathBuf, at: f64) {
        let items = std::fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
        if let Some(Value::Array(items)) = items {
            for item in items {
                if let Some(c) = from_json(&item) {
                    self.put(c, false, at);
                }
            }
        }
        self.file = Some(file);
    }

    /// The jar written to its file (its persistent cookies; nothing without a file).
    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        let kept: Vec<Value> = self.cookies.iter().filter(|c| c.expires.is_some()).map(to_json).collect();
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, Value::Array(kept).to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, file);
        }
    }
}

fn to_json(c: &Cookie) -> Value {
    json!({ "name": c.name, "value": c.value, "domain": c.domain, "hostOnly": c.host_only, "path": c.path, "secure": c.secure,
            "httpOnly": c.http_only, "expires": c.expires, "sameSite": c.same_site })
}

fn from_json(v: &Value) -> Option<Cookie> {
    Some(Cookie {
        name: v.get("name")?.as_str()?.into(),
        value: v.get("value")?.as_str()?.into(),
        domain: v.get("domain")?.as_str()?.into(),
        host_only: v.get("hostOnly")?.as_bool()?,
        path: v.get("path")?.as_str()?.into(),
        secure: v.get("secure")?.as_bool()?,
        http_only: v.get("httpOnly")?.as_bool()?,
        expires: v.get("expires").and_then(Value::as_f64),
        same_site: v.get("sameSite").and_then(Value::as_i64).unwrap_or(1) as i32,
    })
}

/// RFC 6265 5.2: a `Set-Cookie` line as `url` sets it. None for a line with no name=value, or a Domain the host is not
/// in.
pub fn parse(url: &url::Url, line: &str, at: f64) -> Option<Cookie> {
    let host = url.host_str()?.to_ascii_lowercase();
    let mut parts = line.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    if name.is_empty() {
        return None;
    }
    let mut c = Cookie {
        name: name.into(),
        value: value.into(),
        domain: host.clone(),
        host_only: true,
        path: default_path(url),
        secure: false,
        http_only: false,
        expires: None,
        same_site: 1,
    };
    let mut max_age: Option<f64> = None;
    let mut expires: Option<f64> = None;
    for attr in parts {
        let (k, v) = attr.split_once('=').map_or((attr.trim(), ""), |(k, v)| (k.trim(), v.trim()));
        match k.to_ascii_lowercase().as_str() {
            "domain" if !v.is_empty() => {
                let d = v.trim_start_matches('.').to_ascii_lowercase();
                if !domain_match(&host, &d) || !d.contains('.') && d != "localhost" {
                    return None;
                }
                c.domain = d;
                c.host_only = false;
            }
            "path" if v.starts_with('/') => c.path = v.into(),
            "secure" => c.secure = true,
            "httponly" => c.http_only = true,
            "max-age" => max_age = v.parse::<i64>().ok().map(|s| if s <= 0 { 0.0 } else { at + s as f64 }),
            "expires" => expires = http_date(v),
            "samesite" => {
                c.same_site = match v.to_ascii_lowercase().as_str() {
                    "none" => 0,
                    "strict" => 2,
                    _ => 1,
                }
            }
            _ => {}
        }
    }
    c.expires = max_age.or(expires);
    Some(c)
}

/// An HTTP date (`Wed, 21 Oct 2015 07:28:00 GMT`, and the RFC 850 and asctime forms' parts in any order, as RFC 6265
/// 5.1.1 reads them) as seconds since 1970.
fn http_date(text: &str) -> Option<f64> {
    let (mut day, mut month, mut year, mut time) = (None, None, None, None);
    for token in text.split(|c: char| !c.is_ascii_alphanumeric() && c != ':').filter(|t| !t.is_empty()) {
        if time.is_none() && token.contains(':') {
            let mut p = token.split(':').map(|n| n.parse::<u32>().ok());
            if let (Some(Some(h)), Some(Some(m)), Some(Some(s))) = (p.next(), p.next(), p.next()) {
                time = Some((h, m, s));
                continue;
            }
        }
        if month.is_none() && token.len() >= 3 {
            let names = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
            if let Some(i) = names.iter().position(|n| token[..3].eq_ignore_ascii_case(n)) {
                month = Some(i as u32 + 1);
                continue;
            }
        }
        if let Ok(n) = token.parse::<i32>() {
            if day.is_none() && token.len() <= 2 {
                day = Some(n as u32);
            } else if year.is_none() && (token.len() == 2 || token.len() == 4) {
                year = Some(if n < 70 { n + 2000 } else if n < 100 { n + 1900 } else { n });
            }
        }
    }
    let (d, m, y, (hh, mm, ss)) = (day?, month?, year?, time?);
    if !(1..=31).contains(&d) || y < 1601 || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    // Days since 1970 (Howard Hinnant's days_from_civil).
    let (y, m) = (if m <= 2 { y - 1 } else { y } as i64, m as i64);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days * 86400 + hh as i64 * 3600 + mm as i64 * 60 + ss as i64) as f64)
}

static JAR: Mutex<Option<Jar>> = Mutex::new(None);

/// The process's jar.
pub fn with<R>(f: impl FnOnce(&mut Jar) -> R) -> R {
    let mut jar = JAR.lock().unwrap_or_else(|e| e.into_inner());
    f(jar.get_or_insert_with(Jar::default))
}

/// The jar kept in the user data folder the app named (the first environment's).
pub fn keep_in(user_data: &Path) {
    if user_data.as_os_str().is_empty() || std::fs::create_dir_all(user_data).is_err() {
        return;
    }
    with(|jar| {
        if jar.file.is_none() {
            jar.keep_in(user_data.join("unbound-webview2-cookies.json"), now());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> url::Url {
        url::Url::parse(s).unwrap()
    }

    #[test]
    fn a_page_reads_what_it_and_its_server_set() {
        let mut jar = Jar::default();
        let at = 1_000_000.0;
        let page = u("http://app.localhost/a/page.html");
        assert!(jar.set_line(&page, "sid=1; HttpOnly; Path=/", false, at));
        assert!(jar.set_line(&page, "theme=dark", true, at));
        assert!(!jar.set_line(&page, "x=1; HttpOnly", true, at), "a script sets no HttpOnly cookie");
        assert!(!jar.set_line(&page, "sid=2; Path=/", true, at), "nor replaces one");
        assert_eq!(jar.header(&page, true, at), "theme=dark");
        assert_eq!(jar.header(&page, false, at), "theme=dark; sid=1", "the longer path first");
        assert_eq!(jar.header(&u("http://app.localhost/b/"), false, at), "sid=1", "theme's path is /a");
        assert_eq!(jar.header(&u("http://other.localhost/"), false, at), "");
    }

    #[test]
    fn domains_paths_secure_and_expiry() {
        let mut jar = Jar::default();
        let at = 1_000_000.0;
        let page = u("https://www.example.com/");
        assert!(jar.set_line(&page, "d=1; Domain=.example.com", false, at));
        assert!(!jar.set_line(&page, "e=1; Domain=other.com", false, at), "a domain the host is not in");
        assert!(!jar.set_line(&page, "f=1; Domain=com", false, at), "no domain cookie for a bare name");
        assert!(jar.set_line(&page, "s=1; Secure", false, at));
        assert!(jar.set_line(&page, "t=1; Max-Age=10", false, at));
        assert_eq!(jar.header(&u("https://api.example.com/"), false, at), "d=1");
        assert_eq!(jar.header(&u("http://www.example.com/"), false, at), "d=1; t=1", "no secure cookie on http");
        assert_eq!(jar.header(&u("https://www.example.com/"), false, at + 11.0), "d=1; s=1", "t expired");
        assert!(jar.set_line(&page, "d=gone; Domain=example.com; Max-Age=0", false, at));
        assert_eq!(jar.header(&u("https://api.example.com/"), false, at), "", "Max-Age=0 removes it");
    }

    #[test]
    fn http_dates() {
        assert_eq!(http_date("Wed, 21 Oct 2015 07:28:00 GMT"), Some(1445412480.0));
        assert_eq!(http_date("Thursday, 01-Jan-70 00:00:01 GMT"), Some(1.0));
        assert_eq!(http_date("nonsense"), None);
        let c = parse(&u("http://a.localhost/"), "a=1; Expires=Wed, 21 Oct 2015 07:28:00 GMT", 0.0).unwrap();
        assert_eq!(c.expires, Some(1445412480.0));
    }

    #[test]
    fn kept_in_a_file_without_session_cookies() {
        let dir = std::env::temp_dir().join(format!("unbound-webview2-cookies-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("c.json");
        let at = now();
        let page = u("http://app.localhost/");
        let mut jar = Jar::default();
        jar.keep_in(file.clone(), at);
        jar.set_line(&page, "kept=1; Max-Age=3600", false, at);
        jar.set_line(&page, "session=1", false, at);
        jar.save();
        let mut again = Jar::default();
        again.keep_in(file.clone(), at);
        assert_eq!(again.header(&page, false, at), "kept=1");
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&dir);
    }
}

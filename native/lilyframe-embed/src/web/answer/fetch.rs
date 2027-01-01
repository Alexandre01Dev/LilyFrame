//! The way of one request through the web, one hop after the other: whether it may be asked, with which cookies, and who may
//! read the answer. The rules are Fetch's; the bridge's `cors.rs` has those for what carries no cookies, the rest is here.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::super::cookies::Near;
use super::super::net::cors::{self, Crossing, Passed};
use super::csp::Policies;
use super::orb;
use super::super::net::{self, Ask, Body, Got, Head, Host, Reach, Url};
use super::Web;

const MOST_REDIRECTS: usize = 20;
const LONGEST_REFERRER: usize = 4096;

/// What a document says of itself to where its requests go. Only what says less than the usual is told apart.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Policy {
    /// strict-origin-when-cross-origin.
    #[default]
    Usual,
    Origin,
    SameOrigin,
    Nothing,
}

impl Policy {
    /// Referrer-Policy's value, or an iframe's `referrerpolicy`: the last word that is one.
    pub fn read(text: &str) -> Option<Policy> {
        text.rsplit(',').find_map(|word| match word.trim().to_ascii_lowercase().as_str() {
            "no-referrer" => Some(Policy::Nothing),
            "same-origin" => Some(Policy::SameOrigin),
            "origin" | "strict-origin" => Some(Policy::Origin),
            "strict-origin-when-cross-origin" | "origin-when-cross-origin" | "no-referrer-when-downgrade" | "unsafe-url" => {
                Some(Policy::Usual)
            }
            _ => None,
        })
    }

    pub fn of(head: &Head) -> Policy {
        head.header("referrer-policy").and_then(Policy::read).unwrap_or_default()
    }

    fn referrer(self, from: &Url, to: &Url) -> Option<String> {
        let same = from.origin() == to.origin();
        if (from.secure() && !to.secure()) || self == Policy::Nothing || (self == Policy::SameOrigin && !same) {
            return None;
        }
        let whole = from.href();
        let whole = Some(whole).filter(|w| same && self != Policy::Origin && w.len() <= LONGEST_REFERRER);
        Some(whole.unwrap_or_else(|| format!("{}/", from.origin())))
    }
}

/// Who asks, by the library's own record and never by what the message says.
#[derive(Debug, Clone)]
pub struct Asker {
    /// `null`: an opaque one.
    pub origin: String,
    /// None: it says nothing of itself.
    pub address: Option<Url>,
    pub policy: Policy,
    /// What its document's Content-Security-Policy lets it ask for.
    pub policies: Arc<Policies>,
    /// The page, and the frames down to the one that asks.
    pub chain: Vec<Url>,
    /// One of them has no origin: of no site.
    pub apart: bool,
    /// One of them came by https: nothing by http.
    pub secure: bool,
    /// Where the application itself took the view, when that is this machine or the local network: this asker's own origin.
    pub home: Option<Url>,
}

fn of_a_site(a: &Url, b: &Url) -> bool {
    a.scheme == b.scheme && a.host == b.host
}

impl Asker {
    /// How it stands to the site of `to`, for the cookies: every frame up to the page counts.
    pub fn near(&self, to: &Url) -> Near {
        if !self.apart && self.chain.iter().all(|at| of_a_site(at, to)) { Near::Strict } else { Near::Cross }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Navigate,
    Cors,
    NoCors,
    SameOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Credentials {
    Omit,
    SameOrigin,
    Include,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Destination {
    Document,
    Frame,
    Script,
    Worker,
    Style,
    Image,
    Font,
    Media,
    /// A script's own request.
    Empty,
    /// Named by the page, for what is not known.
    Unsaid,
}

impl Destination {
    fn accept(self) -> &'static str {
        match self {
            Destination::Document | Destination::Frame => {
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8"
            }
            Destination::Style => "text/css,*/*;q=0.1",
            Destination::Image => "image/avif,image/webp,image/svg+xml,image/*,*/*;q=0.8",
            _ => "*/*",
        }
    }

    fn name(self) -> Option<&'static str> {
        Some(match self {
            Destination::Document => "document",
            Destination::Frame => "iframe",
            Destination::Script => "script",
            Destination::Worker => "worker",
            Destination::Style => "style",
            Destination::Image => "image",
            Destination::Font => "font",
            Destination::Media => "video",
            Destination::Empty => "empty",
            Destination::Unsaid => return None,
        })
    }
}

pub struct Request {
    pub url: Url,
    /// With its `#`, or empty.
    pub fragment: String,
    pub method: String,
    /// The page's own, those it may write only.
    pub headers: Vec<(String, String)>,
    pub body: Arc<Vec<u8>>,
    pub mode: Mode,
    pub credentials: Credentials,
    pub destination: Destination,
    /// None: the application.
    pub asker: Option<Asker>,
    /// The application's word, but not its choice of address: it leads to the web only.
    pub away: bool,
    pub redirect: Redirect,
}

/// What a page's own request wants of a redirect: that it be followed; that there be none; or to be told that there is one, never where it leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Redirect {
    Follow,
    Error,
    Told,
}

pub struct Answer {
    /// The last address.
    pub url: Url,
    pub fragment: String,
    pub head: Head,
    pub body: Body,
    pub redirected: bool,
    /// Another origin's: a page's script reads of it what CORS says, or nothing.
    pub crossed: bool,
    pub referrer: String,
    /// The document that came is where the application itself took the view, on this machine or the local network.
    pub home: Option<Url>,
    /// It is a redirect, told and not followed (`Redirect::Told`).
    pub sent_on: bool,
    /// One of the addresses on the way was not this machine's and came by http: anybody there could have written the answer.
    pub plain: bool,
}

/// How an address stands to who asks, the farthest last: Sec-Fetch-Site, by which servers refuse what other sites forge.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Stands {
    SameOrigin,
    SameSite,
    /// Two names of perhaps one owner, which only a list of public suffixes would tell: nothing is said.
    Unsure,
    Cross,
}

fn stands(asker: &Asker, to: &Url) -> Stands {
    let Some(from) = asker.chain.last().filter(|_| asker.origin != "null") else { return Stands::Cross };
    let end = |u: &Url| match &u.host {
        Host::Domain(name) => Some(name.rsplitn(3, '.').take(2).map(str::to_owned).collect::<Vec<_>>()),
        _ => None,
    };
    if from.origin() == to.origin() {
        Stands::SameOrigin
    } else if of_a_site(from, to) {
        Stands::SameSite
    } else if from.scheme == to.scheme && end(from).is_some() && end(from) == end(to) {
        Stands::Unsure
    } else {
        Stands::Cross
    }
}

/// The application's own origin reaches itself, wherever it is, and from this machine the rest of this machine.
fn reach(home: Option<&Url>, to: &Url) -> Reach {
    match home {
        Some(home) if home.origin() == to.origin() => Reach::Any,
        Some(home) if net::is_near(home) && net::is_loopback(home) && net::is_loopback(to) => Reach::Loopback,
        _ => Reach::Web,
    }
}

fn safe_method(method: &str) -> bool {
    matches!(method, "GET" | "HEAD")
}

pub fn fetch(web: &Web, mut r: Request, given_up: &AtomicBool) -> Result<Answer, String> {
    let page = r.asker.as_ref().map_or_else(|| r.url.origin(), |a| a.origin.clone());
    // (What is said of the page is kept here, for navigations and forms too.)
    let mut crossing = Crossing::new(page, "", "");
    let mut said = r.asker.as_ref().and_then(|a| Some((a.address.clone()?, a.policy)));
    let mut home = r.asker.as_ref().map_or_else(|| Some(r.url.clone()).filter(|_| !r.away), |a| a.home.clone());
    let mut farthest = Stands::SameOrigin;
    let (mut redirected, mut plain) = (false, false);
    for _ in 0..=MOST_REDIRECTS {
        let url = r.url.clone();
        if !matches!(url.scheme.as_str(), "http" | "https") {
            return Err(format!("{}: not an address of the web", url.origin()));
        }
        if net::url::bad_port(url.port) {
            return Err(format!("{}: a port no page may reach", url.origin()));
        }
        if r.destination != Destination::Document && !url.secure() && r.asker.as_ref().is_some_and(|a| a.secure) {
            return Err(format!("{}: a page that came by https gets nothing by http", url.origin()));
        }
        // (A form alone sends a page with a body.)
        let form = r.destination == Destination::Document && r.method == "POST";
        if let Some(why) = r.asker.as_ref().and_then(|a| a.policies.refusal(r.destination, form, &url, redirected)) {
            return Err(why);
        }
        crossing.hop(&url);
        plain |= !url.secure() && !net::is_loopback(&url);
        if r.mode == Mode::SameOrigin && crossing.crossed {
            return Err(format!("{}: of another origin, where the page asks for its own", url.origin()));
        }
        // (A redirect by another origin's word does not lead home.)
        let reach = reach(home.as_ref(), &url);
        home = home.filter(|_| reach != Reach::Web);
        let cookies = match r.credentials {
            Credentials::Include => true,
            Credentials::SameOrigin => !crossing.crossed,
            Credentials::Omit => false,
        };
        let near = near(&r, &url);
        let referrer = said.as_ref().and_then(|(from, policy)| policy.referrer(from, &url));
        if let Some(asker) = &r.asker {
            let this = stands(asker, &url);
            farthest = if this > farthest { this } else { farthest };
        }
        let checked = r.mode == Mode::Cors && crossing.crossed;
        let mut own = vec![("User-Agent".to_owned(), web.user_agent.to_owned())];
        own.extend(referrer.clone().map(|text| ("Referer".to_owned(), text)));
        if checked {
            preflight(web, &r, &crossing, &own, reach, given_up)?;
        }
        let mut headers = r.headers.clone();
        let mut say = |name: &str, value: String| {
            if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name)) {
                headers.push((name.to_owned(), value));
            }
        };
        say("Accept", r.destination.accept().to_owned());
        say("Accept-Language", web.languages.clone());
        // (What a font or a module is asked with too, for its own origin.)
        let named = r.mode == Mode::Cors && matches!(r.destination, Destination::Font | Destination::Script);
        if checked || named || !safe_method(&r.method) {
            // (A form says no more of where it was than the referrer does.)
            let hidden = r.asker.is_none() || !(checked || named) && referrer.is_none();
            say("Origin", if hidden { "null".to_owned() } else { crossing.origin.clone() });
        }
        if cookies {
            let header = web.state().jar.header(&url, near, false, super::now());
            if !header.is_empty() {
                say("Cookie", header);
            }
        }
        if let Some(said) = metadata(&r, &url, farthest) {
            said.into_iter().for_each(|(name, value)| say(name, value.to_owned()));
        }
        headers.extend(own);
        let (method, body) = (r.method.clone(), r.body.clone());
        let ask = Ask { url: url.clone(), method, headers, body, reach, room: web.room.clone() };
        let Got { head, cookies: lines, body } = net::ask(&ask, given_up)?;
        if cookies {
            // (The page of the view itself sets what it wants, wherever the view came from.)
            let near = if r.destination == Destination::Document { Near::Strict } else { near };
            let mut state = web.state();
            lines.iter().for_each(|line| state.jar.set(&url, near, line, false, super::now()));
        }
        if checked {
            passes(&crossing, &url, &head, r.credentials)?;
        }
        let location = head.header("location").filter(|_| matches!(head.status, 301 | 302 | 303 | 307 | 308));
        let Some(location) = location else {
            let home = home.filter(|_| net::is_near_here(&url, head.remote)).map(|_| url.clone());
            let (fragment, referrer) = (r.fragment, referrer.unwrap_or_default());
            return Ok(Answer { url, fragment, head, body, redirected, crossed: crossing.crossed, referrer, home, plain, sent_on: false });
        };
        match r.redirect {
            Redirect::Follow => {}
            Redirect::Error => return Err(format!("{}: a redirect, and its page wants none", url.origin())),
            Redirect::Told => {
                let (fragment, referrer) = (r.fragment, referrer.unwrap_or_default());
                return Ok(Answer { url, fragment, head, body, redirected, crossed: crossing.crossed, referrer, home: None, plain, sent_on: true });
            }
        }
        if location.len() > net::LONGEST_ADDRESS {
            return Err(format!("{}: a redirect to an address that is too long", url.origin()));
        }
        let to = url.join(location).map_err(|why| format!("{}: a redirect that cannot be followed: {why}", url.origin()))?;
        if let Some((_, fragment)) = location.split_once('#') {
            r.fragment = super::fragment(fragment);
        }
        if (head.status == 303 && r.method != "HEAD") || (matches!(head.status, 301 | 302) && r.method == "POST") {
            (r.method, r.body) = ("GET".to_owned(), Arc::default());
            r.headers.retain(|(name, _)| !name.to_ascii_lowercase().starts_with("content-"));
        }
        // (What was said goes on, or less, by the policy of the answer that sends it on: never the page's address again.)
        let from = referrer.and_then(|text| Url::parse(&text).ok());
        said = said
            .zip(from)
            .map(|((_, policy), from)| (from, head.header("referrer-policy").and_then(Policy::read).unwrap_or(policy)));
        // (Words meant for one origin do not follow the request to another.)
        if to.origin() != url.origin() {
            r.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
        }
        (r.url, redirected) = (to, true);
    }
    Err(format!("{}: redirected more than {MOST_REDIRECTS} times", r.url.origin()))
}

fn near(r: &Request, url: &Url) -> Near {
    let Some(asker) = &r.asker else { return Near::Strict };
    if r.destination != Destination::Document {
        return asker.near(url);
    }
    // (The view itself goes there: who sends it counts, the frames round them do not.)
    if asker.origin != "null" && asker.chain.last().is_some_and(|at| of_a_site(at, url)) {
        Near::Strict
    } else if safe_method(&r.method) {
        Near::Lax
    } else {
        Near::LaxUnsafe
    }
}

/// Fetch Metadata, for an address nobody can listen to on the way.
fn metadata(r: &Request, url: &Url, farthest: Stands) -> Option<[(&'static str, &'static str); 3]> {
    let destination = r.destination.name().filter(|_| url.secure() || net::is_loopback(url))?;
    let site = match (&r.asker, farthest) {
        (None, _) => "none",
        (_, Stands::SameOrigin) => "same-origin",
        (_, Stands::SameSite) => "same-site",
        (_, Stands::Unsure) => return None,
        (_, Stands::Cross) => "cross-site",
    };
    let mode = match r.mode {
        Mode::Navigate => "navigate",
        Mode::Cors => "cors",
        Mode::NoCors => "no-cors",
        Mode::SameOrigin => "same-origin",
    };
    Some([("Sec-Fetch-Site", site), ("Sec-Fetch-Mode", mode), ("Sec-Fetch-Dest", destination)])
}

/// Whether the asker may read an answer of another origin; with cookies, only one that names it.
fn passes(crossing: &Crossing, url: &Url, head: &Head, credentials: Credentials) -> Result<(), String> {
    crossing.check(url, head)?;
    if credentials == Credentials::Include {
        let refused = |why| Err(format!("{}: refused to {} by CORS: {why}", url.href(), crossing.origin));
        if head.header("access-control-allow-origin").map(str::trim) != Some(&crossing.origin) {
            return refused("Access-Control-Allow-Origin is '*', which does not do for a request with cookies");
        }
        if head.header("access-control-allow-credentials").map(str::trim) != Some("true") {
            return refused("Access-Control-Allow-Credentials is not 'true', for a request with cookies");
        }
    }
    Ok(())
}

/// The question before a request no form could send; one answered a moment ago is not asked again.
fn preflight(
    web: &Web,
    r: &Request,
    crossing: &Crossing,
    own: &[(String, String)],
    reach: Reach,
    given_up: &AtomicBool,
) -> Result<(), String> {
    let Some(names) = cors::preflight_needs(&r.method, &r.headers) else { return Ok(()) };
    let key = Passed::key(&crossing.origin, &r.url, &r.method, &names);
    let key = format!("{:?} {key}", r.credentials);
    if web.state().passed.holds(&key) {
        return Ok(());
    }
    let mut headers = own.to_vec();
    let mut say = |name: &str, value: String| headers.push((name.to_owned(), value));
    say("Accept", "*/*".into());
    say("Origin", crossing.origin.clone());
    say("Access-Control-Request-Method", r.method.clone());
    if !names.is_empty() {
        say("Access-Control-Request-Headers", names.join(","));
    }
    let (method, body) = ("OPTIONS".to_owned(), Arc::default());
    let ask = Ask { url: r.url.clone(), method, headers, body, reach, room: web.room.clone() };
    let mut head = net::ask(&ask, given_up)?.head;
    passes(crossing, &r.url, &head, r.credentials)?;
    if r.credentials == Credentials::Include {
        // (With cookies a star is no more than the word `*`.)
        for (name, value) in &mut head.headers {
            if matches!(name.as_str(), "access-control-allow-methods" | "access-control-allow-headers") {
                *value = value.split(',').filter(|word| word.trim() != "*").collect::<Vec<_>>().join(",");
            }
        }
    }
    let age = crossing.check_preflight(&r.url, &head, &r.method, &names)?;
    web.state().passed.keep(key, age);
    Ok(())
}

/// The headers a script reads of an answer.
pub fn readable(answer: &Answer, mode: Mode, credentials: Credentials) -> Vec<(String, String)> {
    let mut head = answer.head.clone();
    head.headers.retain(|(name, _)| !matches!(name.as_str(), "set-cookie" | "set-cookie2"));
    if mode != Mode::Cors || !answer.crossed {
        return head.headers;
    }
    if credentials == Credentials::Include {
        head.headers.iter_mut().filter(|(name, _)| name == "access-control-expose-headers").for_each(|(_, value)| {
            *value = value.split(',').filter(|word| word.trim() != "*").collect::<Vec<_>>().join(",");
        });
    }
    cors::exposed(&head)
}

/// Whether another origin's answer, asked for as a picture, a script or a sheet, may go to the page host at all. The page
/// reads nothing of it, but its process holds it: a document or data of another site, asked with that site's cookies, is
/// none of these, and stays here. So does what its site keeps for its own origin. (`same-site` is not judged: that takes a
/// list of the names under which anybody may have one.)
pub fn may_be_held(answer: &Answer, destination: Destination) -> bool {
    if answer.head.header("cross-origin-resource-policy").is_some_and(|said| said.trim() == "same-origin") {
        return false;
    }
    let kind = super::text::kind(&answer.head).0;
    if orb::refused(answer.head.status, &kind, |name| answer.head.header(name), &answer.body, destination == Destination::Media) {
        return false;
    }
    let start = answer.body.iter().position(|b| !b.is_ascii_whitespace()).map_or(&[][..], |i| &answer.body[i..]);
    let start = start.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(start);
    if matches!(destination, Destination::Image | Destination::Media) {
        return match kind.split_once('/') {
            Some(("image" | "video" | "audio" | "font", _)) => true,
            _ => {
                pictured(&answer.body)
                    || (kind == "application/octet-stream" || kind.is_empty())
                        && !matches!(start.first(), Some(b'<' | b'{' | b'['))
            }
        };
    }
    let data = kind.ends_with("json")
        || kind.ends_with("xml") && kind != "image/svg+xml"
        || matches!(kind.as_str(), "text/html" | "application/xhtml+xml");
    !(data && matches!(start.first(), Some(b'<' | b'{' | b'[')))
}

/// Whether bytes begin as a picture, a film or a sound does, whatever they are said to be.
fn pictured(bytes: &[u8]) -> bool {
    let starts: [&[u8]; 9] =
        [b"\x89PNG", b"\xFF\xD8\xFF", b"GIF8", b"BM", b"RIFF", b"\0\0\x01\0", b"OggS", b"ID3", b"\x1A\x45\xDF\xA3"];
    starts.iter().any(|start| bytes.starts_with(start)) || bytes.get(4..8) == Some(b"ftyp")
}

/// Each policy of Content-Security-Policy, as its directives.
fn policies(head: &Head) -> impl Iterator<Item = Vec<Vec<String>>> + '_ {
    head.headers
        .iter()
        .filter(|(name, _)| name == "content-security-policy")
        .flat_map(|(_, value)| value.split(','))
        .map(|policy| policy.split(';').map(|d| d.split_ascii_whitespace().map(str::to_ascii_lowercase).collect()).collect())
}

/// Whether a document says it has no origin of its own: what other people put on a site is served so.
pub fn sandboxed(head: &Head) -> bool {
    is_shut(head, "allow-same-origin")
}

/// Whether a document's server lets it have scripts.
pub fn may_run(head: &Head) -> bool {
    !is_shut(head, "allow-scripts")
}

/// Whether a sandbox a document asks for is without `allowed`.
fn is_shut(head: &Head, allowed: &str) -> bool {
    policies(head).flatten().any(|d| d.first().is_some_and(|name| name == "sandbox") && !d.iter().any(|w| w == allowed))
}

/// Whether a document lets the pages around its frame show it (frame-ancestors, else X-Frame-Options).
pub fn may_be_framed(answer: &Answer, by: &Asker) -> bool {
    let own = &answer.url;
    let same = |at: &Url| !by.apart && at.origin() == own.origin();
    let mut said = false;
    for directive in policies(&answer.head).flatten().filter(|d| d.first().is_some_and(|name| name == "frame-ancestors")) {
        said = true;
        let lets =
            |at: &Url| directive[1..].iter().any(|source| if source == "'self'" { same(at) } else { is_source(source, at, own) });
        if !by.chain.iter().all(lets) {
            return false;
        }
    }
    let words = answer.head.header("x-frame-options").unwrap_or("").to_ascii_lowercase();
    said || words.split(',').all(|word| match word.trim() {
        "deny" => false,
        "sameorigin" => by.chain.iter().all(same),
        _ => true,
    })
}

/// A source of a policy (`https:`, `*.example.com`, `https://example.com:8443`) and an address.
fn is_source(source: &str, at: &Url, own: &Url) -> bool {
    let scheme_is = |scheme: &str| at.scheme == scheme || (scheme == "http" && at.scheme == "https");
    if source == "*" {
        return true;
    }
    if let Some(scheme) = source.strip_suffix(':') {
        return scheme_is(scheme);
    }
    let (scheme, rest) = source.split_once("://").unwrap_or((&own.scheme, source));
    let rest = rest.split('/').next().unwrap_or("");
    let (host, port) =
        rest.rsplit_once(':').filter(|(_, p)| *p == "*" || p.bytes().all(|b| b.is_ascii_digit())).unwrap_or((rest, ""));
    let named = at.host.text();
    let host_is = match host.strip_prefix('*') {
        Some(end) => end.starts_with('.') && named.ends_with(end),
        None => named == host,
    };
    let port_is = match port {
        "" => at.port == net::url::default_port(&at.scheme),
        "*" => true,
        port => at.port.to_string() == port,
    };
    scheme_is(scheme) && host_is && port_is
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn head(headers: &[(&str, &str)]) -> Head {
        let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Head { status: 200, status_text: String::new(), headers, remote: None }
    }

    fn answer(headers: &[(&str, &str)]) -> Answer {
        let (url, fragment, referrer) = (url("https://bank.test/"), String::new(), String::new());
        Answer {
            url,
            fragment,
            head: head(headers),
            body: Body::default(),
            redirected: false,
            crossed: true,
            referrer,
            home: None,
            plain: false,
            sent_on: false,
        }
    }

    fn asker(chain: &[&str], apart: bool) -> Asker {
        let chain: Vec<Url> = chain.iter().map(|at| url(at)).collect();
        let last = chain.last().cloned().unwrap();
        let origin = if apart { "null".into() } else { last.origin() };
        Asker { origin, address: Some(last), policy: Policy::Usual, policies: Arc::default(), chain, apart, secure: true, home: None }
    }

    #[test]
    fn what_a_page_says_of_itself() {
        let from = url("https://a.test/secret?token=1");
        let say = |policy: Policy, to: &str| policy.referrer(&from, &url(to));
        assert_eq!(say(Policy::Usual, "https://a.test/x").as_deref(), Some("https://a.test/secret?token=1"));
        assert_eq!(say(Policy::Usual, "https://b.test/x").as_deref(), Some("https://a.test/"));
        assert_eq!(say(Policy::Usual, "http://a.test/x"), None);
        assert_eq!(say(Policy::Origin, "https://a.test/x").as_deref(), Some("https://a.test/"));
        assert_eq!(say(Policy::SameOrigin, "https://b.test/x"), None);
        assert_eq!(say(Policy::Nothing, "https://a.test/x"), None);
        assert_eq!(Policy::read("origin, no-referrer, made-up"), Some(Policy::Nothing));
        assert_eq!(Policy::read("unsafe-url"), Some(Policy::Usual));
        assert_eq!(Policy::read("nothing known"), None);
    }

    #[test]
    fn a_site_may_keep_its_answers_for_itself() {
        let held = |policy: &str| {
            let answer = answer(&[("content-type", "image/png"), ("cross-origin-resource-policy", policy)]);
            [Destination::Image, Destination::Script].map(|destination| may_be_held(&answer, destination))
        };
        assert_eq!(held("same-origin"), [false; 2]);
        // (Only this very word counts, as in browsers.)
        assert_eq!([held("cross-origin"), held("same-site"), held("Same-Origin"), held("")], [[true; 2]; 4]);
    }

    #[test]
    fn who_may_show_a_document_in_a_frame() {
        let own = asker(&["https://bank.test/a"], false);
        let evil = asker(&["https://evil.test/", "https://bank.test/a"], false);
        let sandbox = asker(&["https://bank.test/a"], true);
        for (headers, by_own, by_evil, by_sandbox) in [
            (vec![], true, true, true),
            (vec![("x-frame-options", "DENY")], false, false, false),
            (vec![("x-frame-options", "SameOrigin")], true, false, false),
            (vec![("content-security-policy", "default-src 'self'; frame-ancestors 'self'")], true, false, false),
            (vec![("content-security-policy", "frame-ancestors *"), ("x-frame-options", "DENY")], true, true, true),
            (vec![("content-security-policy", "frame-ancestors 'none'")], false, false, false),
            (vec![("content-security-policy", "frame-ancestors")], false, false, false),
            (vec![("content-security-policy", "frame-ancestors 'self' https://evil.test")], true, true, false),
            (vec![("content-security-policy", "frame-ancestors *.test, frame-ancestors 'self'")], true, false, false),
        ] {
            let answer = answer(&headers);
            let got = (may_be_framed(&answer, &own), may_be_framed(&answer, &evil), may_be_framed(&answer, &sandbox));
            assert_eq!(got, (by_own, by_evil, by_sandbox), "{headers:?}");
        }
        for (source, at, is) in [
            ("https:", "https://x.test/", true),
            ("*.test", "https://x.test/", true),
            ("*.test", "https://test.example/", false),
            ("*evil.test", "https://notevil.test/", false),
            ("http://x.test", "https://x.test/", true),
            ("https://x.test", "http://x.test/", false),
            ("x.test:8443", "https://x.test:8443/", true),
            ("x.test", "https://x.test:8443/", false),
            ("x.test:*", "https://x.test:8443/", true),
        ] {
            assert_eq!(is_source(source, &url(at), &url("https://bank.test/")), is, "{source} {at}");
        }
    }

    #[test]
    fn a_document_that_gives_its_origin_away() {
        assert!(sandboxed(&head(&[("content-security-policy", "default-src 'none'; Sandbox allow-scripts")])));
        assert!(!sandboxed(&head(&[("content-security-policy", "sandbox allow-same-origin allow-scripts")])));
        let runs = |policy| may_run(&head(&[("content-security-policy", policy)]));
        assert!(runs("sandbox allow-scripts") && runs("script-src 'self'") && !runs("sandbox allow-same-origin"));
        assert!(!sandboxed(&head(&[("content-security-policy", "script-src sandbox")])) && !sandboxed(&head(&[])));
    }

    #[test]
    fn cookies_go_by_every_frame_round_the_one_that_asks() {
        let to = url("https://bank.test/pay");
        assert_eq!(asker(&["https://bank.test/", "https://bank.test:8443/f"], false).near(&to), Near::Strict);
        assert_eq!(asker(&["https://evil.test/", "https://bank.test/f"], false).near(&to), Near::Cross);
        assert_eq!(asker(&["https://bank.test/"], true).near(&to), Near::Cross);
        assert_eq!(asker(&["http://bank.test/"], false).near(&to), Near::Cross);
        assert_eq!(asker(&["https://www.bank.test/"], false).near(&to), Near::Cross, "no list of public suffixes");
    }

    #[test]
    fn a_page_of_this_machine_reaches_this_machine_only() {
        let reach = |home: &str, to: &str| super::reach(Some(&url(home)), &url(to));
        assert_eq!(reach("http://localhost:3000/", "http://localhost:3000/x"), Reach::Any);
        assert_eq!(reach("http://localhost:3000/", "http://127.0.0.1:8080/x"), Reach::Loopback);
        assert_eq!(reach("http://localhost:3000/", "http://192.168.1.1/"), Reach::Web);
        assert_eq!(reach("http://192.168.1.5/", "http://192.168.1.5/x"), Reach::Any);
        assert_eq!(reach("http://192.168.1.5/", "http://192.168.1.1/"), Reach::Web);
        assert_eq!(reach("http://192.168.1.5/", "http://localhost/"), Reach::Web);
        assert_eq!(super::reach(None, &url("http://localhost/")), Reach::Web);
    }
}

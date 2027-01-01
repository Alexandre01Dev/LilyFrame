//! Tried against small servers on 127.0.0.1. Those of `public` play the web (`net::PUBLIC`): `localhost` and `127.0.0.1`
//! are then two sites, and two ports two origins of one site. Those of `private` are what a page of the web must not reach.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use super::super::net::{FAR, PUBLIC, under_way};
use super::*;

struct Asked {
    /// `GET /x`.
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Asked {
    /// Empty when it is not there.
    fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v)
    }

    fn path(&self) -> &str {
        self.line.split(' ').nth(1).unwrap_or("")
    }
}

struct Server {
    port: u16,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Server {
    fn private(answer: impl Fn(&Asked, &mut TcpStream) + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked: Arc<Mutex<Vec<Asked>>> = Arc::default();
        let (kept, answer) = (asked.clone(), Arc::new(answer));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (kept, answer) = (kept.clone(), answer.clone());
                std::thread::spawn(move || serve(stream, &kept, &*answer));
            }
        });
        Server { port, asked }
    }

    fn public(answer: impl Fn(&Asked, &mut TcpStream) + Send + Sync + 'static) -> Server {
        let server = Server::private(answer);
        PUBLIC.lock().unwrap().push(server.port);
        server
    }

    fn at(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// The same server, as another site.
    fn elsewhere(&self, path: &str) -> String {
        format!("http://localhost:{}{path}", self.port)
    }

    fn lines(&self) -> Vec<String> {
        self.asked.lock().unwrap().iter().map(|a| a.line.clone()).collect()
    }

    /// A header of each request for a path.
    fn headers(&self, path: &str, name: &str) -> Vec<String> {
        self.asked.lock().unwrap().iter().filter(|a| a.path() == path).map(|a| a.header(name).to_owned()).collect()
    }
}

fn serve(stream: TcpStream, kept: &Mutex<Vec<Asked>>, answer: &dyn Fn(&Asked, &mut TcpStream)) {
    let mut out = stream.try_clone().unwrap();
    let mut from = BufReader::new(stream);
    loop {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if from.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let line = line.trim_end().to_owned();
            if line.is_empty() {
                break;
            }
            lines.push(line);
        }
        let headers: Vec<(String, String)> =
            lines[1..].iter().filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.to_ascii_lowercase(), v.to_owned())).collect();
        let line = lines[0].trim_end_matches(" HTTP/1.1").to_owned();
        let mut asked = Asked { line, headers, body: Vec::new() };
        asked.body = vec![0; asked.header("content-length").parse().unwrap_or(0)];
        if from.read_exact(&mut asked.body).is_err() {
            return;
        }
        answer(&asked, &mut out);
        kept.lock().unwrap().push(asked);
    }
}

fn reply(out: &mut TcpStream, status: u16, headers: &[(&str, &str)], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n", body.len());
    headers.iter().for_each(|(k, v)| head.push_str(&format!("{k}: {v}\r\n")));
    let _ = out.write_all(&[head.as_bytes(), b"\r\n", body].concat());
}

const HTML: (&str, &str) = ("Content-Type", "text/html; charset=utf-8");

fn html(out: &mut TcpStream, body: &str) {
    reply(out, 200, &[HTML], body.as_bytes());
}

fn goes(out: &mut TcpStream, status: u16, to: &str) {
    reply(out, status, &[("Location", to)], b"");
}

/// A page host that writes down what it is told.
#[derive(Default)]
struct Link {
    told: Mutex<HashMap<u64, (String, Option<Vec<u8>>)>>,
    times: Mutex<HashMap<u64, usize>>,
    ended: Mutex<Option<String>>,
    moved: Condvar,
}

impl Link {
    fn keep(&self, id: u64, what: (String, Option<Vec<u8>>)) {
        *self.times.lock().unwrap().entry(id).or_default() += 1;
        self.told.lock().unwrap().insert(id, what);
        self.moved.notify_all();
    }

    fn wait(&self, id: u64) -> (String, Option<Vec<u8>>) {
        let (mut told, late) = self
            .moved
            .wait_timeout_while(self.told.lock().unwrap(), Duration::from_secs(40), |told| !told.contains_key(&id))
            .unwrap();
        assert!(!late.timed_out(), "no answer to {id}");
        told.remove(&id).unwrap()
    }

    fn ended(&self) -> Option<String> {
        self.ended.lock().unwrap().clone()
    }
}

impl Sends for Link {
    fn reply(&self, id: u64, text: &str) {
        self.keep(id, (text.to_owned(), None));
    }

    fn reply_bytes(&self, id: u64, head: &str, body: &[u8]) {
        self.keep(id, (head.to_owned(), Some(body.to_vec())));
    }

    fn end(&self, why: &str) {
        self.ended.lock().unwrap().get_or_insert(why.to_owned());
    }
}

struct View {
    web: Arc<Web>,
    woken: Arc<(Mutex<bool>, Condvar)>,
    next: std::cell::Cell<u64>,
    heard: std::cell::RefCell<Vec<Heard>>,
}

struct Page {
    document: Document,
    link: Arc<Link>,
    sends: Arc<dyn Sends>,
    next: std::cell::Cell<u64>,
}

impl View {
    fn new() -> View {
        let woken: Arc<(Mutex<bool>, Condvar)> = Arc::default();
        let wake = woken.clone();
        let wake: Wake = Arc::new(move || {
            *wake.0.lock().unwrap() = true;
            wake.1.notify_all();
        });
        let places = || Arc::into_inner(super::super::files::tests::place("b")).ok_or_else(|| "held".to_owned());
        View { web: Web::new(Box::new(places), wake), woken, next: 1.into(), heard: Vec::new().into() }
    }

    /// The first of what is heard that is one of these; the rest waits for its turn.
    fn hear<T>(&self, which: impl Fn(&Heard) -> Option<T>, most: Duration) -> Option<(Heard, T)> {
        let until = Instant::now() + most;
        loop {
            *self.woken.0.lock().unwrap() = false;
            let mut heard = self.heard.borrow_mut();
            heard.extend(self.web.heard());
            if let Some(i) = heard.iter().position(|h| which(h).is_some()) {
                let one = heard.remove(i);
                let found = which(&one).unwrap();
                return Some((one, found));
            }
            let left = until.checked_duration_since(Instant::now())?;
            drop(self.woken.1.wait_timeout_while(self.woken.0.lock().unwrap(), left, |woken| !*woken).unwrap());
        }
    }

    fn visit(&self, visit: Visit) -> Heard {
        let number = self.next.replace(self.next.get() + 1);
        self.web.go(number, visit);
        self.came(number)
    }

    fn came(&self, number: u64) -> Heard {
        let which = |h: &Heard| match h {
            Heard::Document(Document { number: n, .. }) | Heard::Failed(n, _) | Heard::File(n, _) => (*n == number).then_some(()),
            _ => None,
        };
        self.hear(which, Duration::from_secs(40)).expect("no word on the visit").0
    }

    fn go(&self, address: &str) -> Heard {
        self.visit(Visit { address: address.to_owned(), from: None, form: None })
    }

    fn page(&self, heard: Heard) -> Page {
        let document = match heard {
            Heard::Document(document) => document,
            Heard::Failed(_, why) => panic!("failed: {why}"),
            _ => panic!("no document"),
        };
        let link = Arc::new(Link::default());
        let page = Page { document, sends: link.clone(), link, next: 1.into() };
        page.say(r#"{"t":"ready"}"#);
        page
    }

    fn open(&self, address: &str) -> Page {
        self.page(self.go(address))
    }

    fn failed(&self, address: &str) -> String {
        match self.go(address) {
            Heard::Failed(_, why) => why,
            Heard::File(_, at) => panic!("a file: {at}"),
            _ => panic!("{address} was opened"),
        }
    }

    /// The next line of the console that says this.
    fn line(&self, part: &str) -> (u8, String) {
        let which = |h: &Heard| match h {
            Heard::Console(_, level, text) if text.contains(part) => Some((*level, text.clone())),
            _ => None,
        };
        self.hear(which, Duration::from_secs(5)).unwrap_or_else(|| panic!("no line says {part}")).1
    }

    fn goes(&self) -> Visit {
        let which = |h: &Heard| if let Heard::Goes(_, visit) = h { Some(visit.clone()) } else { None };
        self.hear(which, Duration::from_secs(5)).expect("it goes nowhere").1
    }
}

impl Page {
    fn say(&self, text: &str) {
        self.document.answers.said(&self.sends, text);
    }

    /// A request under way, by its number.
    fn start(&self, text: &str) -> u64 {
        let id = self.next.replace(self.next.get() + 1);
        self.document.answers.asked(&self.sends, id, text);
        id
    }

    fn ask(&self, text: &str) -> String {
        self.link.wait(self.start(text)).0
    }

    /// `"t":kind`, an address, and more members.
    fn of(&self, kind: &str, url: &str, more: &str) -> String {
        self.ask(&format!(r#"{{"t":"{kind}","url":{}{more}}}"#, quote(url)))
    }

    /// A script's fetch: the request's members besides the address, the message's besides the request.
    fn fetch_by(&self, url: &str, more: &str, by: &str) -> Option<Json> {
        let text = self.ask(&format!(r#"{{"t":"protocol-fetch","request":{{"url":{}{more}}}{by}}}"#, quote(url)));
        if text == "null" { None } else { Some(json::parse(&text).unwrap()) }
    }

    fn fetch(&self, url: &str, more: &str) -> Option<Json> {
        self.fetch_by(url, more, "")
    }

    /// The file a page's script, sheet or picture is given.
    fn file(&self, url: &str) -> Option<String> {
        let told = json::parse(&self.of("protocol", url, "")).unwrap();
        told.get("path").and_then(Json::str).map(|file| String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned())
    }

    fn cookies(&self, more: &str) -> String {
        json::parse(&self.of("cookie-get", "http://elsewhere.example/", more)).unwrap().str().unwrap().to_owned()
    }

    fn set_cookie(&self, line: &str, more: &str) -> String {
        self.of("cookie-set", "http://elsewhere.example/", &format!(r#","cookie":{}{more}"#, quote(line)))
    }

    fn frame(&self, url: &str, more: &str) -> Json {
        json::parse(&self.of("frame-load", url, more)).unwrap()
    }

    fn store(&self, kind: &str, key: &str, value: &str, more: &str) {
        self.say(&format!(r#"{{"t":"storage-set","change":{{"kind":"{kind}","url":"x","key":{key},"value":{value}}}{more}}}"#));
    }

    fn stored(&self, kind: &str, more: &str) -> String {
        self.of("storage-get", "http://elsewhere.example/", &format!(r#","kind":"{kind}"{more}"#))
    }

    fn init(&self) -> Json {
        json::parse(&format!("{{{}}}", self.document.init)).unwrap()
    }

    fn html(&self) -> String {
        let file = self.document.page.split(['?', '#']).next().unwrap();
        std::fs::read_to_string(self.document.root.join(file)).unwrap()
    }
}

fn body(answer: &Json) -> String {
    let bytes = base64_decode(answer.get("body64").and_then(Json::str).unwrap()).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn text<'a>(of: &'a Json, name: &str) -> &'a str {
    of.get(name).and_then(Json::str).unwrap_or("")
}

fn frame_number(frame: &Json) -> i64 {
    frame.get("frame").and_then(Json::int).unwrap_or_else(|| panic!("no frame: {frame:?}"))
}

#[test]
fn a_document_and_what_it_names() {
    let server = Server::public(|asked, out| match asked.path() {
        "/app/style.css" => reply(out, 200, &[("Content-Type", "text/css; charset=iso-8859-1")], b"a::after{content:'\xE9'}"),
        "/app/run.js?v=1" => reply(out, 200, &[("Content-Type", "text/javascript")], b"run()"),
        "/app/gone.js" => reply(out, 404, &[], b"nothing"),
        _ => reply(out, 200, &[HTML, ("Referrer-Policy", "origin")], "<p>é</p>".as_bytes()),
    });
    let view = View::new();
    let address = server.at("/app/home page?q=1#part");
    let page = view.open(&address);
    let written = server.at("/app/home%20page?q=1#part");
    assert_eq!((page.document.address.as_str(), page.html().as_str()), (written.as_str(), "<p>é</p>"));
    assert_eq!(page.document.page, "app/home page?q=1#part");
    let init = page.init();
    assert_eq!((text(&init, "url"), text(&init, "referrer"), text(&init, "userAgent")), (written.as_str(), "", USER_AGENT));
    assert!(
        text(&init, "preload").contains(&format!("({});", quote(&written))) && !text(&init, "preload").contains("__ADDRESS__")
    );
    let site = init.get("schemeSite").unwrap();
    assert_eq!(text(site, "base"), server.at(""));
    assert_eq!(page.file(&server.at("/app/style.css")).as_deref(), Some("a::after{content:'é'}"));
    assert_eq!(page.file(&server.at("/app/run.js?v=1")).as_deref(), Some("run()"));
    let told = page.of("protocol", &server.at("/app/style.css"), "");
    let told = json::parse(&told).unwrap();
    assert!(text(&told, "path").starts_with(text(site, "files")) && told.get("keep") == Some(&Json::Bool(false)), "{told:?}");
    assert_eq!(page.of("protocol", &server.at("/app/gone.js"), ""), r#"{"error":"not found"}"#);
    assert_eq!(view.line("gone.js").0, 2);
    // What each is asked with.
    let head = |path: &str, name: &str| server.headers(path, name)[0].clone();
    let home = "/app/home%20page?q=1";
    assert_eq!((head(home, "user-agent"), head(home, "referer")), (USER_AGENT.to_owned(), String::new()));
    assert_eq!((head(home, "sec-fetch-site").as_str(), head(home, "sec-fetch-dest").as_str()), ("none", "document"));
    assert_eq!(head("/app/style.css", "referer"), server.at("/"), "the document's own policy");
    assert_eq!(
        (head("/app/style.css", "sec-fetch-site"), head("/app/style.css", "accept")),
        ("same-origin".into(), "text/css,*/*;q=0.1".into())
    );
    assert!(head(home, "accept-language").contains(lilyframe_host::language::system()));
    // A name the disk cannot hold is read back in what froglight makes of it.
    let odd = view.open(&server.at("/a%2Fb/%25c/x"));
    let name = odd.document.page.clone();
    assert!(!name.contains('%') && name.ends_with("/x"), "{name}");
    odd.file(&server.at(&format!("/{}", name.replace("/x", "/style.css"))));
    assert_eq!(server.lines().last().unwrap(), "GET /a%2Fb/%25c/style.css");
}

#[test]
fn redirects_are_judged_one_by_one() {
    let near = Server::private(|_, out| html(out, "secret"));
    let near_at = near.at("/admin");
    let other = Server::public(|asked, out| match asked.path() {
        "/back" => reply(out, 200, &[("Access-Control-Allow-Origin", "*")], b"other"),
        _ => reply(out, 200, &[("Access-Control-Allow-Origin", "*"), ("Access-Control-Allow-Headers", "authorization")], b"end"),
    });
    let other_at = other.at("/end");
    let server = Server::public(move |asked, out| match asked.path() {
        "/start" => reply(out, 302, &[("Location", "/middle#kept"), ("Set-Cookie", "hop=1; Path=/")], b""),
        "/middle" => goes(out, 301, "end?x=1"),
        "/see" => goes(out, 303, "/end"),
        "/found" => goes(out, 302, "/end"),
        "/keep" => goes(out, 307, "/end"),
        "/loop" => goes(out, 302, "/loop"),
        "/away" => goes(out, 307, &other_at),
        "/hushed" => reply(out, 302, &[("Location", other_at.as_str()), ("Referrer-Policy", "no-referrer")], b""),
        "/less" => reply(out, 302, &[("Location", "/more"), ("Referrer-Policy", "origin")], b""),
        "/more" => reply(out, 302, &[("Location", "/end"), ("Referrer-Policy", "unsafe-url")], b""),
        "/near" => goes(out, 302, &near_at),
        "/file" => goes(out, 302, "file:///etc/hosts"),
        "/ftp" => goes(out, 302, "ftp://example.com/x"),
        "/script" => goes(out, 302, "javascript:alert(1)"),
        "/mail" => goes(out, 302, "http://example.com:25/"),
        "/long" => goes(out, 302, &format!("/{}", "x".repeat(33 << 10))),
        "/none" => reply(out, 302, &[], b"no way"),
        _ => reply(out, 200, &[HTML], format!("end {} {}", asked.line, String::from_utf8_lossy(&asked.body)).as_bytes()),
    });
    let view = View::new();
    let page = view.open(&server.at("/start"));
    assert_eq!(page.document.address, server.at("/end?x=1#kept"));
    assert_eq!(server.headers("/middle", "cookie"), ["hop=1"]);
    assert_eq!(view.open(&server.at("/start#mine")).document.address, server.at("/end?x=1#kept"), "the last one said");
    assert_eq!(view.open(&server.at("/found#mine")).document.address, server.at("/end#mine"), "none said: it stays");
    let post = |path: &str| {
        let answer =
            page.fetch(&server.at(path), r#","method":"post","headers":{"content-type":"text/x"},"body":"data""#).unwrap();
        assert_eq!((answer.get("redirected"), text(&answer, "url")), (Some(&Json::Bool(true)), server.at("/end").as_str()));
        body(&answer)
    };
    let before = server.lines().len();
    assert_eq!([post("/see"), post("/found")], ["end GET /end ", "end GET /end "]);
    assert_eq!(server.headers("/end", "content-type").last().unwrap(), "");
    assert_eq!(post("/keep"), "end POST /end data");
    assert_eq!(server.headers("/end", "content-type").last().unwrap(), "text/x");
    assert_eq!(server.lines().len(), before + 6);
    // Words for one origin do not go to another.
    let answer = page.fetch(&server.at("/away"), r#","headers":{"authorization":"Bearer x"}"#).unwrap();
    assert_eq!((body(&answer).as_str(), text(&answer, "type")), ("end", "cors"));
    assert_eq!(
        (server.headers("/away", "authorization"), other.headers("/end", "authorization")),
        (vec!["Bearer x".into()], vec![String::new()])
    );
    // What is said of the page: what the answer that sends it on lets be said, and never more again.
    assert_eq!(other.headers("/end", "referer"), [server.at("/")]);
    page.fetch(&server.at("/hushed"), "").unwrap();
    assert_eq!(other.headers("/end", "referer").last().unwrap(), "");
    page.fetch(&server.at("/less"), "").unwrap();
    assert_eq!(server.headers("/less", "referer"), [server.at("/end?x=1")]);
    assert_eq!(
        [
            server.headers("/more", "referer"),
            server.headers("/end", "referer").split_off(server.headers("/end", "referer").len() - 1)
        ],
        [[server.at("/")], [server.at("/")]]
    );
    // Twenty and no more.
    assert!(page.fetch(&server.at("/loop"), "").is_none());
    assert_eq!(server.lines().iter().filter(|l| *l == "GET /loop").count(), 21);
    view.line("redirected more than 20 times");
    // To where no page may go: neither the view, nor what a page asks.
    for (path, why) in [
        ("/near", "may not reach this machine"),
        ("/file", "cannot be followed"),
        ("/ftp", "cannot be followed"),
        ("/script", "cannot be followed"),
        ("/mail", "a port no page may reach"),
        ("/long", "too long"),
    ] {
        let failed = view.failed(&server.at(path));
        assert!(failed.contains(why), "{path}: {failed}");
        assert!(page.fetch(&server.at(path), "").is_none() && page.file(&server.at(path)).is_none(), "{path}");
        assert_eq!(page.frame(&server.at(path), "").get("error").and_then(Json::str), Some("not found"), "{path}");
    }
    assert_eq!(near.lines().len(), 0);
    assert!(page.fetch(&server.at("/away"), r#","mode":"same-origin""#).is_none());
    assert_eq!(page.fetch(&server.at("/none"), "").unwrap().get("status").and_then(Json::int), Some(302));
}

/// A page's fetch that wants no redirect has none; one that is to see it is told that there is one, and not where it leads. A script, a worker's or a sheet
/// is one by what its server says it is (served.rs has each type).
#[test]
fn a_page_says_what_it_takes_of_a_redirect_and_a_server_what_its_file_is() {
    let other = Server::public(|_, out| reply(out, 200, &[("Access-Control-Allow-Origin", "*"), ("Content-Type", "text/plain")], b"p { color: red }"));
    let other_at = other.at("/end");
    let server = Server::public(move |asked, out| match asked.path() {
        "/away" => goes(out, 302, &other_at),
        "/sent" => goes(out, 307, "/end"),
        "/picture.js" => reply(out, 200, &[("Content-Type", "image/png")], b"1"),
        "/plain.js" => reply(out, 200, &[("Content-Type", "text/plain")], b"1"),
        "/sure.js" => reply(out, 200, &[("Content-Type", "text/plain"), ("X-Content-Type-Options", "nosniff")], b"1"),
        "/a.js" => reply(out, 200, &[("Content-Type", "text/javascript"), ("X-Content-Type-Options", "nosniff")], b"1"),
        "/sure.css" => reply(out, 200, &[("Content-Type", "text/html"), ("X-Content-Type-Options", "nosniff")], b"p{}"),
        _ => reply(out, 200, &[HTML], b"end"),
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    for path in ["/away", "/sent"] {
        assert!(page.fetch(&server.at(path), r#","redirect":"error""#).is_none(), "{path}");
        let told = page.fetch(&server.at(path), r#","redirect":"manual""#).unwrap();
        assert_eq!((text(&told, "type"), told.get("status").and_then(Json::int), told.get("url")), ("opaqueredirect", Some(0), None), "{path}");
        assert_eq!(text(&page.fetch(&server.at(path), "").unwrap(), "type"), if path == "/away" { "cors" } else { "basic" });
    }
    assert!(other.lines().iter().all(|line| line.contains("/end")) && other.lines().len() == 1, "{:?}", other.lines());
    for redirect in ["error", "manual"] {
        assert_eq!(body(&page.fetch(&server.at("/end"), &format!(r#","redirect":"{redirect}""#)).unwrap()), "end", "none came");
    }
    let taken = |path: &str, used: [&str; 3]| used.map(|used| view_file(&page, &server.at(path), used).is_some());
    let used = ["script", "worker", "imported"];
    assert_eq!(taken("/picture.js", used), [false; 3]);
    assert_eq!(taken("/plain.js", used), [true, true, false], "{}", page.ask(&format!(r#"{{"t":"protocol","url":{},"for":"script"}}"#, quote(&server.at("/plain.js")))));
    assert_eq!(taken("/sure.js", used), [false; 3]);
    assert_eq!(taken("/a.js", used), [true; 3]);
    assert!(view_file(&page, &server.at("/sure.css"), "style").is_none());
    let empty = view_file(&page, &other.at("/other.css"), "style").expect("a sheet that styles nothing");
    assert_eq!(std::fs::read(empty).unwrap(), b"");
}

/// The file the page is given for an address it asks as `used`.
fn view_file(page: &Page, url: &str, used: &str) -> Option<String> {
    let answer = json::parse(&page.of("protocol", url, &format!(r#","for":"{used}""#))).unwrap();
    answer.get("path").and_then(Json::str).map(str::to_owned)
}

#[test]
fn a_page_never_reaches_this_machine_nor_the_local_network() {
    let near = Server::private(|_, out| reply(out, 200, &[HTML, ("Access-Control-Allow-Origin", "*")], b"secret"));
    let server = Server::public(|_, out| html(out, "page"));
    let view = View::new();
    let page = view.open(&server.at("/"));
    let port = near.port;
    for address in [
        near.at("/"),
        near.elsewhere("/"),
        format!("http://[::1]:{port}/"),
        format!("http://[::ffff:127.0.0.1]:{port}/"),
        format!("http://2130706433:{port}/"),
        format!("http://0x7f.1:{port}/"),
        format!("http://127.1:{port}/"),
        format!("http://0.0.0.0:{port}/"),
        format!("http://a.localhost:{port}/"),
        format!("http://localhost.:{port}/"),
        "http://192.168.1.1/".into(),
        "http://10.0.0.1/".into(),
        "http://169.254.169.254/latest/meta-data/".into(),
        "http://printer.local/".into(),
        "http://router/".into(),
        "http://[fe80::1]/".into(),
        "http://broadcasthost/".into(),
    ] {
        let since = Instant::now();
        assert!(page.fetch(&address, r#","mode":"no-cors""#).is_none(), "{address}");
        assert!(page.file(&address).is_none(), "{address}");
        assert_eq!(page.frame(&address, "").get("error").and_then(Json::str), Some("not found"), "{address}");
        let visit = Visit { address: address.clone(), from: Some(page.document.number), form: None };
        assert!(matches!(view.visit(visit), Heard::Failed(_, why) if why.contains("may not reach")), "{address}");
        assert!(!view.web.may_open(page.document.number, &address), "{address}");
        assert!(since.elapsed() < Duration::from_secs(5), "{address}: asked, not refused");
    }
    // A picture is told so, and the page hears no more than that.
    let picture = page.fetch(&near.at("/x.png"), r#","mode":"no-cors","destination":"image""#).unwrap();
    assert_eq!(picture.get("failed"), Some(&Json::Bool(true)));
    // A document of nobody known has no more than a page of the web.
    let from_nobody = Visit { address: near.at("/"), from: Some(77), form: None };
    assert!(matches!(view.visit(from_nobody), Heard::Failed(..)));
    assert_eq!(near.lines().len(), 0);
    for (address, may) in [
        ("https://example.com/", true),
        ("http://example.com/", true),
        ("mailto:a@example.com", true),
        ("file:///etc/hosts", false),
        ("javascript:alert(1)", false),
        ("https://user@example.com/", false),
        ("x-apple.systempreferences:", false),
    ] {
        assert_eq!(view.web.may_open(page.document.number, address), may, "{address}");
    }
}

#[test]
fn a_name_that_leads_here_after_all_gives_nothing() {
    // (The server leaves the web while it is asked, as a name whose address changes between the check and the request.)
    let port = Arc::new(Mutex::new(0));
    let own = port.clone();
    let server = Server::public(move |asked, out| {
        if asked.path() == "/turns" {
            let port = *own.lock().unwrap();
            PUBLIC.lock().unwrap().retain(|p| *p != port);
        }
        html(out, "secret");
    });
    *port.lock().unwrap() = server.port;
    let view = View::new();
    let page = view.open(&server.at("/"));
    assert!(page.fetch(&server.at("/turns"), "").is_none());
    assert_eq!(server.lines(), ["GET /", "GET /turns"], "it was asked");
    view.line("may not reach this machine");
}

#[test]
fn an_application_of_this_machine_opens_its_own() {
    let api = Server::private(|_, out| reply(out, 200, &[("Access-Control-Allow-Origin", "*")], b"api"));
    let public = Server::public(|_, out| html(out, "web"));
    let web_at = public.at("/");
    let app = Server::private(move |asked, out| match asked.path() {
        "/leave" => goes(out, 302, &web_at),
        _ => html(out, "app"),
    });
    let view = View::new();
    let page = view.open(&app.at("/"));
    let number = page.document.number;
    assert_eq!(page.file(&app.at("/x.js")).as_deref(), Some("app"));
    assert_eq!(body(&page.fetch(&api.elsewhere("/"), "").unwrap()), "api", "another program of this machine");
    assert!(page.fetch("http://192.168.1.1/", "").is_none());
    assert!(view.web.may_open(number, &app.at("/more")) && !view.web.may_open(number, &api.at("/")));
    let frame = page.frame(&app.at("/frame"), "");
    let by = format!(r#","frame":{}"#, frame_number(&frame));
    assert!(page.fetch_by(&app.at("/y"), "", &by).is_some());
    // (A sandbox of this machine's own has no origin, and its files all the same; one of another site has the web.)
    let sandbox = |url: &str, by: &str| page.of("protocol", url, &format!("{by},\"opaque\":true"));
    assert!(sandbox(&app.at("/z"), &by).contains("path") && sandbox(&app.at("/z"), "").contains("error"));
    let web = page.frame(&public.at("/"), "");
    assert!(sandbox(&app.at("/z"), &format!(r#","frame":{}"#, frame_number(&web))).contains("error"));
    // Its links lead to its own, and what comes after a page of the web does not.
    let more = view.page(view.visit(Visit { address: app.at("/more"), from: Some(number), form: None }));
    assert!(more.fetch(&app.at("/y"), "").is_some());
    let left = view.open(&app.at("/leave"));
    assert_eq!(left.document.address, public.at("/"));
    assert!(left.fetch(&app.at("/y"), "").is_none() && left.fetch(&api.at("/y"), "").is_none());
    let back = view.visit(Visit { address: app.at("/"), from: Some(left.document.number), form: None });
    assert!(matches!(back, Heard::Failed(..)));
    // A frame of another site in it has the web only.
    let frame = page.frame(&public.at("/"), "");
    let by = format!(r#","frame":{}"#, frame_number(&frame));
    assert!(page.fetch_by(&app.at("/y"), "", &by).is_none());
}

#[test]
fn cookies_are_the_records_and_not_the_messages() {
    let server = Server::public(|asked, out| match asked.path() {
        "/app/home" => reply(
            out,
            200,
            &[
                HTML,
                ("Set-Cookie", "seen=1; Path=/; Expires=Wed, 21 Oct 2037 07:28:00 GMT"),
                ("Set-Cookie", "secret=2; Path=/; HttpOnly"),
                ("Set-Cookie", "deep=3; Path=/app/deep"),
                ("Set-Cookie", "gone=4; Path=/; Max-Age=0"),
                ("Set-Cookie", "strict=5; Path=/; SameSite=Strict"),
                ("Set-Cookie", "none=6; Path=/; SameSite=None; Secure"),
                ("Set-Cookie", "wide=7; Domain=example.com"),
            ],
            b"home",
        ),
        "/short" => reply(out, 200, &[HTML, ("Set-Cookie", "short=1; Path=/; Max-Age=1")], b""),
        _ => html(out, "ok"),
    });
    let view = View::new();
    let page = view.open(&server.at("/app/home"));
    assert_eq!(page.cookies(""), "seen=1; strict=5; none=6", "the address the message says is not read");
    assert_eq!(page.set_cookie("secret=forged; Path=/", ""), "1");
    assert_eq!(page.set_cookie("fromPage=3; Path=/", ""), "1");
    assert_eq!(page.set_cookie("http=1; HttpOnly", ""), "1");
    assert_eq!(page.set_cookie("a=1\r\nX: y", ""), "1");
    assert_eq!(page.cookies(""), "seen=1; strict=5; none=6; fromPage=3");
    page.file(&server.at("/x.js"));
    assert_eq!(server.headers("/x.js", "cookie"), ["seen=1; secret=2; strict=5; none=6; fromPage=3"]);
    page.file(&server.at("/app/deep/x.js"));
    assert_eq!(server.headers("/app/deep/x.js", "cookie"), ["deep=3; seen=1; secret=2; strict=5; none=6; fromPage=3"]);
    page.fetch(&server.at("/omit"), r#","credentials":"omit""#);
    assert_eq!(server.headers("/omit", "cookie"), [""]);
    // From another site: a picture, a frame's document, a link, a form.
    let evil = view.open(&server.elsewhere("/evil"));
    assert_eq!(evil.cookies(""), "");
    evil.file(&server.at("/img.png"));
    evil.frame(&server.at("/frame"), "");
    let visit = |form| Visit { address: server.at("/visit"), from: Some(evil.document.number), form };
    view.visit(visit(None));
    view.visit(visit(Some(("text/plain".into(), b"x".to_vec()))));
    assert_eq!(server.headers("/img.png", "cookie"), ["none=6"]);
    assert_eq!(server.headers("/frame", "cookie"), ["none=6"]);
    // (Those that say nothing of SameSite go with a form for two minutes: seen, secret and fromPage are that young.)
    assert_eq!(
        server.headers("/visit", "cookie"),
        ["seen=1; secret=2; none=6; fromPage=3", "seen=1; secret=2; none=6; fromPage=3"]
    );
    assert_eq!(server.headers("/visit", "origin"), ["".to_owned(), server.elsewhere("")]);
    assert_eq!(server.headers("/visit", "sec-fetch-site"), ["cross-site", "cross-site"]);
    // A cookie ends in its time.
    view.open(&server.at("/short"));
    assert!(page.cookies("").contains("short=1"));
    std::thread::sleep(Duration::from_millis(2100));
    assert!(!page.cookies("").contains("short=1"));
    // Another view knows nothing of it.
    assert_eq!(View::new().open(&server.at("/plain")).cookies(""), "");
}

#[test]
fn cors_and_no_cors() {
    let api = Server::public(|asked, out| {
        let origin = asked.header("origin").to_owned();
        let named = [
            ("Access-Control-Allow-Origin", origin.as_str()),
            ("Access-Control-Allow-Credentials", "true"),
            ("Access-Control-Allow-Methods", "PUT"),
            ("Access-Control-Allow-Headers", "x-token"),
            ("Access-Control-Expose-Headers", "x-exposed"),
        ];
        let star = [
            ("Access-Control-Allow-Origin", "*"),
            ("Access-Control-Allow-Credentials", "true"),
            ("Access-Control-Allow-Methods", "*"),
            ("Access-Control-Allow-Headers", "*"),
            ("Access-Control-Expose-Headers", "*"),
        ];
        let allow = match asked.path() {
            p if p.starts_with("/open") => &named[..],
            p if p.starts_with("/star") => &star[..],
            p if p.starts_with("/no-credentials") => &named[..1],
            _ => &[],
        };
        let own = [
            ("Content-Type", "application/json"),
            ("X-Exposed", "1"),
            ("X-Hidden", "1"),
            ("Set-Cookie", "c=1; Path=/; SameSite=None; Secure"),
        ];
        reply(out, 200, &[&own[..], allow].concat(), b"{\"ok\":true}");
    });
    let server = Server::public(|_, out| html(out, "page"));
    let view = View::new();
    // (The view has a cookie of the other site.)
    view.open(&api.elsewhere("/set"));
    let page = view.open(&server.at("/"));
    let at = |path: &str| api.elsewhere(path);
    assert!(page.fetch(&at("/closed"), "").is_none());
    assert!(view.line("Access-Control-Allow-Origin").1.contains("/closed"));
    let open = page.fetch(&at("/open"), "").unwrap();
    assert_eq!(
        open.get("headers"),
        json::parse(r#"{"content-length":"11","content-type":"application/json","x-exposed":"1"}"#).as_ref()
    );
    assert_eq!((text(&open, "type"), body(&open).as_str()), ("cors", "{\"ok\":true}"));
    let include = r#","credentials":"include""#;
    assert!(page.fetch(&at("/open/c"), include).is_some());
    let put = r#","method":"PUT","headers":{"x-token":"t","cookie":"forged=1"},"body":"{}""#;
    assert!(page.fetch(&at("/open/put"), put).is_some());
    assert!(page.fetch(&at("/open/put"), put).is_some());
    assert!(page.fetch(&at("/closed/put"), put).is_none());
    // A star does not do for a request with cookies: neither its origin, nor the words after.
    assert!(page.fetch(&at("/star"), "").is_some() && page.fetch(&at("/star"), include).is_none());
    assert!(page.fetch(&at("/no-credentials"), "").is_some() && page.fetch(&at("/no-credentials"), include).is_none());
    assert!(page.fetch(&at("/open/x"), &format!(r#"{include},"method":"PATCH""#)).is_none(), "a method that is not named");
    let told = |path: &str| -> Vec<String> {
        let asked = api.asked.lock().unwrap();
        let of = asked.iter().filter(|a| a.path() == path);
        of.map(|a| {
            format!(
                "{} {}|{}|{}",
                a.line.split(' ').next().unwrap(),
                a.header("origin"),
                a.header("cookie"),
                a.header("access-control-request-headers")
            )
        })
        .collect()
    };
    let origin = server.at("");
    assert_eq!(told("/open"), [format!("GET {origin}||")]);
    assert_eq!(told("/open/c"), [format!("GET {origin}|c=1|")]);
    let asked = [format!("OPTIONS {origin}||x-token"), format!("PUT {origin}||"), format!("PUT {origin}||")];
    assert_eq!(told("/open/put"), asked, "a word that says no age holds for 5 seconds");
    assert_eq!(told("/closed/put"), [format!("OPTIONS {origin}||x-token")]);
    // no-cors: a script reads nothing of it, not even where it ended.
    let opaque = page.fetch(&at("/closed"), r#","mode":"no-cors""#).unwrap();
    assert_eq!(
        (text(&opaque, "type"), opaque.get("status").and_then(Json::int), body(&opaque)),
        ("opaque", Some(0), String::new())
    );
    assert_eq!((opaque.get("headers"), opaque.get("url")), (Some(&Json::Object(BTreeMap::new())), None));
    assert!(page.fetch(&at("/closed"), r#","mode":"no-cors","method":"DELETE""#).is_none());
    page.fetch(
        &at("/simple"),
        r#","mode":"no-cors","method":"POST","headers":{"x-token":"1","content-type":"text/plain"},"body":"x""#,
    );
    assert_eq!(
        (api.headers("/simple", "x-token"), api.headers("/simple", "content-type")),
        (vec![String::new()], vec!["text/plain".into()])
    );
}

#[test]
fn a_picture_keeps_its_bytes_and_another_sites_data_stays_here() {
    let img = Server::public(|asked, out| match asked.path() {
        "/a.png" => reply(out, 200, &[("Content-Type", "image/png")], b"PNGBYTES"),
        "/mail.json" => reply(out, 200, &[("Content-Type", "application/json")], b"{\"mail\":1}"),
        "/account.png" => reply(out, 200, &[HTML], b"  <title>account</title>"),
        "/bare.png" => reply(out, 200, &[("Content-Type", "text/html")], b"\x89PNG\r\n"),
        "/lib.js" => reply(out, 200, &[("Content-Type", "text/html")], b"var a = 1"),
        _ => reply(out, 200, &[("Content-Type", "text/html")], b"<p>account"),
    });
    let server = Server::public(|_, out| html(out, "page"));
    let view = View::new();
    let page = view.open(&server.at("/"));
    let picture = r#","mode":"no-cors","credentials":"include","destination":"image""#;
    let answer = page.fetch(&img.elsewhere("/a.png"), picture).unwrap();
    assert_eq!(
        (text(&answer, "type"), answer.get("status").and_then(Json::int), body(&answer).as_str()),
        ("opaque", Some(0), "PNGBYTES")
    );
    let refused = page.fetch(&img.elsewhere("/a.png"), r#","mode":"cors","destination":"image""#).unwrap();
    assert_eq!((refused.get("failed"), refused.get("body64")), (Some(&Json::Bool(true)), None));
    for path in ["/mail.json", "/account.png"] {
        let refused = page.fetch(&img.elsewhere(path), picture).unwrap();
        assert_eq!((refused.get("failed"), refused.get("body64")), (Some(&Json::Bool(true)), None), "{path}");
        view.line("another site's document or data");
    }
    assert!(page.fetch(&img.elsewhere("/bare.png"), picture).unwrap().get("failed").is_none());
    assert_eq!(page.file(&img.elsewhere("/lib.js")).as_deref(), Some("var a = 1"));
    assert!(page.file(&img.elsewhere("/mail.json")).is_none() && page.file(&img.elsewhere("/home.js")).is_none());
    // Raw: the head, then the bytes as they are.
    let id = page.start(&format!(
        r#"{{"t":"protocol-fetch","raw":true,"request":{{"url":{}{picture}}}}}"#,
        quote(&img.elsewhere("/a.png"))
    ));
    let (head, bytes) = page.link.wait(id);
    assert_eq!((json::parse(&head).unwrap().get("body64"), bytes.as_deref()), (None, Some(&b"PNGBYTES"[..])));
    // A module and a font are asked by CORS, a script as it is.
    page.of("protocol", &img.elsewhere("/m.js"), r#","module":"same-origin""#);
    page.file(&img.elsewhere("/f.woff2"));
    let origin = |path: &str| img.headers(path, "origin")[0].clone();
    assert_eq!([origin("/m.js"), origin("/f.woff2"), origin("/lib.js")], [server.at(""), server.at(""), String::new()]);
}

#[test]
fn a_page_does_not_write_what_is_ours() {
    let server = Server::public(|_, out| html(out, "page"));
    let view = View::new();
    let page = view.open(&server.at("/from?secret=1"));
    page.set_cookie("own=1; Path=/", "");
    let forged = r#","method":"POST","body":"b","headers":{"Origin":"http://bank.test","Cookie":"forged=1","REFERER":"http://bank.test/",
        "Host":"bank.test","User-Agent":"x","Sec-Fetch-Site":"none","Proxy-Authorization":"x","Content-Length":"99","Transfer-Encoding":"chunked",
        "Connection":"close","Upgrade":"x","Via":"x","Set-Cookie":"a=1","Access-Control-Request-Method":"GET","X-Own":"mine"}"#;
    assert!(page.fetch(&server.at("/to"), forged).is_some());
    {
        let asked = server.asked.lock().unwrap();
        let to = asked.iter().find(|a| a.path() == "/to").unwrap();
        let own = [
            ("origin", server.at("")),
            ("cookie", "own=1".into()),
            ("referer", server.at("/from?secret=1")),
            ("host", format!("127.0.0.1:{}", server.port)),
            ("user-agent", USER_AGENT.into()),
            ("sec-fetch-site", "same-origin".into()),
            ("proxy-authorization", String::new()),
            ("upgrade", String::new()),
            ("via", String::new()),
            ("set-cookie", String::new()),
            ("access-control-request-method", String::new()),
            ("content-length", "1".into()),
            ("transfer-encoding", String::new()),
            ("x-own", "mine".into()),
        ];
        for (name, value) in own {
            assert_eq!(to.header(name), value, "{name}");
        }
    }
    for refused in [
        r#","headers":{"X":"a\r\nCookie: b=1"}"#,
        r#","headers":{"X y":"a"}"#,
        r#","headers":{"":"a"}"#,
        r#","headers":{"X":"a\u0000"}"#,
        r#","method":"CONNECT""#,
        r#","method":"trace""#,
        r#","method":"GET /x HTTP/1.1\r\nX: y\r\n\r\nGET""#,
        r#","body64":"*""#,
    ] {
        assert!(page.fetch(&server.at("/refused"), refused).is_none(), "{refused}");
    }
    let long = format!(r#","headers":{{"X":"{}"}}"#, "x".repeat(300 << 10));
    assert!(page.fetch(&server.at("/refused"), &long).is_none());
    assert!(server.headers("/refused", "host").is_empty());
    // Of the referrer another site sees who, not where.
    page.file(&server.elsewhere("/x.js"));
    assert_eq!(server.headers("/x.js", "referer"), [server.at("/")]);
}

#[test]
fn only_addresses_of_the_web() {
    let server = Server::public(|_, out| html(out, "page"));
    let view = View::new();
    let page = view.open(&server.at("/"));
    for address in [
        "file:///etc/hosts",
        "/etc/hosts",
        "ftp://example.com/",
        "data:text/html,x",
        "javascript:1",
        "lilyframe:x",
        "blob:x",
        "about:blank",
        "",
        "http://",
        "http:///x",
        "http://user:word@example.com/",
        "http://exa mple.com/",
        "http://example.com:99999/",
        "http://example.com:25/",
        "ws://example.com/",
    ] {
        assert!(!view.failed(address).is_empty(), "{address}");
        assert!(page.fetch(address, "").is_none(), "{address}");
        assert!(page.of("protocol", address, "").starts_with(r#"{"error""#), "{address}");
        assert!(page.frame(address, "").get("error").is_some(), "{address}");
    }
    assert_eq!(page.of("frame-load", "file:///etc/hosts", ""), r#"{"error":"not an address of the web"}"#);
    assert!(view.failed(&format!("http://example.com/{}", "x".repeat(33 << 10))).contains("32 KB"));
    assert!(
        is_address("HTTPS://x")
            && is_address("http://")
            && !is_address("http:/x")
            && !is_address("éhttp://x")
            && !is_address("httpé//")
    );
    // What a page host asks that is no request; what it names wrongly.
    assert_eq!(page.ask(r#"{"t":"shell"}"#), r#"{"error":"no request"}"#);
    assert_eq!(page.ask("[]"), r#"{"error":"no request"}"#);
    assert_eq!(page.ask(r#"{"t":"protocol"}"#), r#"{"error":"not found"}"#);
    assert_eq!(page.ask(r#"{"t":"protocol-fetch"}"#), "null");
    assert_eq!(page.link.ended(), None);
}

#[test]
fn nothing_by_http_inside_https() {
    // (No certificate of this machine is trusted: the asker is made by hand, and the request is the real one.)
    let server = Server::public(|_, out| reply(out, 200, &[HTML, ("Access-Control-Allow-Origin", "*")], b"plain"));
    let view = View::new();
    let secure = Url::parse("https://bank.test/").unwrap();
    let asker = Asker {
        origin: secure.origin(),
        address: Some(secure.clone()),
        chain: vec![secure],
        apart: false,
        secure: true,
        ..nobody()
    };
    let request = |destination| {
        let url = Url::parse(&server.at("/x")).unwrap();
        Request { destination, asker: Some(asker.clone()), ..Request::get(url) }
    };
    for destination in [Destination::Empty, Destination::Script, Destination::Image, Destination::Frame] {
        let why = fetch::fetch(&view.web, request(destination), &AtomicBool::new(false)).err().unwrap();
        assert!(why.contains("gets nothing by http"), "{why}");
    }
    assert_eq!(server.lines().len(), 0);
    // The view itself may go there, and says nothing of where it was.
    assert!(fetch::fetch(&view.web, request(Destination::Document), &AtomicBool::new(false)).is_ok());
    assert_eq!(server.headers("/x", "referer"), [""]);
    // A frame that came by https keeps its rule in a page that came by http, and so does what is in it.
    let page = view.open(&server.at("/"));
    let number = page.document.number;
    let frame =
        |url: &str, parent| Frame { url: Url::parse(url).unwrap(), policy: Policy::Usual, policies: Arc::default(), parent, opaque: false, apart: false };
    {
        let mut state = view.web.state();
        let record = state.records.get_mut(&number).unwrap();
        record.frames.insert(1, frame("https://bank.test/", 0));
        record.frames.insert(2, frame(&server.at("/in"), 1));
    }
    assert!(page.fetch(&server.at("/ok"), "").is_some());
    assert!(page.fetch_by(&server.at("/no"), "", r#","frame":1"#).is_none());
    assert!(page.fetch_by(&server.at("/no"), "", r#","frame":2"#).is_none());
    assert!(page.fetch_by(&server.at("/no"), "", r#","frame":2,"opaque":true"#).is_none());
    assert!(server.headers("/no", "host").is_empty());
}

/// The rules of unbound-electron's remote-page.test.cjs for a frame of another site, whose process may be the frame's.
#[test]
fn a_frame_of_another_site_is_that_site_and_no_other() {
    let server = Server::public(|asked, out| match asked.path() {
        "/" => reply(
            out,
            200,
            &[HTML, ("Set-Cookie", "pageSide=1; Path=/"), ("Set-Cookie", "session=secret; Path=/; HttpOnly")],
            b"page",
        ),
        "/start" => reply(out, 302, &[("Location", "/frame")], b""),
        "/frame" => reply(
            out,
            200,
            &[HTML, ("Set-Cookie", "frameSide=2; Path=/; SameSite=None; Secure"), ("Set-Cookie", "lax=3; Path=/")],
            b"frame",
        ),
        "/denied" => reply(out, 200, &[HTML, ("X-Frame-Options", "SAMEORIGIN")], b"no"),
        "/alone" => reply(out, 200, &[HTML, ("Content-Security-Policy", "sandbox allow-scripts")], b"alone"),
        _ => html(out, "in"),
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    let frame = page.frame(&server.elsewhere("/start"), r#","name":"f""#);
    assert_eq!((text(&frame, "url"), frame.get("status").and_then(Json::int)), (server.elsewhere("/frame").as_str(), Some(200)));
    assert_eq!((text(&frame, "base"), text(&frame, "referrer")), (server.elsewhere("").as_str(), server.at("/").as_str()));
    assert_eq!(std::fs::read(text(&frame, "file")).unwrap(), b"frame");
    assert_ne!(text(&frame, "root"), text(page.init().get("schemeSite").unwrap(), "root"));
    let n = frame_number(&frame);
    let by = format!(r#","frame":{n}"#);
    // Cookies: only what a frame of another site may have, whatever address it says it is.
    assert_eq!(page.cookies(&by), "frameSide=2");
    assert_eq!(page.cookies(""), "pageSide=1");
    let forged = page.of("cookie-get", &server.at("/"), &by);
    assert_eq!(forged, "\"frameSide=2\"");
    page.set_cookie("stolen=1; Path=/", &by);
    assert_eq!((page.cookies(&by).as_str(), page.cookies("").as_str()), ("frameSide=2", "pageSide=1"));
    // Its requests are the frame's: the page's own origin is another one to it.
    assert!(page.fetch_by(&server.at("/steal"), "", &by).is_none());
    assert!(page.fetch_by(&server.elsewhere("/own"), "", &by).is_some());
    assert_eq!(
        (server.headers("/steal", "origin"), server.headers("/steal", "cookie")),
        (vec![server.elsewhere("")], vec![String::new()])
    );
    assert_eq!(
        (server.headers("/own", "cookie"), server.headers("/own", "referer")),
        (vec!["frameSide=2".into()], vec![server.elsewhere("/frame")])
    );
    // Numbers that are nobody's: no more than an opaque origin.
    for by in [
        r#","frame":99"#,
        r#","frame":0"#,
        r#","frame":-1"#,
        r#","frame":1.5"#,
        r#","frame":"1""#,
        r#","frame":null"#,
        r#","frame":{}"#,
        r#","frame":1e300"#,
    ] {
        assert_eq!((page.cookies(by).as_str(), page.set_cookie("x=1", by).as_str()), ("", "0"), "{by}");
        assert!(page.stored("local", by).contains("error"), "{by}");
        assert!(page.fetch_by(&server.at("/as"), "", by).is_none(), "{by}");
    }
    assert!(
        server.headers("/as", "origin").iter().all(|o| o == "null")
            && server.headers("/as", "cookie").iter().all(String::is_empty)
    );
    // A frame in it, back at the page's own site: another site is between.
    let inner = page.frame(&server.at("/inner"), &format!(r#","parent":{n}"#));
    let by_inner = format!(r#","frame":{}"#, frame_number(&inner));
    assert_eq!((server.headers("/inner", "cookie")[0].as_str(), page.cookies(&by_inner).as_str()), ("", ""));
    // Whoever may not be framed; who gives their own origin away.
    assert!(page.frame(&server.elsewhere("/denied"), "").get("error").is_some());
    assert!(page.frame(&server.at("/denied"), "").get("frame").is_some());
    assert!(page.frame(&server.at("/denied"), &format!(r#","parent":{n}"#)).get("error").is_some());
    let alone = page.frame(&server.at("/alone"), "");
    assert_eq!(page.cookies(&format!(r#","frame":{}"#, frame_number(&alone))), "");
    assert!(page.frame(&server.at("/"), r#","parent":99"#).get("error").is_some());
    // Gone, with what is in it.
    page.document.answers.event("frame-gone", &format!(r#"{{"ev":"frame-gone","frame":{n}}}"#));
    assert_eq!((page.cookies(&by).as_str(), page.cookies(&by_inner).as_str(), page.cookies("").as_str()), ("", "", "pageSide=1"));
    let next = page.frame(&server.elsewhere("/frame"), "");
    assert!(frame_number(&next) > frame_number(&alone), "a number is given once");
}

#[test]
fn a_frame_without_an_origin_has_nothing() {
    let server = Server::public(|asked, out| match asked.path() {
        "/" => reply(out, 200, &[HTML, ("Set-Cookie", "session=secret; Path=/")], b"page"),
        "/sandboxed" => reply(out, 200, &[HTML, ("Content-Security-Policy", "sandbox")], b"alone"),
        _ => reply(out, 200, &[HTML, ("Access-Control-Allow-Origin", "*")], b"ok"),
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    let opaque = page.frame(&server.at("/frame"), r#","opaque":true"#);
    let n = frame_number(&opaque);
    // By its own word or by the record's alone: froglight's word may be missing.
    for by in [format!(r#","frame":{n},"opaque":true"#), format!(r#","frame":{n}"#), r#","opaque":true"#.into()] {
        assert_eq!((page.cookies(&by).as_str(), page.set_cookie("forged=1", &by).as_str()), ("", "0"), "{by}");
        assert!(page.stored("local", &by).contains("error"));
        page.store("local", "\"k\"", "\"v\"", &by);
        assert!(page.fetch_by(&server.at("/asked"), r#","credentials":"include""#, &by).is_none(), "a star, with cookies");
        assert!(page.fetch_by(&server.at("/asked"), "", &by).is_some());
    }
    assert!(
        server.headers("/asked", "cookie").iter().all(String::is_empty)
            && server.headers("/asked", "origin").iter().all(|o| o == "null")
    );
    assert_eq!(page.stored("local", ""), r#"{"items":[]}"#);
    // The same address without the sandbox is the page's own.
    let own = page.frame(&server.at("/frame"), "");
    let by = format!(r#","frame":{}"#, frame_number(&own));
    assert_eq!((page.cookies(&by).as_str(), page.set_cookie("forged=1; Path=/", &by).as_str()), ("session=secret", "1"));
    assert!(page.fetch_by(&server.at("/own"), "", &by).is_some());
    assert_eq!(
        (server.headers("/own", "cookie"), server.headers("/own", "origin")),
        (vec!["session=secret; forged=1".into()], vec![String::new()])
    );
    // What is in a sandbox has its walls.
    let inner = page.frame(&server.at("/frame"), &format!(r#","parent":{n}"#));
    assert_eq!(page.cookies(&format!(r#","frame":{}"#, frame_number(&inner))), "");
    let apart = page.frame(&server.at("/apart"), r#","apart":true"#);
    assert_eq!(server.headers("/apart", "cookie"), [""], "{apart:?}");
    // And a page that says so of itself.
    let alone = view.open(&server.at("/sandboxed"));
    assert_eq!((alone.cookies("").as_str(), alone.set_cookie("x=1", "").as_str()), ("", "0"));
    assert!(alone.fetch(&server.at("/alone"), "").is_some());
    assert_eq!(server.headers("/alone", "origin"), ["null"]);
}

#[test]
fn storage_is_an_origins_and_has_an_end() {
    let server = Server::public(|_, out| html(out, "page"));
    let other = Server::public(|_, out| html(out, "other"));
    let view = View::new();
    let page = view.open(&server.at("/"));
    page.store("local", "\"a\"", "\"1\"", "");
    page.store("local", "\"é\\u0000\"", "\"\\\"\\n\"", "");
    page.store("session", "\"s\"", "\"2\"", "");
    assert_eq!(page.stored("local", ""), r#"{"items":[["a","1"],["é\u0000","\"\n"]]}"#);
    assert_eq!(page.stored("session", ""), r#"{"items":[["s","2"]]}"#);
    assert!(page.stored("shared", "").contains("error"));
    // Another port, another name: others. A frame has its own, not the page's.
    assert_eq!(view.open(&other.at("/")).stored("local", ""), r#"{"items":[]}"#);
    assert_eq!(view.open(&server.elsewhere("/")).stored("local", ""), r#"{"items":[]}"#);
    let by = format!(r#","frame":{}"#, frame_number(&page.frame(&other.at("/f"), "")));
    page.store("local", "\"a\"", "\"frame\"", &by);
    assert_eq!(page.stored("local", &by), r#"{"items":[["a","frame"]]}"#);
    assert_eq!(view.open(&other.at("/")).stored("local", ""), r#"{"items":[["a","frame"]]}"#);
    // The next document of the origin finds it.
    let again = view.open(&server.at("/again"));
    again.store("local", "\"a\"", "null", "");
    assert_eq!(page.stored("local", ""), r#"{"items":[["é\u0000","\"\n"]]}"#);
    again.store("local", "null", "null", "");
    assert_eq!(
        (page.stored("local", "").as_str(), page.stored("session", "").as_str()),
        (r#"{"items":[]}"#, r#"{"items":[["s","2"]]}"#)
    );
    // 5 MB, then no more, said once.
    let big = format!("\"{}\"", "x".repeat(2 << 20));
    for key in ["\"1\"", "\"2\"", "\"3\"", "\"4\""] {
        page.store("local", key, &big, "");
    }
    assert_eq!(page.stored("local", "").len(), 2 * (2 << 20) + r#"{"items":[["1",""],["2",""]]}"#.len());
    view.line("storage is full");
    assert_eq!(view.web.heard().len(), 0);
    page.store("local", "\"1\"", "\"small\"", "");
    page.store("local", "\"3\"", &big, "");
    assert!(page.stored("local", "").contains("small") && page.stored("local", "").len() > 4 << 20);
    page.store("local", "null", "null", "");
    page.store("session", "null", "null", "");
    let bytes = view.web.state().stored.bytes;
    assert_eq!(bytes, "a".len() + "frame".len() + AN_ENTRY, "every byte is given back");
}

#[test]
fn a_views_storage_has_an_end_too() {
    let mut stored = Stored::default();
    let value = "x".repeat((5 << 20) - 100);
    let kept = (0..20).filter(|i| stored.set(&format!("http://{i}.test"), 0, "k", &value)).count();
    assert_eq!(kept, 12);
    assert!(stored.set("http://0.test", 0, "k", "less") && stored.set("http://19.test", 1, "k", "little"));
    (0..20).for_each(|i| stored.remove(&format!("http://{i}.test"), 0, None));
    stored.remove("http://19.test", 1, Some("k"));
    assert_eq!((stored.bytes, stored.by_origin.len()), (0, 0));
}

#[test]
fn forms_by_get_and_by_post() {
    let server = Server::public(|asked, out| {
        html(
            out,
            &escape(&format!("{} [{}] {}", asked.line, asked.header("content-type"), String::from_utf8_lossy(&asked.body))),
        );
    });
    let view = View::new();
    let page = view.open(&server.at("/app/form?old=1"));
    let form = |action: &str, method: &str, kind: &str, body: &str| {
        let (action, body) = (quote(action), quote(body));
        page.say(&format!(r#"{{"t":"form","action":{action},"method":"{method}","type":"{kind}","body":{body}}}"#));
    };
    let show = |visit: Visit| {
        assert_eq!(visit.from, Some(page.document.number));
        view.page(view.visit(visit)).html()
    };
    form("find?x=1#part", "get", "", "q=a+b&r=%C3%A9");
    let visit = view.goes();
    assert_eq!((visit.address.as_str(), &visit.form), (server.at("/app/find?q=a+b&r=%C3%A9#part").as_str(), &None));
    assert_eq!(show(visit), "GET /app/find?q=a+b&amp;r=%C3%A9 [] ");
    form(&server.at("/post?k=1"), "post", "application/x-www-form-urlencoded", "a=1&b=2");
    assert_eq!(show(view.goes()), "POST /post?k=1 [application/x-www-form-urlencoded] a=1&amp;b=2");
    assert_eq!(server.headers("/post?k=1", "origin"), [server.at("")]);
    let parts = "--B\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--B--\r\n";
    form("/parts", "post", "multipart/form-data; boundary=B", parts);
    assert_eq!(show(view.goes()), format!("POST /parts [multipart/form-data; boundary=B] {}", escape(parts)));
    // Of many, the last one counts; a type no form has, an address of no site, a method unknown.
    form("/1", "get", "", "");
    form("/2", "post", "text/plain", "a=1\r\n");
    assert_eq!(view.goes().address, server.at("/2"));
    form("/x", "post", "application/json", "{}");
    form("/x", "post", "text/plain\\r\\nX: y", "{}");
    form("file:///etc/hosts", "get", "", "");
    form("javascript:alert(1)", "post", "text/plain", "");
    view.line("go nowhere");
    assert!(!view.web.heard().iter().any(|h| matches!(h, Heard::Goes(..))));
    // Where a script goes.
    assert_eq!(page.ask(&format!(r#"{{"t":"navigate","request":{{"url":{},"replace":true}}}}"#, quote("other#x"))), "1");
    assert_eq!(view.goes().address, server.at("/app/other#x"));
    page.ask(r#"{"t":"navigate","request":{"url":"data:text/html,x"}}"#);
    assert!(!view.web.heard().iter().any(|h| matches!(h, Heard::Goes(..))));
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

#[test]
fn what_is_shown_of_each_kind() {
    let server = Server::public(|asked, out| match asked.path() {
        "/text" => reply(out, 200, &[("Content-Type", "text/plain; charset=windows-1251")], b"<b>\xCF\xF0"),
        "/json" => reply(out, 200, &[("Content-Type", "application/json")], b"{\"a\":\"<\"}"),
        "/picture.png?x=\"" | "/picture.png?x=%22" => reply(out, 200, &[("Content-Type", "image/png")], b"PNG"),
        "/pdf" => reply(out, 200, &[("Content-Type", "application/pdf")], b"%PDF"),
        "/kept" => reply(out, 200, &[HTML, ("Content-Disposition", "attachment; filename=x")], b"<p>"),
        "/nothing" => reply(out, 204, &[], b""),
        "/lost" => reply(out, 404, &[HTML], b"<p>lost"),
        "/broken" => reply(out, 500, &[], b""),
        "/bom" => reply(out, 200, &[("Content-Type", "text/html; charset=iso-8859-1")], b"\xEF\xBB\xBF<p>\xC3\xA9"),
        "/meta" => reply(out, 200, &[("Content-Type", "text/html")], b"<meta charset=koi8-r><p>\xF0"),
        "/said" => reply(out, 200, &[("Content-Type", "text/html; charset=shift_jis")], b"<meta charset=koi8-r><p>\x93\xFA"),
        "/locked" => reply(out, 401, &[HTML, ("WWW-Authenticate", "Basic realm=\"x\"")], b"<p>who are you"),
        "/packed" => reply(out, 200, &[HTML, ("Content-Encoding", "gzip")], &GZIP),
        _ => html(out, "<p>page"),
    });
    // `<p>packed`, by gzip.
    const GZIP: [u8; 29] =
        [31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 179, 41, 176, 43, 72, 76, 206, 78, 77, 1, 0, 68, 125, 52, 234, 9, 0, 0, 0];
    let view = View::new();
    assert!(view.open(&server.at("/text")).html().ends_with("<pre>&lt;b&gt;Пр</pre>"));
    assert!(view.open(&server.at("/json")).html().ends_with("<pre>{&quot;a&quot;:&quot;&lt;&quot;}</pre>"));
    let picture = view.open(&server.at("/picture.png?x=\""));
    assert!(picture.html().contains(&format!("<img src=\"{}\"", server.at("/picture.png?x=%22"))), "{}", picture.html());
    assert_eq!(picture.file(&server.at("/picture.png?x=%22")).as_deref(), Some("PNG"));
    assert_eq!(server.lines().iter().filter(|l| l.contains("picture")).count(), 1, "it came already");
    for path in ["/pdf", "/kept"] {
        assert!(matches!(view.go(&server.at(path)), Heard::File(_, at) if at == server.at(path)), "{path}");
    }
    assert!(view.failed(&server.at("/nothing")).contains("204"));
    assert_eq!(
        (view.open(&server.at("/lost")).html().as_str(), view.open(&server.at("/broken")).html().as_str()),
        ("<p>lost", "")
    );
    let html = |path: &str| view.open(&server.at(path)).html();
    assert_eq!((html("/bom"), html("/said")), ("<p>é".into(), "<meta charset=koi8-r><p>日".into()));
    assert_eq!(
        (html("/meta"), html("/locked"), html("/packed")),
        ("<meta charset=koi8-r><p>П".into(), "<p>who are you".into(), "<p>packed".into())
    );
    assert!(server.headers("/locked", "authorization").iter().all(String::is_empty), "nobody is asked for a password");
    // For a page that sends the view to nothing, nothing happens.
    let page = view.open(&server.at("/"));
    let number = view.next.replace(view.next.get() + 1);
    view.web.go(number, Visit { address: server.at("/nothing"), from: Some(page.document.number), form: None });
    let any = |h: &Heard| (!matches!(h, Heard::Console(..))).then_some(());
    assert!(view.hear(any, Duration::from_millis(600)).is_none());
    // Unpacked, an answer does not say how long it was on its way.
    let packed = page.fetch(&server.at("/packed"), "").unwrap();
    assert_eq!((body(&packed).as_str(), packed.get("headers").unwrap().get("content-length")), ("<p>packed", None));
    assert_eq!(packed.get("headers").unwrap().get("content-encoding"), None);
}

#[test]
fn bodies_in_pieces_too_large_and_cut_short() {
    let server = Server::public(|asked, out| match asked.path() {
        "/pieces" => {
            let _ = out.write_all(b"HTTP/1.1 200 X\r\nTransfer-Encoding: chunked\r\n\r\n");
            for i in 0..200 {
                let piece = format!("{i:04}").repeat(250);
                let _ = out.write_all(format!("{:x}\r\n{piece}\r\n", piece.len()).as_bytes());
                if i % 50 == 0 {
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
            let _ = out.write_all(b"0\r\n\r\n");
        }
        "/said" => {
            let _ = out.write_all(b"HTTP/1.1 200 X\r\nContent-Length: 70000000000\r\n\r\n");
            let _ = out.write_all(&[b'x'; 4096]);
        }
        "/endless" => {
            let _ = out.write_all(b"HTTP/1.1 200 X\r\nTransfer-Encoding: chunked\r\n\r\n");
            let piece = [b"100000\r\n", &vec![b'x'; 1 << 20][..], b"\r\n"].concat();
            // (32 MB at most: what is sent for ever could fill the memory of the machine that runs the test.)
            let _ = (0..32).try_for_each(|_| out.write_all(&piece));
        }
        "/short" => {
            let _ = out.write_all(b"HTTP/1.1 200 X\r\nContent-Length: 100\r\n\r\nabc");
            let _ = out.shutdown(std::net::Shutdown::Both);
        }
        "/headers" => {
            let _ = out.write_all(b"HTTP/1.1 200 X\r\nContent-Length: 0\r\n");
            for i in 0..300 {
                let _ = out.write_all(format!("X-{i}: {}\r\n", "x".repeat(1000)).as_bytes());
            }
            let _ = out.write_all(b"\r\n");
        }
        "/noise" => {
            let _ = out.write_all(b"SSH-2.0-OpenSSH\r\n\r\n");
            let _ = out.shutdown(std::net::Shutdown::Both);
        }
        _ => html(out, "page"),
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    let pieces = body(&page.fetch(&server.at("/pieces"), "").unwrap());
    assert!(pieces.len() == 200_000 && pieces.starts_with("0000") && pieces.ends_with("0199"));
    for (path, why) in [("/said", "over 16 MB"), ("/endless", "over 16 MB"), ("/short", ""), ("/headers", "over 256 KB")] {
        assert!(page.fetch(&server.at(path), "").is_none(), "{path}");
        let said = view.line(&server.at("")).1;
        println!("{path}: {said}");
        assert!(said.contains(why), "{path}: {said}");
    }
    // (What is no HTTP is a page of HTTP/0.9 to the system: its own origin's, so no other page reads it.)
    assert!(page.fetch(&server.elsewhere("/noise"), "").is_none());
    assert!(page.fetch(&server.at("/after"), "").is_some());
    assert_eq!(view.web.room.taken(), 0);
}

#[test]
fn what_nobody_waits_for_is_stopped() {
    let (closed, open) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let seen = closed.clone();
    let server = Server::public(move |asked, out| match asked.path() {
        "/slow" => {
            open.store(true, Ordering::Relaxed);
            let _ = out.write_all(b"HTTP/1.1 200 X\r\nTransfer-Encoding: chunked\r\n\r\n");
            while out.write_all(b"1\r\nx\r\n").is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
            seen.store(true, Ordering::Relaxed);
        }
        _ => html(out, "page"),
    });
    let until = |what: &dyn Fn() -> bool, why: &str| {
        let since = Instant::now();
        while !what() {
            assert!(since.elapsed() < Duration::from_secs(5), "{why}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let view = View::new();
    let page = view.open(&server.at("/"));
    let slow = format!(r#"{{"t":"protocol-fetch","request":{{"url":{}}}}}"#, quote(&server.at("/slow")));
    let idle = || view.web.state().working == 0;
    // Forgotten.
    let id = page.start(&slow);
    until(&|| view.web.state().working == 1, "never asked");
    std::thread::sleep(Duration::from_millis(200));
    page.document.answers.forgotten(id);
    until(&|| idle() && closed.load(Ordering::Relaxed), "not stopped");
    assert!(!page.link.told.lock().unwrap().contains_key(&id), "a forgotten request has no answer");
    // A document replaced while it comes: its word is never heard.
    view.web.go(100, Visit { address: server.at("/slow"), from: None, form: None });
    std::thread::sleep(Duration::from_millis(100));
    view.web.go(101, Visit { address: server.at("/next"), from: None, form: None });
    assert!(matches!(view.came(101), Heard::Document(_)));
    until(&idle, "the first one goes on");
    let of_100 = |h: &Heard| matches!(h, Heard::Document(Document { number: 100, .. }) | Heard::Failed(100, _)).then_some(());
    assert!(view.hear(of_100, Duration::from_millis(200)).is_none());
    // A page host that is over.
    let ids = [page.start(&slow), page.start(&slow)];
    std::thread::sleep(Duration::from_millis(100));
    page.document.answers.over();
    until(&idle, "a page that is over asks on");
    assert!(ids.iter().all(|id| !page.link.told.lock().unwrap().contains_key(id)));
    assert!(!view.web.state().records.contains_key(&page.document.number));
    // The view.
    let page = view.open(&server.at("/"));
    page.start(&slow);
    view.web.go(200, Visit { address: server.at("/slow"), from: None, form: None });
    std::thread::sleep(Duration::from_millis(100));
    view.web.end();
    until(&idle, "a view that ended asks on");
    until(&|| view.web.state().workers == 0, "threads are left");
    assert!(view.web.heard().is_empty());
}

#[test]
fn six_at_a_host_and_the_view_before_all() {
    let (now, most) = (Arc::new(Mutex::new((0, 0))), Arc::new(Mutex::new(0)));
    let (count, top) = (now.clone(), most.clone());
    let server = Server::public(move |asked, out| {
        if asked.path().starts_with("/x") {
            let mut n = count.lock().unwrap();
            n.0 += 1;
            let mut top = top.lock().unwrap();
            *top = n.0.max(*top);
            drop(top);
            drop(n);
            std::thread::sleep(Duration::from_millis(100));
            count.lock().unwrap().0 -= 1;
        }
        html(out, "x");
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    let start =
        |i: i32| page.start(&format!(r#"{{"t":"protocol-fetch","request":{{"url":{}}}}}"#, quote(&server.at(&format!("/x{i}")))));
    let ids: Vec<u64> = (0..60).map(start).collect();
    std::thread::sleep(Duration::from_millis(50));
    let since = Instant::now();
    view.open(&server.at("/first"));
    let took = since.elapsed();
    let refused = ids.iter().filter(|id| page.link.wait(**id).0 == "null").count();
    let lines: Vec<String> =
        view.web.heard().iter().filter_map(|h| if let Heard::Console(_, _, t) = h { Some(t.clone()) } else { None }).collect();
    assert_eq!(refused, 0, "{lines:?}");
    assert_eq!(*most.lock().unwrap(), 6);
    assert!(took < Duration::from_millis(500), "the view waited for its page's requests: {took:?}");
    assert!(ids.iter().all(|id| page.link.times.lock().unwrap()[id] == 1));
}

/// What a page sends is in the application's memory while its server takes it: so much at once, the rest waits, and nothing is refused.
#[test]
fn what_a_page_sends_has_an_end_too() {
    let (there, open) = (Arc::new(Mutex::new((0, 0))), Arc::new(AtomicBool::new(false)));
    let (count, until) = (there.clone(), open.clone());
    let server = Server::public(move |asked, out| {
        if asked.path() == "/up" {
            let mut n = count.lock().unwrap();
            *n = (n.0 + 1, n.1.max(n.0 + 1));
            drop(n);
            while !until.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
            count.lock().unwrap().0 -= 1;
        }
        html(out, "x");
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    let body = "x".repeat(10 << 20);
    let ask = |method: &str, body: &str| {
        page.start(&format!(
            r#"{{"t":"protocol-fetch","request":{{"url":{},"method":"{method}","body":"{body}"}}}}"#,
            quote(&server.at(if body.is_empty() { "/small" } else { "/up" }))
        ))
    };
    let large: Vec<u64> = (0..6).map(|_| ask("POST", &body)).collect();
    let since = Instant::now();
    while there.lock().unwrap().0 < 4 && since.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    // (A small one goes before those that wait.)
    assert!(page.link.wait(ask("GET", "")).0.contains("\"status\":200"));
    // (Who gave its answer is done a moment after it.)
    let since = Instant::now();
    while view.web.state().working != 4 && since.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((*there.lock().unwrap(), view.web.state().working), ((4, 4), 4));
    open.store(true, Ordering::Relaxed);
    for id in large {
        assert!(page.link.wait(id).0.contains("\"status\":200"));
    }
    assert!(there.lock().unwrap().1 <= 4 && page.link.ended().is_none());
    let since = Instant::now();
    while view.web.state().working > 0 && since.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let state = view.web.state();
    assert_eq!((state.bytes_asked, state.bytes_waiting), (0, 0));
}

#[test]
fn a_page_host_that_breaks_a_rule_is_ended() {
    let server = Server::public(|_, out| html(out, "page"));
    let view = View::new();
    let ended = |ready: bool, by: &dyn Fn(&Page)| {
        let page = match view.go(&server.at("/")) {
            Heard::Document(document) => document,
            _ => panic!(),
        };
        let link = Arc::new(Link::default());
        let page = Page { document: page, sends: link.clone(), link, next: 1.into() };
        if ready {
            page.say(r#"{"t":"ready"}"#);
        }
        by(&page);
        page.link.ended().is_some()
    };
    // Before web.js has run, only what the page host itself asks.
    assert!(!ended(false, &|p| assert!(p.file(&server.at("/x.js")).is_some())));
    for message in
        [r#"{"t":"cookie-get","url":"x"}"#, r#"{"t":"storage-get","kind":"local"}"#, r#"{"t":"navigate","request":{"url":"/x"}}"#]
    {
        assert!(ended(false, &|p| p.document.answers.asked(&p.sends, 1, message)), "{message}");
        assert!(!ended(true, &|p| p.document.answers.asked(&p.sends, 1, message)), "{message}");
    }
    assert!(ended(false, &|p| p.say(r#"{"t":"copy","text":"x"}"#)));
    let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    let many = |n: usize| format!("[{}0]", "0,".repeat(n));
    for (message, ends) in [
        ("{".to_owned(), true),
        ("nothing".to_owned(), true),
        (String::new(), true),
        (deep(60), false),
        (deep(70), true),
        (deep(1_000_000), true),
        (many(8000), false),
        (many(100_000), true),
        (r#"{"t":"unheard-of"}"#.to_owned(), false),
        ("null".to_owned(), false),
    ] {
        let short = &message[..message.len().min(20)];
        assert_eq!(ended(true, &|p| p.say(&message)), ends, "said {short}");
        assert_eq!(ended(true, &|p| p.document.answers.asked(&p.sends, 1, &message)), ends, "asked {short}");
    }
    assert!(!ended(true, &|p| p.document.answers.event("frame-gone", "{")), "an event is not worth it");
    // More requests waiting than any page has.
    let slow = Server::public(|_, _| std::thread::sleep(Duration::from_secs(60)));
    let message = format!(r#"{{"t":"protocol-fetch","request":{{"url":{}}}}}"#, quote(&slow.at("/")));
    assert!(!ended(true, &|p| (0..4096).for_each(|_| _ = p.start(&message))));
    assert!(ended(true, &|p| (0..4110).for_each(|_| _ = p.start(&message))));
    let heavy =
        format!(r#"{{"t":"protocol-fetch","request":{{"url":{},"body":"{}"}}}}"#, quote(&slow.at("/")), "x".repeat(50 << 20));
    assert!(ended(true, &|p| (0..10).for_each(|_| _ = p.start(&heavy))));
    assert_eq!(view.web.state().bytes_waiting, 0);
}

#[test]
fn frames_the_console_and_the_copied_text_have_an_end() {
    let server = Server::public(|_, out| html(out, "page"));
    let view = View::new();
    let page = view.open(&server.at("/"));
    let mut parent = 0;
    for deep in 1..=9 {
        let frame = page.frame(&server.at("/deep"), &if parent == 0 { String::new() } else { format!(r#","parent":{parent}"#) });
        assert_eq!(frame.get("error").is_some(), deep == 9, "{deep}");
        parent = frame.get("frame").and_then(Json::int).unwrap_or(0);
    }
    let ids: Vec<u64> =
        (0..260).map(|_| page.start(&format!(r#"{{"t":"frame-load","url":{}}}"#, quote(&server.at("/many"))))).collect();
    let made = ids.iter().filter(|id| page.link.wait(**id).0.contains("\"frame\"")).count();
    assert_eq!(made, 256 - 8);
    view.web.heard();
    // 200 lines a second; how many were lost is said after.
    let line = |text: &str| page.say(&format!(r#"{{"t":"console","level":1,"message":{}}}"#, quote(text)));
    std::thread::sleep(Duration::from_millis(1100));
    (0..5000).for_each(|i| line(&format!("line {i}")));
    let told = view.web.heard();
    assert!((200..=400).contains(&told.len()), "{}", told.len());
    std::thread::sleep(Duration::from_millis(1100));
    line(&"é".repeat(20_000));
    assert!(view.line("more lines").1.starts_with(char::is_numeric));
    assert_eq!(view.line("é").1.len(), LONGEST_LINE);
    // Said while the application does not look: kept up to an end.
    page.say(r#"{"t":"console","level":99,"message":"high"}"#);
    page.say(r#"{"t":"console","level":-5}"#);
    assert_eq!(view.line("high").0, 2);
    // Of copies and addresses the last one.
    let copy = |text: &str| page.say(&format!(r#"{{"t":"copy","text":{}}}"#, quote(text)));
    (0..100).for_each(|i| copy(&format!("copy {i}")));
    copy(&"x".repeat((1 << 20) + 1));
    for at in ["/a", "/b#c"] {
        page.say(&format!(r#"{{"t":"address","url":{}}}"#, quote(&server.at(at))));
    }
    page.say(&format!(r#"{{"t":"address","url":{}}}"#, quote(&server.elsewhere("/other"))));
    page.say(r#"{"t":"address","url":"https://bank.test/"}"#);
    let heard = view.web.heard();
    let copies: Vec<&str> =
        heard.iter().filter_map(|h| if let Heard::Copied(_, t) = h { Some(t.as_str()) } else { None }).collect();
    let addresses: Vec<&str> =
        heard.iter().filter_map(|h| if let Heard::Address(_, t) = h { Some(t.as_str()) } else { None }).collect();
    assert_eq!((copies, addresses), (vec!["copy 99"], vec![server.at("/b#c").as_str()]));
    page.file(&server.at("/after.js"));
    assert_eq!(server.headers("/after.js", "referer"), [server.at("/b")], "its address now");
}

#[test]
fn a_certificate_nobody_vouches_for_is_refused() {
    let folder = super::super::files::tests::place("tls");
    let (key, certificate) = (folder.given().join("k"), folder.given().join("c"));
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let openssl = |words: &[&str]| {
        let mut command = std::process::Command::new("/usr/bin/openssl");
        command
            .args(words)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        command
    };
    let (key, certificate) = (key.to_str().unwrap(), certificate.to_str().unwrap());
    let made = openssl(&[
        "req",
        "-x509",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-days",
        "2",
        "-subj",
        "/CN=localhost",
        "-keyout",
        key,
        "-out",
        certificate,
    ]);
    assert!({ made }.status().unwrap().success());
    let at = format!("127.0.0.1:{port}");
    let mut server =
        openssl(&["s_server", "-accept", &port.to_string(), "-key", key, "-cert", certificate, "-www"]).spawn().unwrap();
    while TcpStream::connect(&at).is_err() {
        std::thread::sleep(Duration::from_millis(50));
    }
    // (The application's own address, on this machine: that lets it be reached, not trusted.)
    let why = View::new().failed(&format!("https://localhost:{port}/"));
    server.kill().unwrap();
    server.wait().unwrap();
    assert!(why.contains("certificate"), "{why}");
}

#[test]
#[ignore = "holds up the network of the whole process for a while: alone"]
fn headers_without_an_end_hold_nothing_up_for_long() {
    let server = Server::public(|asked, out| match asked.path() {
        // (Long lines, short ones, and names that are never the same: the system takes its time by square for the first two.)
        path @ ("/long" | "/short" | "/other") => {
            let _ = out.write_all(b"HTTP/1.1 200 X\r\n");
            let (long, short) = (format!("X: {}\r\n", "x".repeat(1000)).repeat(60), "x: y\r\n".repeat(10_000));
            let (mut from, mut sent) = (0, 0);
            // (32 MB, then silence: for ever, it could fill the memory of the machine that runs the test.)
            while sent < 32 << 20
                && match path {
                    "/long" => {
                        sent += long.len();
                        out.write_all(long.as_bytes())
                    }
                    "/short" => {
                        sent += short.len();
                        out.write_all(short.as_bytes())
                    }
                    _ => {
                        (from, sent) = (from + 5000, sent + 55_000);
                        out.write_all((from..from + 5000).map(|i| format!("x{i}: y\r\n")).collect::<String>().as_bytes())
                    }
                }
                .is_ok()
            {}
            if sent >= 32 << 20 {
                std::thread::sleep(Duration::from_secs(20));
            }
        }
        "/late" => {
            std::thread::sleep(Duration::from_secs(7));
            html(out, "late");
        }
        _ => html(out, "page"),
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    // A server that takes its time is not one of these.
    assert_eq!(body(&page.fetch(&server.at("/late"), "").unwrap()), "late");
    let ask = |path: &str| page.start(&format!(r#"{{"t":"protocol-fetch","request":{{"url":{}}}}}"#, quote(&server.at(path))));
    for path in ["/long", "/short", "/other"] {
        let (since, bad) = (Instant::now(), ask(path));
        std::thread::sleep(Duration::from_millis(500));
        let meanwhile = ask("/good");
        assert_eq!(page.link.wait(bad).0, "null");
        let took = since.elapsed();
        // (One that waited for its head at that time is given up with it, or answered late: whose headers they are is not known.)
        let other = if page.link.wait(meanwhile).0 == "null" { "given up too" } else { "answered" };
        let (over, next) = (since.elapsed(), Instant::now());
        assert!(page.fetch(&server.at("/next"), "").is_some(), "{path}: the network is still held up");
        let next = next.elapsed();
        println!("{path}: given up after {took:?}; the one beside it {other} after {over:?}; the next one took {next:?}");
        assert!(over < Duration::from_secs(9) && next < Duration::from_secs(2), "{path}: {took:?} {over:?} {next:?}");
    }
    view.line("have no end");
}

#[test]
#[ignore = "25 seconds"]
fn a_server_that_says_nothing_is_given_up() {
    let server = Server::public(|asked, out| {
        if asked.path() == "/silent" {
            std::thread::sleep(Duration::from_secs(60));
        }
        html(out, "page");
    });
    let view = View::new();
    let page = view.open(&server.at("/"));
    let since = Instant::now();
    assert!(page.fetch(&server.at("/silent"), "").is_none());
    assert!((24..29).contains(&since.elapsed().as_secs()), "{:?}", since.elapsed());
    view.line("said nothing for 25 s");
}

#[test]
#[ignore = "counts what the whole process holds: alone, with --release"]
fn a_thousand_requests_leave_nothing() {
    let server = Server::public(|asked, out| match asked.path() {
        "/away" => goes(out, 302, "/end"),
        "/lost" => {
            let _ = out.shutdown(std::net::Shutdown::Both);
        }
        _ => reply(out, 200, &[("Content-Type", "text/plain"), ("Set-Cookie", "a=1")], &[b'x'; 20_000]),
    });
    let count = |of: &str| std::fs::read_dir(of).unwrap().count();
    let resident = || {
        let pid = std::process::id().to_string();
        let out = std::process::Command::new("/bin/ps").args(["-o", "rss=", "-p", &pid]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().parse::<usize>().unwrap()
    };
    let threads = || {
        let pid = std::process::id().to_string();
        let out = std::process::Command::new("/bin/ps").args(["-M", &pid]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().lines().count() - 1
    };
    let view = View::new();
    let turn = |requests: usize| {
        let page = view.open(&server.at("/"));
        for some in (0..requests).collect::<Vec<_>>().chunks(100) {
            let ids: Vec<u64> = some
                .iter()
                .map(|i| {
                    let path = ["/a.txt", "/away", "/lost", "/b.txt"][i % 4];
                    let kind = ["protocol", "protocol-fetch"][i / 4 % 2];
                    let at = quote(&server.at(path));
                    page.start(&format!(r#"{{"t":"{kind}","url":{at},"request":{{"url":{at}}}}}"#))
                })
                .collect();
            page.document.answers.forgotten(ids[50.min(ids.len() - 1)]);
            ids.iter().enumerate().filter(|(i, _)| *i != 50.min(ids.len() - 1)).for_each(|(_, id)| _ = page.link.wait(*id));
        }
        view.web.heard();
        page.document.place.given()
    };
    turn(400);
    std::thread::sleep(IDLE + Duration::from_secs(2));
    let before = (count("/dev/fd"), threads(), resident());
    let grown: Vec<usize> = (0..10)
        .map(|_| {
            let folder = turn(1000);
            assert!(!folder.exists(), "a document's folder goes with it");
            // (What this server wrote down of each request is the test's, not the library's.)
            server.asked.lock().unwrap().clear();
            resident()
        })
        .collect();
    assert_eq!((under_way(), view.web.room.taken()), (0, 0));
    std::thread::sleep(IDLE + Duration::from_secs(2));
    let after = (count("/dev/fd"), threads(), resident());
    println!(
        "descriptors, threads, KB resident: {before:?} before, {after:?} after 10000 requests; KB at each thousand {grown:?}"
    );
    let state = view.web.state();
    assert_eq!((state.workers, state.waiting.len(), state.records.len(), state.hosts.len()), (0, 0, 0, 0));
    assert!(after.0 <= before.0 + 4 && after.1 <= before.1 + 4, "{before:?} {after:?}");
    // (The first thousands fill what the system and the allocator keep; a leak goes on.)
    assert!(after.2 < before.2 + 20_000 && grown[9] < grown[4] + 3_000, "{before:?} {after:?} {grown:?}");
}

#[test]
fn what_the_application_may_bind() {
    let to = Arc::new(Mutex::new(String::new()));
    let end = to.clone();
    let server = Server::public(move |asked, out| {
        let kind = |of: &str, more: &[(&str, &str)], out: &mut TcpStream| {
            reply(out, 200, &[&[("Content-Type", of)], more].concat(), b"<p>page</p>");
        };
        let policy = |value: &'static str| [("Content-Security-Policy", value)];
        match asked.path() {
            "/xhtml" => kind("application/xhtml+xml", &[], out),
            "/capitals" => kind("Text/HTML ; charset=utf-8", &[], out),
            "/text" => kind("text/plain", &[], out),
            "/svg" => kind("image/svg+xml", &[], out),
            "/none" => reply(out, 200, &[], b"<!doctype html><p>page</p>"),
            "/shut" => kind("text/html", &policy("default-src 'self'; SandBox allow-scripts"), out),
            "/two" => kind("text/html", &policy("sandbox allow-same-origin, sandbox"), out),
            "/open" => kind("text/html", &policy("sandbox allow-scripts allow-same-origin"), out),
            "/still" => kind("text/html", &policy("sandbox allow-same-origin"), out),
            "/on" => goes(out, 302, &end.lock().unwrap()),
            _ => html(out, "<p>page</p>"),
        }
    });
    let own_page = server.at("/");
    let far = Server::public(move |asked, out| match asked.path() {
        "/on" => goes(out, 302, &own_page),
        _ => html(out, "<p>page</p>"),
    });
    FAR.lock().unwrap().push(far.port);
    let view = View::new();
    let own = format!("http://127.0.0.1:{}", server.port);
    assert!(view.web.allows.set(Box::new(move |origin: &str| origin == own)).is_ok());
    let may = |address: &str| {
        let page = view.open(address);
        (page.document.sound, page.document.bound)
    };
    for (path, sound) in [
        ("/", true),
        ("/xhtml", true),
        ("/capitals", true),
        ("/open", true),
        ("/text", false),
        ("/svg", false),
        ("/none", false),
        ("/shut", false),
        ("/two", false),
        ("/still", false),
    ] {
        assert_eq!(may(&server.at(path)), (sound, sound), "{path}");
        assert_eq!(may(&server.elsewhere(path)), (sound, false), "{path} of another origin");
    }
    // By http, from what is not this machine by its name: itself, or on the way.
    assert_eq!(may(&far.at("/")), (false, false));
    *to.lock().unwrap() = server.at("/");
    assert_eq!(view.open(&far.at("/on")).document.address, server.at("/"));
    assert_eq!(may(&far.at("/on")), (false, false));
    assert_eq!(may(&server.elsewhere("/on")), (true, true), "the last address counts, over this machine");
}

#[test]
fn what_a_page_says_has_an_end() {
    let mut words = Words::default();
    let of = |number: i64, bytes: usize| Word::Said { number, bytes, line: Line::Message("1".into()) };
    let line = |n: i64| of(n, 9000);
    assert!(words.put(Word::Took(1)) && words.put(Word::Took(2)) && words.put(line(1)));
    assert_eq!(std::mem::take(&mut words.took), 3);
    // (What it took is known at once, whatever waits before that.)
    assert!(words.put(Word::Took(usize::MAX)) && words.put(Word::Took(5)));
    assert_eq!(words.took, usize::MAX);
    assert_eq!((words.take(), words.take()), (Some(Word::Took(3)), Some(line(1))));
    assert_eq!((words.take(), words.take(), words.bytes), (Some(Word::Took(usize::MAX)), None, 0));
    let most = (0..2000).take_while(|n| words.put(line(*n))).count();
    assert_eq!(most, MOST_WORD_BYTES / 9000);
    assert!(words.put(Word::Took(1)) && words.put(of(0, 0)) && !words.put(line(0)));
    while words.take().is_some() {}
    assert_eq!((0..2000).take_while(|n| words.put(of(*n, 1))).count(), MOST_WORDS);
    assert_eq!((words.said, words.bytes), (MOST_WORDS, MOST_WORDS));
}

//! Pages of the web, from small servers of these tests' own on 127.0.0.1: one that has nothing of the application's, and one
//! that is bound to it. Where the library shows no page of the web, that is what is checked.

mod common;

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use common::{LONG, click, color, library, on_a_deep_stack, page, said};
use lilyframe_embed::{Driver, Event, Go, Library, Page, Picture, Status, ViewOptions};

/// Red, green once it is clicked. It asks for /clicked then, and for /given when it finds something of the application's.
const SHOP: &str = "<!doctype html><title>Shop</title><body style='margin:0;background:rgb(200,0,0)' \
    onclick='fetch(\"/clicked\"); document.body.style.background = \"rgb(0,200,0)\"'>\
    <script>window.lilyframe && fetch('/given')</script>";

/// The server's port, and what it is asked for.
fn serve() -> (u16, Receiver<String>) {
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = server.local_addr().unwrap().port();
    let (asked, paths) = channel();
    std::thread::spawn(move || {
        for visitor in server.incoming().flatten() {
            let _ = answer(&visitor, &asked);
        }
    });
    (port, paths)
}

/// Answers one request with the page, and tells its path.
fn answer(mut visitor: &TcpStream, asked: &Sender<String>) -> Option<()> {
    let mut lines = BufReader::new(visitor).lines();
    let first = lines.next()?.ok()?;
    let _ = asked.send(first.split(' ').nth(1)?.to_owned());
    while !lines.next()?.ok()?.is_empty() {}
    let head =
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", SHOP.len());
    visitor.write_all((head + SHOP).as_bytes()).ok()
}

/// Whether pages of the web are shown here.
fn there() -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| {
        // (Its folder is named here, where there is one; without a name it is the same.)
        let web = library().with_file_name("web");
        let page_host = web.is_dir().then_some(&*web);
        lilyframe_embed::init(&Library { file: Some(&library()), page_host, ..Library::default() }).unwrap();
        lilyframe_embed::machine().unwrap().web
    })
}

#[test]
fn a_page_of_the_web() {
    on_a_deep_stack(shown);
}

fn shown() {
    let there = there();
    let (port, asked) = serve();
    let shop = Page::new(ViewOptions { width: 480, height: 400, ..ViewOptions::default() }).unwrap();
    if let Err(why) = shop.show(format!("HTTP://127.0.0.1:{port}/shop?q=%C3%A9#top")) {
        assert!(!there, "{why}");
        // (Not by eprintln: a test that passes keeps what that says to itself.)
        let _ = writeln!(io::stderr(), "a page of the web: not checked: {why}");
        return;
    }
    assert!(there);
    let address = said(&shop, address);
    assert_eq!(address, (format!("http://127.0.0.1:{port}/shop?q=%C3%A9#top"), false, false));
    assert_eq!(said(&shop, |e| if let Event::Loaded { title, .. } = e { Some(title) } else { None }), "Shop");
    becomes(&shop, 150.0, 100.0, [200, 0, 0, 255]);
    click(&shop, 150.0, 100.0);
    becomes(&shop, 150.0, 100.0, [0, 200, 0, 255]);

    // Nothing of the application's reaches it.
    loop {
        let path = asked.recv_timeout(LONG).expect("the page asks for /clicked");
        assert_ne!(path, "/given");
        if path == "/clicked" {
            break;
        }
    }
    shop.set("secret", 1).unwrap();
    said(&shop, |e| matches!(e, Event::Console { text, .. } if text.contains("nothing of the application's")).then_some(()));
    let refused = shop.call::<()>("heal", 1).unwrap_err();
    assert!(refused.status() == Status::CallFailed && refused.to_string().contains("a page of the web"), "{refused}");

    // One of the application's own after it, then an address no page may reach.
    shop.show(page().join("index.html")).unwrap();
    becomes(&shop, 58.0, 130.0, [0x2f, 0x6f, 0xde, 0xff]);
    shop.show("http://127.0.0.1:1/").unwrap();
    let refused = shop.wait_loaded(LONG).unwrap_err();
    assert!(refused.status() == Status::LoadFailed && refused.to_string().contains("127.0.0.1:1"), "{refused}");
    let why = said(&shop, |e| if let Event::LoadFailed { why } = e { Some(why) } else { None });
    assert!(why.contains("127.0.0.1:1"), "{why}");
}

/// An address, and whether there is a way back and forward.
fn address(event: Event) -> Option<(String, bool, bool)> {
    if let Event::Address { address, back, forward } = event { Some((address, back, forward)) } else { None }
}

/// What the page of a bound site did with the application: what it bought, and the gold it wrote.
type Seen = Arc<Mutex<(Vec<String>, i64)>>;

/// (A macro: a page the application runs and a threaded one take functions of other bounds.)
macro_rules! bound {
    ($page:expr) => {{
        if !there() {
            return; // (`a_page_of_the_web` says so.)
        }
        let (page, seen) = ($page.unwrap(), Seen::default());
        let (shop, back, purse) = (seen.clone(), seen.clone(), seen.clone());
        page.define("buy", move |item: String| {
            if item != "Potion" {
                return Err(format!("no {item} in /secret/stock"));
            }
            shop.lock().unwrap().0.push(item);
            Ok("Sold")
        })
        .unwrap();
        page.define("sell", move || back.lock().unwrap().0.clear()).unwrap(); // (Given to no site.)
        page.on_change("gold", move |gold: i64| purse.lock().unwrap().1 = gold);
        used(&page, &seen);
    }};
}

#[test]
fn a_site_bound_to_the_application() {
    on_a_deep_stack(|| bound!(Page::new(ViewOptions { width: 300, height: 200, ..ViewOptions::default() })));
}

#[test]
fn a_site_bound_to_a_threaded_page() {
    on_a_deep_stack(|| bound!(Page::threaded(ViewOptions { width: 300, height: 200, ..ViewOptions::default() })));
}

fn used<D: Driver>(page: &Page<D>, seen: &Seen) {
    let [(site, _asked), (other, _)] = [serve(), serve()].map(|(port, asked)| (format!("http://127.0.0.1:{port}"), asked));
    let (first, second) = (format!("{site}/"), format!("{other}/"));
    page.allow(&site, &["buy", "absent"], &["gold"]).unwrap();
    assert_eq!(page.allow("docs.example.com", &[], &[]).unwrap_err().status(), Status::InvalidArgument);
    let why = page.allow(&site, &["buy sell"], &[]).unwrap_err().to_string();
    assert!(why.contains("\"buy sell\" is not a name"), "{why}");
    assert_eq!(page.allow(&site, &[], &[""]).unwrap_err().status(), Status::InvalidArgument);
    page.show(&first).unwrap();
    page.set("gold", 100).unwrap();

    // The application does not poll yet: its listeners are told all the same.
    page.wait_loaded(LONG).unwrap();
    page.run::<()>("lilyframe.values.gold = 7", Some(&site)).unwrap();
    until(|| {
        let _ = page.wait_idle(Duration::from_millis(20));
        seen.lock().unwrap().1 == 7
    });
    assert_eq!(said(page, address), (first.clone(), false, false));
    assert!(!page.go(Go::Back).unwrap());

    // Functions both ways, a value, a message.
    let run = |script: &str| page.run::<String>(script, Some(&site)).unwrap();
    assert_eq!(run("lilyframe.app.buy('Potion')"), "Sold");
    assert_eq!(run("lilyframe.app.buy('Sword').catch((e) => e.message)"), "buy failed");
    said(page, |e| matches!(e, Event::Console { text, .. } if text.contains("buy: no Sword in /secret/stock")).then_some(()));
    assert_eq!(run("lilyframe.app.sell().catch(() => 'refused')"), "refused");
    run("lilyframe.app.absent().then(lilyframe.postMessage); ''");
    page.answer(said(page, |e| if let Event::Call { ask, .. } = e { ask } else { None }), Ok("3")).unwrap();
    said(page, |e| (e == Event::Message("3".to_owned())).then_some(()));
    run("lilyframe.values.gold = 88; ''");
    said(page, |e| (e == Event::Value { name: "gold".to_owned(), json: "88".to_owned() }).then_some(()));
    assert_eq!((seen.lock().unwrap().1, page.get::<i64>("gold").unwrap()), (88, 88));
    run("lilyframe.onmessage = (m) => lilyframe.postMessage([m]); lilyframe.provide({discount: (n) => n + 1}); ''");
    page.post("1").unwrap();
    said(page, |e| (e == Event::Message("[1]".to_owned())).then_some(()));
    assert_eq!(page.call::<i64>("discount", 25).unwrap(), 26);
    assert_eq!(page.run::<String>("document.title", None).unwrap(), "Shop");
    assert_eq!(page.run::<i64>("1", Some(&other)).unwrap_err().status(), Status::Nothing);

    // The user goes to the other site, which has functions too. Until the application takes its address, nothing it says goes
    // there.
    page.allow(&other, &["buy"], &[]).unwrap();
    run(&format!("document.body.innerHTML = `<a href='{second}' style='position:absolute;inset:0'>there</a>`; ''"));
    click(page, 50.0, 50.0);
    until(|| {
        let _ = page.wait_idle(Duration::from_millis(20));
        page.run::<i64>("1", Some(&other)).is_ok()
    });
    let _ = page.wait_idle(Duration::from_millis(20));
    let why = page.call::<i64>("discount", 1).unwrap_err().to_string();
    assert!(why.contains("has not taken the event that says by which one"), "{why}");
    assert_eq!(said(page, address), (second.clone(), true, false));
    assert_eq!(page.run::<String>("typeof lilyframe.app.buy", Some(&other)).unwrap(), "function");
    page.disallow(&other).unwrap();
    assert!(page.go(Go::Reload).unwrap());
    said(page, |e| matches!(e, Event::Loaded { .. }).then_some(()));
    until(|| page.run::<String>("typeof lilyframe", Some(&other)).unwrap() == "undefined");

    // Back.
    assert!(page.go(Go::Back).unwrap());
    // (The page that was loaded again has told its address too.)
    said(page, |e| (address(e)? == (first.clone(), false, true)).then_some(()));
    said(page, |e| matches!(e, Event::Loaded { .. }).then_some(()));
    assert_eq!(run("lilyframe.app.buy('Potion')"), "Sold");

    // Another address does not come, and this page stays. Until the application is told so, nothing it says goes here.
    run("lilyframe.provide({discount: (n) => n + 1}); ''");
    page.show("http://127.0.0.1:1/").unwrap();
    assert_eq!(page.wait_loaded(LONG).unwrap_err().status(), Status::LoadFailed);
    assert_eq!(page.call::<i64>("discount", 1).unwrap_err().status(), Status::CallFailed);
    said(page, |e| matches!(e, Event::LoadFailed { .. }).then_some(()));
    assert_eq!(page.call::<i64>("discount", 1).unwrap(), 2);

    // All is taken back, and an own page comes.
    run("lilyframe.postMessage('late'); ''");
    page.disallow(&site).unwrap();
    assert_eq!(run("lilyframe.app.buy('Potion').catch(() => 'refused')"), "refused");
    assert_eq!(seen.lock().unwrap().0, ["Potion", "Potion"]);
    page.show_sources(&[("own.html", "<title>Own</title>")]).unwrap();
    let mut heard = Vec::new();
    until(|| {
        let _ = page.wait_idle(Duration::from_millis(20));
        while let Some(event) = page.poll().unwrap() {
            heard.push(event);
        }
        heard.iter().any(|e| matches!(e, Event::Loaded { title, .. } if title == "Own"))
    });
    heard.retain(|e| matches!(e, Event::Message(_) | Event::Address { .. } | Event::Loaded { .. }));
    let gone = Event::Address { address: String::new(), back: false, forward: false };
    assert_eq!(heard, [gone, Event::Loaded { title: "Own".to_owned(), again: false }]);
}

#[test]
fn an_application_that_polls_late() {
    on_a_deep_stack(|| {
        for then in ["the user leaves", "all is taken back", "one is taken back", "another's is", "an own page", "no page"] {
            if there() {
                let options = || ViewOptions { width: 300, height: 200, ..ViewOptions::default() };
                late(&Page::new(options()).unwrap(), then);
                late(&Page::threaded(options()).unwrap(), then);
            }
        }
    });
}

#[test]
fn an_application_is_told_that_a_page_does_not_come() {
    on_a_deep_stack(|| {
        for after in [0, 50, 200, 400, 800].map(Duration::from_millis) {
            if there() {
                let (port, _) = serve();
                let page = Page::new(ViewOptions { width: 300, height: 200, ..ViewOptions::default() }).unwrap();
                page.show(format!("http://127.0.0.1:{port}/")).unwrap();
                let start = Instant::now();
                while start.elapsed() < after {
                    let _ = page.wait_idle(Duration::from_millis(20));
                }
                page.show("http://127.0.0.1:1/").unwrap();
                assert_eq!(page.wait_loaded(LONG).unwrap_err().status(), Status::LoadFailed);
                for _ in 0..10 {
                    let _ = page.wait_idle(Duration::from_millis(20));
                }
                let told = std::iter::from_fn(|| page.poll().unwrap());
                assert_eq!(told.filter(|event| matches!(event, Event::LoadFailed { .. })).count(), 1, "{after:?}");
            }
        }
    });
}

/// It hears nothing of a page that is gone, nor of a site that has nothing any more.
fn late<D: Driver>(page: &Page<D>, then: &str) {
    let [site, other] = [serve(), serve()].map(|(port, _)| format!("http://127.0.0.1:{port}"));
    page.allow(&site, &["absent"], &["gold"]).unwrap();
    page.show(format!("{site}/")).unwrap();
    page.wait_loaded(LONG).unwrap();
    let asks = "lilyframe.app.absent(1).catch(() => { document.title = 'refused' })";
    page.run::<i64>(&format!("lilyframe.postMessage('hello'); {asks}; lilyframe.values.gold = 8"), None).unwrap();
    let turn = || drop(page.wait_idle(Duration::from_millis(20)));
    until(|| {
        turn();
        page.get::<i64>("gold").is_ok_and(|gold| gold == 8)
    });
    turn();
    match then {
        "the user leaves" => {
            page.run::<i64>(&format!("setTimeout(() => {{ location.href = '{other}/' }}, 0); 0"), None).unwrap();
            until(|| {
                turn();
                page.run::<String>("location.origin", None).is_ok_and(|at| at == other)
            });
        }
        "all is taken back" => page.disallow(&site).unwrap(),
        "one is taken back" => page.allow(&site, &[], &["gold"]).unwrap(),
        "another's is" => page.disallow(&other).unwrap(),
        "an own page" => page.show_sources(&[("own.html", "")]).unwrap(),
        _ => page.show("http://127.0.0.1:1/").unwrap(),
    }
    let heard = std::iter::from_fn(|| page.poll().unwrap()).filter_map(|event| match event {
        Event::Address { address, .. } => Some(address),
        Event::Message(json) => Some(json),
        Event::Call { name, .. } => Some(name),
        _ => None,
    });
    let told = match then {
        "the user leaves" => format!("{other}/"),
        "one is taken back" => format!("{site}/\"hello\""),
        "another's is" => format!("{site}/\"hello\"absent"),
        _ => format!("{site}/"),
    };
    assert_eq!(heard.collect::<String>(), told, "{then}");
    if ["all is taken back", "one is taken back"].contains(&then) {
        until(|| {
            turn();
            page.run::<String>("document.title", None).is_ok_and(|title| title == "refused")
        });
    }
}

fn until(mut is: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is() {
        assert!(start.elapsed() < LONG, "it does not come");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Runs the page until it has this colour at a point.
fn becomes(page: &Page, x: f32, y: f32, wanted: [u8; 4]) {
    let (mut picture, start) = (Picture::new(), Instant::now());
    loop {
        page.update().unwrap();
        page.refresh(&mut picture).unwrap();
        let there = if picture.pixels().is_empty() { [0; 4] } else { color(&picture, x, y) };
        if there == wanted {
            return;
        }
        assert!(start.elapsed() < LONG, "{there:?} at {x}, {y}, not {wanted:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

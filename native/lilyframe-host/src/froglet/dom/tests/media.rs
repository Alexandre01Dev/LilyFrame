//! A page script's sounds, driven as the library drives them (`ask`), over a host that writes down what it is asked and says
//! what the test has it say; and the address the page was opened at.

use super::*;
use std::cell::RefCell;

thread_local! {
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SAYS: RefCell<String> = const { RefCell::new(String::new()) };
}

fn host(op: &str, arg: &str) -> Option<String> {
    if op == "media.poll" {
        return Some(format!("[{}]", SAYS.with(|s| std::mem::take(&mut *s.borrow_mut()))));
    }
    ASKED.with(|a| a.borrow_mut().push(format!("{} {}", op.trim_start_matches("media."), arg.replace('\t', " "))));
    Some(if op == "media.open" { if arg.contains("missing") { "no such file".into() } else { "+7".into() } } else { String::new() })
}

fn asked() -> Vec<String> {
    ASKED.with(|a| std::mem::take(&mut *a.borrow_mut()))
}

fn says(ready: i64, ended: bool) {
    SAYS.with(|s| *s.borrow_mut() = format!("{{\"id\":7,\"ready\":{ready},\"ended\":{ended},\"error\":null}}"));
}

fn page(href: &str) -> FrogletWorld {
    asked();
    let load = r##"{"href":"HREF","document":{"i":0,"t":"#document","a":{},"c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
        {"i":3,"t":"audio","a":{"src":"sounds/music.m4a#t=2.5","autoplay":""},"c":[]}]}]}]}}"##;
    let mut w = FrogletWorld::from_parts(library(), 8 as *mut c_void, Duration::ZERO);
    w.dom().media.ask = host;
    w.call("__lily_load", &load.replace("HREF", href)).unwrap();
    w
}

/// The kinds of event the element was given, of those that were listened for.
fn heard(w: &mut FrogletWorld, kinds: &[&str]) {
    for (i, kind) in kinds.iter().enumerate() {
        ask(w, 30, handle(3), 100 + i as i64, 0, Some(kind.as_bytes()), None);
    }
}

#[test]
fn a_sound_plays_by_its_attributes() {
    let mut w = page("file:///site/app.html?lang=fr");
    heard(&mut w, &["playing", "ended"]);
    w.call("__lily_run", "").unwrap();
    assert_eq!(asked(), ["open file 0 file:///site/sounds/music.m4a", "at 7 3"]);
    // Its first news: where it starts, then it plays once it can to its end, once.
    says(1, false);
    w.call("__lily_pump", "10").unwrap();
    assert_eq!(asked(), ["seek 7 2.5"]);
    says(4, false);
    w.call("__lily_pump", "20").unwrap();
    assert_eq!(asked(), ["play 7"]);
    w.call("__lily_pump", "30").unwrap();
    assert_eq!(asked(), [""; 0]);
    says(4, true);
    w.call("__lily_pump", "40").unwrap();
    assert_eq!(asked(), ["pause 7"]);
    // Another file: another player; none: it goes.
    ask(&mut w, 48, handle(3), 0, 0, Some(b"src"), Some(b"/other.wav"));
    ask(&mut w, 48, handle(3), 0, 0, Some(b"muted"), Some(b""));
    w.call("__lily_pump", "50").unwrap();
    assert_eq!(asked(), ["close 7", "open file 0 file:///other.wav", "at 7 3", "volume 7 1 1"]);
}

#[test]
fn a_sound_out_of_the_page_stops_and_starts_over_when_it_comes_back() {
    let mut w = page("file:///site/app.html");
    w.call("__lily_run", "").unwrap();
    says(4, false);
    w.call("__lily_pump", "10").unwrap();
    asked();
    let body = w.nodes.get(&3).and_then(|n| n.parent).unwrap();
    w.nodes.get_mut(&3).unwrap().parent = None;
    w.nodes.get_mut(&body).unwrap().children.retain(|&c| c != 3);
    w.call("__lily_pump", "20").unwrap();
    assert_eq!(asked(), ["close 7"]);
    w.call("__lily_pump", "30").unwrap();
    assert_eq!(asked(), [""; 0]);
    w.nodes.get_mut(&3).unwrap().parent = Some(body);
    w.nodes.get_mut(&body).unwrap().children.push(3);
    w.call("__lily_pump", "40").unwrap();
    assert_eq!(asked(), ["open file 0 file:///site/sounds/music.m4a", "at 7 3"]);
}

#[test]
fn no_file_of_another_place_is_asked_for() {
    let mut w = page("file:///site/app.html");
    for src in ["https://a.test/x.mp3", "//a.test/x.mp3", "file:///etc/passwd", "data:audio/wav;base64,AA", "a\\b.wav", "a\tb.wav", ""] {
        w.nodes.get_mut(&3).unwrap().attrs = vec![("src".into(), src.into())];
        w.call("__lily_pump", "10").unwrap();
        assert!(asked().iter().all(|a| !a.starts_with("open")), "{src}");
    }
    // One the host does not open is asked for once.
    w.nodes.get_mut(&3).unwrap().attrs = vec![("src".into(), "missing.wav".into())];
    for at in 20..24 {
        w.call("__lily_pump", &at.to_string()).unwrap();
    }
    assert_eq!(asked(), ["open file 0 file:///site/missing.wav"]);
}

#[test]
fn a_page_knows_the_address_it_was_opened_at() {
    let says = |href: &str| {
        let mut w = page(href);
        [207, 208, 209].map(|op| ask(&mut w, op, super::LOCATION, 0, 0, None, None).2.unwrap_or_default())
    };
    assert_eq!(says("file:///site/app.html?lang=fr&x=1#top"), ["/", "?lang=fr&x=1", "#top"]);
    assert_eq!(says("file:///site/app.html"), ["/", "", ""]);
    assert_eq!(says(&format!("file:///site/app.html?{}", "a".repeat(9000))), ["/", "", ""]);
}

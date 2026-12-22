//! A page nobody can see (another tab chosen, its window covered; 07-window.js): no frames, its timers once a second.

use super::*;

fn page() -> World {
    page_of(PAGE)
}

fn page_of(load: &str) -> World {
    let w = World::new();
    w.call("__lily_load", load);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    w.eval(
        "var told = []; var say = (what) => () => told.push(what);
         document.addEventListener('visibilitychange', () => told.push(document.visibilityState));",
    );
    w
}

fn told(w: &World) -> String {
    w.eval("var t = told.join(' '); told.length = 0; t")
}

/// The host's turn at `now`: what the page did in it, and when it asks to be woken.
fn turn(w: &World, now: &str) -> (String, String) {
    let next = w.call("__lily_pump", now);
    (told(w), next)
}

fn is(got: (String, String), told: &str, next: &str) {
    assert_eq!((got.0.as_str(), got.1.as_str()), (told, next));
}

#[test]
fn the_timers_of_a_hidden_page_wake_it_once_a_second() {
    let w = page();
    w.eval("setInterval(say('tick'), 100)");
    is(turn(&w, "1050"), "", "1100");
    is(turn(&w, "1100"), "tick", "1200");
    w.call("__lily_visibility", "hidden");
    // (Its event is told at once; the timer waits for the second.)
    is(turn(&w, "1110"), "hidden", "2000");
    is(turn(&w, "1500"), "", "2000");
    is(turn(&w, "2000"), "tick", "3000");
    // One of no delay, and what it starts in turn: a second each.
    w.eval("setTimeout(() => { told.push('first'); setTimeout(say('second'), 0); }, 0)");
    is(turn(&w, "2100"), "", "3000");
    assert_eq!(turn(&w, "3000").0.split(' ').filter(|s| *s == "first").count(), 1);
    is(turn(&w, "3010"), "", "4000");
    assert!(turn(&w, "4000").0.contains("second"));
    // A message or a promise is not held back.
    w.eval("onmessage = (e) => told.push(e.data); postMessage('message', '*'); Promise.resolve().then(say('promise'))");
    assert_eq!(turn(&w, "4010").0, "promise message");
    // Seen again: in its own time.
    w.call("__lily_visibility", "visible");
    let (first, next) = turn(&w, "4200");
    assert!(first.starts_with("visible") || first.ends_with("visible"), "{first}");
    assert!(next.parse::<f64>().unwrap() <= 4300.0, "{next}");
}

#[test]
fn a_hidden_page_has_no_frames_until_it_is_seen() {
    let w = page();
    w.eval("var loop = () => { told.push('frame'); requestAnimationFrame(loop); }; requestAnimationFrame(loop)");
    assert_eq!(turn(&w, "1020").0, "frame");
    w.call("__lily_visibility", "hidden");
    is(turn(&w, "1040"), "hidden", "");
    is(turn(&w, "9000"), "", "");
    w.call("__lily_visibility", "visible");
    let next = turn(&w, "9001").1.parse::<f64>().unwrap();
    assert!((9001.0..=9020.0).contains(&next), "{next}");
    assert_eq!(turn(&w, "9020").0.split(' ').next_back(), Some("frame"));
}

#[test]
fn an_iframe_rests_with_its_page() {
    let w = page_of(r#"{"href":"http://site.test/index.html","frameScripts":true,"viewport":[400,300,1],"html":"<p>x</p>"}"#);
    w.eval(
        "var f = document.createElement('iframe'); f.srcdoc = '<script>setInterval(() => parent.told.push(document.visibilityState), 100)</script>';
         document.body.append(f)",
    );
    for now in ["1010", "1020", "1030", "1200"] {
        w.call("__lily_pump", now);
    }
    assert!(told(&w).contains("visible"));
    w.call("__lily_visibility", "hidden");
    w.call("__lily_pump", "1300");
    told(&w);
    for now in ["1400", "1500", "1900"] {
        assert_eq!(turn(&w, now), (String::new(), "2000".into()));
    }
    assert_eq!(turn(&w, "2000").0, "hidden");
}

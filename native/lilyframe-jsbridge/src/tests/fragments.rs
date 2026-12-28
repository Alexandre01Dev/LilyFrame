//! A script that goes to a fragment of its own page (`location.hash`, `location.replace`, `link.click()`) scrolls it there at
//! once, and the history comes back to where the window was. What is awaited is what Edge 159 did with the same cases.

use super::*;

/// #a at 200 px, `<a name=b>` at 400, #A at 500, #top-most's box none, a link to #a and one to `#`.
const PLACES: &str = r##"{"href":"https://a.example/p","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":4,"t":"a","a":{"id":"link","href":"#a"},"c":[]},{"i":5,"t":"a","a":{"id":"up","href":"#"},"c":[]},
  {"i":10,"t":"p","a":{"id":"a"},"c":[]},{"i":11,"t":"a","a":{"name":"b"},"c":[]},{"i":12,"t":"p","a":{"id":"é à"},"c":[]},
  {"i":13,"t":"p","a":{"id":"%41"},"c":[]},{"i":14,"t":"p","a":{"id":"A"},"c":[]}]}]}]}}"##;

fn places() -> World {
    let mut w = World::new();
    for (id, y) in [("10", 200.0), ("11", 400.0), ("12", 500.0), ("13", 600.0), ("14", 700.0)] {
        w.host.laid_out.insert(id, Laid { rect: [0.0, y, 100.0, 20.0], around: None, scrolls: None, drawn: None });
    }
    w.call("__lily_load", PLACES);
    w.call("__lily_run", "");
    w.eval("const $ = (id) => document.getElementById(id), back = () => { history.replaceState(null, '', location.pathname); scrollTo(0, 0); }; 0");
    w
}

#[test]
fn a_script_that_goes_to_a_fragment_scrolls_at_once() {
    let w = places();
    for way in ["location.hash = 'a'", "location.hash = '#a'", "location.replace('#a')", "location.href = '#a'", "location.assign('#a')", "location = '/p#a'", "$('link').click()"] {
        assert_eq!(w.eval(&format!("back(); {way}; scrollY + location.hash")), "200#a", "{way}");
    }
    // By its name, percent-decoded; as it is written first.
    for (fragment, y) in [("b", 400), ("é à", 500), ("%C3%A9%20%C3%A0", 500), ("%41", 600), ("A", 700), ("%62", 400)] {
        assert_eq!(w.eval(&format!("back(); location.href = '#{fragment}'; scrollY")), y.to_string(), "{fragment}");
    }
    // The top of the page; nowhere for what leads to nothing.
    for (way, y) in [("location.href = '#'", 0), ("$('up').click()", 0), ("location.hash = 'top'", 0), ("location.hash = 'ToP'", 0), ("location.hash = 'none'", 900)] {
        assert_eq!(w.eval(&format!("back(); scrollTo(0, 900); {way}; scrollY")), y.to_string(), "{way}");
    }
    assert!(w.host.navigated.is_empty(), "the same document: {:?}", w.host.navigated);
    assert_eq!(w.eval("back(); $('link').addEventListener('click', (e) => e.preventDefault(), { once: true }); $('link').click(); scrollY + location.hash"), "0");
}

/// `location.hash` given the hash it has does nothing; a link to where the page is scrolls it there again, and is no step
/// of the history.
#[test]
fn a_fragment_again_scrolls_again_but_by_the_hash() {
    let w = places();
    w.eval("location.hash = 'a'; scrollTo(0, 0); globalThis.steps = history.length; 0");
    assert_eq!(w.eval("location.hash = '#a'; scrollY"), "0");
    for way in ["$('link').click()", "location.href = '#a'"] {
        assert_eq!(w.eval(&format!("scrollTo(0, 0); {way}; scrollY + ' ' + (history.length - steps)")), "200 0", "{way}");
    }
    // None, where there is one: the top; where there is none: nothing.
    assert_eq!(w.eval("location.hash = ''; scrollY + location.href"), "0https://a.example/p#");
    assert_eq!(w.eval("scrollTo(0, 900); location.hash = ''; scrollY"), "900");
}

/// `scroll-margin` and `scroll-padding`, as `scrollIntoView()` has them.
#[test]
fn a_fragment_keeps_the_room_its_style_asks() {
    let mut w = places();
    w.host.computed.insert("10\t", vec![("scroll-margin-top", "70px")]);
    for way in ["location.hash = 'a'", "$('a').scrollIntoView()"] {
        assert_eq!(w.eval(&format!("back(); {way}; scrollY")), "130", "{way}");
    }
    w.host.computed.insert("1\t", vec![("scroll-padding-top", "10%"), ("scroll-padding-bottom", "auto")]);
    for way in ["location.hash = 'a'", "$('a').scrollIntoView()"] {
        assert_eq!(w.eval(&format!("back(); {way}; scrollY")), "100", "{way}: a tenth of 300 more");
    }
    assert_eq!(w.eval("back(); scrollTo(0, 100); $('a').scrollIntoView({ block: 'nearest' }); scrollY"), "100", "all of its room is in view");
}

/// A step back is where the window was at that step, once its `popstate` is heard; the page's to see to, when it says so.
#[test]
fn the_history_comes_back_to_where_the_window_was() {
    let w = places();
    let mut now = 1000;
    let mut go = |w: &World, way: &str| {
        w.eval(&format!("globalThis.heard = []; {way}; 0"));
        now += 100;
        w.call("__lily_pump", &now.to_string());
        w.eval("scrollY + location.hash + ' ' + heard.join()")
    };
    w.eval("for (const t of ['popstate', 'hashchange']) addEventListener(t, () => heard.push(t + scrollY)); 0");
    w.eval("scrollTo(0, 50); location.hash = 'a'; scrollTo(0, 240); location.hash = 'b'; 0");
    w.call("__lily_pump", "1000");
    assert_eq!(go(&w, "history.back()"), "240#a popstate400,hashchange240");
    assert_eq!(go(&w, "history.back()"), "50 popstate240,hashchange50");
    assert_eq!(go(&w, "history.go(2)"), "400#b popstate50,hashchange400");
    assert_eq!(go(&w, "history.scrollRestoration = 'manual'; history.back()"), "400#a popstate400,hashchange400");
    w.eval("history.scrollRestoration = 'auto'; scrollTo(0, 30); history.pushState(1, '', '/q'); scrollTo(0, 800); 0");
    assert_eq!(go(&w, "addEventListener('popstate', () => scrollTo(0, 5), { once: true }); history.back()"), "30#a popstate800");
}

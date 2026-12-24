//! What takes the focus is brought in view, by a script, Tab, a label or what is typed (dom/js/03-html.js, 02-element.js's
//! bringIntoView). The distances are Chromium's (152), read from the same steps gone through in it
//! (unbound-electron/test/fixtures/focus-scroll).

use super::*;

/// A window of 800 by 400 on fields at 10, 390 (cut by its bottom), 900 and, in a box 100 high that scrolls, 800 below
/// the box's top; a label for the far one, and one that is fixed.
fn page() -> World {
    let mut w = World::new();
    w.host.reflows = true;
    for (id, rect, around, scrolls) in [
        ("3", [10.0, 10.0, 100.0, 20.0], None, None),
        ("4", [10.0, 390.0, 100.0, 20.0], None, None),
        ("5", [0.0, 100.0, 200.0, 100.0], None, Some(1000.0)),
        ("6", [10.0, 900.0, 100.0, 20.0], Some("5"), None),
        ("7", [10.0, 900.0, 100.0, 20.0], None, None),
        ("8", [10.0, 40.0, 100.0, 20.0], None, None),
    ] {
        w.host.laid_out.insert(id, Laid { rect, around, scrolls, drawn: None });
    }
    w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[800,400,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
            {"i":3,"t":"input","a":{"id":"top"}},{"i":4,"t":"input","a":{"id":"cut"}},
            {"i":5,"t":"div","a":{"id":"box"},"c":[{"i":6,"t":"input","a":{"id":"in"}}]},
            {"i":7,"t":"input","a":{"id":"far"}},{"i":8,"t":"label","a":{"id":"name","for":"far"},"c":[{"i":9,"x":"Far"}]}
        ]}]}
    ]}}"##);
    w.call("__lily_run", "");
    w.eval("const $ = (id) => document.getElementById(id), at = () => document.activeElement.id || document.activeElement.localName;");
    w
}

/// The scrolls asked since the last look.
fn scrolled(w: &mut World) -> String {
    let asked = scrolls_asked(w).join(" ");
    w.host.asked.clear();
    asked
}

fn key(w: &World, key: &str, more: &str) -> String {
    w.call("__lily_event", &format!(r#"{{"class":"keyboard","target":"active","type":"keydown","init":{{"key":"{key}"{more}}}}}"#))
}

fn press(w: &World, id: i32, y: i32) {
    for kind in ["down", "up"] {
        w.call("__lily_event", &format!(r#"{{"class":"pointer","type":"{kind}","target":{id},"init":{{"x":20,"y":{y},"button":0}}}}"#));
    }
}

#[test]
fn what_a_script_focuses_is_brought_in_view() {
    let mut w = page();
    w.eval("var seen; $('far').addEventListener('focus', () => seen = scrollY)");
    for (code, asked, why) in [
        ("$('top').focus()", "", "in view"),
        ("$('far').focus()", "[null,0,710]", "out of view: to the middle"),
        ("scrollTo(0, 0); $('far').focus()", "[null,0,0]", "it has the focus already"),
        ("$('top').focus(); $('far').focus({ preventScroll: true })", "", "asked not to"),
        ("$('cut').focus()", "[null,0,10]", "cut by the bottom: just to it"),
        ("scrollTo(0, 0); $('in').focus()", "[null,0,0] [5,0,760]", "in a box: that box alone, the page showing it"),
        ("scrollTo(0, 300); $('box').scrollTop = 0; $('top').focus({ preventScroll: true }); $('in').focus()", "[null,0,300] [5,0,0] [5,0,760] [null,0,-50]", "the box, then the page"),
        ("$('top').focus({ preventScroll: true }); $('far').blur(); $('top').blur()", "", "nothing has it"),
    ] {
        scrolled(&mut w);
        w.eval(code);
        // (The window goes no further than its top: what it was asked shows here.)
        assert_eq!(scrolled(&mut w), asked, "{why}: {code}");
    }
    assert_eq!(w.eval("seen"), "0", "heard once it is in view (the last time, asked not to)");
    w.eval("$('top').focus(); $('far').focus()");
    assert_eq!(w.eval("seen"), "710");
}

#[test]
fn tab_and_a_label_bring_it_in_view_and_a_press_does_not() {
    let mut w = page();
    w.eval("$('top').focus()");
    scrolled(&mut w);
    key(&w, "Tab", "");
    assert_eq!((w.eval("at()"), scrolled(&mut w)), ("cut".into(), "[null,0,10]".into()));
    w.eval("scrollTo(0, 0); $('top').focus()");
    scrolled(&mut w);
    press(&w, 4, 395);
    assert_eq!((w.eval("at()"), scrolled(&mut w)), ("cut".into(), String::new()), "pressed where it shows");
    press(&w, 8, 45);
    assert_eq!((w.eval("at()"), scrolled(&mut w)), ("far".into(), "[null,0,710]".into()), "by its label");
}

/// What is typed is followed by the host, once the page is laid out with it: it is told so, and nothing for a letter
/// that goes nowhere or a value a script writes.
#[test]
fn what_is_typed_is_shown_by_the_host_and_what_is_dropped_is_not() {
    let mut w = page();
    let mut told = |w: &mut World| {
        let told = w.host.asked.iter().filter(|(op, _)| op == "field.show").map(|(_, arg)| arg.clone()).collect::<Vec<_>>().join(" ");
        w.host.asked.clear();
        told
    };
    let letter = |w: &World| w.call("__lily_event", r#"{"class":"text","init":{"data":"x"}}"#);
    w.eval("$('far').focus()");
    told(&mut w);
    letter(&w);
    assert_eq!(told(&mut w), "typed");
    key(&w, "ArrowLeft", "");
    assert_eq!(told(&mut w), "moved");
    key(&w, "ArrowLeft", "");
    assert_eq!(told(&mut w), "", "at its start already");
    for code in ["$('far').value = 'abc'", "$('far').select()", "$('far').setSelectionRange(1, 1)", "document.execCommand('insertText', false, 'y')"] {
        w.eval(code);
        assert_eq!(told(&mut w), "", "{code}");
    }
    w.eval("$('far').blur()");
    told(&mut w);
    letter(&w);
    assert_eq!(told(&mut w), "", "nothing has the focus");
}

/// Tab stops at the next one that takes the focus: the ones after it are not looked at.
#[test]
fn tab_looks_no_further_than_the_next_one() {
    let asked = |fields: usize| {
        let mut w = page();
        w.eval(&format!("document.body.insertAdjacentHTML('beforeend', '<input>'.repeat({fields})); $('top').focus(); 0"));
        w.call("__lily_mutations", "");
        w.host.asked.clear();
        key(&w, "Tab", "");
        assert_eq!(w.eval("at()"), "cut");
        w.host.asked.len()
    };
    assert_eq!(asked(10), asked(500));
}

/// What a Tab costs in a page of many fields: `cargo test --release -- --ignored --nocapture what_a_tab_costs`.
#[test]
#[ignore = "a measure"]
fn what_a_tab_costs() {
    let w = page();
    for fields in [1_000, 10_000, 40_000] {
        w.eval(&format!("document.body.innerHTML = '<table>' + '<tr><td><input>'.repeat({fields}) + '</table><input id=end>'; 0"));
        w.call("__lily_mutations", "");
        for (place, code) in [("the first", "document.querySelector('input').focus()"), ("the middle one", "document.querySelectorAll('input')[document.querySelectorAll('input').length >> 1].focus()"), ("the last", "$('end').focus()")] {
            for shift in ["", r#","shiftKey":true"#] {
                let mut took: Vec<f64> = (0..9)
                    .map(|_| {
                        w.eval(&format!("{code}; 0"));
                        let from = std::time::Instant::now();
                        key(&w, "Tab", shift);
                        from.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                took.sort_by(f64::total_cmp);
                println!("{fields} fields, {}Tab from {place}: {:.2} ms ({:.2} to {:.2})", if shift.is_empty() { "" } else { "Shift+" }, took[4], took[0], took[8]);
            }
        }
    }
}

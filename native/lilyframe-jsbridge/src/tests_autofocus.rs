//! `autofocus` (dom/js/03-html.js's flushAutofocus): the first put in the page that takes the focus has it at the first
//! frame, unless something had it before. The answers are Chromium's (152), read from the same pages
//! (unbound-electron/test/fixtures/autofocus).

use super::*;

fn page(href: &str, body: &str) -> World {
    let w = World::new();
    w.call(
        "__lily_load",
        &format!(r##"{{"href":"file:///site/test.html{href}","viewport":[800,600,1],"document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","c":[{{"i":2,"t":"body","c":[{body}]}}]}}]}}}}"##),
    );
    w.call("__lily_run", "");
    w
}

fn frame(w: &World, now: u32) -> String {
    w.call("__lily_pump", &now.to_string());
    w.eval("document.activeElement.id || document.activeElement.localName")
}

const TWO: &str = r##"{"i":3,"t":"input","a":{"id":"plain"}},{"i":4,"t":"input","a":{"id":"off","autofocus":"","disabled":""}},{"i":5,"t":"input","a":{"id":"a","autofocus":""}},{"i":6,"t":"input","a":{"id":"b","autofocus":""}}"##;

#[test]
fn the_first_that_takes_the_focus_has_it_at_the_first_frame() {
    let w = page("", TWO);
    assert_eq!(w.eval("document.activeElement.localName"), "body", "not while the page is read");
    w.eval("var seen; requestAnimationFrame(() => seen = document.activeElement.id)");
    assert_eq!(frame(&w, 20), "a");
    assert_eq!(w.eval("seen"), "a", "before the frame's callbacks");
    assert!(w.host.asked.iter().any(|(op, arg)| op == "focus" && arg.starts_with('5')), "the window's focus with it: {:?}", w.host.asked);
    // Once and for all.
    w.eval("document.activeElement.blur(); document.body.insertAdjacentHTML('beforeend', '<input id=late autofocus>')");
    assert_eq!(frame(&w, 60), "body");
}

#[test]
fn what_had_the_focus_and_an_address_that_names_a_place_come_first() {
    let w = page("", TWO);
    w.eval("document.getElementById('plain').focus()");
    assert_eq!(frame(&w, 20), "plain");
    assert_eq!(frame(&page("#plain", TWO), 20), "body");
    assert_eq!(frame(&page("#none", TWO), 20), "a", "no such place");
}

#[test]
fn what_scripts_put_in_is_looked_at_in_their_order() {
    let w = page("", r#"{"i":3,"t":"p","a":{"id":"text"}}"#);
    assert_eq!(frame(&w, 20), "body");
    w.eval(
        "const put = (id, where) => document.body.insertAdjacentHTML(where, `<input id=${id} autofocus>`);
         put('gone', 'beforeend'); put('second', 'beforeend'); put('first', 'afterbegin'); document.getElementById('gone').remove();
         document.createElement('div').innerHTML = '<input id=nowhere autofocus>';",
    );
    assert_eq!(frame(&w, 60), "second");
    // The attribute set once it is in the page says nothing.
    let w = page("", r#"{"i":3,"t":"input","a":{"id":"field"}}"#);
    w.eval("document.getElementById('field').autofocus = true");
    assert_eq!(frame(&w, 60), "body");
}

/// What looking for the attribute costs a page that puts 40,000 elements in, before something has the focus and after
/// (nothing looks for it then): `cargo test --release -- --ignored --nocapture what_putting_elements_in_costs`.
#[test]
#[ignore = "a measure"]
fn what_putting_elements_in_costs() {
    let w = page("", r#"{"i":3,"t":"div","a":{"id":"holder"}},{"i":4,"t":"input","a":{"id":"field"}}"#);
    w.eval("var holder = document.getElementById('holder')");
    let ways = [
        ("innerHTML", "holder.innerHTML = '<p class=a>x</p>'.repeat(40000)"),
        ("append", "for (let i = 0; i < 40000; i++) holder.append(document.createElement('p'))"),
    ];
    for state in ["nothing has had the focus", "something has"] {
        for (way, code) in ways {
            let mut took: Vec<f64> = (0..9)
                .map(|_| {
                    w.eval("holder.textContent = ''; 0");
                    w.call("__lily_mutations", "");
                    let from = std::time::Instant::now();
                    w.eval(&format!("{code}; 0"));
                    from.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            took.sort_by(f64::total_cmp);
            println!("40,000 by {way}, {state}: {:.1} ms ({:.1} to {:.1})", took[4], took[0], took[8]);
        }
        // (The attribute is looked for no more once a frame found the focus somewhere.)
        w.eval("document.getElementById('field').focus(); document.body.insertAdjacentHTML('beforeend', '<input autofocus>')");
        frame(&w, 60);
    }
}

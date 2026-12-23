//! What a page is told of where it comes from and of the pages around it: `document.referrer` and
//! `location.ancestorOrigins`, as its host says them (`referrer`, `ancestors` of `__lily_load`) and, for an iframe the page
//! makes itself, as this page is. And the window's named properties, by which a page finds its iframes. Each expected value
//! is Chromium 152's for the same page.

use super::*;

fn page(members: &str, body: &str) -> World {
    let w = World::new();
    w.call(
        "__lily_load",
        &format!(
            r##"{{"href":"https://a.example/p?q=1#h",{members}"viewport":[400,300,1],"document":{{"i":0,"t":"#document","c":[
 {{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[]}},{{"i":3,"t":"body","a":{{}},"c":[{body}]}}]}}]}}}}"##
        ),
    );
    w.call("__lily_run", "");
    w
}

#[test]
fn a_page_is_told_what_its_host_says() {
    let told = "[document.referrer, location.ancestorOrigins.length, ...location.ancestorOrigins].join(' ')";
    assert_eq!(page("", "").eval(told), " 0");
    let framed = page(r#""frame":true,"referrer":"https://b.example/","ancestors":["https://b.example","https://c.example"],"#, "");
    assert_eq!(framed.eval(told), "https://b.example/ 2 https://b.example https://c.example");
    let list = "(() => { const l = location.ancestorOrigins; let made; try { new DOMStringList(); } catch (e) { made = e.name; }
        return [l === location.ancestorOrigins, l instanceof DOMStringList, String(l), l[1], l.item(0), l.item(7), l.contains('https://c.example'), l.contains('x'), made].join(' '); })()";
    assert_eq!(framed.eval(list), "true true [object DOMStringList] https://c.example https://b.example  true false TypeError");
}

#[test]
fn an_iframe_made_in_the_page_is_told_of_that_page() {
    let w = page("", r#"{"i":4,"t":"iframe","a":{},"c":[]}"#);
    // (Its window is this page's own until more of it is read: then a realm's.)
    for more in ["", "f.contentWindow.Array;"] {
        assert_eq!(
            w.eval(&format!(
                "(() => {{ const f = document.querySelector('iframe'); {more} const w = f.contentWindow; \
                 return [w.document.referrer, ...w.location.ancestorOrigins].join(' '); }})()"
            )),
            "https://a.example/p?q=1 https://a.example",
            "{more}"
        );
    }
    assert_eq!(w.eval("document.implementation.createHTMLDocument('').referrer"), "", "one no window shows");
}

/// HTML's named access on the Window object: an iframe's name is its window's, its id alone its element's.
#[test]
fn an_iframe_is_named_by_its_id_as_an_element_and_by_its_name_as_a_window() {
    let w = page(
        "",
        r#"{"i":4,"t":"iframe","a":{"id":"by_id"},"c":[]},{"i":5,"t":"iframe","a":{"name":"by_name"},"c":[]},
           {"i":6,"t":"iframe","a":{"id":"both","name":"both"},"c":[]},{"i":7,"t":"p","a":{"id":"by_name"},"c":[]}"#,
    );
    assert_eq!(
        w.eval("const all = document.querySelectorAll('iframe'); [by_id === all[0], by_name === all[1].contentWindow, both === all[2].contentWindow].join()"),
        "true,true,true"
    );
}

//! A panic in a native function a script called (src/panics.rs): the script gets an error that says nothing of it, the
//! process and the world go on, and the next call answers.

use super::*;
use crate::dom::ffi::*;
use crate::panics::{TRIP, caught};

/// Runs `code`, whose first call of the native `function` panics: what the script caught, as `name|message|kind`.
fn stopped(w: &World, function: &'static str, code: &str) -> String {
    TRIP.set(function);
    let got = w.eval(&format!(
        "(() => {{ try {{ {code}; return 'no error' }} catch (e) {{ return e.name + '|' + e.message + '|' + (e instanceof Error) + '|' + /machine|panick|\\.rs/.test(e.stack) }} }})()"
    ));
    assert_eq!(TRIP.replace(""), "", "{function} was not called by: {code}");
    got
}

const ERROR: &str = "Error|internal error|true|false";

/// A page whose body holds `html`.
fn page(html: &str) -> World {
    let w = World::new();
    w.call(
        "__lily_load",
        r##"{"href":"file:///site/p.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##,
    );
    w.call("__lily_run", "");
    w.eval(&format!("document.body.innerHTML = '{html}'"));
    w
}

#[test]
fn a_function_of_the_dom_that_panics_is_an_error_of_the_script_and_the_next_call_answers() {
    let w = page("<p id=a class=c>one</p><p id=b>two</p>");
    for (function, code, again, answer) in [
        ("lfdom_parse_fragment", "document.body.innerHTML = '<i>x</i>'", "document.body.innerHTML = '<p id=a class=c>one</p><p id=b>two</p>'; document.body.children.length", "2"),
        ("lfdom_query", "document.querySelectorAll('p.c')", "document.querySelectorAll('p.c').length", "1"),
        ("lfdom_matches", "document.getElementById('a').matches('p:first-child')", "document.getElementById('a').matches('p:first-child')", "true"),
        ("lfdom_closest", "document.getElementById('a').closest('body')", "document.getElementById('a').closest('body').localName", "body"),
        ("lfdom_string", "document.getElementById('a').outerHTML", "document.getElementById('a').outerHTML", "<p id=\"a\" class=\"c\">one</p>"),
        ("lfdom_set_attr", "document.getElementById('a').setAttribute('title', 't')", "document.getElementById('a').setAttribute('title', 't'); document.getElementById('a').title", "t"),
        ("lfdom_clone", "document.body.cloneNode(true)", "document.body.cloneNode(true).children.length", "2"),
        ("lfdom_insert", "document.body.append(document.createElement('b'))", "document.body.append(document.createElement('b')); document.body.lastChild.localName", "b"),
        ("lfdom_remove", "document.getElementById('b').remove()", "document.getElementById('b').remove(); document.getElementById('b')", "null"),
    ] {
        assert_eq!(stopped(&w, function, code), ERROR, "{function}");
        assert_eq!(w.eval(again), answer, "after {function}");
    }
}

/// A change stopped midway: the changes of the element after it are recorded for the host again, and nothing kept from
/// before it is given for the tree as it is now.
#[test]
fn a_change_stopped_midway_leaves_the_next_ones_told_to_the_host() {
    let w = page("<p id=a><i>1</i><i>2</i></p>");
    w.eval("globalThis.live = document.getElementById('a').getElementsByTagName('i'); live.length");
    w.call("__lily_mutations", "");
    assert_eq!(stopped(&w, "set_text_content, its children gone", "document.getElementById('a').textContent = 'x'"), ERROR);
    assert_eq!(w.eval("live.length"), "0");
    w.call("__lily_mutations", "");
    w.eval("document.getElementById('a').title = 'told'; document.getElementById('a').textContent = 'told too'");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains("\"told\"") && records.contains("told too"), "{records}");
}

/// A streamed parse that panicked is over: the next write says so, and a new one parses.
#[test]
fn a_streamed_parse_that_panics_is_over_and_the_next_one_parses() {
    unsafe {
        let w = lfdom_new();
        let doc = lfdom_create_document(w);
        let div = lfdom_create_element(w, doc, c"http://www.w3.org/1999/xhtml".as_ptr(), 28, c"div".as_ptr(), 3);
        lfdom_insert(w, doc, div, 0);
        let mut n = 0;
        let write = |stream: u32, n: &mut usize| {
            let p = lfdom_stream_write(w, stream, c"<b>x".as_ptr(), 4, 1, n);
            if p.is_null() { Vec::new() } else { std::slice::from_raw_parts(p, *n).to_vec() }
        };
        let stream = lfdom_stream_open(w, div, div, 0, 1, 0, 0);
        TRIP.set("lfdom_stream_write");
        assert_eq!(write(stream, &mut n), [0u32; 0]);
        assert_eq!(caught("the glue", || 1), None, "the glue is to throw");
        assert_eq!(caught("the glue", || 1), Some(1), "once");
        lfdom_stream_free(w, stream);
        let stream = lfdom_stream_open(w, div, div, 0, 1, 0, 0);
        assert_eq!(write(stream, &mut n).iter().rev().take(2).copied().collect::<Vec<_>>(), [0, 3], "parsed to its end");
        assert_eq!(caught("the glue", || 1), Some(1));
        lfdom_free(w);
    }
}

/// The bridge's own operations (the network, the ports, the workers): the operation is refused.
#[test]
fn an_operation_of_the_bridge_that_panics_is_refused() {
    test_code_cache();
    let js = unsafe { lfjs_new(None, std::ptr::null_mut(), 0, 0, 0) };
    let eval = |code: &str| {
        let status = unsafe { lfjs_eval(js, code.as_ptr().cast(), code.len(), c"t.js".as_ptr(), 0) };
        let mut n = 0;
        let p = if status == LFJS_OK { unsafe { lfjs_text(js, &mut n) } } else { unsafe { lfjs_error(js, &mut n) } };
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p.cast::<u8>(), n) }).into_owned()
    };
    TRIP.set("shim");
    assert_eq!(eval("try { __lily_host('lily.capabilities') } catch (e) { e.name + '|' + e.message }"), "Error|internal error");
    assert_eq!(eval("__lily_host('lily.capabilities')"), "{}");
    unsafe { lfjs_free(js) };
}

/// The entry itself (V8, JavaScriptCore, Hermes: Rust under the host's call): it fails with an error, the next one runs.
#[cfg(not(lfjs_quickjs))]
#[test]
fn an_entry_that_panics_fails_and_the_next_one_runs() {
    let w = World::new();
    TRIP.set("entry");
    let status = unsafe { lfjs_eval(w.js, c"1".as_ptr(), 1, c"t.js".as_ptr(), 0) };
    assert_eq!((status, w.error().as_str()), (LFJS_EXCEPTION, "internal error"));
    assert_eq!(w.eval("1 + 1"), "2");
}

/// A native function's own panic, not one of the native DOM's under it.
#[cfg(not(lfjs_quickjs))]
#[test]
fn a_native_function_that_panics_is_an_error_of_the_script() {
    let w = page("<p>one</p>");
    assert_eq!(stopped(&w, "query", "document.querySelectorAll('p')"), ERROR);
    assert_eq!(w.eval("document.querySelectorAll('p').length"), "1");
}

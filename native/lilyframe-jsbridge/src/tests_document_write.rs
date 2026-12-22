//! document.write while the page is read (HTML's document.write() steps, src/dom/js/09-host.js): what a script writes
//! goes in after it, in the order written; a written inline script runs inside the call; a written `<script src>` runs
//! once the script that wrote it returned and before the parser goes on, what was written after it waiting for it.

use super::*;

fn page_with(scripts: &[&str]) -> String {
    let mut nodes = Vec::new();
    for (k, code) in scripts.iter().enumerate() {
        let code = code.replace('\\', "\\\\").replace('"', "\\\"");
        nodes.push(format!(r#"{{"i":{},"t":"script","a":{{}},"r":"{code}"}}"#, 10 + k));
    }
    format!(
        r##"{{"href":"file:///site/write.html","viewport":[400,300,1],"document":{{"i":0,"t":"#document","c":[
 {{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[]}},{{"i":3,"t":"body","a":{{}},"c":[{}]}}]}}]}}}}"##,
        nodes.join(",")
    )
}

fn load(scripts: &[&str], files: &[(&str, &str)]) -> World {
    let mut w = World::new();
    for (name, code) in files {
        w.host.web_scripts.insert((*name).into(), ((*code).into(), false));
    }
    w.call("__lily_load", &page_with(scripts));
    w.call("__lily_run", "");
    w
}

/// The scripts a script writes run before the page's next one, in order, after the writer returned (as tdl.require of
/// WebGL Aquarium writes its files and its page's next script uses them); the nodes written land after the writer.
#[test]
fn a_written_script_with_a_src_runs_before_the_parser_goes_on() {
    let w = load(
        &[
            "var log = []; document.write('<script src=\"w1.js\"><\\/script><p id=after1>x</p>'); document.write('<script src=\"w2.js\"><\\/script>'); log.push('writer ' + typeof w1);",
            "log.push('next ' + w1 + ' ' + w2);",
        ],
        &[("w1.js", "var w1 = 'one'; log.push('w1');"), ("w2.js", "var w2 = 'two'; log.push('w2 ' + !!document.getElementById('after1'));")],
    );
    assert_eq!(w.eval("log.join()"), "writer undefined,w1,w2 true,next one two", "{:?}", w.host.console);
    assert_eq!(
        w.eval("[...document.body.childNodes].map((n) => n.id || (n.getAttribute && n.getAttribute('src')) || n.nodeName).join()"),
        "SCRIPT,w1.js,after1,w2.js,SCRIPT"
    );
    // (A written script is the parser's: its load event, and not async.)
    assert_eq!(w.eval("String(document.querySelector('[src=\"w1.js\"]').async)"), "false");
}

/// A written inline script runs inside the document.write call; two writes keep their order.
#[test]
fn a_written_inline_script_runs_inside_the_call() {
    let w = load(
        &["var log = []; document.write('<i id=a></i>'); document.write('<script>log.push(\"inline \" + !!document.getElementById(\"a\"))<\\/script>'); log.push('after'); document.write('<b id=b></b>');"],
        &[],
    );
    assert_eq!(w.eval("log.join()"), "inline true,after", "{:?}", w.host.console);
    assert_eq!(w.eval("[...document.body.childNodes].map((n) => n.id || n.nodeName).join()"), "SCRIPT,a,SCRIPT,b");
}

/// A written script that writes a script in turn: what it wrote runs before what was written after it.
#[test]
fn what_a_written_script_writes_comes_before_what_was_written_after_it() {
    let w = load(
        &[
            "var log = []; document.write('<script src=\"w3.js\"><\\/script><script>log.push(\"tail\")<\\/script>'); log.push('writer');",
            "log.push('next');",
        ],
        &[("w3.js", "document.write('<script src=\"w4.js\"><\\/script>'); log.push('w3');"), ("w4.js", "log.push('w4');")],
    );
    assert_eq!(w.eval("log.join()"), "writer,w3,w4,tail,next", "{:?}", w.host.console);
    assert_eq!(
        w.eval("[...document.body.childNodes].map((n) => (n.getAttribute && n.getAttribute('src')) || n.nodeName).join()"),
        "SCRIPT,w3.js,w4.js,SCRIPT,SCRIPT"
    );
}

/// An async written script and one after the page was read are not the parser's: the first runs later, the second is
/// ignored (as before), and neither stops the page.
#[test]
fn an_async_written_script_does_not_block() {
    let w = load(
        &["var log = []; document.write('<script async src=\"w5.js\"><\\/script>'); log.push('writer');", "log.push('next');"],
        &[("w5.js", "log.push('w5');")],
    );
    assert!(w.eval("log.join()").starts_with("writer,next"), "{}", w.eval("log.join()"));
    w.eval("document.write('<p id=late></p>')");
    assert_eq!(w.eval("String(document.getElementById('late'))"), "null");
}

/// Written by a script of the head: what a head holds stays there, the rest opens the body (its scripts' texts in the
/// order written, before the page's own).
#[test]
fn what_the_heads_scripts_write_opens_the_body() {
    let mut w = World::new();
    w.call(
        "__lily_load",
        r##"{"href":"file:///site/write.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[
 {"i":2,"t":"head","a":{},"c":[{"i":10,"t":"script","a":{},"r":"document.write('<meta name=m><p id=a>one</p><i id=b></i>')"},
  {"i":11,"t":"script","a":{},"r":"document.write('<b id=c></b>')"}]},
 {"i":3,"t":"body","a":{},"c":[{"i":4,"t":"p","a":{"id":"own"},"c":[]}]}]}]}}"##,
    );
    w.call("__lily_run", "");
    assert_eq!(w.eval("[...document.head.children].map((n) => n.nodeName).join()"), "SCRIPT,META,SCRIPT", "{:?}", w.host.console);
    assert_eq!(w.eval("[...document.body.childNodes].map((n) => n.id || n.nodeName).join()"), "a,b,c,own");
}

//! Messages between a page and an iframe's page in a world of the host's (FrogLight runs each iframe's page in a JS
//! world of its own): `iframe.contentWindow.postMessage` goes out as `frame.post`, `parent.postMessage` in the iframe's
//! world as `frame.up`, and the host's `__lily_message` / `__lily_frame_message` come in as the windows' message events.

use super::*;

/// A page with an iframe (host id 4), as a top page loads it.
const TOP: &str = r##"{"href":"file:///site/top.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":4,"t":"iframe","a":{"id":"f","srcdoc":"<p>in the frame</p>"},"c":[]}]}]}]}}"##;

/// An iframe's page, as the host loads it in the iframe's own world (`frame`).
const FRAME: &str = r##"{"href":"about:srcdoc","frame":true,"viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##;

fn asked(w: &World, op: &str) -> Vec<String> {
    w.host.asked.iter().filter(|(o, _)| o == op).map(|(_, a)| a.clone()).collect()
}

#[test]
fn an_iframes_world_posts_to_the_page_around_it_and_hears_it() {
    let w = World::new();
    w.call("__lily_load", FRAME);
    w.call("__lily_run", "");
    assert_eq!(w.eval("String(parent !== window && top === parent && parent.parent === parent)"), "true");
    w.eval("parent.postMessage({ hello: 'from the frame', n: [1, 2] }, '*')");
    assert_eq!(asked(&w, "frame.up"), vec![r#"{"hello":"from the frame","n":[1,2]}"#.to_string()]);
    // A value JSON cannot carry is not sent (and nothing throws).
    w.eval("parent.postMessage(undefined, '*')");
    assert_eq!(asked(&w, "frame.up").len(), 1);
    w.eval("var heard = []; addEventListener('message', (e) => heard.push(JSON.stringify(e.data) + ' ' + (e.source === parent)))");
    w.call("__lily_message", r#"{"reply":42}"#);
    assert_eq!(w.eval("heard.join('|')"), r#"{"reply":42} true"#);
    // A message that is not JSON is dropped.
    w.call("__lily_message", "{not json");
    assert_eq!(w.eval("String(heard.length)"), "1");
}

#[test]
fn a_top_pages_world_has_no_parent_but_itself_and_takes_no_frame_message() {
    let w = World::new();
    w.call("__lily_load", TOP);
    w.call("__lily_run", "");
    assert_eq!(w.eval("String(parent === window && top === window)"), "true");
    w.eval("var heard = []; addEventListener('message', (e) => heard.push(e.data))");
    w.call("__lily_message", r#"{"forged":true}"#);
    assert_eq!(w.eval("String(heard.length)"), "0");
    // A page may still name its own parent (a script's assignment), as a browser's window lets it.
    assert_eq!(w.eval("parent = 5; String(parent)"), "5");
}

#[test]
fn a_page_posts_to_its_iframes_world_and_hears_it_from_its_contentwindow() {
    let w = World::new();
    w.call("__lily_load", TOP);
    w.call("__lily_run", "");
    w.eval("document.getElementById('f').contentWindow.postMessage({ to: 'the frame' }, '*')");
    assert_eq!(asked(&w, "frame.post"), vec!["4\n{\"to\":\"the frame\"}".to_string()]);
    w.eval("var heard = []; addEventListener('message', (e) => heard.push(JSON.stringify(e.data) + ' ' + (e.source === document.getElementById('f').contentWindow)))");
    w.call("__lily_frame_message", "4\n{\"from\":\"the frame\"}");
    assert_eq!(w.eval("heard.join('|')"), r#"{"from":"the frame"} true"#);
}

//! `hidden=until-found`: what an address's fragment leads to is opened (HTML's ancestor revealing algorithm).

use super::*;

fn page(fragment: &str) -> World {
    let w = World::new();
    w.call(
        "__lily_load",
        &format!(
            r##"{{"href":"https://a.example/p{fragment}","viewport":[400,300,1],"document":{{"i":0,"t":"#document","c":[
 {{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[]}},{{"i":3,"t":"body","a":{{}},"c":[
  {{"i":4,"t":"details","a":{{"id":"box"}},"c":[
   {{"i":5,"t":"summary","a":{{"id":"head"}},"c":[]}},
   {{"i":6,"t":"div","a":{{"id":"panel","hidden":"Until-Found"}},"c":[{{"i":7,"t":"p","a":{{"id":"text"}},"c":[]}}]}}]}},
  {{"i":8,"t":"p","a":{{"id":"gone","hidden":""}},"c":[]}}]}}]}}]}}}}"##
        ),
    );
    w.call("__lily_run", "");
    w
}

const STATE: &str = "[box.open, panel.hidden, gone.hidden].join(' ')";
const HEARD: &str = "globalThis.heard = []; for (const t of ['beforematch', 'toggle']) document.body.addEventListener(t, (e) => heard.push(t + ' ' + e.target.id + ' ' + panel.hidden + ' ' + box.open), true)";

#[test]
fn a_fragment_opens_what_hides_its_element() {
    let w = page("");
    assert_eq!(w.eval(STATE), "false until-found true");
    w.eval(HEARD);
    w.eval("location.hash = '#text'");
    assert_eq!(w.eval(STATE), "true false true", "the closed details and the panel, from the element out");
    assert_eq!(w.eval("heard[0]"), "beforematch panel until-found false", "told before it is shown");
    assert_eq!(page("#panel").eval(STATE), "true false true", "the page's own address, and the element itself");
}

#[test]
fn a_fragment_opens_nothing_else() {
    assert_eq!(page("#head").eval(STATE), "false until-found true", "a closed details shows its summary");
    assert_eq!(page("#gone").eval(STATE), "false until-found true", "hidden for good");
    let w = page("");
    w.eval("panel.addEventListener('beforematch', () => panel.remove())");
    w.eval("location.hash = '#text'");
    assert_eq!(w.eval("box.open"), "false", "taken away by the page as it was told: nothing more is opened");
}

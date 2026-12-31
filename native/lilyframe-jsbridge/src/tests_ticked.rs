//! What the user of a page without scripts ticked before its world was made (`__lily_ticked`, the host's `ticks.rs`).
use super::*;

#[test]
fn a_world_made_late_knows_what_was_ticked() {
    let w = World::new();
    let input = |i: i32, more: &str| format!(r#"{{"i":{i},"t":"input","a":{{{more}}},"c":[]}}"#);
    let (one, two, three) = (
        input(5, r#""type":"radio","name":"g","checked":"""#),
        input(6, r#""type":"radio","name":"g""#),
        input(7, r#""type":"checkbox""#),
    );
    w.call("__lily_load", &format!(r##"{{"href":"file:///site/page.html","viewport":[400,300,1],"document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[]}},{{"i":3,"t":"body","a":{{}},"c":[{{"i":4,"t":"form","a":{{}},"c":[{one},{two},{three}]}}]}}]}}]}}}}"##));
    w.call("__lily_run", "");
    let boxes = "[...document.querySelectorAll('input')].map((e) => [e.checked, e.defaultChecked, e.matches(':checked'), e.matches(':user-valid')].map(Number).join('')).join(' ')";
    assert_eq!(w.eval(boxes), "1110 0000 0000");
    w.call("__lily_ticked", "5 0 0,6 1 1,7 1 1");
    assert_eq!(w.eval(boxes), "0100 1011 1011");
    // A form sent holds them; one reset is its file's again.
    assert_eq!(w.eval("[...new FormData(document.forms[0])].join(' ')"), "g,on");
    assert_eq!(w.eval(&format!("document.forms[0].reset(); {boxes}")), "1110 0000 0000");
}

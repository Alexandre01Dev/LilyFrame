//! What a press holds is `:active` for the page's scripts (dom/js/09-host.js's holdActive). The same in a window beside
//! Chromium 152: unbound-electron/test/pressed.test.cjs, whose table these answers are.

use super::*;

#[test]
fn what_a_press_holds_is_active_for_scripts() {
    let w = World::new();
    w.call(
        "__lily_load",
        r##"{"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
        {"i":3,"t":"section","a":{"id":"s"},"c":[{"i":4,"t":"button","a":{"id":"b"}}]},
        {"i":5,"t":"label","a":{"id":"l","for":"c"}},
        {"i":6,"t":"input","a":{"id":"c","type":"checkbox"}},
        {"i":7,"t":"div","a":{"id":"h"}}]}]}]}}"##,
    );
    w.call("__lily_run", "");
    w.eval(
        "document.getElementById('h').attachShadow({ mode: 'open' }).innerHTML = '<p id=in></p>';
         const on = () => [...document.querySelectorAll(':active')].map((e) => e.id || e.localName).join(' ');
         var heard = []; for (const t of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']) addEventListener(t, (e) => heard.push(`${t}: ${on()}`), true);
         var told = () => `${on()} | ${heard.splice(0).join(' | ')}`;",
    );
    let pointer = |kind: &str, id: i32, button: i32| {
        w.call("__lily_event", &format!(r#"{{"class":"pointer","type":"{kind}","target":{id},"init":{{"x":5,"y":{},"button":{button}}}}}"#, id * 20));
    };
    let told = || w.eval("told()");
    pointer("down", 4, 0);
    assert_eq!(told(), "html body s b | pointerdown: html body s b | mousedown: html body s b");
    assert_eq!(w.eval("b.matches(':active') && s.matches('section:active') && !l.matches(':active')"), "true");
    // Wherever the pointer goes meanwhile, whatever other button is pressed; over before its events.
    pointer("move", 7, 0);
    pointer("down", 7, 2);
    pointer("up", 7, 2);
    assert_eq!(told().split(" | ").next(), Some("html body s b"));
    pointer("up", 7, 0);
    // (No click: the other button's press was the last one, as in Chromium.)
    assert_eq!(told(), " | pointerup:  | mouseup: ");
    // A label's control with it; the ancestors of what a shadow tree holds.
    pointer("down", 5, 0);
    assert_eq!(told(), "html body l c | pointerdown: html body l c | mousedown: html body l c");
    pointer("up", 5, 0);
    assert_eq!(told().split(" | ").next(), Some(""));
    pointer("down", 7, 0);
    assert_eq!(told().split(" | ").next(), Some("html body h"));
    // Taken out and let go, nothing is.
    w.eval("var gone = document.getElementById('h'); gone.remove()");
    pointer("up", 2, 0);
    assert_eq!(told().split(" | ").next(), Some(""));
    assert_eq!(w.eval("document.body.append(gone); gone.matches(':active')"), "false");
}

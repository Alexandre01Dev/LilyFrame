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

fn touch_page() -> World {
    let w = World::new();
    w.call(
        "__lily_load",
        r##"{"viewport":[390,800,2],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
        {"i":3,"t":"button","a":{"id":"b"}},{"i":4,"t":"input","a":{"id":"field"}},{"i":5,"t":"input","a":{"id":"box","type":"checkbox"}}]}]}]}}"##,
    );
    w.call("__lily_run", "");
    assert_eq!(w.eval("navigator.maxTouchPoints"), "0");
    w.call("__lily_window", r#"{"touch":true}"#);
    w.eval(
        "const seen = [], take = () => seen.splice(0).join(' ');
         for (const t of ['pointerdown', 'touchstart', 'pointerup', 'touchend', 'mousemove', 'mousedown', 'mouseup', 'click'])
           document.addEventListener(t, e => {
             if (e instanceof TouchEvent) {
               const p = e.changedTouches.item(0);
               if (!(p instanceof Touch && e.touches instanceof TouchList && e.changedTouches[0] === p && p.target === e.target &&
                   p.clientX === 7 && p.clientY === 19 && p.screenX === 11 && e.targetTouches.length === e.touches.length &&
                   e.changedTouches.item(1) === null && e.isTrusted)) throw Error('invalid touch');
               seen.push(t + e.touches.length);
             } else seen.push(t + (e.pointerType || ''));
           }, true);",
    );
    w
}

fn contact(w: &World, id: i32, kind: &str, source: &str) -> String {
    let event = format!(r#"{{"class":"pointer","type":"{kind}","target":{id},"init":{{"pointerType":"{source}","x":7,"y":19,"screenX":11,"button":0}}}}"#);
    w.call("__lily_event", &event)
}

#[test]
fn tap_orders_touch_before_compatibility_mouse_and_preserves_a_real_mouse() {
    let w = touch_page();
    assert_eq!(w.eval("navigator.maxTouchPoints"), "2");
    contact(&w, 3, "down", "touch");
    assert_eq!(contact(&w, 3, "up", "touch"), "");
    assert_eq!(w.eval("take()"), "pointerdowntouch touchstart1 pointeruptouch touchend0 mousemove mousedown mouseup clicktouch");
    contact(&w, 3, "down", "mouse");
    contact(&w, 3, "up", "mouse");
    assert_eq!(w.eval("take()"), "pointerdownmouse mousedown pointerupmouse mouseup clickmouse");
}

#[test]
fn touch_or_click_cancellation_suppresses_activation_but_pointerdown_alone_keeps_click() {
    let w = touch_page();
    for kind in ["touchstart", "touchend", "click", "pointerdown", "mousedown"] {
        w.eval(&format!("document.getElementById('b').addEventListener('{kind}', e => e.preventDefault(), {{once:true}})"));
        contact(&w, 3, "down", "touch");
        let response = contact(&w, 3, "up", "touch");
        assert_eq!(response == "prevented", matches!(kind, "touchstart" | "touchend" | "click"), "{kind}");
        let heard = w.eval("take()");
        assert_eq!(heard.contains("clicktouch"), !kind.starts_with("touch"), "{kind}: {heard}");
        assert_eq!(heard.contains("mousedown"), matches!(kind, "click" | "mousedown"), "{kind}: {heard}");
    }
}

#[test]
fn a_tap_focuses_the_field_and_activates_a_checkbox_once() {
    let w = touch_page();
    w.eval("document.getElementById('field').ontouchend = e => e.preventDefault()");
    contact(&w, 4, "down", "touch");
    assert_eq!(contact(&w, 4, "up", "touch"), "prevented");
    assert_eq!(w.eval("document.activeElement.id"), "");
    w.eval("document.getElementById('field').ontouchend = null");
    contact(&w, 4, "down", "touch");
    contact(&w, 4, "up", "touch");
    assert_eq!(w.eval("document.activeElement.id"), "field");
    assert_eq!(w.call("__lily_event", r#"{"class":"text","init":{"data":"ab"}}"#), "handled");
    assert_eq!(w.eval("document.getElementById('field').value"), "ab");
    contact(&w, 5, "down", "touch");
    contact(&w, 5, "up", "touch");
    assert_eq!(w.eval("document.getElementById('box').checked"), "true");
}

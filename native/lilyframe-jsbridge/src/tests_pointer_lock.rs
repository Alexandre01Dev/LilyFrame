//! Pointer Lock 2.0 (src/dom/js/09-host.js, 02-element.js, 04-document.js): only from a user's gesture; the locked
//! element takes every mouse event with its movement and a place that stays; Escape, the page hidden or the element
//! gone frees it.

use super::*;

fn page() -> World {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    w.eval(
        "var told = []; var label = document.getElementById('label');
         document.addEventListener('pointerlockchange', () => told.push('change ' + (document.pointerLockElement ? document.pointerLockElement.id : 'none')));
         document.addEventListener('pointerlockerror', () => told.push('error'));
         var lock = (el) => el.requestPointerLock().then(() => told.push('locked'), (e) => told.push('refused ' + e.name));
         for (const t of ['mousemove', 'mousedown', 'click']) document.addEventListener(t, (e) => told.push(t + ' ' + e.target.id + ' ' + e.clientX + ',' + e.clientY + ' ' + e.movementX + ',' + e.movementY));
         document.addEventListener('keydown', (e) => told.push('key ' + e.key));",
    );
    w
}

fn told(w: &World) -> String {
    w.eval("var t = told.join('|'); told.length = 0; t")
}

const MOVE: &str = r#"{"class":"pointer","type":"move","target":8,"init":{"x":30,"y":40}}"#;

fn host_told(w: &World) -> Vec<String> {
    w.host.asked.iter().filter(|(op, _)| op == "pointerLock").map(|(_, arg)| arg.clone()).collect()
}

#[test]
fn a_lock_needs_a_gesture_and_takes_every_mouse_event() {
    let w = page();
    w.eval("lock(label)");
    w.call("__lily_pump", "1010");
    assert_eq!(told(&w), "refused NotAllowedError|error");
    assert_eq!(w.eval("String(document.pointerLockElement)"), "null");
    // From a press: locked to the label (the press itself went to what was under the pointer; the click to what the
    // press's and the release's targets share, the body).
    w.eval("document.getElementById('go').addEventListener('mousedown', () => lock(label), { once: true })");
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.call("__lily_event", r#"{"class":"pointer","type":"up","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.call("__lily_pump", "1020");
    assert_eq!(told(&w), "mousedown go 10,20 0,0|click  10,20 0,0|change label|locked");
    assert_eq!(w.eval("document.pointerLockElement.id"), "label");
    assert_eq!(host_told(&w), ["1"]);
    // Moves over the button go to the label: how far, from where it was locked.
    w.call("__lily_event", MOVE);
    w.call("__lily_event", r#"{"class":"pointer","type":"move","target":8,"init":{"x":25,"y":45}}"#);
    assert_eq!(told(&w), "mousemove label 10,20 20,20|mousemove label 10,20 -5,5");
    // Asked again: already locked, nothing told.
    w.eval("lock(label)");
    w.call("__lily_pump", "1030");
    assert_eq!(told(&w), "locked");
}

#[test]
fn escape_frees_the_lock_and_a_new_one_needs_a_new_gesture() {
    let w = page();
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.eval("lock(label)");
    w.call("__lily_pump", "1010");
    assert_eq!(w.eval("document.pointerLockElement.id"), "label");
    told(&w);
    // Escape: not the page's.
    let r = w.call("__lily_event", r#"{"class":"keyboard","target":"active","type":"keydown","init":{"key":"Escape"}}"#);
    assert_eq!(r, "prevented");
    w.call("__lily_pump", "1020");
    assert_eq!(told(&w), "change none");
    assert_eq!(host_told(&w), ["1", "0"]);
    // The gesture has lapsed: refused.
    w.call("__lily_pump", "8000");
    w.eval("lock(label)");
    w.call("__lily_pump", "8010");
    assert_eq!(told(&w), "refused NotAllowedError|error");
    // Released by the page itself: it may lock again without one.
    w.call("__lily_event", r#"{"class":"keyboard","target":"active","type":"keydown","init":{"key":"a"}}"#);
    w.eval("lock(label)");
    w.call("__lily_pump", "8020");
    w.eval("document.exitPointerLock()");
    w.call("__lily_pump", "8030");
    assert_eq!(told(&w), "key a|change label|locked|change none");
    w.call("__lily_pump", "16000");
    w.eval("lock(label)");
    w.call("__lily_pump", "16010");
    assert_eq!(told(&w), "change label|locked");
}

#[test]
fn the_lock_ends_with_the_element_or_the_page_shown() {
    let w = page();
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.eval("lock(label)");
    w.call("__lily_pump", "1010");
    told(&w);
    // The element leaves the document: freed.
    w.eval("label.remove()");
    assert_eq!(w.eval("String(document.pointerLockElement)"), "null");
    w.call("__lily_pump", "1020");
    assert_eq!(told(&w), "change none");
    // Another one in the document, from a gesture, then the page hidden: freed; hidden, none is given.
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.eval("lock(document.getElementById('go'))");
    w.call("__lily_pump", "1030");
    w.call("__lily_visibility", "hidden");
    w.call("__lily_pump", "1040");
    assert_eq!(told(&w), "mousedown go 10,20 0,0|change go|locked|change none");
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.eval("lock(document.getElementById('go'))");
    w.call("__lily_pump", "1050");
    assert!(told(&w).ends_with("refused WrongDocumentError|error"));
    // A detached element: refused.
    w.call("__lily_visibility", "visible");
    w.eval("lock(document.createElement('div'))");
    w.call("__lily_pump", "1060");
    assert_eq!(told(&w), "refused WrongDocumentError|error");
    // The window left (the host's blur of the window): freed.
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.eval("lock(document.getElementById('go'))");
    w.call("__lily_pump", "1070");
    w.call("__lily_event", r#"{"class":"focus","type":"blur","target":"window"}"#);
    w.call("__lily_pump", "1080");
    assert_eq!(told(&w), "mousedown go 10,20 0,0|change go|locked|change none");
    assert_eq!(host_told(&w), ["1", "0", "1", "0", "1", "0"]);
}

/// A host that holds the pointer still says how far the hand went, and where it left the pointer: the page hears the
/// movement at the place where it was locked, and nothing of it once let go.
#[test]
fn a_held_pointer_gives_the_movement_that_the_host_measured() {
    let w = page();
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":8,"init":{"x":10,"y":20,"button":0}}"#);
    w.eval("lock(label)");
    w.call("__lily_pump", "1010");
    told(&w);
    for by in ["3000,-12", "-1,0.5"] {
        let (x, y) = by.split_once(',').unwrap();
        w.call("__lily_event", &format!(r#"{{"class":"pointer","type":"move","target":"none","init":{{"x":10,"y":20,"movementX":{x},"movementY":{y}}}}}"#));
    }
    assert_eq!(told(&w), "mousemove label 10,20 3000,-12|mousemove label 10,20 -1,0.5");
    w.call("__lily_event", r#"{"type":"pointerunlock"}"#);
    w.call("__lily_pump", "1020");
    assert_eq!(told(&w), "change none");
    assert_eq!(host_told(&w), ["1", "0"]);
    // (Given back where it was: the next move counts from there.)
    w.call("__lily_event", r#"{"class":"pointer","type":"move","target":8,"init":{"x":13,"y":24}}"#);
    assert_eq!(told(&w), "mousemove go 13,24 3,4");
    w.call("__lily_pump", "9000");
    w.eval("lock(label)");
    w.call("__lily_pump", "9010");
    assert!(told(&w).ends_with("refused NotAllowedError|error"), "a new one needs a new gesture");
}

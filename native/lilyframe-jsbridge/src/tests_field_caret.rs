//! Where a press or a drag puts a text control's caret (dom/js/0897-editing.js's pressField), and so where what is typed
//! next goes; the events its page hears of it. The same in a window beside Chromium 152, its real text laid out:
//! unbound-electron/test/field-caret.test.cjs, whose table these answers are.

use super::*;

fn page() -> World {
    let w = World::new();
    w.call(
        "__lily_load",
        r##"{"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
        {"i":3,"t":"input","a":{"id":"field","value":"abcdef ghi"}},
        {"i":4,"t":"textarea","a":{"id":"area"},"c":[{"i":5,"x":"one two\nthree four"}]},
        {"i":6,"t":"input","a":{"id":"faces","value":"a😀b😀c"}},
        {"i":7,"t":"input","a":{"id":"secret","type":"password","value":"ab cd ef"}},
        {"i":8,"t":"input","a":{"id":"mail","type":"email","value":"a@b.test"}},
        {"i":9,"t":"input","a":{"id":"other","value":"abcdef"}}]}]}]}}"##,
    );
    w.call("__lily_run", "");
    w.eval(
        "var heard = []; const $ = (id) => document.getElementById(id);
         for (const t of ['selectstart', 'select', 'selectionchange']) document.addEventListener(t, (e) => heard.push(t + ' ' + (e.target.id ?? 'document')));
         for (const t of ['mousedown', 'mouseup']) document.addEventListener(t, (e) => 'value' in e.target && heard.push(`${t} ${e.target.selectionStart},${e.target.selectionEnd}`));
         var told = (id) => `${$(id).value} ${$(id).selectionStart},${$(id).selectionEnd} | ${heard.splice(0).join(' | ')}`;",
    );
    w
}

fn pointer(w: &World, kind: &str, id: i32, x: i32, shift: bool) -> String {
    let event = format!(r#"{{"class":"pointer","type":"{kind}","target":{id},"init":{{"x":{x},"y":5,"button":0,"shiftKey":{shift}}}}}"#);
    w.call("__lily_event", &event)
}

/// A text control (its host id) pressed and let go at `x`, `presses` times.
fn press(w: &World, id: i32, x: i32, presses: usize, shift: bool) {
    // (So far from the last press that this one is not its second; the right button's moves no selection.)
    let away = r#"{"class":"pointer","type":"TYPE","target":2,"init":{"x":700,"y":500,"button":1}}"#;
    for kind in ["down", "up"] {
        w.eval(&format!("document.body.addEventListener('mouse{kind}', (e) => e.preventDefault(), {{ once: true }})"));
        w.call("__lily_event", &away.replace("TYPE", kind));
    }
    for _ in 0..presses {
        pointer(w, "down", id, x, shift);
        pointer(w, "up", id, x, shift);
    }
}

fn types(w: &World, text: &str) {
    assert_eq!(w.call("__lily_event", &format!(r#"{{"class":"text","init":{{"data":"{text}"}}}}"#)), "handled");
}

fn key(w: &World, key: &str) {
    w.call("__lily_event", &format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"{key}"}}}}"#));
}

/// What the page reads of a control, and what it heard once its tasks ran.
fn told(w: &World, id: &str) -> String {
    w.call("__lily_pump", "1000");
    w.eval(&format!("told('{id}')"))
}

/// What it reads of it only.
fn reads(w: &World, id: &str) -> String {
    told(w, id).split_once(" | ").unwrap().0.to_string()
}

#[test]
fn what_is_typed_goes_where_the_press_was() {
    let w = page();
    press(&w, 3, 10, 1, false);
    assert_eq!(told(&w, "field"), "abcdef ghi 1,1 | mousedown 0,0 | mouseup 1,1 | selectionchange field");
    types(&w, "X");
    assert_eq!(told(&w, "field"), "aXbcdef ghi 2,2 | selectionchange field");
    press(&w, 3, 190, 1, false);
    types(&w, "Y");
    assert_eq!(reads(&w, "field"), "aXbcdef ghiY 12,12");
    // A word, then the whole; its text replaced by what is typed.
    press(&w, 3, 20, 2, false);
    assert_eq!(reads(&w, "field"), "aXbcdef ghiY 0,7");
    types(&w, "W");
    assert_eq!(reads(&w, "field"), "W ghiY 1,1");
    press(&w, 3, 20, 3, false);
    types(&w, "V");
    assert_eq!(reads(&w, "field"), "V 1,1");
    // A line of a text area, its end with it.
    press(&w, 4, 20, 3, false);
    assert_eq!(reads(&w, "area"), "one two\nthree four 0,8");
    types(&w, "L");
    assert_eq!(reads(&w, "area"), "Lthree four 1,1");
}

#[test]
fn a_drag_selects_and_a_press_with_shift_extends() {
    let w = page();
    pointer(&w, "down", 3, 10, false);
    pointer(&w, "move", 3, 30, false);
    pointer(&w, "move", 3, 50, false);
    assert_eq!(reads(&w, "field"), "abcdef ghi 1,5");
    pointer(&w, "up", 3, 50, false);
    assert_eq!(told(&w, "field"), "abcdef ghi 1,5 | mouseup 1,5 | select field", "said once it is done");
    press(&w, 3, 80, 1, true);
    assert_eq!(reads(&w, "field"), "abcdef ghi 1,8");
    key(&w, "Backspace");
    assert_eq!(reads(&w, "field"), "ahi 1,1");
    // Back past where it began.
    pointer(&w, "down", 9, 30, false);
    pointer(&w, "move", 9, 50, false);
    pointer(&w, "move", 9, 10, false);
    pointer(&w, "up", 9, 10, false);
    assert_eq!(reads(&w, "other"), "abcdef 1,3");
    // On what is selected nothing moves until the button is let go.
    press(&w, 9, 20, 0, false);
    pointer(&w, "down", 9, 20, false);
    assert_eq!(reads(&w, "other"), "abcdef 1,3");
    pointer(&w, "up", 9, 20, false);
    assert_eq!(told(&w, "other"), "abcdef 2,2 | mouseup 1,3 | selectionchange other");
    // But in a control that had not the focus, at once.
    w.eval("$('other').setSelectionRange(1, 3); $('mail').focus()");
    told(&w, "other");
    press(&w, 9, 20, 1, false);
    assert_eq!(told(&w, "other"), "abcdef 2,2 | mousedown 1,3 | mouseup 2,2 | selectionchange other");
}

/// Its value's units, not the characters the host counts; a password's text is not asked for, nor its words shown.
#[test]
fn a_rank_of_the_hosts_is_a_place_in_the_value() {
    let w = page();
    press(&w, 6, 30, 1, false);
    types(&w, "U");
    assert_eq!(reads(&w, "faces"), "a😀bU😀c 5,5");
    press(&w, 7, 20, 1, false);
    types(&w, "T");
    assert_eq!(reads(&w, "secret"), "abT cd ef 3,3");
    press(&w, 7, 20, 2, false);
    assert_eq!(reads(&w, "secret"), "abT cd ef 0,9");
    let asked: Vec<&String> = w.host.asked.iter().filter(|(op, _)| op == "edit.field").map(|(_, arg)| arg).collect();
    assert!(!asked.is_empty() && asked.iter().all(|a| !a.contains("ab")), "{asked:?}");
}

#[test]
fn a_script_that_selects_as_the_press_is_heard_has_its_say() {
    let w = page();
    // As the focus comes: its selection stays, wherever the press is.
    w.eval("$('other').addEventListener('focus', () => $('other').select(), { once: true })");
    press(&w, 9, 20, 1, false);
    assert_eq!(reads(&w, "other"), "abcdef 0,6");
    types(&w, "K");
    assert_eq!(reads(&w, "other"), "K 1,1");
    // Before the press does what it does: no more there. As the button is let go: that is the last.
    w.eval("$('field').addEventListener('mousedown', () => $('field').setSelectionRange(5, 5), { once: true })");
    press(&w, 3, 10, 1, false);
    assert_eq!(reads(&w, "field"), "abcdef ghi 1,1");
    w.eval("$('field').addEventListener('mouseup', () => $('field').setSelectionRange(1, 3), { once: true })");
    press(&w, 3, 80, 1, false);
    types(&w, "K");
    assert_eq!(reads(&w, "field"), "aKdef ghi 2,2");
    // A press the page keeps moves nothing.
    w.eval("$('field').addEventListener('mousedown', (e) => e.preventDefault())");
    press(&w, 3, 80, 1, false);
    assert_eq!(reads(&w, "field"), "aKdef ghi 2,2");
}

/// Until something moves it the caret is at the start; a value a script sets takes it to its end; Tab selects an input's.
#[test]
fn the_caret_of_a_field_nobody_pressed() {
    let w = page();
    w.eval("$('field').focus()");
    types(&w, "F");
    assert_eq!(reads(&w, "field"), "Fabcdef ghi 1,1");
    w.eval("$('other').value = 'made'; $('other').focus()");
    types(&w, "F");
    assert_eq!(reads(&w, "other"), "madeF 5,5");
    w.eval("$('faces').focus()");
    key(&w, "Tab");
    assert_eq!(reads(&w, "secret"), "ab cd ef 0,8");
    types(&w, "G");
    assert_eq!(reads(&w, "secret"), "G 1,1");
    // A copy has none of it; a control that takes the focus says so each time, moved or not.
    w.eval("{ const c = $('secret').cloneNode(); c.id = 'copy'; c.type = 'text'; document.body.append(c); c.focus(); }");
    assert_eq!(told(&w, "copy"), "G 0,0 | selectionchange copy");
    // The same value again moves nothing.
    w.eval("$('field').setSelectionRange(2, 4); $('field').value = $('field').value");
    assert_eq!(reads(&w, "field"), "Fabcdef ghi 2,4");
}

/// An address and a number have a caret for the user and none for the scripts.
#[test]
fn a_field_that_has_no_selection_for_its_scripts() {
    let w = page();
    press(&w, 8, 0, 1, false);
    types(&w, "S");
    assert_eq!(reads(&w, "mail"), "Sa@b.test null,null");
    assert_eq!(w.eval("try { $('mail').setSelectionRange(0, 1) } catch (e) { e.name }"), "InvalidStateError");
    assert_eq!(w.eval("try { $('mail').selectionStart = 1 } catch (e) { e.name }"), "InvalidStateError");
}

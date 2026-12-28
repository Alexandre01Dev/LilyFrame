//! The press that opens the context menu (dom/js/09-host.js's contextMenu): what the page hears of it and when, what is
//! selected, what the host's own menu is told; and the word the user then puts in place of another (0898-composition.js).
//! On macOS the menu is the press's, elsewhere the release's, as in Chromium.

use super::*;

const MAC: bool = cfg!(target_os = "macos");

fn page() -> World {
    let w = World::new();
    w.call(
        "__lily_load",
        r##"{"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
        {"i":3,"t":"input","a":{"id":"field","value":"abcdef ghi"}},
        {"i":4,"t":"a","a":{"id":"link","href":"pond.html#deep"},"c":[{"i":5,"t":"img","a":{"id":"picture","src":"frog.png"}}]},
        {"i":6,"t":"p","a":{"id":"text"},"c":[{"i":7,"x":"text"}]}]}]}]}}"##,
    );
    w.call("__lily_run", "");
    w.eval(
        "var heard = [], refuse = ''; const $ = (id) => document.getElementById(id);
         for (const t of ['mousedown', 'mouseup', 'click', 'auxclick', 'contextmenu', 'beforeinput', 'input']) addEventListener(t, (e) => {
           if (refuse === t) e.preventDefault();
           heard.push(t + (e.inputType ? ` ${e.inputType} ${e.data}` : ':' + e.button));
         }, true);
         var told = () => heard.splice(0).join(' '), field = () => `${$('field').value} ${$('field').selectionStart},${$('field').selectionEnd}`;",
    );
    w
}

/// A button pressed then let go of on a node: what the host is told of each.
fn press(w: &World, id: i32, x: i32, button: i32, control: bool) -> [String; 2] {
    ["down", "up"].map(|kind| {
        w.call("__lily_event", &format!(r#"{{"class":"pointer","type":"{kind}","target":{id},"init":{{"x":{x},"y":5,"button":{button},"ctrlKey":{control}}}}}"#))
    })
}

/// What it is told of the menu: at the press on macOS, at the release elsewhere, nothing at the other.
fn menu(answers: [String; 2]) -> String {
    let [down, up] = answers;
    let (menu, other) = if MAC { (down, up) } else { (up, down) };
    assert!(!other.contains('\n'), "{other:?}");
    menu.split_once('\n').map(|(_, menu)| menu.to_owned()).unwrap_or_else(|| panic!("no menu in {menu:?}"))
}

#[test]
fn the_menu_comes_when_the_system_opens_it_unless_the_page_cancels_it() {
    let w = page();
    let in_order = if MAC { "mousedown:2 contextmenu:2 mouseup:2 auxclick:2" } else { "mousedown:2 mouseup:2 auxclick:2 contextmenu:2" };
    assert_eq!(menu(press(&w, 6, 300, 2, false)), "{}");
    assert_eq!(w.eval("told()"), in_order);
    w.eval("refuse = 'contextmenu'");
    assert_eq!(menu(press(&w, 6, 300, 2, false)), "", "cancelled");
    assert_eq!(w.eval("told()"), in_order);
}

#[test]
fn the_main_button_with_control_is_the_right_one_on_macos_only() {
    let w = page();
    let answers = press(&w, 6, 300, 0, true);
    if MAC {
        assert_eq!(menu(answers), "{}");
        assert_eq!(w.eval("told()"), "mousedown:0 contextmenu:0 mouseup:0");
    } else {
        assert!(!answers.concat().contains('\n'), "{answers:?}");
        assert_eq!(w.eval("told()"), "mousedown:0 mouseup:0 click:0");
    }
    press(&w, 6, 500, 0, false);
    assert_eq!(w.eval("told()"), "mousedown:0 mouseup:0 click:0", "the next one clicks");
}

#[test]
fn the_host_is_told_the_link_and_the_image_under_the_pointer() {
    let w = page();
    assert_eq!(menu(press(&w, 5, 300, 2, false)), r#"{"link":"file:///site/pond.html#deep","image":"file:///site/frog.png"}"#);
    assert_eq!(menu(press(&w, 4, 500, 2, false)), r#"{"link":"file:///site/pond.html#deep"}"#);
}

#[test]
fn a_word_put_in_place_of_another_is_one_edit_that_is_undone() {
    let w = page();
    w.eval("$('field').focus(); told()");
    let correct = r#"{"class":"compose","type":"correct","init":{"data":"pond","from":0,"count":6}}"#;
    assert_eq!(w.call("__lily_event", correct), "handled");
    assert_eq!(w.eval("told()"), "beforeinput insertReplacementText pond input insertReplacementText pond");
    assert_eq!(w.eval("field()"), "pond ghi 4,4");
    let undo = format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"z","metaKey":{MAC},"ctrlKey":{}}}}}"#, !MAC);
    w.call("__lily_event", &undo);
    assert_eq!(w.eval("$('field').value"), "abcdef ghi");
    w.eval("refuse = 'beforeinput'");
    w.call("__lily_event", correct);
    assert_eq!(w.eval("$('field').value"), "abcdef ghi", "the page refused it");
}

/// (Elsewhere a right press selects no word.)
#[cfg(target_os = "macos")]
#[test]
fn the_word_under_the_menu_is_selected_unless_the_press_is_in_what_was() {
    let w = page();
    press(&w, 3, 20, 2, false);
    assert_eq!(w.eval("field()"), "abcdef ghi 0,6");
    w.eval("$('field').setSelectionRange(0, 0)");
    press(&w, 3, 60, 2, false);
    assert_eq!(w.eval("field()"), "abcdef ghi 0,6", "the end of its last letter");
    w.eval("$('field').setSelectionRange(1, 9)");
    press(&w, 3, 20, 2, false);
    assert_eq!(w.eval("field()"), "abcdef ghi 1,9");
}

#[test]
fn spellcheck_is_what_the_nearest_element_says() {
    let w = page();
    w.eval(
        "document.body.innerHTML = '<div spellcheck=false><p><input id=a></p><textarea id=b spellcheck></textarea><p spellcheck=true><input id=c><input id=d spellcheck=FALSE></p></div><input id=e>'",
    );
    assert_eq!(w.eval("[...'abcde'].map((id) => $(id).spellcheck).join()"), "false,true,true,false,true");
}

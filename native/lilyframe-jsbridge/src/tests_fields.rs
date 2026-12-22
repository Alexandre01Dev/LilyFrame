//! The user's keys in a text control (09-host.js), against what Brave does with the same ones on macOS: tests_fields.txt
//! is its record, `== <control> <value> <selection>` then `<key> :: <beforeinput and input events> => <value> <selection>`
//! (the keys sent by DevTools with the editing commands macOS gives them).
#![cfg(target_os = "macos")]

use super::*;

const BRAVE: &str = include_str!("tests_fields.txt");

fn page() -> World {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[]}]}]}}"##);
    w.call("__lily_run", "");
    w.eval(
        r#"document.body.innerHTML = '<input id=f><textarea id=t></textarea><input id=m maxlength=3>';
         var log = [];
         for (const t of ['beforeinput', 'input']) document.addEventListener(t, (e) =>
           log.push(t + ' ' + JSON.stringify(e.data) + ' ' + e.inputType + (e.isComposing ? ' C' : ' -') + (e.cancelable ? ' x' : '') + (t === 'beforeinput' ? ' R' : '')), true);
         var start = (id, value, at, to) => { const old = document.getElementById(id); old.blur(); old.replaceWith(old.cloneNode()); const el = document.getElementById(id); el.value = value; el.focus(); el.setSelectionRange(at, to); };
         var told = (id) => { const el = document.getElementById(id); return log.splice(0).join(' | ') + ' => ' + JSON.stringify(el.value) + ' ' + el.selectionStart + ',' + el.selectionEnd; };"#,
    );
    w
}

#[test]
fn the_keys_of_a_field_do_what_brave_does() {
    let w = page();
    let (mut el, mut from, mut held_before, mut wrong, mut steps) = ("", "", "", Vec::new(), 0);
    for line in BRAVE.lines().filter(|l| !l.is_empty()) {
        if let Some(case) = line.strip_prefix("== ") {
            from = case;
            let (id, rest) = case.split_once(' ').unwrap();
            let (value, selection) = rest.rsplit_once(' ').unwrap();
            el = id;
            w.eval(&format!("start('{el}', {value}, {selection}); log.length = 0"));
            continue;
        }
        let (step, expected) = line.split_once(" :: ").unwrap();
        if let Some(script) = step.strip_prefix('=') {
            w.eval(script);
        } else {
            let step = match step {
                "U" => "z+meta",
                "R" => "z+meta+shift",
                step => step,
            };
            let mut parts = step.split('+');
            let key = parts.next().unwrap();
            let held: Vec<&str> = parts.collect();
            let mods: String = held.iter().map(|m| format!(r#","{m}Key":true"#)).collect();
            let event = format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"{key}"{mods}}}}}"#);
            let taken = w.call("__lily_event", &event) == "prevented";
            if !taken && held.is_empty() && key.len() == 1 {
                w.call("__lily_event", &format!(r#"{{"class":"text","init":{{"data":"{key}"}}}}"#));
            }
            // (Up and down in a field of one line are the host's, which knows where they go: the ends.)
            if !taken && matches!(step, "ArrowUp" | "ArrowDown") {
                continue;
            }
        }
        let got = w.eval(&format!("told('{el}')"));
        steps += 1;
        // Two of Blink's own ways are not taken. An undo of several Backspaces fires no beforeinput there (its undo step
        // lost the element it began in); an undo of what a script or maxlength had made void fires its events all the
        // same, for nothing.
        let quiet = expected.strip_prefix("input null history").is_some() && got.split_once(" | ").is_some_and(|(before, rest)| before.starts_with("beforeinput null history") && rest == expected);
        let (events, now) = expected.split_once("=> ").unwrap();
        let void = events.starts_with("beforeinput null history") && now == held_before && got == format!(" => {now}");
        held_before = now;
        if got != expected && !quiet && !void {
            wrong.push(format!("{from}, {step}:\n  ours  {got}\n  brave {expected}"));
        }
    }
    assert!(steps > 100 && wrong.is_empty(), "{} of {steps} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// What was done to a value a script then changed cannot be undone, and a cancelled `historyUndo` does nothing.
#[test]
fn an_undo_a_page_cancels_or_made_stale_changes_nothing() {
    let w = page();
    let key = |k: &str, more: &str| w.call("__lily_event", &format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"{k}"{more}}}}}"#));
    let type_text = |t: &str| w.call("__lily_event", &format!(r#"{{"class":"text","init":{{"data":"{t}"}}}}"#));
    w.eval("start('f', 'ab', 2, 2); var stop = (e) => e.inputType === 'historyUndo' && e.preventDefault(); f.addEventListener('beforeinput', stop)");
    type_text("c");
    assert_eq!(key("z", r#","metaKey":true"#), "prevented");
    assert_eq!(w.eval("f.value"), "abc");
    w.eval("f.removeEventListener('beforeinput', stop); f.addEventListener('beforeinput', (e) => { if (e.inputType === 'historyUndo') f.value = 'x'; })");
    key("z", r#","metaKey":true"#);
    assert_eq!(w.eval("f.value"), "x", "changed while it was asked");
    // The field gone, or no text to have: nothing breaks.
    w.eval("f.addEventListener('beforeinput', () => f.remove())");
    type_text("d");
    key("z", r#","metaKey":true"#);
    assert_eq!(w.eval("1 + 1"), "2");
}

/// Typed or pasted, a text stops at the control's maxlength (a character is never cut in two); a script's value does not.
#[test]
fn what_the_user_types_stops_at_the_maxlength() {
    let w = page();
    w.eval("start('m', '', 0, 0)");
    w.call("__lily_event", r#"{"class":"text","init":{"data":"ab\ud83d\udc38"}}"#);
    assert_eq!(w.eval("told('m')"), r#"beforeinput "ab🐸" insertText - x R | input "ab" insertText - => "ab" 2,2"#);
    w.eval("m.setSelectionRange(0, 2); document.execCommand('insertText', false, '12345')");
    // (A script's command asks nothing before; undone by a command too.)
    assert_eq!(w.eval("told('m')"), r#"input "123" insertText - => "123" 3,3"#);
    w.eval("document.execCommand('undo')");
    assert_eq!(w.eval("told('m')"), r#"input null historyUndo - => "ab" 0,2"#);
    w.eval("m.value = 'longer'; m.setSelectionRange(6, 6)");
    w.call("__lily_event", r#"{"class":"text","init":{"data":"x"}}"#);
    assert_eq!(w.eval("told('m')"), r#"beforeinput "x" insertText - x R => "longer" 6,6"#);
}

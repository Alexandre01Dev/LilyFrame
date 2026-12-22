//! What an input method composes (dom/js/0898-composition.js), against what Brave does with the same compositions:
//! tests_composition.txt is its record (events, `C` those of a composition, `x` the cancelable ones, `R` a beforeinput's
//! ranges; then the value or the content, and the selection), taken with DevTools' `Input.imeSetComposition` and
//! `Input.insertText`. selectionchange is left out of it: it comes in a task of its own. A page whose user agent is
//! WebKit's is told as WebKit tells it: tests_composition_webkit.txt, taken the same way in a WKWebView (macOS 27) through
//! its `NSTextInputClient`.

use super::*;

const BRAVE: &str = include_str!("tests_composition.txt");
const WEBKIT: &str = include_str!("tests_composition_webkit.txt");
const LIKE_CHROMIUM: &str = "Mozilla/5.0 (Test) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const LIKE_WEBKIT: &str = "Mozilla/5.0 (Test) AppleWebKit/537.36 (KHTML, like Gecko) Example/1.0 Safari/537.36";

fn page() -> World {
    page_of(LIKE_CHROMIUM)
}

fn page_of(user_agent: &str) -> World {
    let w = World::new();
    w.call("__lily_load", &format!(r##"{{"userAgent":"{user_agent}","href":"file:///site/test.html","viewport":[800,600,1],"document":{{"i":0,"t":"#document","c":[
        {{"i":1,"t":"html","c":[{{"i":2,"t":"body","c":[]}}]}}]}}}}"##));
    w.call("__lily_run", "");
    w.eval(
        r#"document.body.innerHTML = '<input id=f value="ab"><textarea id=t>ab</textarea><div id=p contenteditable><p>ab</p></div><div id=e contenteditable></div><div id=q contenteditable><p><b>ab</b>cd</p></div><input id=m maxlength=3 value="ab">';
         var log = []; const n = (x) => x && (x.nodeType === 3 ? '#' + x.data : x.localName + (x.id ? '#' + x.id : ''));
         for (const t of ['keydown','keypress','keyup','compositionstart','compositionupdate','compositionend','beforeinput','textInput','input','change'])
           document.addEventListener(t, (e) => { let r = ''; if (t === 'beforeinput') r = ' R' + e.getTargetRanges().map((r) => n(r.startContainer) + r.startOffset + '-' + n(r.endContainer) + r.endOffset).join();
             log.push(t + (e.data !== undefined ? ' ' + JSON.stringify(e.data) : '') + (e.inputType ? ' ' + e.inputType : '') + (e.isComposing !== undefined ? (e.isComposing ? ' C' : ' -') : '') + (e.key ? ' ' + e.key + ' ' + e.keyCode : '') + (e.cancelable ? ' x' : '') + r); }, true);
         var put = (id, at, to) => { const el = document.getElementById(id); el.focus(); if ('value' in el) el.setSelectionRange(at, to ?? at); else { const t = document.createTreeWalker(el, 4).nextNode(); t ? getSelection().setBaseAndExtent(t, at, t, to ?? at) : getSelection().collapse(el, 0); } log.length = 0; };
         var told = (id) => { const el = document.getElementById(id), s = getSelection(); return log.splice(0).join(' | ') + ' => ' + ('value' in el ? JSON.stringify(el.value) + ' ' + el.selectionStart + ',' + el.selectionEnd : el.innerHTML + ' ' + n(s.anchorNode) + s.anchorOffset + ',' + n(s.focusNode) + s.focusOffset); };"#,
    );
    w
}

fn compose(w: &World, kind: &str, text: &str, from: usize, count: usize) -> String {
    let data = crate::json::quote(text);
    w.call("__lily_event", &format!(r#"{{"class":"compose","type":"{kind}","init":{{"data":{data},"from":{from},"count":{count}}}}}"#))
}

fn mark(w: &World, text: &str) {
    compose(w, "mark", text, text.encode_utf16().count(), 0);
}

fn commit(w: &World, text: &str) {
    compose(w, "commit", text, 0, 0);
}

#[test]
fn a_composition_is_told_and_shown_as_brave_does() {
    as_recorded(BRAVE, LIKE_CHROMIUM, 50);
}

/// Safari's events, for the editors that wait for them there (Slate, Lexical).
#[test]
fn a_composition_is_told_as_webkit_does_to_a_page_with_its_user_agent() {
    as_recorded(WEBKIT, LIKE_WEBKIT, 40);
}

fn as_recorded(record: &str, user_agent: &str, least: usize) {
    let w = page_of(user_agent);
    let (mut el, mut wrong, mut steps) = ("", Vec::new(), 0);
    let mut commits = [].iter();
    for line in record.lines() {
        if let Some(id) = line.strip_prefix("== ") {
            el = id;
            commits = ["日本", "û", "Y", "R"].iter();
            w.eval(&format!("put('{el}', {})", if el == "e" { 0 } else { 1 }));
            continue;
        }
        let (step, expected) = line.split_once(" :: ").unwrap();
        match step {
            "mark ^" => mark(&w, "^"),
            "commit e^" => commit(&w, "ê"),
            "mark ni" => mark(&w, "に"),
            "mark nihon 0,2" => drop(compose(&w, "mark", "日本", 0, 2)),
            "mark x" => mark(&w, "x"),
            "empty" => mark(&w, ""),
            "mark over a selection" => {
                w.eval(&format!("put('{el}', 0, 2)"));
                mark(&w, "^");
            }
            "mark z" => mark(&w, "z"),
            "blur" => drop(w.eval("document.activeElement.blur()")),
            "mark y" | "mark w" => {
                w.eval(&format!("put('{el}', 1)"));
                mark(&w, &step[5..]);
            }
            "script moves the caret" => {
                w.eval(&format!("{{ const c = document.getElementById('{el}'); 'value' in c ? c.setSelectionRange(0, 0) : getSelection().collapse(c, 0); }}"));
            }
            "backspace" => {
                w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Backspace","keyCode":8}}"#);
            }
            "mark with replacement" => {
                w.eval(&format!("put('{el}', 1)"));
                compose(&w, "replace", "", 1, 1);
                mark(&w, "R");
            }
            "commit" => {
                // (An empty host's composition over a selection was not taken.)
                let text = commits.find(|t| expected.contains(&format!("compositionend \"{t}\""))).unwrap();
                commit(&w, text);
            }
            _ => panic!("{step}"),
        }
        let got = w.eval(&format!("told('{el}')"));
        steps += 1;
        if got != expected {
            wrong.push(format!("{el}, {step}:\n  ours  {got}\n  theirs {expected}"));
        }
    }
    assert!(steps > least && wrong.is_empty(), "{} of {steps} differ\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_final_text_is_held_to_a_fields_maxlength() {
    let w = page();
    w.eval("put('m', 1)");
    mark(&w, "日本");
    assert_eq!(w.eval("m.value"), "a日本b", "what is composed is not");
    commit(&w, "日本");
    assert_eq!(w.eval("m.value + ' ' + log.at(-1)"), "a日b compositionend \"日本\" x");
}

/// Over all of a text: in the same node, which an editor holds on to (Lexical selects the space it made for it on an empty
/// line, and puts back a text taken away).
#[test]
fn what_is_composed_over_a_text_is_in_its_node() {
    for agent in [LIKE_CHROMIUM, LIKE_WEBKIT] {
        let w = page_of(agent);
        w.eval("put('p', 0, 2); var t = p.firstChild.firstChild, seen = []; new MutationObserver((l) => l.forEach((m) => seen.push(m.type))).observe(p, { subtree: true, childList: true, characterData: true })");
        mark(&w, "^");
        assert_eq!(w.eval("t.isConnected + ' ' + p.innerHTML + ' ' + seen.join()"), "true <p>^</p> characterData", "{agent}");
        commit(&w, "ô");
        assert_eq!(w.eval("p.innerHTML"), "<p>ô</p>", "{agent}");
    }
}

/// An accent chosen for a letter held: it takes the letter's place, and nothing else's.
#[test]
fn an_accent_takes_the_place_of_the_letter_held() {
    let w = page();
    w.eval("put('f', 2)");
    assert_eq!(compose(&w, "replace", "ê", 1, 1), "handled");
    assert_eq!(w.eval("told('f')"), "keypress - ê 234 x | beforeinput \"ê\" insertText - x R | input \"ê\" insertText - => \"aê\" 2,2");
    w.eval("put('q', 2)");
    compose(&w, "replace", "ô", 1, 1);
    assert_eq!(w.eval("q.innerHTML"), "<p><b>aô</b>cd</p>");
    // Nothing before the caret, or more than there is.
    w.eval("put('q', 0)");
    compose(&w, "replace", "x", 1, 1);
    compose(&w, "replace", "é", 4_000_000_000, 4_000_000_000);
    assert!(w.eval("q.textContent").contains('é'));
}

/// Bold asked for at the caret, then a letter of a dead key: it waits for the accent.
#[test]
fn a_format_asked_for_is_that_of_what_is_composed() {
    for agent in [LIKE_CHROMIUM, LIKE_WEBKIT] {
        let w = page_of(agent);
        w.eval("put('p', 1); document.execCommand('bold')");
        mark(&w, "^");
        commit(&w, "ê");
        assert_eq!(w.eval("p.innerHTML + ' ' + document.queryCommandState('bold')"), "<p>a<b>ê</b>b</p> true", "{agent}");
        mark(&w, "に");
        commit(&w, "日");
        assert_eq!(w.eval("p.innerHTML"), "<p>a<b>ê日</b>b</p>", "{agent}");
    }
}

/// The key an input method had does nothing itself (keyCode 229, as browsers tell it): Enter chooses a phrase.
#[test]
fn a_key_of_the_input_method_does_nothing_itself() {
    let w = page();
    w.eval("put('p', 1)");
    mark(&w, "に");
    w.eval("log.length = 0");
    let enter = r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Enter","code":"Enter","keyCode":229}}"#;
    assert_eq!(w.call("__lily_event", enter), "prevented");
    assert_eq!(w.eval("told('p')"), "keydown C Enter 229 x => <p>aにb</p> #aにb2,#aにb2");
    commit(&w, "日");
    assert_eq!(w.eval("p.innerHTML"), "<p>a日b</p>");
    // One undo for all of it.
    let undo = if cfg!(target_os = "macos") { "metaKey" } else { "ctrlKey" };
    w.call("__lily_event", &format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"z","{undo}":true}}}}"#));
    assert_eq!(w.eval("p.innerHTML"), "<p>ab</p>");
}

/// What a hostile page does of it: nodes gone, the focus moved, the text rewritten, in each of its events.
#[test]
fn a_page_may_take_the_text_away_while_it_is_composed() {
    let acts = ["e.remove()", "e.innerHTML = ''", "e.textContent = 'other'", "f.focus()", "document.body.textContent = ''", "getSelection().removeAllRanges()", "e.contentEditable = 'false'", "e.firstChild && e.firstChild.splitText && e.firstChild.splitText(0)"];
    let events = ["compositionstart", "compositionupdate", "beforeinput", "textInput", "input", "compositionend"];
    let each = acts.len() * events.len();
    for k in 0..2 * each {
        let (agent, act, on) = ([LIKE_CHROMIUM, LIKE_WEBKIT][k / each], acts[k % acts.len()], events[k % each / acts.len()]);
        let w = page_of(agent);
        w.eval(&format!("put('e', 0); document.addEventListener('{on}', () => {{ try {{ {act}; }} catch {{}} }});"));
        for _ in 0..2 {
            mark(&w, "^");
            compose(&w, "mark", "日本", 9, 9);
            commit(&w, "ê");
            mark(&w, "x");
            mark(&w, "");
            compose(&w, "replace", "y", 1, 1);
        }
        assert_eq!(w.eval("1 + 1"), "2", "{act} on {on}");
    }
}

/// Slate's and Lexical's way with WebKit's events: they refuse the final text's own input and write it themselves; what
/// was composed is out of the page by then, so it is there once.
#[test]
fn a_page_like_webkits_writes_the_final_text_itself() {
    let w = page_of(LIKE_WEBKIT);
    w.eval("addEventListener('beforeinput', (ev) => { if (ev.inputType !== 'insertFromComposition') return; ev.preventDefault(); if (ev.target === f) f.setRangeText(ev.data, f.selectionStart, f.selectionEnd, 'end'); else { const r = getSelection().getRangeAt(0); r.insertNode(new Text(ev.data)); r.collapse(); p.normalize(); } })");
    for (el, whole) in [("p", "p.innerHTML"), ("f", "f.value")] {
        w.eval(&format!("put('{el}', 1)"));
        mark(&w, "^");
        commit(&w, "ê");
        assert_eq!(w.eval(whole).replace("<p>", "").replace("</p>", ""), "aêb", "{el}");
        assert_eq!(w.eval("log.filter((l) => /^input/.test(l)).join() + log.at(-1)"), "input \"^\" insertCompositionText C,input null deleteCompositionText Ccompositionend \"ê\" x", "{el}");
    }
}

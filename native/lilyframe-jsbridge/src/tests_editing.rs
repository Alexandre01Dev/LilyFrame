//! The selection and the editing of `contenteditable` elements (dom/js/0897-editing.js). No host lays the page out here:
//! an element's display is its tag's, and what asks where the caret is on screen (lines) is tested in lilyframe-host.

use super::*;

/// A page with an editing host (#e, id 3), a text after it (#after) and a field (#f). `set('ab|c')` gives the host that
/// content and the caret where `|` is (a selection between `[` and `]`), `got()` says both back; `log` has its events.
fn page() -> World {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
            {"i":3,"t":"div","a":{"id":"e","contenteditable":"true"}},{"i":4,"t":"p","a":{"id":"after"},"c":[{"i":5,"x":"after it"}]},{"i":6,"t":"input","a":{"id":"f"}}
        ]}]}
    ]}}"##);
    w.call("__lily_run", "");
    w.eval(
        r#"const e = document.getElementById('e'), after = document.getElementById('after'), f = document.getElementById('f'), sel = getSelection();
         let log = [];
         const texts = () => { const out = [], i = document.createTreeWalker(e, 4); while (i.nextNode()) out.push(i.currentNode); return out; };
         const mark = (m) => { for (const t of texts()) { const k = t.data.indexOf(m); if (k >= 0) {
           t.deleteData(k, 1);
           if (t.data) return [t, k];
           const p = t.parentNode, at = [...p.childNodes].indexOf(t); t.remove(); return [p, at]; } } return null; };
         const set = (html) => { e.innerHTML = html; const c = mark('|'); if (c) { sel.collapse(...c); return got(); }
           let a = mark('['), b = mark(']'); if (a[0].nodeType === 1) { set(html.replace('[', '').replace(']', '')); } sel.setBaseAndExtent(...a, ...b); return got(); };
         const put = (t, o, m) => { if (t.nodeType === 3) { t.insertData(o, m); return () => t.deleteData(o, 1); } const x = document.createTextNode(m); t.insertBefore(x, t.childNodes[o] || null); return () => x.remove(); };
         const got = () => { if (!sel.rangeCount) return e.innerHTML + ' (none)'; const c = e.cloneNode(true); const path = (n) => { const p = []; while (n !== e) { if (!n) return null; p.unshift([...n.parentNode.childNodes].indexOf(n)); n = n.parentNode; } return p; };
           const r = sel.getRangeAt(0), at = (n, o, m) => { const p = path(n); if (!p) return; let t = c; for (const k of p) t = t.childNodes[k]; put(t, o, m); };
           if (r.collapsed) at(r.startContainer, r.startOffset, '|'); else { at(r.endContainer, r.endOffset, ']'); at(r.startContainer, r.startOffset, '['); }
           return c.innerHTML.replaceAll('&nbsp;', '_').replaceAll('\uFEFF', '~'); };
         const spot = (n) => n && (n.id || (n.nodeType === 3 ? JSON.stringify(n.data) : n.localName));
         for (const t of ['keydown', 'keypress', 'beforeinput', 'textInput', 'input', 'focus', 'blur', 'selectstart', 'copy', 'cut', 'paste']) e.addEventListener(t, (v) => log.push(t + (v.inputType ? ':' + v.inputType + (v.data === null ? '' : '=' + v.data) : t === 'textInput' ? '=' + v.data : '')));
         document.addEventListener('selectionchange', () => log.push('selectionchange'));
         const take = () => log.splice(0).join(' ');
         const why = (g) => { try { g(); return 'nothing'; } catch (x) { return x.name; } };"#,
    );
    w
}

fn key(w: &World, key: &str, more: &str) -> String {
    w.call("__lily_event", &format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"{key}"{more}}}}}"#))
}

fn text(w: &World, t: &str) -> String {
    w.call("__lily_event", &format!(r#"{{"class":"text","init":{{"data":"{t}"}}}}"#))
}

/// White space typed and deleted beside other white space, in every place of a run of it, against Brave's record
/// (tests_spaces.txt: the content, the command, the content then; `_` a no-break space). One line of it is left out, where
/// Blink keeps a space that ends its element as it drops the same one before an element.
#[test]
fn white_space_is_kept_shown_as_brave_does() {
    let w = page();
    let (mut wrong, mut n) = (Vec::new(), 0);
    for line in include_str!("tests_spaces.txt").lines().filter(|l| !l.is_empty()) {
        let mut parts = line.split('\t');
        let (from, command, to) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
        let (command, value) = command.split_once('=').unwrap_or((command, ""));
        let q = crate::json::quote;
        let got = w.eval(&format!("e.focus(); set({}.replaceAll('_', '\\u00a0')); document.execCommand('{command}', false, {}); got()", q(from), q(value)));
        n += 1;
        if got != to {
            wrong.push(format!("{from:?} {command} {value:?}\n   ours  {got:?}\n   Brave {to:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {n} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// `set`, for places beside elements too.
const SET_AT: &str = r#"const setAt = (html) => { e.innerHTML = html.replace(/[[\]|]/g, '<!--$&-->'); const found = {}; const all = [], walk = document.createTreeWalker(e, 128); while (walk.nextNode()) all.push(walk.currentNode);
   for (const c of all) { const p = c.previousSibling, n = c.nextSibling, up = c.parentNode, text = (x) => x && x.nodeType === 3; let at;
     if (text(p) && text(n)) { at = [p, p.length]; p.appendData(n.data); n.remove(); } else at = text(p) ? [p, p.length] : text(n) ? [n, 0] : [up, [...up.childNodes].indexOf(c)];
     found[c.data] = at; c.remove(); }
   for (const p of e.querySelectorAll('p')) if (e.style.whiteSpace) p.style.whiteSpace = e.style.whiteSpace; // (nothing inherits here)
   if (found['|']) sel.collapse(...found['|']); else sel.setBaseAndExtent(...found['['], ...found[']']); };"#;

/// The block a deletion begins in stays, its ends beside blocks being in them, and an empty line is held open: as in Brave
/// (tests_blocks.txt, the same way; after `== pre-wrap`, in preserved white space). Left out of its record: what shows the
/// same lines or white space by other nodes (Enter before a `<br>`), the lone empty block Blink takes out of its host, its
/// joining of one line, not all, of a paragraph with line feeds, and the `<p></p>` it leaves before a rule deleted.
#[test]
fn a_deletion_leaves_the_block_it_began_in() {
    let w = page();
    w.eval(SET_AT);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for line in include_str!("tests_blocks.txt").lines().filter(|l| !l.is_empty()) {
        if let Some(style) = line.strip_prefix("== ") {
            w.eval(&format!("e.style.whiteSpace = '{style}'"));
            continue;
        }
        let mut parts = line.split('\t');
        let (from, command, to) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
        // (Its line feeds are written \n.)
        let (command, value) = command.split_once('=').unwrap_or((command, ""));
        let q = crate::json::quote;
        let got = w.eval(&format!("e.focus(); setAt({}.replaceAll('_', '\\u00a0')); document.execCommand('{command}', false, {}); got()", q(&from.replace("\\n", "\n")), q(value))).replace('\n', "\\n").replace(" style=\"white-space: pre-wrap;\"", "");
        n += 1;
        if got != to {
            wrong.push(format!("{from:?} {command} {value:?}\n   ours  {got:?}\n   Brave {to:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {n} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// Bold, italic and underlined, given, taken back, one over the other, and for the next text typed: as in Brave
/// (tests_formatting.txt: the content, the commands and what is typed then, the content, `queryCommandState` after each;
/// the empty `style` it leaves is left out of it, and what only a page's style says: a heading's text, a link's line).
#[test]
fn text_is_given_a_format_and_loses_it_as_in_brave() {
    let w = page();
    w.eval(SET_AT);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for line in include_str!("tests_formatting.txt").lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        // (Recorded on macOS, where a selection has the style its start has; elsewhere, the one all of it has.)
        if cfg!(not(target_os = "macos")) && ["<p>a[<b>b</b>c]</p>", "<p><b>[a</b>b]</p>", "<p><b>a[b</b>c]</p>"].contains(&parts[0]) && parts[1] == "bold" {
            continue;
        }
        let (commands, typed) = parts[1].split_once('=').unwrap_or((parts[1], ""));
        let q = crate::json::quote;
        let got = w.eval(&format!(
            "e.focus(); setAt({}); var st = []; for (const v of {}.split('+')) {{ document.execCommand(v); st.push(document.queryCommandState(v)); }} if ({typed}) document.execCommand('insertText', false, {typed}); got() + '\\t' + st.join()",
            q(parts[0]), q(commands), typed = q(typed)
        ));
        n += 1;
        // (The state asked after an undo names the undo, which has none.)
        if got != format!("{}\t{}", parts[2], parts[3]) {
            wrong.push(format!("{} {}\n   ours  {got}\n   Brave {}\t{}", parts[0], parts[1], parts[2], parts[3]));
        }
    }
    assert!(wrong.is_empty(), "{} of {n} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// Custom elements in what is edited, whose callbacks move it about while a command does: the tree stays one.
#[test]
fn a_custom_element_may_move_what_a_command_moves() {
    let w = page();
    w.eval(SET_AT);
    w.eval("var act = null, left = 0; const calls = (n) => { if (act && left-- > 0) act(n); }; customElements.define('x-a', class extends HTMLElement { connectedCallback() { calls(this); } disconnectedCallback() { calls(this); } })");
    for act in ["n.remove()", "e.innerHTML = ''", "e.firstChild && e.firstChild.remove()", "e.prepend(n)", "n.parentNode && n.parentNode.append(n)", "n.append(...e.childNodes)", "n.parentNode && n.parentNode.parentNode.append(n.parentNode)", "n.style.fontWeight = 'bold'", "n.nextSibling && n.nextSibling.remove()", "sel.removeAllRanges()"] {
        for command in ["bold", "italic", "underline", "delete", "insertParagraph", "insertText"] {
            w.eval(&format!("act = null; setAt('<p>a[b<x-a>c</x-a><b>d<x-a>e</x-a>f</b></p><p>g<b><x-a>h</x-a></b>]i<b>j</b></p>'); left = 40; act = (n) => {{ try {{ {act}; }} catch {{}} }}; document.execCommand('{command}', false, 'x'); document.execCommand('undo'); document.execCommand('redo')"));
            // (Every node once, each the child of what it is in.)
            assert_eq!(w.eval("(() => { const seen = new Set(), walk = (n, up) => { if (seen.has(n) || n.parentNode !== up) return 'wrong'; seen.add(n); let last = null; for (const c of n.childNodes) { if (c.previousSibling !== last) return 'order'; last = c; const r = walk(c, n); if (r) return r; } return ''; }; return walk(document.documentElement, document); })()"), "", "{act} {command}");
        }
    }
}

/// A link being edited is text: no focus of its own (its editor would lose it), and not followed; one in a part that is
/// not edited is a link.
#[test]
fn a_link_being_edited_is_text() {
    let w = page();
    w.eval("e.innerHTML = '<p>a <a id=in href=#in>b</a> <span contenteditable=false><a id=off href=#off>c</a></span></p>'; e.focus()");
    w.eval("document.getElementById('in').focus(); document.getElementById('in').click()");
    assert_eq!(w.eval("document.activeElement.id + location.hash"), "e");
    w.eval("document.getElementById('off').focus(); document.getElementById('off').click()");
    assert_eq!(w.eval("document.activeElement.id + location.hash"), "off#off");
}

/// The user's keys for it: asked of the page, told, undone at once; nothing in a host of plain text, nor once refused,
/// nor of what a handler took away.
#[test]
fn the_keys_for_bold_ask_the_page_first() {
    let w = page();
    w.eval(SET_AT);
    w.eval("var ev = []; for (const t of ['beforeinput', 'input']) e.addEventListener(t, (x) => ev.push(t + ' ' + x.inputType + ' ' + x.cancelable + ' ' + (x.getTargetRanges ? x.getTargetRanges().map((r) => r.startOffset + '-' + r.endOffset).join() : '')))");
    let command = if cfg!(target_os = "macos") { r#","metaKey":true"# } else { r#","ctrlKey":true"# };
    let set = |to: &str| w.eval(&format!("e.focus(); setAt({}); ev.length = 0", crate::json::quote(to)));
    set("<p>a[b]c</p>");
    assert_eq!(key(&w, "b", command), "prevented");
    assert_eq!(w.eval("got() + ' ' + ev.join('|')"), "<p>a<b>[b]</b>c</p> beforeinput formatBold true 1-2|input formatBold false ");
    key(&w, "z", command);
    assert_eq!(w.eval("got()"), "<p>a[b]c</p>");
    // At a caret nothing changes yet, and moving it away gives it up.
    set("<p>a|b</p>");
    key(&w, "i", command);
    assert_eq!(w.eval("got() + ' ' + ev.join('|') + ' ' + document.queryCommandState('italic')"), "<p>a|b</p> beforeinput formatItalic true 1-1 true");
    w.eval("sel.collapse(e.firstChild.firstChild, 2); sel.collapse(e.firstChild.firstChild, 1)");
    set("<p>|ab</p>");
    assert_eq!(w.eval("document.queryCommandState('italic')"), "false");
    w.eval("e.contentEditable = 'plaintext-only'");
    set("<p>a[b]c</p>");
    key(&w, "b", command);
    assert_eq!(w.eval("got() + ' ' + ev.length + document.queryCommandEnabled('bold')"), "<p>a[b]c</p> 0false");
    w.eval("e.contentEditable = 'true'; e.addEventListener('beforeinput', (x) => { if (act) act(x); }); var act = (x) => x.preventDefault()");
    set("<p>a[b]c</p>");
    key(&w, "b", command);
    assert_eq!(w.eval("got()"), "<p>a[b]c</p>");
    for act in ["e.innerHTML = ''", "e.textContent = 'x'", "e.remove()", "e.firstChild.firstChild.data = ''", "sel.removeAllRanges()"] {
        w.eval(&format!("act = () => {{ {act}; }}; document.body.append(e)"));
        set("<p>a[b<i>c</i></p><p>d]e</p>");
        key(&w, "b", command);
        assert_eq!(w.eval("1 + 1"), "2", "{act}");
    }
}

fn pump(w: &World) {
    for t in 1..4 {
        w.call("__lily_pump", &(t * 10).to_string());
    }
}

/// `set(from)`, a key, what is there then.
fn after(w: &World, from: &str, name: &str, more: &str) -> String {
    w.eval(&format!("set({})", crate::json::quote(from)));
    assert_eq!(key(w, name, more), "prevented", "{from}: {name}");
    w.eval("got()")
}

const WORD: &str = if cfg!(target_os = "macos") { r#","altKey":true"# } else { r#","ctrlKey":true"# };
const COMMAND: &str = if cfg!(target_os = "macos") { r#","metaKey":true"# } else { r#","ctrlKey":true"# };
const SHIFT: &str = r#","shiftKey":true"#;

#[test]
fn a_selection_has_an_anchor_a_focus_and_a_direction() {
    let w = page();
    w.eval("e.innerHTML = 'one<b>two</b>three'; const [a, b, c] = texts();");
    assert_eq!(w.eval("[sel.rangeCount, sel.type, sel.anchorNode, sel.isCollapsed, sel.direction, why(() => sel.getRangeAt(0)), why(() => sel.collapseToStart()), why(() => sel.extend(a, 0)), String(sel)].join()"),
        "0,None,,true,none,IndexSizeError,InvalidStateError,InvalidStateError,");
    // Backward: its anchor is its range's end.
    assert_eq!(w.eval("sel.setBaseAndExtent(c, 2, a, 1); [sel.type, sel.anchorNode === c, sel.anchorOffset, sel.focusNode === a, sel.focusOffset, sel.direction, sel.getRangeAt(0).startContainer === a, String(sel)].join()"),
        "Range,true,2,true,1,backward,true,netwoth");
    assert_eq!(w.eval("sel.extend(c, 4); [sel.direction, sel.anchorOffset, sel.focusOffset, String(sel)].join()"), "forward,2,4,re");
    assert_eq!(w.eval("sel.collapseToEnd(); [sel.type, sel.anchorNode === c, sel.anchorOffset, sel.direction].join()"), "Caret,true,4,none");
    // The range is the selection's own, a live one.
    assert_eq!(w.eval("sel.setBaseAndExtent(a, 1, a, 3); const r = sel.getRangeAt(0); a.insertData(0, 'x'); [r === sel.getRangeAt(0), sel.anchorOffset, sel.focusOffset].join()"), "true,2,4");
    assert_eq!(w.eval("r.setEnd(b, 1); [sel.focusNode === b, sel.focusOffset].join()"), "true,1");
    // One range only; of this document only.
    assert_eq!(w.eval("const r2 = new Range(); r2.selectNodeContents(c); sel.addRange(r2); [sel.rangeCount, sel.getRangeAt(0) === r].join()"), "1,true");
    assert_eq!(w.eval("sel.removeAllRanges(); sel.addRange(r2); [sel.getRangeAt(0) === r2, why(() => sel.removeRange(r)), sel.removeRange(r2), sel.rangeCount].join()"), "true,NotFoundError,,0");
    assert_eq!(w.eval("sel.collapse(document.createElement('p'), 0); [sel.rangeCount, why(() => sel.collapse(a, 99)), why(() => sel.collapse(null)), why(() => sel.collapse({}))].join()"), "0,IndexSizeError,nothing,TypeError");
    assert_eq!(w.eval("sel.selectAllChildren(e); [sel.anchorNode === e, sel.anchorOffset, sel.focusOffset, sel.containsNode(b), sel.containsNode(after), sel.toString()].join()"), "true,0,3,true,false,xonetwothree");
    assert_eq!(w.eval("sel.setBaseAndExtent(b, 1, c, 1); [sel.containsNode(b), sel.containsNode(b, true), sel.containsNode(b.parentNode, true)].join()"), "false,true,true");
    // What it holds taken out of the page: nothing is selected.
    assert_eq!(w.eval("sel.collapse(b, 1); b.parentNode.remove(); [spot(sel.anchorNode), sel.anchorOffset].join()"), "e,1");
}

#[test]
fn a_selection_that_changed_is_told_once_in_a_task() {
    let w = page();
    w.eval("e.innerHTML = 'one'; const t = e.firstChild; pump = 0;");
    pump(&w);
    w.eval("take()");
    assert_eq!(w.eval("sel.collapse(t, 1); sel.collapse(t, 2); sel.extend(t, 3); take()"), "focus");
    pump(&w);
    assert_eq!(w.eval("take()"), "selectionchange");
    assert_eq!(w.eval("sel.setBaseAndExtent(t, 2, t, 3); 1"), "1");
    pump(&w);
    assert_eq!(w.eval("take()"), "", "the same");
    w.eval("setTimeout(() => t.insertData(0, 'ab'), 0)");
    pump(&w);
    assert_eq!(w.eval("take()"), "selectionchange", "moved by a change of the tree");
}

#[test]
fn an_editing_host_a_script_selects_in_or_focuses_has_the_caret() {
    let w = page();
    w.eval("e.innerHTML = '<p>one</p>'; take()");
    assert_eq!(w.eval("sel.collapse(e.firstChild.firstChild, 2); [spot(document.activeElement), got()].join()"), "e,<p>on|e</p>");
    assert_eq!(w.eval("e.blur(); [spot(document.activeElement), sel.anchorOffset].join()"), "body,2");
    assert_eq!(w.eval("e.focus(); got()"), "<p>on|e</p>", "it keeps the caret it had");
    assert_eq!(w.eval("sel.removeAllRanges(); e.blur(); e.focus(); got()"), "<p>|one</p>");
    assert_eq!(w.eval("e.innerHTML = '<p><br></p>'; e.blur(); sel.removeAllRanges(); e.focus(); got()"), "<p>|<br></p>");
    // A field that takes the focus takes the caret: what is typed is its.
    assert_eq!(w.eval("f.focus(); [sel.isCollapsed, spot(sel.anchorNode)].join()"), "true,body");
    assert_eq!(text(&w, "x"), "handled");
    assert_eq!(w.eval("[f.value, e.innerHTML].join()"), "x,<p><br></p>");
}

#[test]
fn text_typed_goes_where_the_caret_is_asked_first_and_told_after() {
    let w = page();
    w.eval("set('ab|c'); take()");
    pump(&w);
    w.eval("take()");
    assert_eq!(key(&w, "X", ""), "", "the character comes after");
    assert_eq!(text(&w, "X"), "handled");
    assert_eq!(w.eval("[got(), take()].join(' / ')"), "abX|c / keydown keypress beforeinput:insertText=X textInput=X input:insertText=X");
    // The ranges it is to change; cancelled, it changes nothing.
    w.eval("let asked = ''; e.onbeforeinput = (v) => { const [r] = v.getTargetRanges(); asked = [r instanceof StaticRange, r.startOffset, r.endOffset, v.cancelable].join(); v.preventDefault(); }; set('a[b]c')");
    assert_eq!(text(&w, "Y"), "handled");
    assert_eq!(w.eval("[got(), asked].join()"), "a[b]c,true,1,2,true");
    w.eval("e.onbeforeinput = null; e.addEventListener('textInput', (v) => v.preventDefault(), { once: true })");
    text(&w, "Y");
    assert_eq!(w.eval("got()"), "a[b]c", "the legacy textInput can cancel it too");
    text(&w, "Y");
    assert_eq!(w.eval("got()"), "aY|c");
    // Into a block held open by its <br>, an empty host, after an U+FEFF, a composed letter.
    for (from, to) in [("<p>|<br></p>", "<p>é|</p>"), ("|", "é|"), ("<span>\u{FEFF}|</span>", "<span>~é|</span>"), ("<b>a</b>|", "<b>aé|</b>")] {
        w.eval(&format!("set({})", crate::json::quote(from)));
        text(&w, "é");
        assert_eq!(w.eval("got()"), to, "{from}");
    }
    // Observers see it.
    w.eval("set('ab|'); let seen = []; new MutationObserver((l) => seen.push(...l.map((r) => r.type + ' ' + r.oldValue))).observe(e, { characterData: true, characterDataOldValue: true, childList: true, subtree: true })");
    text(&w, "c");
    assert_eq!(w.eval("seen.join()"), "characterData ab");
}

#[test]
fn spaces_typed_stay_shown_where_white_space_collapses() {
    let w = page();
    w.eval("set('ab|')");
    text(&w, " ");
    assert_eq!(w.eval("got()"), "ab_|");
    text(&w, " ");
    assert_eq!(w.eval("got()"), "ab__|");
    text(&w, "c");
    assert_eq!(w.eval("got()"), "ab_ c|");
    w.eval("set('ab|')");
    text(&w, " ");
    text(&w, "c");
    assert_eq!(w.eval("got()"), "ab c|");
    w.eval("e.style.whiteSpace = 'pre-wrap'; set('ab|')");
    text(&w, " ");
    text(&w, " ");
    assert_eq!(w.eval("got()"), "ab  |");
}

#[test]
fn characters_and_words_are_deleted_and_blocks_joined() {
    let w = page();
    for (from, name, more, to) in [
        ("abc|", "Backspace", "", "ab|"),
        ("a|bc", "Delete", "", "a|c"),
        ("a[bc]d", "Backspace", "", "a|d"),
        ("a👩‍👧|b", "Backspace", "", "a|b"),
        // (An accent alone, as Chromium.)
        ("ae\u{301}|b", "Backspace", "", "ae|b"),
        ("a🇫🇷|b", "Backspace", "", "a|b"),
        ("a❤️|b", "Backspace", "", "a|b"),
        ("a👍🏽|b", "Backspace", "", "a|b"),
        ("ae\u{301}|b", "ArrowLeft", "", "a|e\u{301}b"),
        ("a|", "Backspace", "", "|<br>"),
        ("|a", "Backspace", "", "|a"),
        ("one two|", "Backspace", WORD, "one_|"),
        ("one |two three", "Delete", WORD, if cfg!(target_os = "macos") { "one_| three" } else { "one |three" }),
        ("one [two] three", "Backspace", "", "one_| three"),
        ("a x| b", "Backspace", "", "a_| b"),
        ("[a] b", "Backspace", "", "|_b"),
        ("a [b]", "Backspace", "", "a_|"),
        ("a |b", "Backspace", "", "a|b"),
        ("<p>one</p><p>|two</p>", "Backspace", "", "<p>one|two</p>"),
        ("<p>one|</p><p>two</p>", "Delete", "", "<p>one|two</p>"),
        ("<p>one</p><p>|<br></p>", "Backspace", "", "<p>one|</p>"),
        ("<p><br></p><p>|two</p>", "Backspace", "", "<p>|two</p>"),
        ("<p>one</p><p>|<br>two</p>", "Backspace", "", "<p>one|</p><p>two</p>"),
        ("<p><br></p><p>|<br></p>", "Backspace", "", "<p>|<br></p>"),
        ("<p>o[ne</p><p>x</p><p>tw]o</p>", "Backspace", "", "<p>o|o</p>"),
        ("one<div>|two</div>", "Backspace", "", "one|two"),
        ("one<br>|two", "Backspace", "", "one|two"),
        ("<p>a<b>b|</b></p>", "Backspace", "", "<p>a|</p>"),
        ("<p>x|</p><p>y</p>", "Backspace", "", "<p>|<br></p><p>y</p>"),
        ("a<span contenteditable=\"false\">@x</span>|b", "Backspace", "", "a|b"),
        ("a|<img>b", "Delete", "", "a|b"),
    ] {
        assert_eq!(after(&w, from, name, more), to, "{from} {name}");
    }
    // What it asks: the ranges, before anything went.
    w.eval("let asked = ''; e.onbeforeinput = (v) => { const [r] = v.getTargetRanges(); asked = [v.inputType, spot(r.startContainer), r.startOffset, spot(r.endContainer), r.endOffset].join(); v.preventDefault(); }");
    assert_eq!(after(&w, "<p>one</p><p>|two</p>", "Backspace", ""), "<p>one</p><p>|two</p>");
    assert_eq!(w.eval("asked"), "deleteContentBackward,\"one\",3,\"two\",0");
    after(&w, "one two|", "Backspace", WORD);
    assert_eq!(w.eval("asked"), "deleteWordBackward,\"one two\",4,\"one two\",7");
    // Asked too with nothing to delete, as Chromium does.
    after(&w, "|", "Backspace", "");
    assert_eq!(w.eval("asked"), "deleteContentBackward,e,0,e,0");
    if cfg!(target_os = "macos") {
        after(&w, "one two|", "Backspace", COMMAND);
        assert_eq!(w.eval("asked"), "deleteSoftLineBackward,\"one two\",0,\"one two\",7");
    }
}

#[test]
fn enter_makes_a_paragraph_and_shift_enter_a_line() {
    let w = page();
    for (from, more, to) in [
        ("<p>one|two</p>", "", "<p>one</p><p>|two</p>"),
        ("<p class=\"c\" id=\"i\">one|</p>", "", "<p class=\"c\" id=\"i\">one</p><p class=\"c\" id=\"i\">|<br></p>"),
        ("<p id=\"i\">on|e</p>", "", "<p id=\"i\">on</p><p id=\"i\">|e</p>"),
        ("<p>a<b id=\"i\">b|c</b>d</p>", "", "<p>a<b id=\"i\">b</b></p><p><b>|c</b>d</p>"),
        ("<p>|one</p>", "", "<p><br></p><p>|one</p>"),
        ("<p>a<b>b|c</b>d</p>", "", "<p>a<b>b</b></p><p><b>|c</b>d</p>"),
        ("<h1>one|</h1>", "", "<h1>one</h1><div>|<br></div>"),
        ("one|", "", "one<div>|<br></div>"),
        ("one|two", "", "one<div>|two</div>"),
        ("<ul><li>a</li><li>|<br></li></ul>", "", "<ul><li>a</li></ul><div>|<br></div>"),
        ("<p>o[n]e</p>", "", "<p>o</p><p>|e</p>"),
        ("<p>one|</p>", SHIFT, "<p>one<br>|<br></p>"),
        ("<p>on|e</p>", SHIFT, "<p>on<br>|e</p>"),
    ] {
        assert_eq!(after(&w, from, "Enter", more), to, "{from}");
    }
    w.eval("e.style.whiteSpace = 'pre-wrap'");
    assert_eq!(after(&w, "one|", "Enter", SHIFT), "one\n|\n");
    w.eval("e.contentEditable = 'plaintext-only'; take()");
    assert_eq!(after(&w, "on|e", "Enter", ""), "on\n|e");
    assert_eq!(w.eval("take().replaceAll('\\n', '\\\\n').replace(/^.*keydown/, 'keydown')"), "keydown keypress beforeinput:insertLineBreak textInput=\\n input:insertLineBreak");
}

/// Texts, how Chrome 152 on macOS cuts them into words (`~`: not a word) and where its caret stops, a word at a time from
/// the start and from the end. (Not there: what a dictionary cuts, and Hebrew's quotes, which QuickJS's own cuts do not know.)
#[test]
fn words_are_cut_and_the_caret_stops_as_in_chrome() {
    let w = page();
    w.eval(&format!("globalThis.words = {}; e.style.whiteSpace = 'pre-wrap';", include_str!("tests/word_stops.json")));
    assert_eq!(
        w.eval("const cuts = new Intl.Segmenter('en', { granularity: 'word' }); words.map(([text, cut]) => [cut.join('|'), [...cuts.segment(text)].map((s) => s.segment + (s.isWordLike ? '' : '~')).join('|')]).filter(([a, b]) => a !== b).join(' ; ')"),
        ""
    );
    if !cfg!(target_os = "macos") {
        return;
    }
    // (A line's end within a text, and an underscore before a sign: a stop of one more or one less than there.)
    assert_eq!(
        w.eval(
            "const stops = (text, way) => { e.textContent = text; const at = e.firstChild, out = []; sel.collapse(at, way === 'forward' ? 0 : text.length);
               for (let was = -1; (was = sel.focusOffset, sel.modify('move', way, 'word'), sel.focusNode === at && sel.focusOffset !== was);) out.push(sel.focusOffset);
               return out.join(); };
             JSON.stringify(words.filter(([text, , forward, back]) => stops(text, 'forward') !== forward.join() || stops(text, 'backward') !== back.join()).map(([text]) => text))"
        ),
        r#"["a \n b","a_.b"]"#
    );
}

#[test]
fn the_arrows_move_the_caret_and_shift_selects() {
    let w = page();
    for (from, name, more, to) in [
        ("a|bc", "ArrowRight", "", "ab|c"),
        ("ab|c", "ArrowLeft", "", "a|bc"),
        ("a|b<i>c</i>", "ArrowRight", "", "ab|<i>c</i>"),
        ("ab|<i>c</i>", "ArrowRight", "", "ab<i>c|</i>"),
        ("<p>one|</p><p>two</p>", "ArrowRight", "", "<p>one</p><p>|two</p>"),
        ("<p>one</p><p>|two</p>", "ArrowLeft", "", "<p>one|</p><p>two</p>"),
        ("<p>one|</p><p><br></p>", "ArrowRight", "", "<p>one</p><p>|<br></p>"),
        ("a[bc]d", "ArrowRight", "", "abc|d"),
        ("a[bc]d", "ArrowLeft", "", "a|bcd"),
        ("one| two", "ArrowRight", WORD, if cfg!(target_os = "macos") { "one two|" } else { "one |two" }),
        ("one two|", "ArrowLeft", WORD, "one |two"),
        // (Signs: a word of their own, as Edge on Windows and Chrome on macOS go.)
        ("|one, two", "ArrowRight", WORD, "one|, two"),
        ("one|, two", "ArrowRight", WORD, if cfg!(target_os = "macos") { "one,| two" } else { "one, |two" }),
        ("one, |two", "ArrowLeft", WORD, "one|, two"),
        ("|a.b", "ArrowRight", WORD, "a|.b"),
        ("a|<span contenteditable=\"false\">@x</span>b", "ArrowRight", "", "a<span contenteditable=\"false\">@x</span>|b"),
        ("a|bc", "ArrowRight", SHIFT, "a[b]c"),
        ("  a|  \n b", "ArrowRight", "", "  a | \n b"),
        ("ab|cd", "Home", "", "|abcd"),
        ("ab|cd", "End", "", "abcd|"),
        ("<span>\u{FEFF}</span>|<img>", "ArrowRight", "", "<span>~</span><img>|"),
    ] {
        assert_eq!(after(&w, from, name, more), to, "{from} {name}");
    }
    assert_eq!(after(&w, "<p>one</p><p>tw|o</p>", "a", COMMAND), "[<p>one</p><p>two</p>]");
    // (macOS: from a selection to its paragraph's start from its start, to the end from its end.)
    if cfg!(target_os = "macos") {
        let control = r#","ctrlKey":true"#;
        assert_eq!(after(&w, "<p>on[e</p><p>t]wo</p>", "a", control), "<p>|one</p><p>two</p>");
        assert_eq!(after(&w, "<p>on[e</p><p>t]wo</p>", "e", control), "<p>one</p><p>two|</p>");
    }
    assert_eq!(w.eval("sel.collapse(texts()[0], 1); sel.modify('extend', 'forward', 'character'); sel.modify('extend', 'forward', 'character'); [got(), sel.direction].join()"), "<p>o[ne]</p><p>two</p>,forward");
    assert_eq!(w.eval("sel.collapse(texts()[0], 2); sel.modify('extend', 'backward', 'word'); [got(), sel.direction].join()"), "<p>[on]e</p><p>two</p>,backward");
    assert_eq!(w.eval("sel.modify('move', 'forward', 'nonsense'); sel.modify('move', 'left', 'character'); got()"), "<p>|one</p><p>two</p>");
}

#[test]
fn the_clipboard_and_undo_in_an_editing_host() {
    let w = page();
    w.eval("set('a[bc]d'); take()");
    // (The bridge's tests answer `clipboard.read` with nothing: what a paste inserts is the host's test.)
    assert_eq!(key(&w, "x", COMMAND), "prevented");
    assert_eq!(w.eval("[got(), take()].join(' / ')"), "a|d / keydown cut beforeinput:deleteByCut input:deleteByCut");
    assert_eq!(key(&w, "z", COMMAND), "prevented");
    assert_eq!(w.eval("got()"), "a[bc]d");
    assert_eq!(key(&w, "z", &format!("{COMMAND}{SHIFT}")), "prevented");
    assert_eq!(w.eval("[got(), take()].join(' / ')"), "a|d / keydown beforeinput:historyUndo input:historyUndo keydown beforeinput:historyRedo input:historyRedo");
    // Letters typed in a row are undone together, a paragraph's cut too; what a script changed since is left alone.
    w.eval("set('<p>x|y</p>')");
    for t in ["a", "b", "c"] {
        text(&w, t);
    }
    key(&w, "Enter", "");
    assert_eq!(w.eval("got()"), "<p>xabc</p><p>|y</p>");
    key(&w, "z", COMMAND);
    assert_eq!(w.eval("got()"), "<p>xabc|y</p>");
    key(&w, "z", COMMAND);
    assert_eq!(w.eval("got()"), "<p>x|y</p>");
    text(&w, "q");
    w.eval("e.innerHTML = 'other'; sel.collapse(e, 0)");
    key(&w, "z", COMMAND);
    assert_eq!(w.eval("got()"), "|other");
}

#[test]
fn exec_command_edits_a_host_without_asking() {
    let w = page();
    w.eval("set('a|b'); take()");
    assert_eq!(w.eval("[document.execCommand('insertText', false, 'xy'), got(), take()].join(' / ')"), "true / axy|b / textInput=xy input:insertText=xy");
    assert_eq!(w.eval("document.execCommand('delete'); document.execCommand('forwardDelete'); got()"), "ax|");
    assert_eq!(w.eval("document.execCommand('insertParagraph'); got()"), "ax<div>|<br></div>");
    assert_eq!(w.eval("document.execCommand('insertLineBreak'); got()"), "ax<div><br>|<br></div>");
    assert_eq!(w.eval("document.execCommand('selectAll'); [sel.anchorNode === e, sel.focusOffset, document.queryCommandSupported('insertParagraph'), document.execCommand('fontName')].join()"), "true,2,true,false");
}

/// Odd trees and handlers that take the caret's place away: nothing throws past the edit, nothing is typed elsewhere.
#[test]
fn an_edit_whose_place_is_gone_does_nothing() {
    let w = page();
    w.eval("set('<p>one|</p>'); e.onbeforeinput = () => e.replaceChildren()");
    assert_eq!(text(&w, "x"), "handled");
    assert_eq!(w.eval("e.onbeforeinput = null; got()"), "x|");
    w.eval("set('<p>one|</p>'); e.onbeforeinput = () => e.remove()");
    text(&w, "x");
    key(&w, "Backspace", "");
    key(&w, "Enter", "");
    assert_eq!(w.eval("e.onbeforeinput = null; document.body.prepend(e); [e.innerHTML, after.textContent].join()"), "<p>one</p>,after it");
    w.eval("set('<p>o[ne</p><p>tw]o</p>'); e.oninput = () => { e.innerHTML = ''; }");
    key(&w, "Backspace", "");
    assert_eq!(w.eval("e.oninput = null; got()"), "|");
    // Not edited: a host turned off, what it holds that is not, the page's text.
    w.eval("set('a|b'); e.contentEditable = 'false'");
    assert_eq!(text(&w, "x"), "");
    assert_eq!(w.eval("[e.innerHTML, e.isContentEditable].join()"), "ab,false");
    w.eval("e.contentEditable = 'true'; sel.collapse(after.firstChild, 2)");
    text(&w, "x");
    assert_eq!(w.eval("after.textContent"), "after it");
}

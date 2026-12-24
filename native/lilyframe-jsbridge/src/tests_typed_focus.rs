//! What has the focus, and so what is typed in: Tab from one control to the next, a text control included, and what had
//! the focus taken out, disabled or hidden (dom/js/03-html.js, 09-host.js). The answers are Chromium's (152), read from
//! the same steps gone through in it (unbound-electron/test/fixtures/typed-focus).

use super::*;

/// Fields, a button and a text, in the order of their numbers; `log` has the focus events, `at()` what has the focus.
fn page() -> World {
    page_in(World::new())
}

fn page_in(w: World) -> World {
    page_as(w, "")
}

/// As `page_in`, with these members of its record too.
fn page_as(w: World, more: &str) -> World {
    w.call("__lily_load", &r##"{MORE"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
            {"i":3,"t":"input","a":{"id":"name","value":"user"}},{"i":4,"t":"input","a":{"id":"pass","type":"password","value":"word"}},
            {"i":5,"t":"button","a":{"id":"go"}},{"i":6,"t":"input","a":{"id":"off","disabled":""}},{"i":7,"t":"textarea","a":{"id":"area"}},
            {"i":8,"t":"div","a":{"id":"box"},"c":[{"i":9,"t":"input","a":{"id":"held"}}]},{"i":10,"t":"p","a":{"id":"plain"}},
            {"i":11,"t":"input","a":{"id":"last"}}
        ]}]}
    ]}}"##.replacen("MORE", more, 1));
    w.call("__lily_run", "");
    w.eval(
        "const log = [], $ = (id) => document.getElementById(id);
         for (const t of ['change', 'blur', 'focusout', 'focus', 'focusin'])
           document.addEventListener(t, (e) => log.push(t + ' ' + e.target.id + (t === 'change' ? '' : '>' + (e.relatedTarget ? e.relatedTarget.id : ''))), true);
         const at = () => { const a = document.activeElement; return a.id || a.localName; };
         const take = () => log.splice(0).join(' ');
         const values = () => ['name', 'pass', 'held', 'last'].map((id) => $(id)?.value ?? '-').join();
         const why = (f) => { try { f(); return 'nothing'; } catch (x) { return x.name; } };",
    );
    w
}

fn key(w: &World, key: &str, shift: bool) -> String {
    w.call("__lily_event", &format!(r#"{{"class":"keyboard","target":"active","type":"keydown","init":{{"key":"{key}","shiftKey":{shift}}}}}"#))
}

/// A letter as the host gives it: its key, then its text unless the page took the key.
fn letter(w: &World, c: char) {
    if key(w, &c.to_string(), false) != "prevented" {
        w.call("__lily_event", &format!(r#"{{"class":"text","init":{{"data":"{c}"}}}}"#));
    }
}

fn tasks(w: &World) {
    for t in 1..4 {
        w.call("__lily_pump", &(t * 10).to_string());
    }
}

#[test]
fn tab_leaves_a_text_field_and_the_letters_go_where_it_goes() {
    let mut w = page();
    w.eval("$('name').focus(); take()");
    letter(&w, 'a');
    w.host.asked.clear();
    assert_eq!(key(&w, "Tab", false), "prevented", "the page's own: the host moves nothing");
    assert_eq!(w.eval("take()"), "change name blur name>pass focusout name>pass focus pass>name focusin pass>name");
    assert_eq!(w.eval("[at(), $('pass').selectionStart, $('pass').selectionEnd].join()"), "pass,0,4", "its text selected");
    assert!(w.host.asked.contains(&("focus".into(), "4 visible".into())), "the window's focus with it: {:?}", w.host.asked);
    letter(&w, 'b');
    assert_eq!(w.eval("values()"), "auser,b,,", "the password in its own field");
    // To a button, over a disabled field to a text area, and back.
    let mut seen = Vec::new();
    for back in [false, false, false, false, true, true, true, true, true] {
        key(&w, "Tab", back);
        letter(&w, 'x');
        seen.push(w.eval("at()"));
    }
    assert_eq!(seen.join(" "), "go area held last held area go pass name");
    assert_eq!(w.eval("values() + ' ' + $('area').value"), "x,x,x,x xx");
    // A page that takes the key keeps the focus; one whose handler moves it has Tab go on from there.
    w.eval("var before = (e) => e.preventDefault(); addEventListener('keydown', (e) => before(e));");
    key(&w, "Tab", false);
    assert_eq!(w.eval("at()"), "name");
    w.eval("before = () => $('area').focus()");
    key(&w, "Tab", false);
    assert_eq!(w.eval("before = () => {}; at()"), "held");
    // Shortcuts.
    for held in ["ctrlKey", "metaKey", "altKey"] {
        w.call("__lily_event", &format!(r#"{{"class":"keyboard","target":"active","type":"keydown","init":{{"key":"Tab","{held}":true}}}}"#));
        assert_eq!(w.eval("at()"), "held", "{held}");
    }
}

#[test]
fn what_is_taken_out_disabled_or_hidden_loses_the_focus() {
    let mut w = page();
    w.host.reflows = true;
    let lost = |w: &World, code: &str| {
        w.eval("$('held').focus(); take()");
        letter(w, 'x');
        w.eval(code);
        tasks(w);
        let told = w.eval("[at(), take()].join('|')");
        let before = w.eval("values()");
        letter(w, 'y');
        assert_eq!(w.eval("values()"), before, "{code}: nothing written");
        told
    };
    let told = "body|change held blur held> focusout held>";
    assert_eq!(lost(&w, "$('held').disabled = true"), told);
    // (On from its place.)
    key(&w, "Tab", false);
    assert_eq!(w.eval("at()"), "last");
    w.eval("$('held').disabled = false; $('held').value = ''");
    // At once, and heard while it is still there.
    w.eval("var where; $('held').addEventListener('blur', () => where = $('held')?.parentNode?.id)");
    for code in ["$('held').remove()", "$('box').remove()", "$('box').textContent = ''", "$('box').innerHTML = '<b>new</b>'", "$('box').replaceChildren()",
        "$('box').replaceWith('x')", "document.body.append($('box'))", "document.body.append($('box'), 'y')", "$('box').removeChild($('held'))"]
    {
        w.eval("where = ''; if (!globalThis.box0) { box0 = $('box'); held0 = $('held'); } box0.replaceChildren(held0); $('area').after(box0); held0.value = ''; held0.focus()");
        letter(&w, 'x');
        w.eval("take()");
        assert_eq!(w.eval(&format!("{code}; [at(), take(), where].join('|')")), format!("{told}|box"), "{code}");
        letter(&w, 'y');
        assert_eq!(w.eval("held0.value"), "x", "{code}: nothing written");
    }
    w.eval("box0.replaceChildren(held0); $('area').after(box0); held0.focus(); held0.remove()");
    key(&w, "Tab", false);
    assert_eq!(w.eval("at()"), "last", "on from where it was");
    w.eval("box0.append(held0); held0.focus(); held0.remove()");
    key(&w, "Tab", true);
    assert_eq!(w.eval("at()"), "area", "and back");
    // Moved in one go, it keeps it.
    assert_eq!(w.eval("box0.append(held0); held0.focus(); take(); document.body.moveBefore(held0, null); at() + '|' + take()"), "held|");
    // Shown no more (the host's word: no box), once the host has laid it out.
    w.host.raw_layout.insert("9", "[]".into());
    assert_eq!(w.eval("at()"), "held", "never asked while the page changes");
    w.call("__lily_event", r#"{"type":"unshown"}"#);
    assert_eq!(w.eval("at()"), "body");
    assert_eq!(w.eval("$('name').focus(); held0.focus(); at()"), "name", "nor does a script give it the focus");
}

#[test]
fn nothing_has_the_focus_and_tab_goes_on_from_where_it_was() {
    let w = page();
    w.eval("$('pass').focus(); $('pass').blur()");
    letter(&w, 'x');
    assert_eq!(w.eval("values()"), "user,word,,");
    key(&w, "Tab", false);
    assert_eq!(w.eval("at()"), "go");
    w.eval("$('pass').focus(); $('pass').blur()");
    key(&w, "Tab", true);
    assert_eq!(w.eval("at()"), "name");
    // From the text pressed.
    for kind in ["down", "up"] {
        w.call("__lily_event", &format!(r#"{{"class":"pointer","type":"{kind}","target":10,"init":{{"x":5,"y":5,"button":0}}}}"#));
    }
    assert_eq!(w.eval("at()"), "body");
    key(&w, "Tab", false);
    assert_eq!(w.eval("at()"), "last");
}

/// What a handler of the focus' last events does to the tree, the change that made it lose the focus, and what Chromium
/// 152 leaves: what the change threw, the page, what has the focus, what was heard.
#[rustfmt::skip]
const TURNS: &[(&str, &str, &str)] = &[
    ("ref.remove()", "b.insertBefore(a, ref)", "NotFoundError <div id=b></div><div id=c></div> at body blur,focusout"),
    ("c.append(ref)", "b.insertBefore(inner, ref)", "NotFoundError <div id=a></div><div id=b></div><div id=c><ref></div> at body blur,focusout"),
    ("a.append(b)", "b.append(a)", "HierarchyRequestError <div id=c></div> at body blur,focusout"),
    ("a.append(b)", "b.replaceChild(a, ref)", "HierarchyRequestError <div id=c></div> at body blur,focusout"),
    ("ref.remove()", "b.replaceChild(a, ref)", "nothing <div id=b><div id=a><in></div></div><div id=c></div> at body blur,focusout"),
    ("inner.remove()", "inner.remove()", "NotFoundError <div id=a></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("c.append(inner)", "a.removeChild(inner)", "NotFoundError <div id=a></div><div id=b><ref></div><div id=c><in></div> at body blur,focusout"),
    ("c.append(inner)", "inner.remove()", "NotFoundError <div id=a></div><div id=b><ref></div><div id=c><in></div> at body blur,focusout"),
    ("a.append('new')", "a.textContent = ''", "nothing <div id=a></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("c.append(inner)", "a.textContent = ''", "nothing <div id=a></div><div id=b><ref></div><div id=c><in></div> at body blur,focusout"),
    ("a.append(b)", "b.replaceChildren(a)", "HierarchyRequestError <div id=c></div> at body blur,focusout"),
    ("a.append(b)", "b.append(a, 'y')", "HierarchyRequestError <div id=c></div> at body blur,focusout"),
    ("a.remove()", "document.adoptNode(a)", "NotFoundError <div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("b.append(a)", "document.adoptNode(a)", "NotFoundError <div id=b><ref><div id=a><in></div></div><div id=c></div> at body blur,focusout"),
    ("inner.addEventListener('blur', again); inner.focus()", "a.remove()", "nothing <div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "document.adoptNode(a)", "nothing <div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "document.implementation.createHTMLDocument('').adoptNode(inner)", "nothing <div id=a></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "{ const r = document.createRange(); r.selectNodeContents(a); r.deleteContents(); }", "nothing <div id=a></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "{ const r = document.createRange(); r.selectNodeContents(a); r.extractContents(); }", "nothing <div id=a></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "a.outerHTML = '<p></p>'", "nothing <p></p><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "a.replaceWith(c)", "nothing <div id=c></div><div id=b><ref></div> at body blur,focusout"),
    ("1", "a.replaceWith(a)", "nothing <div id=a><in></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "a.replaceChildren(inner)", "nothing <div id=a><in></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "a.prepend(inner)", "nothing <div id=a><in></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("1", "a.normalize()", "nothing <div id=a><in></div><div id=b><ref></div><div id=c></div> at in "),
    ("throw new Error('no')", "a.remove()", "nothing <div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("throw new Error('no')", "b.append(a)", "nothing <div id=b><ref><div id=a><in></div></div><div id=c></div> at body blur,focusout"),
    // (Chromium's `activeElement` is null in a page without a body; HTML's its root element, as here.)
    ("document.body.remove()", "a.remove()", "nothing no body at html blur,focusout"),
    ("document.body.innerHTML = ''", "a.remove()", "NotFoundError  at body blur,focusout"),
    ("document.body.innerHTML = ''", "b.append(a)", "NotFoundError  at body blur,focusout"),
    ("document.body.innerHTML = ''", "a.innerHTML = 'x'", "nothing  at body blur,focusout"),
    ("document.documentElement.append(inner)", "a.replaceChildren()", "nothing <div id=a></div><div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("document.adoptNode(a)", "a.remove()", "NotFoundError <div id=b><ref></div><div id=c></div> at body blur,focusout"),
    ("document.adoptNode(b)", "b.append(inner)", "nothing <div id=a></div><div id=c></div> at body blur,focusout"),
    ("a.replaceChildren()", "a.replaceChildren(ref)", "nothing <div id=a><ref></div><div id=b></div><div id=c></div> at body blur,focusout"),
    ("b.innerHTML = ''", "b.replaceChild(inner, ref)", "nothing <div id=a></div><div id=b><in></div><div id=c></div> at body blur,focusout"),
    ("a.remove(); document.body.append(a)", "a.remove()", "nothing <div id=b><ref></div><div id=c></div> at body blur,focusout"),
];

/// The page's own handlers run in the middle of a removal: the tree they leave is the one the change is made in, or the
/// change is refused, as in Chromium; it never makes a tree that holds itself.
#[test]
fn a_page_that_changes_the_tree_as_the_focus_leaves_it() {
    let w = page();
    w.eval(
        r#"globalThis.heard = []; const body0 = document.body, root0 = document.documentElement;
        var again = () => inner.focus();
        const whole = (top) => {
          const seen = new Set();
          const walk = (n) => {
            if (seen.has(n)) throw new Error('a node twice');
            seen.add(n);
            let on = 0, back = 0;
            for (let k = n.firstChild; k; k = k.nextSibling, on++) { if (k.parentNode !== n || on > 50) throw new Error('a child astray'); walk(k); }
            for (let k = n.lastChild; k; k = k.previousSibling) if (++back > on) break;
            if (back !== on) throw new Error('one way only');
          };
          walk(top);
        };
        const tried = (setup, change) => {
          if (!document.documentElement) document.append(root0);
          if (!document.body) document.documentElement.append(body0);
          document.body.innerHTML = '<div id=a><input id=in></div><div id=b><i id=ref></i></div><div id=c></div>';
          const [a, b, c, ref, inner] = ['a', 'b', 'c', 'ref', 'in'].map($);
          Object.assign(globalThis, { a, b, c, ref, inner });
          inner.addEventListener('blur', () => (0, eval)(setup), { once: true });
          for (const t of ['change', 'blur', 'focusout']) inner.addEventListener(t, () => heard.push(t));
          inner.focus(); heard.length = 0;
          const said = why(() => (0, eval)(change));
          for (const n of [document, a, b, c, ref, inner]) { let top = n; while (top.parentNode) top = top.parentNode; whole(top); }
          return said + ' ' + (document.body || { innerHTML: 'no body' }).innerHTML.replaceAll('"', '').replace(/<\/?(input|i) ?[^>]*>/g, (t) => t.startsWith('</') ? '' : '<' + (t.match(/id=(\w+)/) || [])[1] + '>')
            + ' at ' + (document.activeElement?.id || document.activeElement?.localName) + ' ' + heard;
        }; 0"#,
    );
    let mut wrong = Vec::new();
    for (setup, change, answer) in TURNS {
        let said = w.eval(&format!("tried({setup:?}, {change:?})"));
        if said != *answer {
            wrong.push(format!("{setup} / {change}:\n  {said}\n  {answer}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), TURNS.len(), wrong.join("\n"));
}

/// What leaving the focus costs a removal: `cargo test --release -- --ignored --nocapture what_a_removal_costs`.
#[test]
#[ignore = "a measure"]
fn what_a_removal_costs() {
    let w = page_in(World::with_memory(1 << 30));
    w.eval(
        "const fill = (focus, nodes) => {
           document.body.innerHTML = '<input id=out><div id=all></div>';
           $('all').innerHTML = '<p><b></b></p>'.repeat(nodes / 2) + '<p><input id=in></p>';
           (focus === 'none' ? { focus() {} } : $(focus)).focus();
         };
         const ways = { innerHTML: () => { $('all').innerHTML = ''; }, remove: () => $('all').remove(), one: () => { const all = $('all'); while (all.firstChild) all.firstChild.remove(); },
           text: () => { $('all').textContent = ''; } }; 0",
    );
    for (way, nodes) in ["innerHTML", "remove", "one", "text"].iter().flat_map(|way| [10_000, 20_000, 40_000].map(|n| (way, n))) {
        let took = ["none", "out", "in"].map(|focus| {
            let mut took: Vec<f64> = (0..7)
                .map(|_| {
                    w.eval(&format!("fill('{focus}', {nodes}); 0"));
                    w.call("__lily_mutations", "");
                    let from = std::time::Instant::now();
                    w.eval(&format!("ways.{way}(); 0"));
                    from.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            took.sort_by(f64::total_cmp);
            format!("{focus} {:.1} ({:.1})", took[3], took[0])
        });
        unsafe { lfjs_trim(w.js) };
        println!("{way}, {nodes} nodes: {} ms; {} MB in use after", took.join(", "), unsafe { lfjs_memory_used(w.js) } >> 20);
    }
}

/// The page of an iframe (the host's words are the page around's): it has the focus or has not, and its window hears of it;
/// Tab comes into it from either end and past its last leaves it. The page around: the same of its iframe.
#[test]
fn the_focus_goes_from_page_to_page() {
    let w = page_as(World::new(), r#""frame":true,"#);
    let tell = |what: &str| {
        w.call("__lily_event", what);
    };
    let ops = |w: &World, op: &str| w.host.asked.iter().filter(|(o, _)| o == op).map(|(_, a)| a.clone()).collect::<Vec<_>>();
    w.eval("for (const t of ['focus', 'blur']) addEventListener(t, (e) => e.target === window && log.push(t + ' window')); 0");
    let now = |w: &World| w.eval("[at(), document.hasFocus(), take()].join('|')");
    assert_eq!(now(&w), "body|false|");
    tell(r#"{"type":"pagefocus","on":true}"#);
    assert_eq!(now(&w), "body|true|focus window");
    tell(r#"{"type":"tab","entering":true,"back":false}"#);
    assert_eq!(now(&w), "name|true|focus name> focusin name>");
    letter(&w, 'x');
    assert!(ops(&w, "tab.out").is_empty());
    key(&w, "Tab", true);
    assert_eq!(ops(&w, "tab.out"), ["back"], "before its first");
    assert_eq!(now(&w), "body|true|change name blur name> focusout name>", "told by the page around that it has it no more");
    tell(r#"{"type":"pagefocus","on":false}"#);
    assert_eq!(now(&w), "body|false|blur window");
    tell(r#"{"type":"tab","entering":true,"back":true}"#);
    assert_eq!(now(&w), "last|true|focus window focus last> focusin last>");
    key(&w, "Tab", false);
    assert_eq!(ops(&w, "tab.out"), ["back", "on"], "past its last");
    // Of itself, and lost with what had it.
    tell(r#"{"type":"pagefocus","on":false}"#);
    w.eval("take(); $('pass').focus()");
    assert_eq!(now(&w), "pass|true|focus window focus pass> focusin pass>");
    tell(r#"{"type":"pagefocus","on":false}"#);
    assert_eq!(now(&w), "body|false|blur pass> focusout pass> blur window");
    // Nothing to stop at: the page has it, once.
    w.eval("document.body.innerHTML = '<p>text</p>'; take()");
    tell(r#"{"type":"pagefocus","on":true}"#);
    tell(r#"{"type":"tab","entering":true,"back":false}"#);
    assert_eq!(ops(&w, "tab.out").len(), 2);
    key(&w, "Tab", false);
    assert_eq!(ops(&w, "tab.out").len(), 3);
}

/// An iframe that has the focus is taken out: this page has it no more, its window hears nothing, and Tab goes on from where
/// the focus was in this page before the iframe's page took it; from the iframe's place when a press or a script of this
/// page put it there. The next thing that takes the focus, or a press, gives it back to the page (Chromium 152).
#[test]
fn an_iframe_that_had_the_focus_is_taken_out() {
    let ways: [(&str, &str, &str, &str); 5] = [
        ("its page took it", "", r#"{"target":4,"type":"focus","by":"frame"}"#, "body|false| Tab empty|true|"),
        ("pressed", "", r#"{"target":4,"type":"focus","by":"press"}"#, "body|false| Tab b|true|focus window focus b"),
        ("focused by a script", "$('first').focus()", "", "body|false|blur first Tab b|true|focus window focus b"),
        ("something else focused then", "after = () => $('b').focus()", r#"{"target":4,"type":"focus","by":"frame"}"#, "b|true|focus window focus b Tab empty|true|blur b blur window"),
        ("a press on the body then", "after = () => {}; presses = true", r#"{"target":4,"type":"focus","by":"frame"}"#, "body|true|focus window Tab a|true|focus a"),
    ];
    for (way, script, told, expected) in ways {
        let w = World::new();
        w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[
            {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[{"i":3,"t":"input","a":{"id":"a"}},{"i":4,"t":"iframe","a":{"id":"first"}},{"i":5,"t":"input","a":{"id":"b"}},
                {"i":6,"t":"iframe","a":{"id":"empty"}},{"i":7,"t":"input","a":{"id":"c"}}]}]}
        ]}}"##);
        w.call("__lily_run", "");
        w.eval(
            "const log = [], $ = (id) => document.getElementById(id); let after = null, presses = false;
             for (const t of ['focus', 'blur']) addEventListener(t, (e) => log.push(t + ' ' + (e.target === window ? 'window' : e.target.id + (e.relatedTarget ? '>' + e.relatedTarget.id : ''))), true);
             const now = () => [document.activeElement.id || document.activeElement.localName, document.hasFocus(), log.splice(0).join(' ')].join('|'); $('b').focus(); 0",
        );
        w.eval(&format!("{script}; 0"));
        if !told.is_empty() {
            w.call("__lily_event", told);
        }
        assert_eq!(w.eval("document.activeElement.id + document.hasFocus()"), "firsttrue", "{way}");
        // (Which other element is said only when a script focused the iframe itself.)
        assert_eq!(w.eval("log.splice(0).join(' ')"), if told.is_empty() { "focus b blur b>first blur window focus first>b" } else { "focus b blur b blur window" }, "{way}");
        w.eval("$('first').remove(); after?.(); 0");
        if w.eval("presses") == "true" {
            assert_eq!(w.eval("now()"), "body|false|", "{way}");
            w.call("__lily_event", r#"{"class":"pointer","type":"down","target":2,"init":{"x":5,"y":400,"button":0}}"#);
        }
        let gone = w.eval("now()");
        key(&w, "Tab", false);
        assert_eq!(format!("{gone} Tab {}", w.eval("now()")), expected, "{way}");
    }
}

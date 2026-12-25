//! `document.currentScript` and what a script promised, as it is run: HTML's microtask checkpoint is the end of running a
//! script, so what it promised still finds its element there, and runs before its `load`. (tailwindcss.com's page stood
//! still: Next.js reads its files' address from the element of the last of its chunks, in a promise.)

use super::*;

const PAGE: &str = r##"{"href": "https://site.test/p.html", "document": {"i": 0, "t": "#document", "c": [{"i": 1, "t": "html", "a": {}, "c": [{"i": 2, "t": "head", "a": {}, "c": [{"i": 3, "t": "script", "a": {"id": "first"}, "r": "var said = [], where = () => (document.currentScript ? document.currentScript.id : 'none'); Promise.resolve().then(() => said.push('first promise ' + where())); said.push('first ' + where()); var add = (id, code) => { const s = document.createElement('script'); s.id = id; s.textContent = code; document.head.append(s); }; add('inner', \"said.push('inner ' + where()); Promise.resolve().then(() => said.push('inner promise ' + where()));\"); said.push('first again ' + where());"},
 {"i": 4, "t": "script", "a": {"id": "a", "src": "a.js", "onload": "said.push('a load ' + where())"}, "r": ""},
 {"i": 5, "t": "script", "a": {"id": "d", "src": "d.js", "defer": "", "onload": "said.push('d load ' + where())"}, "r": ""},
 {"i": 6, "t": "script", "a": {"id": "m", "type": "module"}, "r": "said.push('m ' + where()); Promise.resolve().then(() => said.push('m promise ' + where()));"},
 {"i": 7, "t": "script", "a": {"id": "w"}, "r": "document.write(\"<script id=w2>said.push('w2 ' + where()); Promise.resolve().then(() => said.push('w2 promise ' + where()));</\" + \"script>\"); Promise.resolve().then(() => said.push('w promise ' + where()));"},
 {"i": 8, "t": "script", "a": {"id": "t"}, "r": "Promise.resolve().then(() => said.push('t promise ' + where())); null.x;"},
 {"i": 9, "t": "script", "a": {"id": "later"}, "r": "setTimeout(() => { add('late', \"said.push('late ' + where()); Promise.resolve().then(() => said.push('late promise ' + where()));\"); said.push('timer goes on ' + where()); const s = document.createElement('script'); s.id = 'e'; s.src = 'e.js'; s.onload = () => said.push('e load ' + where()); document.head.append(s); }, 60);"}]},
 {"i": 50, "t": "body", "a": {}, "c": []}]}]}, "network": true}"##;

/// The lines Chromium 152 says for the same page.
#[test]
fn what_a_script_promised_still_finds_its_element() {
    let mut w = World::new();
    for name in ["a", "d", "e"] {
        let text = format!("said.push('{name} ' + where()); Promise.resolve().then(() => said.push('{name} promise ' + where()));");
        w.host.web_scripts.insert(format!("/{name}.js"), (text, false));
    }
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let chromium = "first first|inner inner|first again first|first promise first|inner promise first|a a|a promise a|a load none|\
                    w2 w2|w2 promise w|w promise w|t promise t|d d|d promise d|d load none|m none|m promise none";
    assert_eq!(w.eval("said.join('|')"), chromium, "{:?}", w.host.console);
    w.eval("said.length = 0");
    for t in 1..6 {
        w.call("__lily_pump", &format!("{}", 100 + t * 20));
    }
    assert_eq!(w.eval("said.join('|')"), "late late|timer goes on none|late promise none|e e|e promise e|e load none", "{:?}", w.host.console);
}

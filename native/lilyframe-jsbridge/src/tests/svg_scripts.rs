//! Scripts inside an svg, which run as HTML's do: svg_scripts.html read by the page then stepped through, its lines beside those of
//! Chromium 152 (svg_scripts.txt: chrome-headless-shell 152.0.7977.30, the same page and files from a server of this machine,
//! two runs alike).

use super::*;

/// The model the host gives of a page of this markup (its document's JSON), as the compiler writes it: a script's text is its `r`.
fn model_of(html: &str) -> String {
    let w = World::new();
    let said = w.eval(&format!(
        "{{ let i = 0; const walk = (n) => n.nodeType === 3 ? {{ i: ++i, x: n.data }} : n.nodeType === 8 ? {{ t: '#comment', x: n.data }} : n.nodeType !== 1 ? null : {{ i: ++i, t: n.nodeName.toLowerCase(),
           a: Object.fromEntries([...n.attributes].map((a) => [a.name, a.value])),
           ...(['script', 'style'].includes(n.localName) ? {{ r: n.textContent }} : {{ c: [...(n.localName === 'template' ? n.content : n).childNodes].map(walk).filter((n) => n !== null) }}) }};
           JSON.stringify({{ i: 0, t: '#document', c: [walk(new DOMParser().parseFromString({}, 'text/html').documentElement)] }}); }}",
        crate::json::quote(html)
    ));
    assert!(said.starts_with("{\"i\":0"), "{said}");
    said
}

#[test]
fn an_svgs_scripts_run_as_htmls() {
    let html = include_str!("svg_scripts.html").replace("OTHER/", "https://other.test/");
    let model = model_of(&html);
    for (href, flag, folder) in [("https://net.test/app/page", r#","network":true"#, "https://net.test/app/"), ("file:///site/page.html", "", "/site/")] {
        let mut w = World::new();
        for query in html.split("f.js?").skip(1).filter_map(|rest| rest.split(['"', '\'', ' ']).next()) {
            for at in [folder, "https://other.test/", "", "/app/"] {
                w.host.web_scripts.insert(format!("{at}f.js?{query}"), (format!("ran.push('f.js?{query}')"), false));
            }
        }
        for at in [folder, "", "/app/"] {
            w.host.web_scripts.insert(format!("{at}late.js"), ("late.push('late.js')".into(), false));
        }
        // (An address with nothing in it is the page's own as an address goes: its server would answer the page.)
        let own = [href, "", folder, "/app/page", "/site/page.html"];
        w.host.web_scripts.extend(own.map(|at| (at.into(), ("<!doctype html>".into(), false))));
        w.call("__lily_load", &format!(r#"{{"href":"{href}"{flag},"viewport":[400,300,1],"document":{model}}}"#));
        w.call("__lily_run", "");
        let said = settle(&w, "await new Promise((r) => setTimeout(r, 60)); return await steps();");
        let said = w.eval(&format!("JSON.parse({})", crate::json::quote(&said)));
        let chromium = include_str!("svg_scripts.txt");
        let differing: Vec<_> = chromium.lines().zip(said.lines()).filter(|(want, got)| want != got).map(|(want, got)| format!("Chromium {want}\n    here {got}")).collect();
        assert!(differing.is_empty() && said.lines().count() == chromium.lines().count(), "{href}:\n{}\n{:?}", differing.join("\n"), w.host.console);
        assert!(!w.host.asked.iter().any(|(op, arg)| op.starts_with("script.") && own.contains(&arg.as_str())), "{href}: {:?}", w.host.asked);
        // (Neither `crossorigin` nor `referrerpolicy` says anything there, and `src` names no file.)
        let asked: Vec<_> = w.host.asked.iter().filter(|(op, arg)| op == "script.load" && (arg.contains("f.js?cross") || arg.contains("f.js?src"))).map(|(_, arg)| arg.as_str()).collect();
        assert!(!asked.is_empty() && asked.iter().all(|arg| arg.ends_with("f.js?cross") && !arg.contains('\n')), "{href}: {asked:?}");
    }
}

/// Files a script puts in run as they come, `async` or not: SVGScriptElement has no order to keep (HTML's do with `async = false`).
#[test]
fn an_svgs_script_files_run_as_they_come() {
    let mut w = World::new();
    for (name, coming) in [("/slow.js", true), ("/quick.js", false)] {
        w.host.web_scripts.insert(name.into(), (format!("ran.push('{name}')"), coming));
    }
    w.call("__lily_load", &PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1));
    w.call("__lily_run", "");
    w.eval(
        "globalThis.ran = []; for (const src of ['/slow.js', '/quick.js']) { const s = document.createElementNS('http://www.w3.org/2000/svg', 'script'); \
         s.setAttribute('href', src); s.addEventListener('load', () => ran.push('load')); document.body.append(s); } ''",
    );
    w.call("__lily_pump", "1000");
    w.call("__lily_pump", "1010");
    assert_eq!(w.eval("ran.join()"), "/quick.js,load");
    w.host.web_scripts.get_mut("/slow.js").unwrap().1 = false;
    w.call("__lily_pump", "1020");
    w.call("__lily_pump", "1030");
    assert_eq!(w.eval("ran.join()"), "/quick.js,load,/slow.js,load");
}

/// One the page's markup holds has the page wait for its file, unless it is `async`; `defer` says nothing there.
#[test]
fn a_page_waits_for_the_file_of_an_svgs_script() {
    let mut w = World::new();
    for name in ["/app/slow.js", "/app/any.js"] {
        w.host.web_scripts.insert(name.into(), (format!("ran.push('{name}')"), true));
    }
    let model = model_of(
        "<script>globalThis.ran = []</script><svg><script href=any.js async></script><script>ran.push('before')</script><script href=slow.js defer></script><script>ran.push('after')</script></svg>",
    );
    w.call("__lily_load", &format!(r#"{{"href":"https://net.test/app/page","network":true,"viewport":[400,300,1],"document":{model}}}"#));
    w.call("__lily_run", "");
    assert_eq!(w.eval("ran.join()"), "before");
    w.host.web_scripts.get_mut("/app/slow.js").unwrap().1 = false;
    w.call("__lily_pump", "1000");
    w.call("__lily_pump", "1010");
    assert_eq!(w.eval("ran.join()"), "before,/app/slow.js,after");
    w.host.web_scripts.get_mut("/app/any.js").unwrap().1 = false;
    w.call("__lily_pump", "1020");
    w.call("__lily_pump", "1030");
    assert_eq!(w.eval("ran.join()"), "before,/app/slow.js,after,/app/any.js");
}

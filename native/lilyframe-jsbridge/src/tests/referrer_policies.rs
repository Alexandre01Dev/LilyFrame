//! How much of its address a page of the web lets its requests say: its `<meta name=referrer>`, told to the host as the page
//! is read and as its scripts change it (`page.policy`), and the `referrerpolicy` of an element, said with what the element
//! asks for (`says`, before its name). Chromium 152's facts are those of unbound-electron's
//! test/fixtures/referrer-policies, where a page asks real servers.

use super::*;

/// A page at https://site.test/page.html of `head`'s and `body`'s nodes, its host having the scripts it names.
fn page(head: &str, body: &str) -> World {
    let mut w = World::new();
    for name in ["a", "b", "c", "module", "imported", "dynamic", "classic", "by-classic", "by-inline", "by-plain", "by-other", "by-written"] {
        let text = match name {
            "module" => "import './imported.js'; import('./dynamic.js')",
            "classic" => "import('./by-classic.js')",
            _ => "",
        };
        for at in ["", "https://site.test", "https://other.test"] {
            w.host.web_scripts.insert(format!("{at}/{name}.js"), (text.to_owned(), false));
        }
    }
    w.host.coming = Some(Default::default());
    w.call(
        "__lily_load",
        &format!(
            r##"{{"href":"https://site.test/page.html","network":true,"viewport":[400,300,1],"document":{{"i":0,"t":"#document","c":[
            {{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[{head}]}},{{"i":3,"t":"body","a":{{}},"c":[{body}]}}]}}]}}}}"##
        ),
    );
    w.call("__lily_run", "");
    w
}

fn node(id: u32, tag: &str, attributes: &[(&str, &str)], text: &str) -> String {
    let attributes: Vec<String> = attributes.iter().map(|(name, value)| format!("\"{name}\":\"{value}\"")).collect();
    format!(r#"{{"i":{id},"t":"{tag}","a":{{{}}},"{}}}"#, attributes.join(","), if text.is_empty() { r#"c":[]"#.to_owned() } else { format!(r#"r":"{text}""#) })
}

fn meta(id: u32, content: &str) -> String {
    node(id, "meta", &[("name", "referrer"), ("content", content)], "")
}

/// What the host was asked for or told since the last call, in order, each once for each time in a row: the page's policy,
/// the files, the requests with what they say of the page.
fn said(w: &mut World) -> Vec<String> {
    let mut said: Vec<String> = Vec::new();
    for (op, arg) in std::mem::take(&mut w.host.asked) {
        match op.as_str() {
            "page.policy" => said.push(format!("the page: {arg}")),
            "script.load" | "script.coming" | "script.ahead" | "image.coming" => {
                said.push(arg.trim_matches(['[', ']', '"']).replace("\\n", " ").replace('\n', " ").replace("https://other.test", "OTHER").replace("https://site.test", ""))
            }
            "fetch.later" => {
                let of = |name: &str| arg.split(&format!("\"{name}\":\"")).nth(1).map(|v| format!(" {name}={}", v.split('"').next().unwrap()));
                let url = of("url").unwrap().replace(" url=https://site.test", "").replace(" url=https://other.test", "OTHER");
                said.push(format!("{url}{}{}", of("policy").unwrap_or_default(), of("referrer").unwrap_or_default()));
            }
            "navigate" => said.push(arg.replace("https://site.test", "").replace("https://other.test", "OTHER").replace(r#","replace":false"#, "")),
            _ => {}
        }
    }
    said.dedup();
    said
}

fn pump(w: &World) {
    for t in 1..6 {
        w.call("__lily_pump", &t.to_string());
    }
}

/// A script hears of the page as far as it is read: what it asks for before the `<meta name=referrer>` goes by the page's
/// answer, what it asks for after by the meta.
#[test]
fn the_page_says_it_as_it_is_read() {
    let script = |id, name: &str| node(id, "script", &[], &format!("fetch('/{name}')"));
    let mut w = page(&[script(10, "first"), meta(11, "Origin"), script(12, "second"), meta(13, "nonsense"), meta(14, ""), script(15, "third")].join(","), &[meta(16, "never"), script(17, "fourth")].join(","));
    assert_eq!(
        said(&mut w),
        ["the page: ", "/first policy=", "the page: origin", "/second policy=origin", "/third policy=origin", "the page: no-referrer", "/fourth policy=no-referrer"]
    );
}

/// The last is the last that was read, which a table may have put before itself, not the last of the tree.
#[test]
fn a_meta_put_before_its_table_holds_after_those_in_it() {
    let table = r#"{"i":20,"t":"table","a":{},"c":[{"i":21,"t":"tbody","a":{},"c":[{"i":22,"t":"tr","a":{},"c":[{"i":23,"t":"td","a":{},"c":[META]}]}]}]}"#.replace("META", &meta(24, "unsafe-url"));
    let mut w = page("", &[meta(25, "no-referrer"), table.clone()].join(","));
    assert_eq!(said(&mut w), ["the page: ", "the page: no-referrer"]);
    let mut w = page("", &[meta(25, "nonsense"), table].join(","));
    assert_eq!(said(&mut w), ["the page: ", "the page: unsafe-url"]);
}

/// Chromium 152: a meta put in or changed holds at once, one taken out still does, one that names no policy changes nothing.
#[test]
fn the_page_says_it_as_its_scripts_change_it() {
    let mut w = page(&meta(10, "origin"), "");
    said(&mut w);
    let mut told = |script: &str| {
        w.eval(&format!("{script}; ''"));
        said(&mut w)
    };
    assert_eq!(told("globalThis.m = document.querySelector('meta'); m.content = 'no-referrer'"), ["the page: no-referrer"]);
    for nothing in ["m.content = ''", "m.content = ' origin '", "m.content = 'origin, unsafe-url'", "m.name = 'other'", "m.content = 'unsafe-url'"] {
        assert_eq!(told(nothing), [""; 0], "{nothing}");
    }
    assert_eq!(told("m.name = 'REFERRER'"), ["the page: unsafe-url"]);
    assert_eq!(told("m.remove()"), [""; 0]);
    assert_eq!(told("m.content = 'same-origin'"), [""; 0], "it is nowhere in the page");
    assert_eq!(told("document.body.append(m)"), ["the page: same-origin"]);
    assert_eq!(told("document.head.innerHTML += '<meta name=referrer content=default>'"), ["the page: strict-origin-when-cross-origin"]);
    // (Neither one of a shadow tree nor one of a template is the page's.)
    assert_eq!(told("const h = document.createElement('div'); document.body.append(h); h.attachShadow({ mode: 'open' }).append(m)"), [""; 0]);
    assert_eq!(told("const t = document.createElement('template'); document.body.append(t); t.content.append(m)"), [""; 0]);
    assert_eq!(told("document.body.append(document.importNode(m, true))"), ["the page: same-origin"]);
}

#[test]
fn an_element_says_it_with_what_it_asks_for() {
    let own = ("referrerpolicy", "Unsafe-URL");
    let mut w = page(&node(10, "script", &[("src", "/a.js"), own], ""), &node(11, "script", &[("src", "/module.js"), ("type", "module"), own], ""));
    pump(&w);
    let asked = said(&mut w);
    // (What a module imports is asked for as it was.)
    for name in ["/a.js", "module /module.js", "module /imported.js", "module /dynamic.js"] {
        assert!(asked.contains(&format!("says unsafe-url {name}")), "{name}: {asked:?}");
        assert!(!asked.contains(&name.to_owned()), "{name}: {asked:?}");
    }
    w.eval(
        "globalThis.put = (tag, more) => { const e = document.createElement(tag); Object.assign(e, more); document.body.append(e); return e; };
         put('script', { referrerPolicy: 'origin', src: '/b.js' }); put('script', { referrerPolicy: 'never', src: '/c.js' });
         put('img', { referrerPolicy: 'never', src: 'https://other.test/i.png' }); put('img', { referrerPolicy: 'nonsense', src: 'https://other.test/j.png' });
         put('link', { referrerPolicy: 'no-referrer', rel: 'stylesheet', href: '/k.css' }); ''",
    );
    pump(&w);
    let asked = said(&mut w);
    for name in ["says origin /b.js", "/c.js", "says no-referrer OTHER/i.png no-cors", "OTHER/j.png no-cors", "says no-referrer sheet /k.css"] {
        assert!(asked.contains(&name.to_owned()), "{name}: {asked:?}");
    }
    assert!(!asked.iter().any(|a| ["/b.js", "OTHER/i.png no-cors", "sheet /k.css"].contains(&a.as_str())), "never without it: {asked:?}");
}

/// An import() goes by the policy of the script it is in, an inline one too, and not by another inline script's: Chromium 152
/// says nothing of the page for it in a script with `referrerpolicy=no-referrer`, where we said the page's origin.
#[test]
fn an_import_says_what_its_script_does() {
    let own = ("referrerpolicy", "no-referrer");
    let scripts = [
        node(10, "script", &[("src", "/classic.js"), own], ""),
        node(11, "script", &[own], "import('/by-inline.js')"),
        node(12, "script", &[], "import('/by-plain.js')"),
        node(13, "script", &[("referrerpolicy", "origin")], "import('/by-other.js')"),
        node(14, "script", &[], "document.write('<script referrerpolicy=unsafe-url>import(`/by-written.js`)<\\/script>')"),
    ];
    let mut w = page("", &scripts.join(","));
    pump(&w);
    let asked = said(&mut w);
    for name in ["says no-referrer module /by-classic.js", "says no-referrer module /by-inline.js", "module /by-plain.js", "says origin module /by-other.js", "says unsafe-url module /by-written.js"] {
        assert!(asked.contains(&name.to_owned()), "{name}: {asked:?}");
        let file = name.rsplit(' ').next().unwrap();
        assert!(asked.iter().filter(|a| a.ends_with(file)).all(|a| a == name), "{name}, and never otherwise: {asked:?}");
    }
}

#[test]
fn a_fetch_says_what_its_script_does() {
    let mut w = page(&meta(10, "origin"), "");
    said(&mut w);
    w.eval(
        "fetch('/none', { referrerPolicy: 'no-referrer' }); fetch('/empty', { referrerPolicy: '' }); fetch('/nobody', { referrer: '' });
         fetch('/client', { referrer: 'about:client' }); fetch('/mine', { referrer: '/other?a', referrerPolicy: 'unsafe-url' }); fetch('/foreign', { referrer: 'https://other.test/x' });
         const r = new Request('/request', { referrerPolicy: 'no-referrer-when-downgrade', referrer: '' }); fetch(r); fetch(new Request(r, { method: 'POST' })); ''",
    );
    pump(&w);
    let expected = [
        "/none policy=no-referrer",
        "/empty policy=origin",
        "/nobody policy=origin referrer=",
        "/client policy=origin",
        "/mine policy=unsafe-url referrer=/other?a",
        "/foreign policy=origin",
        "/request policy=no-referrer-when-downgrade referrer=",
        "/request policy=origin",
    ];
    assert_eq!(said(&mut w).iter().map(|a| a.replace("https://site.test", "")).collect::<Vec<_>>(), expected);
    assert_eq!(
        w.eval("(() => { const r = new Request('/x', { referrer: '/other', referrerPolicy: 'same-origin' }), c = r.clone(), d = new Request('/x'); return [r.referrer, r.referrerPolicy, c.referrer, c.referrerPolicy, d.referrer, d.referrerPolicy].join(); })()"),
        "https://site.test/other,same-origin,https://site.test/other,same-origin,about:client,"
    );
    assert_eq!(w.eval("['nonsense', ' origin', 'never'].map((p) => { try { new Request('/x', { referrerPolicy: p }); return 'taken'; } catch (e) { return e.name; } }).join()"), "TypeError,TypeError,TypeError");
    assert_eq!(w.eval("(() => { try { new Request('/x', { referrer: 'http://[' }); return 'taken'; } catch (e) { return e.name; } })()"), "TypeError");
}

#[test]
fn a_link_says_it_to_where_it_goes() {
    for (attributes, says) in [
        ("", ""),
        ("referrerpolicy=origin", r#","policy":"origin""#),
        ("referrerpolicy=never", ""),
        ("rel=noreferrer", r#","policy":"no-referrer""#),
        ("rel='nofollow NoReferrer' referrerpolicy=unsafe-url", r#","policy":"no-referrer""#),
        ("rel='noopener noreferrers'", ""),
    ] {
        let mut w = page("", "");
        said(&mut w);
        w.eval(&format!("document.body.innerHTML = `<a href='https://other.test/next' {attributes}>go</a>`; document.querySelector('a').click(); ''"));
        pump(&w);
        assert_eq!(said(&mut w), [format!(r#"{{"url":"OTHER/next"{says}}}"#)], "{attributes}");
    }
}

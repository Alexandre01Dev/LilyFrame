//! Module graphs that cannot be loaded, linked or run, and what their page can import after: with a cycle, a file that is
//! missing at each place of it, an export that is not there, a module that throws, in a page, its iframe, an import()
//! inside a module. quickjs-ng kept a pointer to a module it had freed when an import of a cycle failed (its
//! vendor/quickjs-ng/LILYFRAME.md, "A module graph"). What each case answers is Chromium 152's, as measured
//! (chrome-headless-shell 152.0.7977.30, the same files from a server of this machine). A file that was missing is so for the
//! page's life: it is not asked for again, there or not. `forget` has these tests go on from there all the same, for only
//! then does the engine link and run the modules that a failed graph left.

use super::*;

/// `n`.js: its imports, then its name said in `log` and exported.
fn module(name: &str, imports: &[&str]) -> (String, String) {
    let imports: String = imports.iter().map(|i| format!("import './{i}.js'; ")).collect();
    (name.to_owned(), format!("{imports}log.push('{name}'); export const {name} = '{name}';"))
}

/// A page from the web whose site has these modules and no other, and `get(name)`: what importing one comes to. An
/// iframe's page has a realm of its own.
fn page_with(files: &[(String, String)]) -> World {
    const PAGE: &str = r##"{"href":"https://net.test/app/page","network":true,"frameScripts":true,"document":{"i":0,"t":"#document","c":[
      {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##;
    let mut w = World::new();
    serve(&mut w, files);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(GET);
    w
}

/// (`why`: what each failure said, for a test that fails.)
const GET: &str = "globalThis.log = []; globalThis.why = []; \
     globalThis.get = (n) => import('./' + n + '.js').then((m) => 'came ' + Object.keys(m), (e) => (why.push(n + ': ' + e.message), e.name)); ''";

/// Added to the site's files, by their paths in it, as its page asks for them, and by their addresses, as a page of
/// about:srcdoc does.
fn serve(w: &mut World, files: &[(String, String)]) {
    for (name, text) in files {
        for at in ["", "https://net.test"] {
            w.host.web_scripts.insert(format!("{at}/app/{name}.js"), (text.clone(), false));
        }
    }
}

/// What each import comes to, one after the other, then the modules that ran. Garbage is made between them: what a
/// failed graph left is written over.
fn imports(w: &World, names: &[&str]) -> String {
    let asked: String = names.iter().map(|n| format!("r.push(await get('{n}')); for (let i = 0; i < 200; i++) new Function('return ' + i + '.' + r.length)();\n")).collect();
    settle(w, &format!("const r = []; {asked} return r.concat(log.join()).join(' | ');"))
}

const FAILED: &str = "TypeError";

/// The page forgets which files were missing (hooks.js, in the tests' build alone).
fn forget(w: &World) {
    w.eval("globalThis[Symbol.for('forget the missing modules')](); ''");
}

/// Two modules that import each other, one of them a file that is not there: none of the two can be imported, whatever is
/// asked first and however often, though the file comes.
#[test]
fn a_cycle_with_a_missing_file_fails_from_each_of_its_modules() {
    let files = [module("a", &["b", "missing"]), module("b", &["a"])];
    for order in [["a", "b", "a", "b"], ["b", "a", "b", "a"]] {
        let mut w = page_with(&files);
        assert_eq!(imports(&w, &order), format!("\"{FAILED} | {FAILED} | {FAILED} | {FAILED} | \""), "{order:?}: {:?}", w.host.console);
        serve(&mut w, &[module("missing", &[])]);
        assert_eq!(imports(&w, &["b", "a"]), format!("\"{FAILED} | {FAILED} | \""), "{order:?}: {:?}", w.host.console);
        assert_eq!(w.host.asked.iter().filter(|(op, arg)| op == "script.load" && arg.ends_with("/missing.js")).count(), 1, "{order:?}: {:?}", w.host.asked);
        forget(&w);
        assert_eq!(imports(&w, &["b", "a"]), r#""came b | came a | missing,a,b""#, "{order:?}: {:?}", w.host.console);
    }
}

/// The same from a page's module scripts: two inline ones, each failing on its own, then a third that needs nothing of them.
#[test]
fn a_pages_module_scripts_that_fail_leave_the_next_ones_running() {
    let w = page_with(&[module("a", &["b", "missing"]), module("b", &["a"]), module("c", &[])]);
    w.eval(
        "for (const n of ['a', 'b', 'c']) { const s = document.createElement('script'); s.type = 'module'; \
         s.textContent = `import { ${n} } from './${n}.js'; log.push('inline ' + ${n});`; document.body.append(s); } ''",
    );
    assert_eq!(imports(&w, &["b", "c"]), format!("\"{FAILED} | came c | c,inline c\""), "{:?}", w.host.console);
}

/// The console says which module did not come and which script does not run for it, once for each script; nothing of an
/// import() that fails, which its caller is told, nor of a script whose modules all came.
#[test]
fn a_module_that_does_not_come_is_said_with_the_script_it_stops() {
    let w = page_with(&[module("a", &["b"]), module("b", &["missing"]), module("c", &[])]);
    w.eval(
        "for (const n of ['a', 'c']) { const s = document.createElement('script'); s.type = 'module'; s.src = './' + n + '.js'; document.body.append(s); } \
         const s = document.createElement('script'); s.type = 'module'; s.textContent = `import './b.js'; log.push('inline')`; document.body.append(s); ''",
    );
    assert_eq!(imports(&w, &["c", "b"]), format!("\"came c | {FAILED} | c\""), "{:?}", w.host.console);
    let said: Vec<&String> = w.host.console.iter().filter(|l| l.contains("missing.js")).collect();
    let of = |script: &str| said.iter().filter(|l| l.contains("Failed to load the module https://net.test/app/missing.js") && l.contains(script)).count();
    assert_eq!((said.len(), of("script ./a.js that imports it"), of("inline script that imports it")), (2, 1, 1), "{said:?}");
}

/// A module of the failed graph that needs nothing missing is imported by itself, and runs once.
#[test]
fn a_module_that_came_for_a_failed_import_runs_when_it_is_asked_for() {
    let mut w = page_with(&[module("a", &["b", "missing"]), module("b", &[])]);
    assert_eq!(imports(&w, &["a"]), format!("\"{FAILED} | \""));
    assert_eq!(imports(&w, &["b", "a", "b"]), format!("\"came b | {FAILED} | came b | b\""), "{:?}", w.host.console);
    serve(&mut w, &[module("missing", &[])]);
    assert_eq!(imports(&w, &["a"]), format!("\"{FAILED} | b\""), "{:?}", w.host.console);
    forget(&w);
    assert_eq!(imports(&w, &["a"]), r#""came a | b,missing,a""#, "{:?}", w.host.console);
}

/// Two modules of the failed graph that need nothing missing import each other: a page's own way to a cycle that such a graph
/// left. Each runs once.
#[test]
fn a_cycle_that_came_for_a_failed_import_runs_when_it_is_asked_for() {
    let mut w = page_with(&[module("a", &["b", "missing"]), module("b", &["c"]), module("c", &["b"])]);
    assert_eq!(imports(&w, &["a", "b", "c", "a"]), format!("\"{FAILED} | came b | came c | {FAILED} | c,b\""), "{:?}", w.host.console);
    serve(&mut w, &[module("missing", &[])]);
    assert_eq!(imports(&w, &["a", "c"]), format!("\"{FAILED} | came c | c,b\""), "{:?}", w.host.console);
}

/// A cycle of three, the missing file imported by each of them in turn; then the file comes: each module runs once, after
/// those it imports.
#[test]
fn a_longer_cycle_with_the_missing_file_at_each_place() {
    for (place, ran) in [("a", "b,missing,a,c"), ("b", "missing,b,a,c"), ("c", "b,a,missing,c")] {
        let files: Vec<_> = [("a", "b"), ("b", "c"), ("c", "a")].iter().map(|&(name, next)| if name == place { module(name, &[next, "missing"]) } else { module(name, &[next]) }).collect();
        let mut w = page_with(&files);
        assert_eq!(imports(&w, &["a", "b", "c", "b"]), format!("\"{FAILED} | {FAILED} | {FAILED} | {FAILED} | \""), "{place}: {:?}", w.host.console);
        serve(&mut w, &[module("missing", &[])]);
        assert_eq!(imports(&w, &["c", "a", "b"]), format!("\"{FAILED} | {FAILED} | {FAILED} | \""), "{place}: {:?}", w.host.console);
        forget(&w);
        assert_eq!(imports(&w, &["c", "a", "b"]), format!("\"came c | came a | came b | {ran}\""), "{place}: {:?}", w.host.console);
    }
}

/// An export that is not there (the graph is loaded and cannot be linked), and a module that throws as it runs: what each
/// of the others answers then, the ones that ran before it included.
#[test]
fn a_graph_that_cannot_be_linked_or_that_throws() {
    let w = page_with(&[
        ("a".into(), "import { b } from './b.js'; import { nothing } from './c.js'; log.push('a'); export const a = 'a';".into()),
        module("b", &["a"]),
        module("c", &[]),
    ]);
    assert_eq!(imports(&w, &["a", "b", "c", "a", "b"]), r#""SyntaxError | SyntaxError | came c | SyntaxError | SyntaxError | c""#, "{:?}", w.host.console);
    let w = page_with(&[module("a", &["b", "thrower"]), module("b", &["a"]), ("thrower".into(), "log.push('thrower'); throw new RangeError('no');".into())]);
    assert_eq!(imports(&w, &["a", "b", "thrower", "a"]), r#""RangeError | RangeError | RangeError | RangeError | b,thrower""#, "{:?}", w.host.console);
}

/// import() of the failing graph by a module while its own graph runs, and by the graph's own module once it came.
#[test]
fn an_import_inside_a_module_of_a_graph_that_fails() {
    let mut w = page_with(&[
        module("a", &["b", "missing"]),
        module("b", &["a"]),
        ("d".into(), "export const d = await import('./a.js').then(() => 'came', (e) => e.name); log.push('d ' + d);".into()),
        ("e".into(), "import './f.js'; export const e = await get('b'); log.push('e ' + e);".into()),
        ("f".into(), "import './e.js'; import('./a.js').catch(() => log.push('f')); export const f = 1;".into()),
    ]);
    assert_eq!(imports(&w, &["d", "b"]), format!("\"came d | {FAILED} | d {FAILED}\""), "{:?}", w.host.console);
    w.eval("log.length = 0");
    assert_eq!(imports(&w, &["e", "b"]), format!("\"came e | {FAILED} | f,e {FAILED}\""), "{:?}", w.host.console);
    serve(&mut w, &[module("missing", &[])]);
    w.eval("log.length = 0");
    assert_eq!(imports(&w, &["b"]), format!("\"{FAILED} | \""), "{:?}", w.host.console);
    forget(&w);
    assert_eq!(imports(&w, &["b"]), r#""came b | missing,a,b""#, "{:?}", w.host.console);
}

/// The failing graph asked for by a page and by its iframe, whose realm is another of the same runtime: each has its own
/// modules, and those of one do not go with the other.
#[test]
fn a_page_and_its_iframe_import_the_failing_graph_each_for_itself() {
    let mut w = page_with(&[module("a", &["b", "missing"]), module("b", &["a"])]);
    let framed = settle(
        &w,
        &format!(
            "globalThis.f = document.createElement('iframe'); f.srcdoc = '<script>' + {} + '</' + 'script><p>x'; document.body.append(f);
             for (let i = 0; i < 100 && !(f.contentWindow && f.contentWindow.get); i++) await new Promise((r) => setTimeout(r, 20));
             const child = f.contentWindow, r = [child.get !== get];
             for (const n of ['a', 'b']) r.push(await get(n), await child.get(n), await child.get(n), await get(n));
             return r.join();",
            crate::json::quote(GET)
        ),
    );
    assert_eq!(framed, format!("\"true,{}\"", [FAILED; 8].join(",")), "{:?}", w.host.console);
    serve(&mut w, &[module("missing", &[])]);
    let both = "const child = f.contentWindow; return [await child.get('b'), child.log.join(), await get('b'), log.join()].join(' | ');";
    assert_eq!(settle(&w, both), format!("\"{FAILED} |  | {FAILED} | \""), "{:?}", w.host.console);
    // (What was missing is each page's own to know, and to forget.)
    w.eval("f.contentWindow[Symbol.for('forget the missing modules')](); ''");
    assert_eq!(settle(&w, both), format!("\"came b | missing,a,b | {FAILED} | \""), "{:?}", w.host.console);
    forget(&w);
    assert_eq!(settle(&w, "f.remove(); return [await get('b'), log.join()].join(' | ');"), r#""came b | missing,a,b""#, "{:?}", w.host.console);
}

/// What a page's own code imports by a relative name is read against its document's base URL: its `<base>`'s, else its
/// address, a srcdoc's the address of the page around it, which its host gives (`base`); one a module imports, against that
/// module's. A srcdoc page's import() came to nothing at all.
#[test]
fn a_pages_own_code_imports_from_its_documents_base() {
    for (address, head, want) in [
        (r#""href":"https://net.test/app/page""#, "", "/app/"),
        (r#""href":"https://net.test/app/page""#, r#"{"i":4,"t":"base","a":{"href":"../c/d/"},"c":[]}"#, "/c/d/"),
        (r#""href":"about:srcdoc","base":"https://net.test/app/page?q""#, "", "/app/"),
        (r#""href":"about:srcdoc","base":"https://net.test/app/page?q""#, r#"{"i":4,"t":"base","a":{"href":"../c/"},"c":[]}"#, "/c/"),
    ] {
        let mut w = World::new();
        for folder in ["/app/", "/c/", "/c/d/"] {
            for at in ["", "https://net.test"] {
                w.host.web_scripts.insert(format!("{at}{folder}x.js"), (format!("export const at = '{folder}';"), false));
                w.host.web_scripts.insert(format!("{at}{folder}in/y.js"), ("import { at } from '../x.js'; export const below = at; export const later = () => import('../x.js').then((m) => m.at);".into(), false));
            }
        }
        w.call(
            "__lily_load",
            &format!(
                r##"{{{address},"network":true,"document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[{head}]}},{{"i":3,"t":"body","a":{{}},"c":[]}}]}}]}}}}"##
            ),
        );
        w.call("__lily_run", "");
        let got = settle(
            &w,
            "globalThis.r = {}; globalThis.say = (k, p) => p.then((m) => m.at, (e) => e.message).then((at) => { r[k] = at; });
             const run = (text, type) => { const s = document.createElement('script'); if (type) s.type = type; s.textContent = text; document.body.append(s); };
             run(`say('inline', import('./x.js')); say('eval', eval(\"import('./x.js')\")); say('Function', new Function(\"return import('./x.js')\")());`);
             run(`import { at } from './x.js'; import { below, later } from './in/y.js'; r.module = at; r.below = below; say('in a module', import('./x.js')); later().then((at) => { r.later = at; });`, 'module');
             setTimeout(\"say('a string', import('./x.js'))\", 1);
             for (let i = 0; i < 200 && Object.keys(r).length < 8; i++) await new Promise((r) => setTimeout(r, 10));
             return Object.keys(r).sort().map((k) => k + ' ' + r[k]).join();",
        );
        let all = ["Function", "a string", "below", "eval", "in a module", "inline", "later", "module"].map(|k| format!("{k} {want}")).join(",");
        assert_eq!(got, format!("\"{all}\""), "{address} {head}: {:?}", w.host.console);
    }
}

/// What a worker's script imports by `import()` is read against that script's address, a module's or a classic one's, by a
/// relative name or a whole address: it has no document, whose base URL a page's own
/// code is read against.
#[test]
fn a_worker_imports_from_its_scripts_address() {
    for kind in ["module", "classic"] {
        let mut w = World::new();
        for at in ["", "https://net.test"] {
            w.host.web_scripts.insert(format!("{at}/app/in/x.js"), ("export const at = 'its folder';".into(), false));
            w.host.web_scripts.insert(format!("{at}/app/x.js"), ("export const at = 'its parent';".into(), false));
            w.host.web_scripts.insert(
                format!("{at}/app/in/own%20worker.js"),
                (
                    "const say = (p) => p.then((m) => m.at, (e) => e.name);
                     Promise.all([say(import('./x.js')), say(import('../x.js')), say(import('https://net.test/app/x.js')), say(import('./missing.js')), say(import('bare'))]).then((all) => postMessage(all.join()));"
                        .into(),
                    false,
                ),
            );
        }
        w.call("__lily_load", &PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1));
        w.call("__lily_run", "");
        let got = settle(
            &w,
            &format!(
                "globalThis.out = null; const wk = new Worker('in/own worker.js', {{ type: '{kind}' }}); wk.onmessage = (e) => {{ out = e.data; }}; wk.onerror = (e) => {{ out = 'error ' + e.message; }};
                 for (let i = 0; i < 300 && out === null; i++) await new Promise((r) => setTimeout(r, 10));
                 wk.terminate(); return String(out);"
            ),
        );
        assert_eq!(got, r#""its folder,its parent,its parent,TypeError,TypeError""#, "{kind}: {:?}", w.host.console);
    }
}

/// What an inline module imports is asked for with the user's cookies when its element says
/// `crossorigin="use-credentials"`, and what that imports in turn; not another inline module's of the same page.
#[test]
fn an_inline_modules_imports_go_with_the_cookies_its_element_asks_for() {
    let mut w = World::new();
    for (name, text) in [("with", "import './below.js';"), ("below", ""), ("without", "")] {
        w.host.web_scripts.insert(format!("https://b.test/{name}.js"), (text.into(), false));
    }
    w.call("__lily_load", &PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1));
    w.call("__lily_run", "");
    settle(
        &w,
        "const run = (text, cookies) => new Promise((ok) => {
           const s = document.createElement('script'); s.type = 'module'; if (cookies) s.crossOrigin = 'use-credentials';
           globalThis.ran = ok; s.textContent = text + ' ran();'; document.body.append(s);
         });
         await run(\"import 'https://b.test/with.js';\", true); await run(\"import 'https://b.test/without.js';\", false); return true;",
    );
    let mut asked: Vec<String> = w.host.asked.iter().filter(|(op, arg)| op == "script.load" && arg.contains("b.test")).map(|(_, arg)| arg.replace('\n', " ").replace("https://b.test/", "")).collect();
    asked.sort();
    asked.dedup();
    assert_eq!(asked, ["module without.js", "module+ below.js", "module+ with.js"], "{:?} {:?}", w.host.console, w.host.asked);
}

/// A page's module graph is asked of its host a module's imports at a time, as soon as that module is compiled and before
/// any of them is loaded, a level of the graph before the next: they come together (`script.ahead`).
#[test]
fn a_modules_imports_are_asked_for_together_before_any_is_loaded() {
    let w = page_with(&[
        module("main", &["a", "b"]),
        module("a", &["a1", "a2"]),
        module("b", &["b1", "a1"]),
        module("a1", &[]),
        module("a2", &["last"]),
        module("b1", &[]),
        module("last", &[]),
    ]);
    assert_eq!(imports(&w, &["main"]), r#""came main | a1,last,a2,a,b1,b,main""#, "{:?}", w.host.console);
    let short = |arg: &str| arg.replace("https://net.test/app/", "").replace("/app/", "").replace("module\\n", "").replace("module\n", "").replace(".js", "").replace(['[', ']', '"'], "");
    // (Whether the first is asked for ahead of itself, and which of the last two comes first, is each engine's.)
    let mut asked: Vec<String> = w.host.asked.iter().filter(|(op, _)| op == "script.ahead" || op == "script.load").map(|(op, arg)| format!("{} {}", if op == "script.ahead" { "ahead" } else { "load" }, short(arg))).filter(|asked| asked != "ahead main").collect();
    let last = asked.len().saturating_sub(2);
    asked[last..].sort();
    assert_eq!(
        asked,
        ["load main", "ahead a,b", "load a", "ahead a1,a2", "load b", "ahead b1,a1", "load a1", "load a2", "ahead last", "load b1", "load last"],
        "{:?}",
        w.host.asked
    );
}

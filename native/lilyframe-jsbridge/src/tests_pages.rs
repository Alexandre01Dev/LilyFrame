//! An iframe's page of its page's origin, in its page's world (`lfjs_new_page`, src/dom/js/0869-pages.js): `parent`, `top`,
//! `contentWindow`, `contentDocument` and `frameElement` are the things themselves, each page with its own globals and its
//! own host. What each test awaits is what Edge 159 answered for the same pages (27 December 2026).

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The host of one page: what it was asked, and what it answers of the page's iframes.
#[derive(Default)]
struct PageHost {
    ops: RefCell<Vec<(String, String)>>,
    /// `frame.here`: the address of what an iframe shows, when it is of the page's origin.
    here: RefCell<String>,
    /// `frame.loads`' answer, for every iframe.
    loads: std::cell::Cell<u8>,
    /// What `frame.open` does: a page without scripts gets its window.
    #[allow(clippy::type_complexity)]
    open: RefCell<Option<Box<dyn Fn()>>>,
}

unsafe extern "C" fn page_host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    let state = unsafe { &*(user as *const PageHost) };
    let text = |p: *const c_char, n: usize| if n == 0 { String::new() } else { String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p.cast(), n) }).into_owned() };
    let (op, arg) = (text(op, op_length), text(arg, arg_length));
    state.ops.borrow_mut().push((op.clone(), arg.clone()));
    let answer = match op.as_str() {
        "frame.here" => Some(state.here.borrow().clone()),
        "frame.loads" => Some(format!("[{}]", vec![state.loads.get().to_string(); arg.matches("],").count() + 1].join(","))),
        "frame.open" => {
            if let Some(open) = state.open.borrow().as_ref() {
                open();
            }
            None
        }
        "box" => Some("[1,2,30,40]".to_string()),
        "layout" => Some("[1,2,30,40,0,1,2,30,40,0,0,0,0,0,0,0,0,30,40,30,40,0,0,-1,1,2]".to_string()),
        "computed" => arg.ends_with("\tcolor").then(|| "\"rgb(1, 2, 3)\"".to_string()),
        "reflow" => Some("1".to_string()),
        _ => None,
    };
    if let Some(a) = answer {
        unsafe { lfjs_result(js, a.as_ptr().cast(), a.len()) };
    }
    0
}

/// A page of a world: the world's own (number 0), or an iframe's in it.
struct Page {
    js: *mut Lfjs,
    number: c_int,
    host: Rc<PageHost>,
}

impl Page {
    fn world(href: &str, html: &str) -> Page {
        test_code_cache();
        let host = Rc::new(PageHost::default());
        let js = unsafe { lfjs_new(Some(page_host), Rc::as_ptr(&host) as *mut c_void, 64 << 20, 1 << 20, LFJS_DOM) };
        assert!(!js.is_null());
        unsafe { lfjs_set_budget(js, 5000) };
        let page = Page { js, number: 0, host };
        page.load(href, html, "\"goes\":true,\"family\":true");
        page
    }

    /// The page of the iframe of host id `element` of `around`, at `href`; `around` and those around it are `pages`.
    fn within(&self, element: i32, href: &str, html: &str, pages: &str, ancestors: &str) -> Page {
        let page = self.made(0);
        page.load(href, html, &format!("\"goes\":true,\"family\":true,\"frame\":true,\"crossOrigin\":false,\"pages\":{pages},\"element\":{element},\"ancestors\":{ancestors}"));
        page
    }

    fn made(&self, realm: c_int) -> Page {
        let host = Rc::new(PageHost::default());
        let number = unsafe { lfjs_new_page(self.js, Some(page_host), Rc::as_ptr(&host) as *mut c_void, realm) };
        assert!(number > 0, "no page made: {}", self.error());
        Page { js: self.js, number, host }
    }

    fn load(&self, href: &str, html: &str, more: &str) {
        self.call("__lily_load", &format!("{{\"href\":{},\"viewport\":[800,600,1],\"liveClock\":true,{more},\"html\":{}}}", crate::json::quote(href), crate::json::quote(html)));
        self.call("__lily_run", "");
    }

    fn within_it<T>(&self, f: impl FnOnce() -> T) -> T {
        let was = unsafe { lfjs_enter_page(self.js, self.number) };
        let out = f();
        unsafe { lfjs_enter_page(self.js, was) };
        out
    }

    fn call(&self, name: &str, arg: &str) -> String {
        let name = CString::new(name).unwrap();
        self.within_it(|| {
            let status = unsafe { lfjs_call(self.js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) };
            assert_eq!(status, LFJS_OK, "{}", self.error());
            let text = self.text();
            unsafe { lfjs_run_jobs(self.js) };
            text
        })
    }

    /// A script of the page, run by a task of its own as a browser's are; its answer's text.
    fn eval(&self, code: &str) -> String {
        self.within_it(|| {
            let status = unsafe { lfjs_eval(self.js, code.as_ptr().cast(), code.len(), c"test.js".as_ptr(), 0) };
            assert_eq!(status, LFJS_OK, "{}", self.error());
            self.text()
        })
    }

    /// The same, in a task of the page's event loop.
    fn task(&self, code: &str) -> String {
        self.eval(&format!("globalThis.said = undefined; setTimeout(() => {{ try {{ said = String((() => {{ {code} }})()); }} catch (e) {{ said = e.name + ': ' + e.message; }} }}, 0); 0"));
        self.pump();
        self.eval("said")
    }

    fn pump(&self) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let now = self.eval("performance.now()");
        self.call("__lily_pump", &now);
    }

    fn text(&self) -> String {
        let mut length = 0usize;
        let p = unsafe { lfjs_text(self.js, &mut length) };
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p.cast(), length) }).into_owned()
    }

    fn error(&self) -> String {
        let mut length = 0usize;
        let p = unsafe { lfjs_error(self.js, &mut length) };
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p.cast(), length) }).into_owned()
    }

    fn asked(&self, op: &str) -> Vec<String> {
        self.host.ops.borrow().iter().filter(|(o, _)| o == op).map(|(_, a)| a.clone()).collect()
    }

    /// The host id of an element of the page, as its records gave it.
    fn host_id(&self, id: &str) -> i32 {
        let records = self.call("__lily_mutations", "");
        self.host.ops.borrow_mut().push(("records".into(), records));
        let all: Vec<String> = self.asked("records");
        let mark = format!("\"id\":\"{id}\"");
        let text = all.iter().rev().find(|r| r.contains(&mark)).unwrap_or_else(|| panic!("no record of #{id}: {all:?}"));
        let before = &text[..text.find(&mark).unwrap()];
        let at = before.rfind("\"i\":").unwrap() + 4;
        before[at..].split(|c: char| c != '-' && !c.is_ascii_digit()).next().unwrap().parse().unwrap()
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        if self.number == 0 {
            unsafe { lfjs_free(self.js) };
        }
    }
}

const TOP: &str = "<!doctype html><title>haut</title><body><script>
  window.a = { n: 1 }; window.say = (t) => 'said ' + t; let notGlobal = 1; window.heard = [];
  addEventListener('message', (e) => heard.push([e.data, e.source, e.origin]));
  { const f = document.createElement('iframe'); f.id = 'f'; f.src = 'child.html'; document.body.append(f); }</script></body>";

const CHILD: &str = "<!doctype html><title>enfant</title><body><p id=p>x</p><script>
  window.mine = { v: 7 }; window.seen = []; const t = (n, f) => { try { seen.push(n + '=' + f()); } catch (e) { seen.push(n + '!' + e.name); } };
  t('a', () => parent.a.n); t('say', () => parent.say('x')); t('top', () => top.a === parent.a && parent === top && parent.window === parent);
  t('frame', () => parent.frames[0] === window); t('length', () => parent.length); t('element', () => frameElement.id);
  t('interfaces', () => [frameElement instanceof HTMLElement, frameElement instanceof parent.HTMLElement, parent.Array === Array].join());
  t('title', () => parent.document.title); t('let', () => typeof parent.notGlobal);
  parent.left = { by: 'child' }; parent.postMessage('direct', '*');</script></body>";

fn pair() -> (Page, Page) {
    let top = Page::world("http://a.test/top.html", TOP);
    let f = top.host_id("f");
    let child = top.within(f, "http://a.test/child.html", CHILD, "[0]", "[\"http://a.test\"]");
    (top, child)
}

#[test]
fn a_page_and_its_iframes_reach_each_others_objects() {
    let (top, child) = pair();
    assert_eq!(
        child.eval("seen.join(' ; ')"),
        "a=1 ; say=said x ; top=true ; frame=true ; length=1 ; element=f ; interfaces=false,true,false ; title=haut ; let=undefined"
    );
    // What the child left in its parent is the child's object; its message came from its window.
    top.pump();
    assert_eq!(top.task("const w = f.contentWindow; return [left.by, left instanceof Object, w.mine.v, heard[0][0], heard[0][1] === w, heard[0][2]].join()"), "child,false,7,direct,true,http://a.test");
    assert_eq!(
        top.task("const d = f.contentDocument, w = f.contentWindow; return [d.title, d === w.document, d.defaultView === w, w.parent === window, w.top === window, w.frameElement === f, w.Array !== Array, w.location.href].join()"),
        "enfant,true,true,true,true,true,true,http://a.test/child.html"
    );
    // An error of the child's code is the child's own TypeError.
    assert_eq!(top.task("const w = f.contentWindow; try { w.eval('null.x'); } catch (e) { return [e instanceof TypeError, e instanceof w.TypeError].join(); }"), "false,true");
}

/// Each page's changes are its own host's to show, whoever makes them, and its host is told that there are some.
#[test]
fn what_a_page_changes_in_another_is_told_to_that_ones_host() {
    let (top, child) = pair();
    child.call("__lily_mutations", "");
    top.call("__lily_mutations", "");
    let woken = child.asked("page.wake").len();
    assert_eq!(top.task("f.contentDocument.getElementById('p').textContent = 'changed'; f.contentWindow.setTimeout('window.ticked = 1', 0); return 'done'"), "done");
    assert!(child.asked("page.wake").len() > woken, "the child's host was not told");
    assert_eq!(top.call("__lily_mutations", ""), "[]");
    let records = child.call("__lily_mutations", "");
    assert!(records.contains("\"x\":\"changed\""), "{records}");
    child.pump();
    assert_eq!(child.eval("typeof parent.ticked + ' ' + ticked"), "undefined 1");
    // And back: the child writes in its parent.
    assert_eq!(child.task("parent.document.title = 'renamed'; parent.document.body.append('from the child'); return 'done'"), "done");
    assert_eq!(child.call("__lily_mutations", ""), "[]");
    let records = top.call("__lily_mutations", "");
    assert!(records.contains("from the child"), "{records}");
}

/// A node keeps its object as it goes from one document to the other, and its box is asked of the host that shows it.
#[test]
fn a_node_goes_from_one_page_to_the_other() {
    let (top, child) = pair();
    assert_eq!(
        top.task("const w = f.contentWindow, p = f.contentDocument.getElementById('p'); document.body.append(p); return [p.ownerDocument === document, document.getElementById('p') === p, f.contentDocument.getElementById('p')].join()"),
        "true,true,"
    );
    let before = child.asked("box").len();
    assert_eq!(
        top.task("const d = document.createElement('input'); d.value = 'typed'; f.contentDocument.body.append(d); globalThis.field = d; const r = d.getBoundingClientRect(); return [d.ownerDocument === f.contentDocument, r.width, d.value, getComputedStyle(d).color, f.contentWindow.getComputedStyle(d).color].join('|')"),
        "true|30|typed|rgb(1, 2, 3)|rgb(1, 2, 3)"
    );
    assert!(child.asked("box").len() > before, "the box was not asked of the child's host");
    top.eval("field.value = 'again'; 0");
    let records = child.call("__lily_mutations", "");
    assert!(records.contains("\"n\":\"value\",\"v\":\"again\""), "{records}");
}

/// Its iframe sent to another page of the origin: the window the page held stands for the new one, whose globals are new.
/// Taken out: no window, no document, no timer; what the page held still works.
#[test]
fn an_iframe_navigates_and_is_taken_out() {
    let top = Page::world("http://a.test/top.html", TOP);
    top.eval("globalThis.w = f.contentWindow; w.mark = 1; w.addEventListener('hello', () => { w.greeted = 1; }); globalThis.first = f.contentDocument; 0");
    let f = top.host_id("f");
    let child = top.within(f, "http://a.test/child.html", CHILD, "[0]", "[\"http://a.test\"]");
    assert_eq!(top.task("w.dispatchEvent(new w.Event('hello')); return [w === f.contentWindow, first === f.contentDocument, w.mark, w.mine.v, w.greeted].join()"), "true,false,1,7,1");
    assert_eq!(child.eval("mark"), "1");
    top.eval("globalThis.old = f.contentDocument; globalThis.oldAdd = w.eval('(() => 41 + 1)'); 0");
    let next = top.within(f, "http://a.test/next.html", "<!doctype html><title>suivant</title><body><p id=z>gras</p><script>window.after = 1</script></body>", "[0]", "[\"http://a.test\"]");
    unsafe { lfjs_free_page(top.js, child.number) };
    assert_eq!(top.task("return [w === f.contentWindow, typeof w.mine, w.after, old === f.contentDocument, old.title, oldAdd()].join()"), "true,undefined,1,false,enfant,42");
    top.eval("globalThis.el = f; globalThis.held = f.contentWindow; globalThis.heldNode = f.contentDocument.getElementById('z'); held.setTimeout(() => { globalThis.late = 1; }, 0); f.remove(); 0");
    next.pump();
    assert_eq!(
        top.task("return [el.contentWindow, el.contentDocument, held.closed, held.parent, held.top, held.frameElement, heldNode.textContent, typeof late].map(String).join()"),
        "null,null,true,null,null,null,gras,undefined"
    );
    unsafe { lfjs_free_page(top.js, next.number) };
    top.call("__lily_mutations", "");
    assert_eq!(top.task("return heldNode.textContent + ' ' + typeof held.after"), "gras number");
}

/// An iframe's page without a script gets its window when the page reaches for it; one of another origin never does.
#[test]
fn a_page_without_scripts_opens_when_reached_for_and_another_origins_never() {
    let top = Page::world("http://a.test/top.html", TOP);
    let f = top.host_id("f");
    *top.host.here.borrow_mut() = "http://a.test/child.html".into();
    top.host.loads.set(1);
    let (js, host) = (top.js, Rc::new(PageHost::default()));
    let kept = host.clone();
    *top.host.open.borrow_mut() = Some(Box::new(move || {
        let number = unsafe { lfjs_new_page(js, Some(page_host), Rc::as_ptr(&host) as *mut c_void, 0) };
        let page = Page { js, number, host: host.clone() };
        page.load("http://a.test/child.html", "<!doctype html><title>calme</title><p id=q>q", &format!("\"goes\":true,\"family\":true,\"frame\":true,\"crossOrigin\":false,\"pages\":[0],\"element\":{f},\"ancestors\":[\"http://a.test\"]"));
    }));
    top.eval("f.addEventListener('load', () => { globalThis.loads = (globalThis.loads || 0) + 1; }); 0");
    for _ in 0..3 {
        top.pump();
    }
    assert_eq!(top.eval("loads + ' ' + f.contentWindow.location.href"), "1 http://a.test/child.html");
    assert!(top.asked("frame.open").is_empty(), "opened though nobody reached for it");
    assert_eq!(top.eval("f.contentDocument.title + ' ' + f.contentDocument.getElementById('q').textContent + ' ' + typeof f.contentWindow.Array"), "calme q function");
    assert_eq!(top.asked("frame.open").len(), 1);
    drop(kept);
    // Sent to another site: its window is HTML's cross-origin one, its document none of the page's.
    *top.host.here.borrow_mut() = String::new();
    top.call("__lily_frame_went", &f.to_string());
    for _ in 0..3 {
        top.pump();
    }
    let far = "const t = (g) => { try { return String(g()); } catch (e) { return e.name; } }; [t(() => f.contentWindow.a), t(() => f.contentWindow.document), t(() => f.contentDocument), t(() => typeof f.contentWindow.postMessage)].join()";
    assert_eq!(top.eval(far), "SecurityError,SecurityError,null,function");
}

/// An iframe in a srcdoc's page: of the page's origin, though `about:srcdoc` names none, on the web and among a site's files;
/// one of another site, and any within an opaque srcdoc, is never the page's to reach.
#[test]
fn an_iframe_in_a_srcdocs_page_is_of_the_pages_origin() {
    const INNER: &str = "<!doctype html><title>cadre</title><body><script>for (const [id, src] of [['own', 'child.html'], ['far', 'http://b.test/x.html']]) { const e = document.createElement('iframe'); e.id = id; e.src = src; document.body.append(e); }</script></body>";
    let tried = "const t = (g) => { try { return String(g()); } catch (e) { return e.name; } }; const read = (e) => [t(() => e.contentDocument && e.contentDocument.title), t(() => e.contentWindow.location.href), t(() => typeof e.contentWindow.Array)].join();";
    // (Among files the host tells no base: the page around the srcdoc's does.)
    for (base, origin, told) in [("http://a.test", "http://a.test", "\"base\":\"http://a.test/top.html\","), ("file:///C:/site", "null", "")] {
        let top = Page::world(&format!("{base}/top.html"), TOP);
        let f = top.host_id("f");
        let page = top.made(0);
        *page.host.here.borrow_mut() = format!("{base}/child.html");
        page.load("about:srcdoc", INNER, &format!("\"goes\":true,\"family\":true,\"frame\":true,{told}\"crossOrigin\":false,\"pages\":[0],\"element\":{f},\"ancestors\":[\"{origin}\"]"));
        let own = page.host_id("own");
        let refused = "null,SecurityError,SecurityError";
        let has = |id: &str| page.eval(&format!("(() => {{ {tried} return read(document.getElementById('{id}')); }})()"));
        assert_eq!(has("far"), refused, "{base}");
        // Not come yet: the empty page a browser has there, of the page's origin.
        assert_eq!(has("own"), ",about:blank,function", "{base}");
        // Come, without a script: it waits for a page to reach for it, the one around the two among them.
        let (js, ops) = (page.js, Rc::new(PageHost::default()));
        let (_kept, address, ancestors, around) = (ops.clone(), format!("{base}/child.html"), format!("[\"{origin}\",\"{origin}\"]"), page.number);
        *page.host.open.borrow_mut() = Some(Box::new(move || {
            let number = unsafe { lfjs_new_page(js, Some(page_host), Rc::as_ptr(&ops) as *mut c_void, 0) };
            let child = Page { js, number, host: ops.clone() };
            child.load(&address, "<!doctype html><title>calme</title><p>q", &format!("\"goes\":true,\"family\":true,\"frame\":true,\"crossOrigin\":false,\"pages\":[{around},0],\"element\":{own},\"ancestors\":{ancestors}"));
        }));
        page.host.loads.set(1);
        for _ in 0..3 {
            page.pump();
        }
        assert!(page.asked("frame.open").is_empty(), "opened though nobody reached for it");
        let here = format!("(() => {{ {tried} const d = f.contentDocument; return read(d.getElementById('own')) + ' ' + d.getElementById('own').contentWindow.parent.parent.a.n; }})()");
        assert_eq!(top.eval(&here), format!("calme,{base}/child.html,function 1"));
        assert_eq!(page.asked("frame.open").len(), 1);
        assert_eq!(has("far"), refused, "{base}");
    }
}

/// The same in a srcdoc's page of an opaque origin (a `sandbox` without allow-same-origin), which is in a world of its own:
/// nothing there is its to reach, its page's files neither.
#[test]
fn an_iframe_in_an_opaque_srcdocs_page_is_nobodys() {
    // (The last as a site's files have it, their page's address not told.)
    for (src, told) in [("http://a.test/child.html", "\"base\":\"http://a.test/top.html\","), ("file:///C:/site/child.html", ""), ("child.html", "")] {
        let host = Rc::new(PageHost::default());
        let js = unsafe { lfjs_new(Some(page_host), Rc::as_ptr(&host) as *mut c_void, 64 << 20, 1 << 20, LFJS_DOM) };
        let opaque = Page { js, number: 0, host };
        *opaque.host.here.borrow_mut() = String::new();
        opaque.host.loads.set(1);
        opaque.load("about:srcdoc", &format!("<!doctype html><iframe id=own src='{src}'></iframe>"), &format!("\"goes\":true,\"frame\":true,\"opaque\":true,{told}\"crossOrigin\":true,\"ancestors\":[]"));
        for _ in 0..3 {
            opaque.pump();
        }
        let read = "(() => { const e = document.getElementById('own'), t = (g) => { try { return String(g()); } catch (x) { return x.name; } }; return [e.contentDocument, t(() => e.contentWindow.document), t(() => e.contentWindow.location.href)].join(); })()";
        assert_eq!(opaque.eval(read), ",SecurityError,SecurityError", "{src}");
        assert!(opaque.asked("script.load").is_empty() && opaque.asked("frame.document").is_empty(), "its text was asked for");
    }
}

/// An observer of one page hears of the other's document, and the pages of a world are let go with it.
#[test]
fn an_observer_hears_of_the_other_pages_changes() {
    let (top, child) = pair();
    top.eval("globalThis.changes = []; new MutationObserver((l) => changes.push(...l.map((r) => r.type + ':' + r.target.nodeName))).observe(f.contentDocument.body, { childList: true, subtree: true }); 0");
    child.task("document.body.append(document.createElement('hr')); return 1");
    child.call("__lily_mutations", "");
    assert_eq!(top.eval("changes.join()"), "childList:BODY");
}

/// The iframe of an iframe, and two iframes of one page: each finds the others, by `top` and by `parent.frames`.
#[test]
fn pages_further_apart_find_each_other() {
    let top = Page::world("http://a.test/top.html", &TOP.replace("</script>", "{ const g = document.createElement('iframe'); g.id = 'g'; g.name = 'gee'; g.src = 'g.html'; document.body.append(g); }</script>"));
    let (f, g) = (top.host_id("f"), top.host_id("g"));
    let inner = "<!doctype html><body><script>window.level = 1; { const i = document.createElement('iframe'); i.id = 'i'; i.src = 'deep.html'; document.body.append(i); }</script></body>";
    let first = top.within(f, "http://a.test/child.html", inner, "[0]", "[\"http://a.test\"]");
    let second = top.within(g, "http://a.test/g.html", "<!doctype html><script>window.level = 'g'</script>", "[0]", "[\"http://a.test\"]");
    let i = first.host_id("i");
    let deep = first.within(i, "http://a.test/deep.html", "<!doctype html><script>window.level = 2</script>", &format!("[{},0]", first.number), "[\"http://a.test\",\"http://a.test\"]");
    assert_eq!(deep.task("return [parent.level, parent.parent === top, top.a.n, top.frames.gee.level, parent.frames[0] === window, frameElement.id].join()"), "1,true,1,g,true,i");
    assert_eq!(second.task("return [parent.frames[0].level, parent.frames[0].frames[0].level, parent.gee === window].join()"), "1,2,true");
}

const EMPTY: &str = "<!doctype html><title>haut</title><body><script>
  window.a = { n: 1 }; { const f = document.createElement('iframe'); f.id = 'f'; document.body.append(f); }</script></body>";

/// An iframe's empty page written in by its page (document.open, write, close): there at once, its scripts its own, its load
/// after, its listeners forgotten and its window kept.
#[test]
fn a_page_writes_the_document_of_an_empty_iframe() {
    let top = Page::world("http://a.test/top.html", EMPTY);
    assert_eq!(
        top.eval(
            "globalThis.L = []; globalThis.d = f.contentDocument; globalThis.w = f.contentWindow; f.addEventListener('load', () => L.push('load ' + d.readyState));
             L.push(d.compatMode, d.readyState, d.documentElement.outerHTML); w.x = 1; globalThis.heard = 0; w.addEventListener('ping', () => heard++);
             const old = d.body; L.push(d.open() === d, d.readyState, d.childNodes.length); d.addEventListener('DOMContentLoaded', () => L.push('dcl ' + d.readyState)); w.addEventListener('load', () => L.push('load window'));
             d.write('<!doctype html><html><head><title>t</title></head><body class=c><div id=a>'); L.push(d.readyState, d.compatMode, !!d.getElementById('a'), d.title);
             d.write('un<b>deux'); L.push(d.getElementById('a').textContent);
             d.write('</b></div><script>window.y = x + parent.a.n; document.write(\"<i id=z>z</i>\")</scr' + 'ipt><p id=p>q</p>'); L.push(w.y, d.body.innerHTML); d.close(); L.push('closed ' + d.readyState);
             w.dispatchEvent(new w.Event('ping')); L.push(heard, w.x, old === d.body, d.URL, w.location.href, d === f.contentDocument); L.join(' | ')"
        ),
        "BackCompat | complete | <html><head></head><body></body></html> | true | loading | 0 | loading | CSS1Compat | true | t | undeux | 2 | <div id=\"a\">un<b>deux</b></div><script>window.y = x + parent.a.n; document.write(\"<i id=z>z</i>\")</script><i id=\"z\">z</i><p id=\"p\">q</p> | dcl interactive | closed complete | 0 | 1 | false | http://a.test/top.html | http://a.test/top.html | true"
    );
    top.pump();
    assert_eq!(top.eval("L.slice(-2).join()"), "load window,load complete");
    // Without open(), a document that was read is opened by the first write; without close(), it stays being read.
    assert_eq!(top.eval("d.write('encore'); [d.body.innerHTML, d.readyState, d.compatMode].join()"), "encore,loading,BackCompat");
}

/// Its host page comes once there is something to show, in the realm it has: what is in it is told to that host as changes,
/// and what comes after; one that stays empty is never asked for.
#[test]
fn an_empty_iframe_gets_its_host_page_once_something_is_in_it() {
    let top = Page::world("http://a.test/top.html", EMPTY);
    let f = top.host_id("f");
    top.eval("globalThis.w = f.contentWindow; globalThis.d = f.contentDocument; void w.Array; 0");
    top.call("__lily_mutations", "");
    assert!(top.asked("frame.blank").is_empty(), "asked for an iframe with nothing in it");
    top.eval("w.ticks = 0; w.setInterval(() => w.ticks++, 1); d.body.className = 'k'; d.body.innerHTML = '<p id=p>texte</p>'; 0");
    top.call("__lily_mutations", "");
    let asked = top.asked("frame.blank");
    assert_eq!(asked.len(), 1);
    let words: Vec<i32> = asked[0].split(' ').map(|n| n.parse().unwrap()).collect();
    assert_eq!((words[0], words[2]), (f, 1), "the iframe, quirks mode");
    let child = top.made(words[1]);
    assert_eq!(child.number, words[1]);
    let clock = child.call(
        "__lily_attach",
        &format!(
            "{{\"href\":\"about:blank\",\"viewport\":[200,80,1],\"liveClock\":true,\"goes\":true,\"family\":true,\"frame\":true,\"number\":{},\"pages\":[0],\"element\":{f},\"ancestors\":[\"http://a.test\"],\
             \"document\":{{\"i\":0,\"t\":\"#document\",\"c\":[{{\"i\":1,\"t\":\"html\",\"a\":{{}},\"c\":[{{\"i\":2,\"t\":\"head\",\"a\":{{}},\"c\":[]}},{{\"i\":3,\"t\":\"body\",\"a\":{{}},\"c\":[]}}]}}]}}}}",
            child.number
        ),
    );
    assert!(clock.parse::<f64>().is_ok(), "{clock}");
    let records = child.call("__lily_mutations", "");
    assert!(records.contains(r#"{"o":"attr","i":3,"n":"class","v":"k"}"#) && records.contains(r#""o":"insert","p":3"#) && records.contains("texte"), "{records}");
    assert_eq!(top.eval("[w === f.contentWindow, d === f.contentDocument, w.innerWidth, w.parent === window, d.getElementById('p').getBoundingClientRect().width].join()"), "true,true,200,true,30");
    assert!(!child.asked("box").is_empty());
    child.pump();
    assert_ne!(top.eval("w.ticks"), "0", "its timers stopped");
    top.eval("d.body.append('plus'); 0");
    assert!(child.call("__lily_mutations", "").contains("plus"));
    assert_eq!(top.call("__lily_mutations", ""), "[]");
}

/// What an iframe's script made before its page was one of its own stays its own: a port it holds, a worker it started, which it hears,
/// posts to and ends.
#[test]
fn a_written_page_keeps_the_ports_and_the_workers_it_made() {
    let top = Page::world("http://a.test/top.html", EMPTY);
    let f = top.host_id("f");
    top.eval(
        r#"globalThis.w = f.contentWindow; globalThis.got = []; w.document.body.innerHTML = '<p>x';
           w.eval(`const c = new MessageChannel(); c.port1.onmessage = (e) => parent.got.push('port ' + e.data); parent.port = c.port2;
             globalThis.made = new Worker(URL.createObjectURL(new Blob(["postMessage('first'); onmessage = (e) => postMessage('heard ' + e.data);"])));
             made.onmessage = (e) => parent.got.push(e.data);`); 0"#,
    );
    top.pump();
    let wait = |child: &Page, until: &str| {
        for _ in 0..1000 {
            top.pump();
            child.pump();
            if top.eval(until) == "true" {
                return;
            }
        }
        panic!("{until}: {}", top.eval("got.join()"));
    };
    top.call("__lily_mutations", "");
    let asked = top.asked("frame.blank");
    let number: i32 = asked[0].split(' ').nth(1).unwrap().parse().unwrap();
    let child = top.made(number);
    child.call(
        "__lily_attach",
        &format!(
            "{{\"href\":\"about:blank\",\"viewport\":[200,80,1],\"liveClock\":true,\"goes\":true,\"family\":true,\"frame\":true,\"number\":{number},\"pages\":[0],\"element\":{f},\"ancestors\":[\"http://a.test\"],\
             \"document\":{{\"i\":0,\"t\":\"#document\",\"c\":[{{\"i\":1,\"t\":\"html\",\"a\":{{}},\"c\":[{{\"i\":2,\"t\":\"head\",\"a\":{{}},\"c\":[]}},{{\"i\":3,\"t\":\"body\",\"a\":{{}},\"c\":[]}}]}}]}}}}"
        ),
    );
    wait(&child, "got.includes('first')");
    top.eval("w.eval('made.postMessage(1)'); port.postMessage(2); 0");
    wait(&child, "got.includes('heard 1') && got.includes('port 2')");
    let workers = |page: &Page| page.within_it(|| workers::children_of(world::World::of(page.js).unwrap()).len());
    assert_eq!((workers(&top), workers(&child)), (0, 1), "its own, which goes with it");
    top.eval("w.eval('made.terminate()'); 0");
}

/// A page around reads how the navigation of its iframe ended: the status its answer came with, 0 where none was told.
#[test]
fn a_frames_navigation_says_its_answers_status() {
    let top = Page::world("http://a.test/top.html", TOP);
    let f = top.host_id("f");
    let child = top.made(0);
    child.load(
        "http://a.test/missing.html",
        "<!doctype html>",
        &format!("\"goes\":true,\"status\":404,\"family\":true,\"frame\":true,\"crossOrigin\":false,\"pages\":[0],\"element\":{f},\"ancestors\":[\"http://a.test\"]"),
    );
    let status = "performance.getEntriesByType('navigation')[0].responseStatus";
    assert_eq!(top.task(&format!("return [f.contentWindow.{status}, {status}].join()")), "404,0");
}

/// Each page of a world may use as much memory as when it had a world of its own: two hold what one alone may not, and a
/// page that goes takes its share with it.
#[test]
fn a_page_of_a_world_brings_its_own_share_of_memory() {
    let top = Page::world("http://a.test/top.html", TOP);
    let limit = || world::World::of(top.js).unwrap().memory.borrow().limit() >> 20;
    assert_eq!(limit(), 64);
    let f = top.host_id("f");
    let child = top.within(f, "http://a.test/child.html", "<!doctype html>", "[0]", "[\"http://a.test\"]");
    assert_eq!(limit(), 128);
    let hold = "globalThis.held = new Uint8Array(40 << 20); return held.length >> 20";
    assert_eq!((top.task(hold), child.task(hold)), ("40".into(), "40".into()));
    let room = world::World::of(top.js).unwrap().memory.borrow().room().unwrap();
    assert!(room < 48 << 20, "what the two hold counts against what the two have: {} MB left", room >> 20);
    unsafe { lfjs_free_page(top.js, child.number) };
    assert_eq!(limit(), 64);
}

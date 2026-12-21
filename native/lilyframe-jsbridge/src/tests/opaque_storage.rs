//! An opaque origin's page (an iframe's page in a sandbox without allow-same-origin, a data: page), as the host loads it
//! in a world of its own saying so (`__lily_load`'s `opaque`, lilyframe-host's scripts.rs): no storage, no cookies, none
//! of the origin of the address it came from. As Chromium has such a document, reading its localStorage,
//! sessionStorage or caches, reading or setting document.cookie, and indexedDB.open are SecurityError DOMExceptions,
//! worded as Chromium words them; the host is never asked for its address's cookies. (Before: the page used a storage
//! and a cookie jar of its own, and an iframe of a page from the web in an Electron window read and set the cookies of
//! its address's origin through the host's `cookie.get` and `cookie.set`, sandbox or not.)

use super::*;

/// An iframe's page as the host loads it: of `href`, in a frame, `opaque` or not, a page from the web (`network`).
fn frame_load(href: &str, opaque: bool) -> String {
    format!(
        r##"{{"href":"{href}","network":true,"frame":true,"crossOrigin":true{},"viewport":[400,300,1],"document":{{"i":0,"t":"#document","c":[
 {{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[]}},{{"i":3,"t":"body","a":{{}},"c":[]}}]}}]}}}}"##,
        if opaque { r#","opaque":true"# } else { "" }
    )
}

/// What each access does: its value, or the error's name, whether it is a DOMException, and its message.
const ACCESSES: &str = r#"
    (() => {
      const tried = (f) => { try { return 'ok ' + f(); } catch (e) { return [e.name, e instanceof DOMException, e.message].join(' / '); } };
      return [
        tried(() => localStorage.length),
        tried(() => sessionStorage.length),
        tried(() => document.cookie),
        tried(() => { document.cookie = 'set=1'; return 'set'; }),
        tried(() => typeof caches),
        tried(() => typeof indexedDB.open('db')),
        String('localStorage' in window && 'sessionStorage' in window),
      ].join('\n');
    })()
"#;

/// A world granted storage (IndexedDB of its own, in memory), a page of the web's session cookies at hand, `load`ed.
fn loaded(load: &str) -> World {
    let mut w = World::granted("capability storage");
    w.host.web_cookies = Some("session=secret".into());
    w.call("__lily_load", load);
    w.call("__lily_run", "");
    w
}

#[test]
fn an_opaque_origins_page_has_no_storage_no_cookies_and_no_caches_as_in_chromium() {
    let w = loaded(&frame_load("https://other.example/frame.html", true));
    let sandboxed = "The document is sandboxed and lacks the 'allow-same-origin' flag.";
    let lines: Vec<String> = w.eval(ACCESSES).lines().map(str::to_owned).collect();
    assert_eq!(
        lines,
        [
            format!("SecurityError / true / Failed to read the 'localStorage' property from 'Window': {sandboxed}"),
            format!("SecurityError / true / Failed to read the 'sessionStorage' property from 'Window': {sandboxed}"),
            format!("SecurityError / true / Failed to read the 'cookie' property from 'Document': {sandboxed}"),
            format!("SecurityError / true / Failed to set the 'cookie' property on 'Document': {sandboxed}"),
            "SecurityError / true / Failed to read the 'caches' property from 'Window': Cache storage is disabled because the context is sandboxed and lacks the 'allow-same-origin' flag.".to_string(),
            lines[5].clone(),
            "true".to_string(),
        ]
    );
    assert!(lines[5].starts_with("SecurityError / true / "), "indexedDB.open: {}", lines[5]);
    // The host was never asked for its address's cookies, nor for its storage.
    assert!(
        !w.host.asked.iter().any(|(op, _)| op.starts_with("cookie.") || op.starts_with("storage.")),
        "{:?}",
        w.host.asked.iter().filter(|(op, _)| op.starts_with("cookie.") || op.starts_with("storage.")).collect::<Vec<_>>()
    );
    // Nothing a script does gets around it: the getters are the window's own, and the page's own script cannot load
    // itself again as another page (a later __lily_load keeps the host's word).
    assert_eq!(
        w.eval("try { Object.getOwnPropertyDescriptor(window, 'localStorage').get.call(window).length; 'read' } catch (e) { e.name }"),
        "SecurityError"
    );
    assert_eq!(w.eval("try { Storage.prototype.getItem.call(sessionStorage, 'x'); 'read' } catch (e) { e.name }"), "SecurityError");
}

#[test]
fn a_data_pages_storage_cookies_and_caches_are_refused_in_chromiums_words_for_data_urls() {
    let w = loaded(&frame_load("data:text/html,<p>data</p>", true));
    let lines: Vec<String> = w.eval(ACCESSES).lines().map(str::to_owned).collect();
    assert_eq!(lines[0], "SecurityError / true / Failed to read the 'localStorage' property from 'Window': Storage is disabled inside 'data:' URLs.");
    assert_eq!(lines[2], "SecurityError / true / Failed to read the 'cookie' property from 'Document': Cookies are disabled inside 'data:' URLs.");
    assert_eq!(lines[3], "SecurityError / true / Failed to set the 'cookie' property on 'Document': Cookies are disabled inside 'data:' URLs.");
    assert_eq!(lines[4], "SecurityError / true / Failed to read the 'caches' property from 'Window': Cache storage is disabled inside 'data:' URLs.");
    assert!(lines[5].starts_with("SecurityError / true / "), "indexedDB.open: {}", lines[5]);
}

/// The same frame of an origin of its own (not opaque) keeps them all, and its address's session cookies (an Electron
/// window's iframe of a page from the web), its cache storage too.
#[test]
fn a_frame_whose_origin_is_not_opaque_keeps_its_storage_and_cookies() {
    let w = loaded(&frame_load("https://other.example/frame.html", false));
    let lines: Vec<String> = w.eval(ACCESSES).lines().map(str::to_owned).collect();
    assert_eq!(lines[..6], ["ok 0", "ok 0", "ok session=secret", "ok set", "ok object", "ok object"]);
    assert!(w.host.asked.iter().any(|(op, arg)| op == "cookie.get" && arg == "https://other.example/frame.html"), "{:?}", w.host.asked);
    assert_eq!(w.eval("localStorage.setItem('k', 'v'); sessionStorage.setItem('k', 'w'); localStorage.getItem('k') + sessionStorage.getItem('k')"), "vw");
    assert_eq!(w.eval("String('caches' in window)"), "true");
}

/// The host's word is read once, at its first load: neither the page nor a later load turns an opaque page into one
/// with storage, and a malformed or repeated `opaque` is not taken as one that is not.
#[test]
fn the_opaque_word_is_the_hosts_first_loads() {
    let w = loaded(&frame_load("https://other.example/frame.html", true));
    w.call("__lily_load", &frame_load("https://other.example/frame.html", false));
    w.call("__lily_run", "");
    assert_eq!(w.eval("try { localStorage.length; 'read' } catch (e) { e.name }"), "SecurityError");
    assert!(w.eval("try { indexedDB.open('db'); 'opened' } catch (e) { e.name }").starts_with("SecurityError"));
    assert!(crate::idb::load_said(r#"{"href":"https://a.example/","opaque":true}"#).opaque);
    assert!(!crate::idb::load_said(r#"{"href":"https://a.example/","opaque":true,"opaque":false}"#).opaque, "said twice");
    assert!(!crate::idb::load_said(r#"{"href":"https://a.example/","html":"\"opaque\":true"}"#).opaque, "not its first level");
    assert!(!crate::idb::load_said(r#"{"href":"https://a.example/"}"#).opaque);
    assert!(crate::idb::load_said(" \n{ \"opaque\" : true ,\t\"href\" : \"https://a.example/\" }").opaque, "JSON's white space");
    assert!(!crate::idb::load_said(r#"{"opaque":false}"#).opaque);
    assert!(!crate::idb::load_said(r#"{"opaque":"true"}"#).opaque, "a string is not true");
    for nothing in ["", "   ", "{}", " { } ", "[]", r#"{"opaque":true"#, r#"{"opaque" true}"#] {
        assert!(!crate::idb::load_said(nothing).opaque, "{nothing:?}");
    }
}

/// Whether the world's capabilities grant `name` now.
fn granted(w: &World, name: &str) -> bool {
    crate::world::World::of(w.js).expect("a world").caps().granted(name)
}

/// The origin IndexedDB gives the world's page (`IdbWorld::top_origin`: None, no storage of any origin).
fn idb_origin(w: &World) -> Option<String> {
    let dom = unsafe { crate::lilyjs_dom(w.js) } as *mut crate::dom::ffi::DomWorld;
    assert!(!dom.is_null());
    unsafe { (*dom).idb.top_origin.clone() }
}

/// Defence in depth, one: a host that declares `storage` for an opaque origin's world (FrogLight and the C# host give
/// an iframe's world none; a host that did, or a page's own world loaded opaque) has it withdrawn by the bridge at the
/// load that says so, before any script runs; what the page's DOM reads of its capabilities says none either. A world
/// whose load is not opaque keeps it.
#[test]
fn an_opaque_origins_world_never_has_the_storage_capability_even_when_the_host_declares_it() {
    let w = World::granted("capability storage");
    assert!(granted(&w, "storage"), "declared");
    w.call("__lily_load", &frame_load("https://other.example/frame.html", true));
    assert!(!granted(&w, "storage"), "withdrawn at the opaque load");
    w.call("__lily_run", "");
    assert!(!granted(&w, "storage"));
    // (A later load does not give it back, opaque or not.)
    w.call("__lily_load", &frame_load("https://other.example/frame.html", false));
    assert!(!granted(&w, "storage"));
    let w = loaded(&frame_load("https://other.example/frame.html", false));
    assert!(granted(&w, "storage"), "not opaque: kept");
    assert!(crate::world::World::of(w.js).unwrap().withdraw("storage"));
    assert!(!crate::world::World::of(w.js).unwrap().withdraw("storage"), "withdrawn once");
}

/// Defence in depth, two: IndexedDB's origin for an opaque page is the opaque marker (no origin), never its address's,
/// even when the world keeps a storage capability (the guard above taken away: the pin alone holds); a later load of
/// that address, not opaque, does not turn it into that origin. A frame of an origin of its own has its address's.
#[test]
fn indexeddbs_origin_for_an_opaque_page_is_none_never_its_addresss() {
    let w = loaded(&frame_load("https://other.example/frame.html", true));
    assert_eq!(idb_origin(&w), None);
    // (The world given its storage again, as a host bug or a later change might: the pin still refuses.)
    crate::world::World::of(w.js).unwrap().declare_after_seal_for_tests("capability storage");
    assert!(granted(&w, "storage"));
    assert!(w.eval("try { indexedDB.open('db'); 'opened' } catch (e) { e.name }").starts_with("SecurityError"));
    w.call("__lily_load", &frame_load("https://other.example/frame.html", false));
    assert_eq!(idb_origin(&w), None, "a later load of its address: still none");
    let w = loaded(&frame_load("https://other.example/frame.html", false));
    assert_eq!(idb_origin(&w).as_deref(), Some("https://other.example"));
    assert_eq!(w.eval("typeof indexedDB.open('db')"), "object");
}

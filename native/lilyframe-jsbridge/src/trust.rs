//! The bridge's own check of what a world's scripts may ask of the host (`caps.rs`'s capabilities), done natively for
//! every host operation before the host sees it, whatever the DOM's JavaScript made of it (one realm: a page can
//! replace what the DOM calls). The host checks the same names again (FrogLight: lilyframe-host's `grants.rs`); a host
//! that checks nothing (the C# host) is protected by this alone.
//!
//! - `fs.*` needs `fs`, `pty.*` needs `pty`, `node.*` needs `node`.
//! - `clipboard.read` needs the user's own paste in progress (the host's Ctrl+V, Shift+Insert given to the page), or
//!   `clipboard-read` during the user's gesture; `clipboard.write` the user's own copy (Ctrl+C, Ctrl+X, Ctrl+Insert,
//!   Shift+Delete), or `clipboard-write` during a gesture.
//! - `open` (window.open) and a `navigate` to a web or mail address (outside the app) need the user's gesture or
//!   `open-external`.
//! - The user's gesture is HTML's transient activation, 5 s after a keydown other than Escape, a mousedown, a
//!   pointerdown or a pointer's press, known from the host's own calls (`__lily_event`, which a page's script cannot
//!   call: the DOM's entries are native, lilyjs_call), never from the page's events.
//! - A realm that is not the page's (a worker's scope, an iframe's realm under frameScripts) has none of these, granted
//!   or not, and a worker reaches only what a worker needs: its console, its scripts and its site's files, the bridge's
//!   own operations (`lily.*`; the network refuses it without `net`, which it is not granted).
//!
//! A refusal throws a `NotAllowedError` naming the capability (`caps::refusal`).

use std::time::{Duration, Instant};

use crate::json::Json;
use crate::world::World;

/// The realm a host call comes from (lilyjs_calling_realm): its kind.
pub const REALM_MAIN: i32 = 0;
#[allow(dead_code)] // (named by the V8 engine's realms; lilyjs.c has its own)
pub const REALM_FRAME: i32 = 1;
pub const REALM_WORKER: i32 = 2;
/// What the host is told instead for a worker whose origin is opaque whatever its page's: a data: URL's, or one made by it
/// (workers.rs). Its rights here are a worker's.
pub const REALM_WORKER_APART: i32 = 3;

/// HTML's transient activation, Chromium's span.
const ACTIVATION: Duration = Duration::from_secs(5);

/// What a host's `__lily_event` says the user did: a gesture (activation), their own paste or copy.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gesture {
    pub activation: bool,
    pub paste: bool,
    pub copy: bool,
}

impl Gesture {
    /// The gesture of the event the host gives (`__lily_event`'s JSON): only keydowns, mousedowns, pointerdowns and a
    /// pointer's press count.
    pub fn of_event(text: &str) -> Gesture {
        // (Cheap first: most events are pointer moves.)
        if !(text.contains("down") || text.contains("keydown")) {
            return Gesture::default();
        }
        let Ok(e) = Json::parse(text) else { return Gesture::default() };
        let class = e.get("class").and_then(Json::str).unwrap_or("");
        let kind = e.get("type").and_then(Json::str).unwrap_or("");
        let init = e.get("init");
        let flag = |k: &str| init.and_then(|i| i.get(k)).and_then(Json::bool).unwrap_or(false);
        let key = init.and_then(|i| i.get("key")).and_then(Json::str).unwrap_or("");
        match (class, kind) {
            ("pointer", "down") | ("mouse", "mousedown") | ("mouse", "pointerdown") => Gesture { activation: true, ..Gesture::default() },
            ("keyboard", "keydown") if key != "Escape" => {
                let command = flag("ctrlKey") || flag("metaKey");
                let lower = key.to_ascii_lowercase();
                Gesture {
                    activation: true,
                    paste: (command && lower == "v") || (flag("shiftKey") && key == "Insert"),
                    copy: (command && (lower == "c" || lower == "x" || key == "Insert")) || (flag("shiftKey") && key == "Delete"),
                }
            }
            _ => Gesture::default(),
        }
    }
}

impl World {
    /// The host gives the page the user's input (`lfjs_call("__lily_event")`): its gesture noted, the paste or copy held for
    /// the call. Returns what to restore after it.
    pub fn begin_gesture(&self, g: Gesture) -> (bool, bool) {
        if g.activation {
            self.activation_at.set(Some(Instant::now()));
        }
        let before = (self.paste.get(), self.copy.get());
        self.paste.set(g.paste);
        self.copy.set(g.copy);
        before
    }

    pub fn end_gesture(&self, before: (bool, bool)) {
        self.paste.set(before.0);
        self.copy.set(before.1);
    }

    /// Whether the user gave a gesture in the last 5 s.
    pub fn activation_fresh(&self) -> bool {
        self.activation_at.get().is_some_and(|at| at.elapsed() <= ACTIVATION)
    }
}

/// Whether an address leaves the app (the system's browser or mail client).
fn external(url: &str) -> bool {
    matches!(scheme(url).as_str(), "http" | "https" | "mailto")
}

fn scheme(url: &str) -> String {
    url.trim_start().split(':').next().unwrap_or("").to_ascii_lowercase()
}

/// The operations a worker's scope may ask besides the bridge's own (`lily.*`, `net.*`): its console, its scripts, its
/// site's files, randomness.
fn worker_may(op: &str) -> bool {
    matches!(op, "console" | "script.load" | "script.foreign" | "fetch" | "resource.exists" | "random")
}

/// Err(message) when the realm may not ask `op` now; Ok(true) when the call goes on; Ok(false) when it is answered with
/// nothing (an operation a worker has no use for: no error, no host call).
pub fn check(world: &World, kind: i32, op: &str, arg: &[u8]) -> Result<bool, String> {
    use crate::caps::refusal;
    let caps = world.caps();
    let main = kind == REALM_MAIN;
    let needs = |name: &str, what: &str| -> Result<bool, String> {
        if main && caps.granted(name) { Ok(true) } else { Err(refusal(name, what)) }
    };
    if let Some(rest) = op.strip_prefix("fs.") {
        return needs("fs", &format!("lilyframe.fs.{rest}"));
    }
    if let Some(rest) = op.strip_prefix("pty.") {
        return needs("pty", &format!("lilyframe.pty.{rest}"));
    }
    if let Some(rest) = op.strip_prefix("node.") {
        return needs("node", &format!("lilyframe.node.{rest}"));
    }
    if let Some(rest) = op.strip_prefix("plugin.") {
        return needs("plugin", &format!("lilyframe.plugins ({rest})"));
    }
    // The system's file dialogs (`lilyframe.dialog`): the page's own realm, on the user's gesture (a page cannot put a
    // dialog up unasked); what the user chooses there is theirs to give it, whatever its grants (the host's).
    if let Some(rest) = op.strip_prefix("dialog.") {
        if !main {
            return Err(format!("NotAllowedError: lilyframe.dialog.{rest}: only the page itself shows the system's dialogs"));
        }
        if rest != "available" && !world.activation_fresh() {
            return Err(format!("NotAllowedError: lilyframe.dialog.{rest}: the system's dialogs open on the user's gesture only"));
        }
        return Ok(true);
    }
    // A file input's dialog, on the user's gesture: an iframe's too, as in browsers.
    if op == "files.choose" && kind != REALM_WORKER && !world.activation_fresh() {
        return Err("NotAllowedError: File chooser dialog can only be shown with a user activation.".into());
    }
    // The menu bar (`lilyframe.menu`): the page's own realm.
    if let Some(rest) = op.strip_prefix("menu.") {
        if !main {
            return Err(format!("NotAllowedError: lilyframe.menu.{rest}: only the page itself sets the app's menu"));
        }
        return Ok(true);
    }
    match op {
        // A file shown in the system's file manager (`lilyframe.shell.reveal`): one of the `fs` folders' (the host
        // checks the path), on the user's gesture.
        "shell.reveal" => {
            if main && caps.granted("fs") && world.activation_fresh() {
                return Ok(true);
            }
            return Err(refusal("fs", "Showing a file in the system's file manager (during a gesture only)"));
        }
        "clipboard.read" => {
            if main && (world.paste.get() || (caps.granted("clipboard-read") && world.activation_fresh())) {
                return Ok(true);
            }
            return Err(refusal("clipboard-read", "Reading the clipboard (outside the user's own paste, during a gesture only)"));
        }
        "clipboard.write" => {
            if main && (world.copy.get() || (caps.granted("clipboard-write") && world.activation_fresh())) {
                return Ok(true);
            }
            return Err(refusal("clipboard-write", "Writing the clipboard (outside the user's own copy, during a gesture only)"));
        }
        "open" => {
            if main && (world.activation_fresh() || caps.granted("open-external")) {
                return Ok(true);
            }
            return Err(refusal("open-external", "Opening another window without the user's gesture"));
        }
        "navigate" => {
            let url = Json::parse(&String::from_utf8_lossy(arg)).ok().and_then(|j| j.get("url").and_then(Json::str).map(str::to_owned)).unwrap_or_default();
            // (A page from the web in an Electron app's window going to another page of the web does not leave the
            // app: its main process loads or refuses it, as Electron's will-navigate, on no gesture.)
            let in_app = main && world.network_page.get() && matches!(scheme(&url).as_str(), "http" | "https");
            if external(&url) && !in_app && !(main && (world.activation_fresh() || caps.granted("open-external"))) {
                return Err(refusal("open-external", "Leaving the app for a web or mail address without the user's gesture"));
            }
            if !main && kind == REALM_WORKER {
                return Ok(false);
            }
            return Ok(true);
        }
        _ => {}
    }
    if kind == REALM_WORKER && !worker_may(op) {
        return Ok(false);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The native check alone, as the shim asks it for the realm that calls (no DOM, no script in between): each
    // refusal is the native side's own, whatever the JS layer above it refuses first (the counter-check of 2026-11-25,
    // R9: with these checks cut, M1, M2, M7 and M10 went unseen, the JS refusing before them).

    /// A world whose host declared `caps`, dropped at the end.
    struct Declared(*mut World);
    impl Declared {
        fn new(caps: &str) -> Declared {
            let w = World::new(None, std::ptr::null_mut());
            assert_eq!(unsafe { &*w }.declare(caps), 0, "{caps}");
            Declared(w)
        }
    }
    impl std::ops::Deref for Declared {
        type Target = World;
        fn deref(&self) -> &World {
            unsafe { &*self.0 }
        }
    }
    impl Drop for Declared {
        fn drop(&mut self) {
            World::discard(self.0);
        }
    }

    const ALL: &str = "capability fs\ncapability pty\ncapability node\ncapability clipboard-read\ncapability clipboard-write\ncapability open-external";
    const GRANTED_OPS: [(&str, &str); 11] = [
        ("fs.read", "C:/x"),
        ("fs.write", "[\"C:/x\",\"\",true,true]"),
        ("fs.home", ""),
        ("pty.spawn", "{\"file\":\"cmd.exe\"}"),
        ("pty.env", ""),
        ("node.start", "{\"main\":\"/tmp/x.js\"}"),
        ("node.send", "1 {}"),
        ("clipboard.read", ""),
        ("clipboard.write", "x"),
        ("open", "{\"url\":\"https://attacker.example/\"}"),
        ("navigate", "{\"url\":\"https://attacker.example/\"}"),
    ];

    /// M1: what the page was granted is never an iframe's realm's or a worker's, during the user's gesture too.
    #[test]
    fn the_native_check_gives_an_iframes_and_a_workers_realm_nothing_the_page_was_granted() {
        let w = Declared::new(ALL);
        let before = w.begin_gesture(Gesture { activation: true, paste: true, copy: true });
        for (op, arg) in GRANTED_OPS {
            assert_eq!(check(&w, REALM_MAIN, op, arg.as_bytes()), Ok(true), "{op}: the page itself");
            for kind in [REALM_FRAME, REALM_WORKER] {
                assert!(check(&w, kind, op, arg.as_bytes()).is_err(), "{op} given to realm {kind}");
            }
        }
        w.end_gesture(before);
    }

    /// `node`: a page without it starts no Node program, whatever it asks, and the refusal names the capability; with
    /// it, every `node.*` operation goes on (the host checks again, lilyframe-host's node.rs).
    #[test]
    fn the_native_check_gives_node_programs_only_to_a_page_granted_node() {
        let none = Declared::new("capability pty\ncapability fs");
        for op in ["node.available", "node.start", "node.write", "node.send", "node.kill"] {
            let refused = check(&none, REALM_MAIN, op, b"{\"main\":\"/tmp/x.js\"}").expect_err(op);
            assert!(refused.contains("node") && refused.contains("NotAllowedError"), "{op}: {refused}");
        }
        let granted = Declared::new("capability node");
        for op in ["node.available", "node.start", "node.write", "node.end", "node.send", "node.disconnect", "node.kill"] {
            assert_eq!(check(&granted, REALM_MAIN, op, b"1 {}"), Ok(true), "{op}");
        }
    }

    /// M2: a worker's realm asks the host only what a worker has a use for (its scripts, fetch, its console); the rest is
    /// answered with nothing, the host never asked.
    #[test]
    fn the_native_check_asks_the_host_only_what_a_worker_needs() {
        let w = Declared::new("");
        for op in ["title", "scroll", "reflow", "cookie", "history.push", "storage.set", "focus", "selection", "caret", "lily.made.up"] {
            assert_eq!(check(&w, REALM_WORKER, op, b"{}"), Ok(false), "a worker's {op} reached the host");
            assert_eq!(check(&w, REALM_MAIN, op, b"{}"), Ok(true), "the page's {op}");
        }
        assert_eq!(check(&w, REALM_WORKER, "navigate", b"{\"url\":\"page2.html\"}"), Ok(false), "a worker navigates nothing");
        for op in ["console", "script.load", "script.foreign", "fetch", "resource.exists", "random"] {
            assert_eq!(check(&w, REALM_WORKER, op, b"\"x\""), Ok(true), "a worker's {op}");
        }
    }

    /// M7: the clipboard is read during the user's own paste, or with `clipboard-read` during the user's gesture; never
    /// with the capability alone, never with a gesture alone.
    #[test]
    fn the_native_check_reads_the_clipboard_only_on_the_users_paste_or_gesture() {
        let granted = Declared::new("capability clipboard-read\ncapability clipboard-write");
        assert!(check(&granted, REALM_MAIN, "clipboard.read", b"").is_err(), "the capability alone, no gesture");
        assert!(check(&granted, REALM_MAIN, "clipboard.write", b"x").is_err(), "the capability alone, no gesture");
        let b = granted.begin_gesture(Gesture { activation: true, paste: false, copy: false });
        assert_eq!(check(&granted, REALM_MAIN, "clipboard.read", b""), Ok(true), "the capability during a gesture");
        assert_eq!(check(&granted, REALM_MAIN, "clipboard.write", b"x"), Ok(true));
        granted.end_gesture(b);
        let none = Declared::new("");
        let b = none.begin_gesture(Gesture { activation: true, paste: false, copy: false });
        assert!(check(&none, REALM_MAIN, "clipboard.read", b"").is_err(), "a gesture alone");
        assert!(check(&none, REALM_MAIN, "clipboard.write", b"x").is_err(), "a gesture alone");
        none.end_gesture(b);
        let b = none.begin_gesture(Gesture { activation: true, paste: true, copy: true });
        assert_eq!(check(&none, REALM_MAIN, "clipboard.read", b""), Ok(true), "the user's own paste");
        assert_eq!(check(&none, REALM_MAIN, "clipboard.write", b"x"), Ok(true), "the user's own copy");
        none.end_gesture(b);
        let fresh = Declared::new("");
        assert!(check(&fresh, REALM_MAIN, "clipboard.read", b"").is_err(), "no paste, no gesture");
    }

    /// M10: an address that leaves the app (the system's browser or mail client) is opened on the user's gesture or with
    /// `open-external`; never otherwise. An address of the app's own needs neither.
    #[test]
    fn the_native_check_leaves_the_app_only_on_the_users_gesture_or_open_external() {
        let none = Declared::new("");
        for url in ["https://attacker.example/c?d=x", "http://attacker.example/", "mailto:a@attacker.example"] {
            let arg = format!("{{\"url\":\"{url}\"}}");
            assert!(check(&none, REALM_MAIN, "navigate", arg.as_bytes()).is_err(), "navigate {url} without a gesture");
            assert!(check(&none, REALM_MAIN, "open", arg.as_bytes()).is_err(), "open {url} without a gesture");
        }
        assert_eq!(check(&none, REALM_MAIN, "navigate", b"{\"url\":\"page2.html\"}"), Ok(true), "the app's own page");
        let b = none.begin_gesture(Gesture { activation: true, paste: false, copy: false });
        assert_eq!(check(&none, REALM_MAIN, "navigate", b"{\"url\":\"https://example.com/\"}"), Ok(true), "on a gesture");
        none.end_gesture(b);
        let granted = Declared::new("capability open-external");
        assert_eq!(check(&granted, REALM_MAIN, "navigate", b"{\"url\":\"https://example.com/\"}"), Ok(true), "open-external");
        assert_eq!(check(&granted, REALM_MAIN, "open", b"{\"url\":\"https://example.com/\"}"), Ok(true), "open-external");
    }

    /// A page from the web whose network is its app's main process (an Electron app's window): another page of the web
    /// stays in the app, on no gesture; a mail address, a window, an iframe's or a worker's navigation are as before.
    #[test]
    fn the_native_check_keeps_a_page_from_the_webs_navigations_in_its_app() {
        let web = Declared::new("");
        web.network_page.set(true);
        let next = b"{\"url\":\"https://net.test/next\"}";
        assert_eq!(check(&web, REALM_MAIN, "navigate", next), Ok(true), "the page's own network");
        assert!(check(&web, REALM_MAIN, "navigate", b"{\"url\":\"mailto:a@net.test\"}").is_err(), "mail leaves the app");
        assert!(check(&web, REALM_MAIN, "open", next).is_err(), "a window is not a navigation");
        assert!(check(&web, REALM_FRAME, "navigate", next).is_err(), "an iframe's realm");
        assert_eq!(check(&web, REALM_WORKER, "navigate", b"{\"url\":\"page2.html\"}"), Ok(false), "a worker");
        let page = Declared::new("");
        assert!(check(&page, REALM_MAIN, "navigate", next).is_err(), "a page of the app's own");
        assert!(crate::idb::load_said(r#"{"href":"https://net.test/","network":true,"html":"<p>{\"network\":false}"}"#).network);
        assert!(!crate::idb::load_said(r#"{"href":"https://net.test/","network":true,"network":false}"#).network, "said twice");
        assert!(!crate::idb::load_said(r#"{"href":"https://net.test/","html":"\"network\":true"}"#).network, "not its first level");
    }

    #[test]
    fn only_the_hosts_input_events_are_gestures() {
        let key = |k: &str, ctrl: bool, shift: bool| {
            Gesture::of_event(&format!(
                r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"{k}","ctrlKey":{ctrl},"shiftKey":{shift},"metaKey":false}}}}"#
            ))
        };
        assert_eq!(key("v", true, false), Gesture { activation: true, paste: true, copy: false });
        assert_eq!(key("V", true, false), Gesture { activation: true, paste: true, copy: false });
        assert_eq!(key("Insert", false, true), Gesture { activation: true, paste: true, copy: false });
        assert_eq!(key("c", true, false), Gesture { activation: true, paste: false, copy: true });
        assert_eq!(key("x", true, false), Gesture { activation: true, paste: false, copy: true });
        assert_eq!(key("a", false, false), Gesture { activation: true, paste: false, copy: false });
        assert_eq!(key("v", false, false), Gesture { activation: true, paste: false, copy: false });
        assert_eq!(key("Escape", false, false), Gesture::default());
        assert!(Gesture::of_event(r#"{"class":"pointer","type":"down","target":3,"init":{}}"#).activation);
        assert!(Gesture::of_event(r#"{"class":"mouse","type":"mousedown","target":3,"init":{}}"#).activation);
        assert_eq!(Gesture::of_event(r#"{"class":"pointer","type":"move","target":3,"init":{}}"#), Gesture::default());
        assert_eq!(Gesture::of_event(r#"{"class":"keyboard","type":"keyup","init":{"key":"v","ctrlKey":true}}"#), Gesture::default());
        assert_eq!(Gesture::of_event("not json, down"), Gesture::default());
    }

    /// The system's dialogs, the menu bar and Finder: the page's own realm only; a dialog and a reveal on the user's
    /// gesture only (a page cannot put a dialog up or open Finder unasked), a reveal with `fs` only.
    #[test]
    fn the_desktop_answers_the_page_itself_and_its_gestures() {
        let w = Declared::new("capability fs");
        assert_eq!(check(&w, REALM_MAIN, "dialog.available", b""), Ok(true));
        assert_eq!(check(&w, REALM_MAIN, "menu.set", b"[]"), Ok(true), "a menu needs no gesture");
        for op in ["dialog.open", "dialog.save", "shell.reveal"] {
            assert!(check(&w, REALM_MAIN, op, b"{}").is_err(), "{op} without a gesture");
        }
        let before = w.begin_gesture(Gesture { activation: true, ..Gesture::default() });
        for op in ["dialog.open", "dialog.save", "shell.reveal"] {
            assert_eq!(check(&w, REALM_MAIN, op, b"{}"), Ok(true), "{op} on the user's gesture");
        }
        for op in ["dialog.open", "dialog.available", "menu.set", "shell.reveal"] {
            for kind in [REALM_FRAME, REALM_WORKER] {
                assert!(check(&w, kind, op, b"{}").is_err(), "{op} given to realm {kind}");
            }
        }
        w.end_gesture(before);
        let bare = Declared::new("");
        let before = bare.begin_gesture(Gesture { activation: true, ..Gesture::default() });
        assert!(check(&bare, REALM_MAIN, "shell.reveal", b"{}").is_err(), "a reveal without fs");
        assert_eq!(check(&bare, REALM_MAIN, "dialog.open", b"{}"), Ok(true), "a dialog needs no capability");
        bare.end_gesture(before);
    }
}

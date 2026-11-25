//! The bridge's own check of what a world's scripts may ask of the host (`caps.rs`'s capabilities), done natively for
//! every host operation before the host sees it, whatever the DOM's JavaScript made of it (one realm: a page can
//! replace what the DOM calls). The host checks the same names again (FrogLight: lilyframe-host's `grants.rs`); a host
//! that checks nothing (the C# host) is protected by this alone.
//!
//! - `fs.*` needs `fs`, `pty.*` needs `pty`.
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
    let scheme = url.trim_start().split(':').next().unwrap_or("").to_ascii_lowercase();
    matches!(scheme.as_str(), "http" | "https" | "mailto")
}

/// The operations a worker's scope may ask besides the bridge's own (`lily.*`, `net.*`): its console, its scripts, its
/// site's files, randomness.
fn worker_may(op: &str) -> bool {
    matches!(op, "console" | "script.load" | "fetch" | "resource.exists" | "random")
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
    match op {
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
            if external(&url) && !(main && (world.activation_fresh() || caps.granted("open-external"))) {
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
}

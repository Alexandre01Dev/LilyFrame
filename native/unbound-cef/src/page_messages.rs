//! Slice 5: the page's side of CEF's process messages. In CEF an app's render process runs its own code beside the
//! page (OBS's obs-browser-page: `window.obsstudio`, its calls sent to the browser process, their callbacks and the
//! events OBS dispatches in the page). Unbound has no render process: the page is FrogLight's, linked to this library
//! (web.rs), and the preload its INIT carries stands in for that code.
//!
//! - **To the page**: a message the app sends its page (`frame.send_process_message(PID_RENDERER, …)`) becomes a
//!   message on the link (`TO_PAGE`), which the preload reads: OBS's `executeCallback`, `DispatchJSEvent`, `Visibility`
//!   and `Active`; `execute_java_script`'s code is one too (`exec`).
//! - **From the page**: a call of `window.obsstudio` comes on the link (`FROM_PAGE`) and is heard by the client's
//!   `on_process_message_received` as the render process would have sent it: its name, the callback's id first, then
//!   the call's arguments.
//!
//! `window.obsstudio` is given only to OBS's pages (its user agent product, `… OBS/<version>`), with obs-browser's
//! nineteen functions and the version OBS 31.1's obs-browser says.

use serde_json::{json, Value as Json};

use crate::values::Value;

/// cef_process_id_t.
pub const PID_BROWSER: i32 = 0;
pub const PID_RENDERER: i32 = 1;

/// obs-browser's version, as OBS 31.1.2's obs-browser-page.exe gives it (`window.obsstudio.pluginVersion`).
pub const OBS_BROWSER_VERSION: &str = "2.25.3";

/// What obs-browser's page may call (browser-app.cpp's exposed functions); OBS's browser process answers each by the
/// page's control level.
pub const OBS_FUNCTIONS: [&str; 19] = [
    "getControlLevel",
    "getCurrentScene",
    "getStatus",
    "startRecording",
    "stopRecording",
    "startStreaming",
    "stopStreaming",
    "pauseRecording",
    "unpauseRecording",
    "startReplayBuffer",
    "stopReplayBuffer",
    "saveReplayBuffer",
    "startVirtualcam",
    "stopVirtualcam",
    "getScenes",
    "setCurrentScene",
    "getTransitions",
    "getCurrentTransition",
    "setCurrentTransition",
];

/// The app is OBS: its user agent product names it (`Chrome/127.0.0.0 OBS/31.1.2`).
pub fn app_is_obs(user_agent_product: &str) -> bool {
    user_agent_product.split_whitespace().any(|p| p.starts_with("OBS/"))
}

/// The page's preload: the link's messages read, `window.obsstudio` defined for OBS's pages.
pub fn preload(obs: bool) -> String {
    let obs = if obs { json!({ "version": OBS_BROWSER_VERSION, "functions": OBS_FUNCTIONS }).to_string() } else { "null".into() };
    PRELOAD.replace("__OBS__", &obs)
}

const PRELOAD: &str = r#"(() => {
  'use strict';
  // unbound-cef's page side (slice 5): what an app's render process does beside its page in CEF.
  const G = globalThis;
  const lf = G.lilyframe;
  const plugin = lf && lf.plugins && lf.plugins.electron;
  if (!plugin) return;
  try { delete G.lilyframe; } catch (_) {}
  const send = (msg) => plugin.call('send', JSON.stringify(msg));
  const parse = (text) => { try { return JSON.parse(text); } catch (_) { return null; } };
  const OBS = __OBS__;
  const callbacks = new Map();
  let lastCallback = 0;
  if (OBS) {
    const obs = { pluginVersion: OBS.version };
    for (const name of OBS.functions) {
      obs[name] = function (...args) {
        // As obs-browser: a function first is the call's callback, kept by its id; the other arguments follow it.
        let id = 0;
        if (typeof args[0] === 'function') {
          id = ++lastCallback;
          callbacks.set(id, args.shift());
        }
        const plain = (a) => (typeof a === 'string' || typeof a === 'number' || typeof a === 'boolean' ? a : null);
        send({ t: 'obs', name, id, args: args.map(plain) });
      };
    }
    G.obsstudio = obs;
  }
  const hook = (name, value) => {
    const f = G.obsstudio && G.obsstudio[name];
    if (typeof f === 'function') f(value);
  };
  plugin.onEvent((batch) => {
    if (!Array.isArray(batch)) return;
    for (const m of batch) {
      try {
        switch (m && m.t) {
          case 'exec':
            (0, G.eval)(String(m.code));
            break;
          case 'callback': {
            const f = callbacks.get(m.id);
            callbacks.delete(m.id);
            if (typeof f === 'function') f(parse(m.json));
            break;
          }
          case 'event':
            G.dispatchEvent(new CustomEvent(String(m.name), m.json == null ? {} : { detail: parse(m.json) }));
            break;
          case 'visibility':
            hook('onVisibilityChange', !!m.visible);
            break;
          case 'active':
            hook('onActiveChange', !!m.active);
            break;
        }
      } catch (e) {
        console.error(e);
      }
    }
  });
})();
"#;

/// A message the app sends its page, as the preload reads it; None for one the page has no use for.
pub fn to_page(name: &str, args: &[Value]) -> Option<Json> {
    let string = |i: usize| match args.get(i) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    };
    let int = |i: usize| match args.get(i) {
        Some(Value::Int(n)) => *n,
        Some(Value::Double(d)) => *d as i32,
        _ => 0,
    };
    let boolean = |i: usize| match args.get(i) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Int(n)) => *n != 0,
        _ => false,
    };
    match name {
        "executeCallback" => Some(json!({ "t": "callback", "id": int(0), "json": string(1) })),
        "DispatchJSEvent" => Some(json!({ "t": "event", "name": string(0)?, "json": string(1) })),
        "Visibility" => Some(json!({ "t": "visibility", "visible": boolean(0) })),
        "Active" => Some(json!({ "t": "active", "active": boolean(0) })),
        _ => None,
    }
}

/// `execute_java_script`'s code, for the preload to run.
pub fn exec(code: &str) -> Json {
    json!({ "t": "exec", "code": code })
}

/// A page's message as the client hears it from the render process: its name and its arguments (the callback's id
/// first). None for anything but a call of one of obs-browser's functions.
pub fn from_page(msg: &Json) -> Option<(String, Vec<Value>)> {
    if msg.get("t")?.as_str()? != "obs" {
        return None;
    }
    let name = msg.get("name")?.as_str()?;
    if !OBS_FUNCTIONS.contains(&name) {
        return None;
    }
    let id = msg.get("id").and_then(Json::as_i64).and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
    let mut values = vec![Value::Int(id)];
    for a in msg.get("args").and_then(Json::as_array).map_or(&[][..], |a| a.as_slice()) {
        values.push(match a {
            Json::String(s) => Value::String(s.clone()),
            Json::Bool(b) => Value::Bool(*b),
            // (V8 says an integer that fits 32 bits is an int: obs-browser sends it as one.)
            Json::Number(n) => match n.as_i64().and_then(|n| i32::try_from(n).ok()) {
                Some(n) => Value::Int(n),
                None => Value::Double(n.as_f64().unwrap_or(0.0)),
            },
            _ => Value::Null,
        });
    }
    Some((name.to_owned(), values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obs_is_known_by_its_product() {
        assert!(app_is_obs("Chrome/127.0.0.0 OBS/31.1.2"));
        assert!(!app_is_obs("Chrome/127.0.0.0"));
        assert!(!app_is_obs(""));
        assert!(preload(true).contains("\"2.25.3\"") && preload(true).contains("\"setCurrentTransition\""));
        assert!(preload(false).contains("const OBS = null;"));
    }

    #[test]
    fn a_call_is_heard_as_the_render_process_sends_it() {
        let call = json!({ "t": "obs", "name": "setCurrentScene", "id": 0, "args": ["Scène 2"] });
        assert_eq!(from_page(&call), Some(("setCurrentScene".into(), vec![Value::Int(0), Value::String("Scène 2".into())])));
        let call = json!({ "t": "obs", "name": "getStatus", "id": 7, "args": [true, 3, 1.5, null] });
        assert_eq!(
            from_page(&call),
            Some(("getStatus".into(), vec![Value::Int(7), Value::Bool(true), Value::Int(3), Value::Double(1.5), Value::Null]))
        );
        assert_eq!(from_page(&json!({ "t": "obs", "name": "quit", "id": 1, "args": [] })), None, "only obs-browser's functions");
        assert_eq!(from_page(&json!({ "t": "send" })), None);
    }

    #[test]
    fn the_app_s_messages_reach_the_preload() {
        let callback = to_page("executeCallback", &[Value::Int(4), Value::String("{\"name\":\"Scène\"}".into())]).unwrap();
        assert_eq!(callback, json!({ "t": "callback", "id": 4, "json": "{\"name\":\"Scène\"}" }));
        let event = to_page("DispatchJSEvent", &[Value::String("obsSceneChanged".into()), Value::String("{}".into())]).unwrap();
        assert_eq!(event, json!({ "t": "event", "name": "obsSceneChanged", "json": "{}" }));
        assert_eq!(to_page("Visibility", &[Value::Bool(true)]).unwrap(), json!({ "t": "visibility", "visible": true }));
        assert_eq!(to_page("Active", &[Value::Bool(false)]).unwrap(), json!({ "t": "active", "active": false }));
        assert_eq!(to_page("DispatchJSEvent", &[]), None, "an event has a name");
        assert_eq!(to_page("Other", &[]), None);
        assert_eq!(exec("1+1"), json!({ "t": "exec", "code": "1+1" }));
    }
}

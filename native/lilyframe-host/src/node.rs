//! Node programs for a page's scripts (the DOM's `lilyframe.node`): an application's back-end written for Node (a
//! language server, a build, a service of its own) run on an isolate of the JS bridge's V8 in this process
//! (`lfjs_node_start_piped`, the bridge's src/node; docs/node-isolate.md), rather than in a `node` the user would have
//! to have installed and that would cost a process of its own. Only a world the host granted the `node` capability
//! (`grants.rs`: `--grant node`, an approved application) is given them, never because of where its page came from: a
//! Node program does whatever its user can (files, programs, the network), as `pty`'s shells do.
//!
//! The operations, as `host_op` passes them:
//! - `node.available` → `{"available":true}`, or `{"available":false}` when the bridge has no Node runtime (QuickJS,
//!   Windows);
//! - `node.start` `{"main","args":[],"cwd","env":{}|null,"ipc":true}` → `{"id"}` or `{"e":"message"}`: `main` and `cwd`
//!   relative to the site's folder when they are not absolute; `env` null: this process's environment;
//! - `node.write` `"<id> <base64 bytes>"` (its stdin), `node.end` `"<id>"` (its stdin's end), `node.send`
//!   `"<id> <JSON>"` (its `process.on('message')`), `node.disconnect` `"<id>"`, `node.kill` `"<id>"`.
//!
//! What the programs give back is kept until the host takes it (`take_events`, at its next frame; the host's loop is
//! woken for it as for a shell's output): `[[id,"o",base64],[id,"e",base64],[id,"m",JSON],[id,"d"],[id,"x",code],…]`,
//! in the order each program gave them. `LF_TRACE_NODE=1` prints each start and each batch given to the page.

use crate::files::{base64_decode, base64_encode};
use crate::json;
use std::ffi::c_void;
use std::path::Path;
use std::sync::Mutex;

/// What a program gave, for the page.
enum Item {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    Message(String),
    Disconnected,
    Exited(i32),
}

/// What the programs gave since the host last took it, in order, and the programs that run.
#[derive(Default)]
struct Queue {
    items: Vec<(u32, Item)>,
    running: Vec<u32>,
}

static QUEUE: Mutex<Option<Queue>> = Mutex::new(None);

fn with_queue<T>(f: impl FnOnce(&mut Queue) -> T) -> T {
    let mut guard = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Queue::default))
}

/// The bridge's output kinds (its src/node/mod.rs `OUT_*`) and input kinds (`IN_*`).
const OUT_STDOUT: i32 = 1;
const OUT_STDERR: i32 = 2;
const OUT_MESSAGE: i32 = 3;
const OUT_DISCONNECT: i32 = 4;
const IN_STDIN: i32 = 0;
const IN_STDIN_END: i32 = 1;
const IN_MESSAGE: i32 = 3;
const IN_DISCONNECT: i32 = 4;

/// A program's output, on its own thread: kept for the page, the host's loop woken.
unsafe extern "C" fn on_output(_: *mut c_void, id: u32, kind: i32, bytes: *const u8, length: usize) {
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the bridge's bytes, valid for the call.
        let data = if bytes.is_null() || length == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(bytes, length) }.to_vec() };
        let item = match kind {
            OUT_STDOUT => Item::Stdout(data),
            OUT_STDERR => Item::Stderr(data),
            OUT_MESSAGE => Item::Message(String::from_utf8_lossy(&data).into_owned()),
            OUT_DISCONNECT => Item::Disconnected,
            _ => return,
        };
        with_queue(|q| {
            // Bytes written in many small writes reach the page as one chunk.
            if let Some((last, prev)) = q.items.last_mut()
                && *last == id
            {
                match (prev, &item) {
                    (Item::Stdout(p), Item::Stdout(more)) | (Item::Stderr(p), Item::Stderr(more)) => {
                        p.extend_from_slice(more);
                        return;
                    }
                    _ => {}
                }
            }
            q.items.push((id, item));
        });
        crate::pty::wake_host_loop();
    });
}

/// A program's end, on its own thread.
unsafe extern "C" fn on_exit(_: *mut c_void, id: u32, code: i32) {
    let _ = std::panic::catch_unwind(|| {
        with_queue(|q| {
            q.running.retain(|r| *r != id);
            q.items.push((id, Item::Exited(code)));
        });
        crate::pty::wake_host_loop();
    });
}

/// A host operation `node.*` (`site`: the page's site folder, for relative paths); None for one it does not know.
pub fn operate(op: &str, arg: &str, site: Option<&Path>) -> Option<String> {
    match op {
        "node.available" => Some(format!("{{\"available\":{}}}", crate::jsbridge::node_pipes().is_some())),
        "node.start" => Some(start(arg, site).unwrap_or_else(|e| format!("{{\"e\":{}}}", json::quote(&e)))),
        "node.write" => {
            let (id, data) = arg.split_once(' ')?;
            Some(give(id.parse().ok()?, IN_STDIN, &base64_decode(data)?).to_string())
        }
        "node.end" => Some(give(arg.trim().parse().ok()?, IN_STDIN_END, &[]).to_string()),
        "node.send" => {
            let (id, message) = arg.split_once(' ')?;
            // Only JSON reaches the program (its `process.on('message')` parses it).
            json::parse(message)?;
            Some(give(id.parse().ok()?, IN_MESSAGE, message.as_bytes()).to_string())
        }
        "node.disconnect" => Some(give(arg.trim().parse().ok()?, IN_DISCONNECT, &[]).to_string()),
        "node.kill" => {
            let id: u32 = arg.trim().parse().ok()?;
            if with_queue(|q| q.running.contains(&id))
                && let Some(pipes) = crate::jsbridge::node_pipes()
            {
                // SAFETY: an id of the bridge's (an ended one is ignored).
                unsafe { (pipes.stop)(id) };
            }
            Some("1".into())
        }
        _ => None,
    }
}

/// Gives program `id` an input; whether it took it (1) or no such program of the page's runs (0).
fn give(id: u32, kind: i32, bytes: &[u8]) -> u8 {
    let Some(pipes) = crate::jsbridge::node_pipes() else { return 0 };
    if !with_queue(|q| q.running.contains(&id)) {
        return 0;
    }
    // SAFETY: the bytes are alive for the call; the bridge copies them.
    (unsafe { (pipes.input)(id, kind, bytes.as_ptr(), bytes.len()) } == 1) as u8
}

fn start(arg: &str, site: Option<&Path>) -> Result<String, String> {
    let pipes = crate::jsbridge::node_pipes().ok_or("this JS bridge has no Node runtime")?;
    let a = json::parse(arg).ok_or("bad arguments")?;
    let main = a.get("main").and_then(|v| v.str()).filter(|m| !m.is_empty()).ok_or("no main")?;
    let resolve = |p: &str| -> String {
        let path = crate::files::path_of(p);
        match site {
            Some(site) if path.is_relative() => site.join(path).to_string_lossy().into_owned(),
            _ => path.to_string_lossy().into_owned(),
        }
    };
    let main = resolve(main);
    let cwd = match a.get("cwd").and_then(|v| v.str()).filter(|c| !c.is_empty()) {
        Some(c) => resolve(c),
        None => site.map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()),
    };
    if !Path::new(&cwd).is_dir() {
        return Err(format!("ENOENT: no folder {cwd}"));
    }
    let args: Vec<String> = a.get("args").map(|v| v.array().iter().filter_map(|x| x.str().map(json::quote)).collect()).unwrap_or_default();
    let env: Vec<String> = match a.get("env") {
        Some(json::Json::Object(m)) => m.iter().filter_map(|(k, v)| Some(format!("{}:{}", json::quote(k), json::quote(v.str()?)))).collect(),
        _ => std::env::vars_os().map(|(k, v)| format!("{}:{}", json::quote(&k.to_string_lossy()), json::quote(&v.to_string_lossy()))).collect(),
    };
    let ipc = a.get("ipc").and_then(|v| v.boolean()).unwrap_or(true);
    let name = Path::new(&main).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // At rest for 10 s, its heap is given back (as VsCompiled's extension host's, docs/node-isolate.md).
    let options = format!(
        "{{\"main\":{},\"args\":[{}],\"cwd\":{},\"env\":{{{}}},\"stdio\":\"pipe\",\"ipc\":{ipc},\"trimAfter\":10000,\"name\":{}}}",
        json::quote(&main),
        args.join(","),
        json::quote(&cwd),
        env.join(","),
        json::quote(&format!("node {name}"))
    );
    if std::env::var_os("LF_TRACE_NODE").is_some() {
        eprintln!("node: start {main} {args:?} in {cwd}");
    }
    // The program may give output before `start` answers: it is queued (its id known to the page once answered).
    let guard = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the options' bytes for the call; the callbacks are this module's (they take the queue's lock, held
    // until the id is recorded, so an early end is recorded after its start).
    let id = unsafe { (pipes.start)(options.as_ptr().cast(), options.len(), Some(on_exit), Some(on_output), std::ptr::null_mut()) };
    let mut guard = guard;
    if id == 0 {
        return Err("the Node runtime could not start the program".into());
    }
    let q = guard.get_or_insert_with(Queue::default);
    if !q.items.iter().any(|(i, item)| *i == id && matches!(item, Item::Exited(_))) {
        q.running.push(id);
    }
    Ok(format!("{{\"id\":{id}}}"))
}

/// Whether a program has something for the page: the host takes it at its next frame.
pub fn pending() -> bool {
    with_queue(|q| !q.items.is_empty())
}

/// What the programs gave since the last call, as the page's `__lily_node` reads it; None when there is nothing.
pub fn take_events() -> Option<String> {
    let items = with_queue(|q| std::mem::take(&mut q.items));
    if items.is_empty() {
        return None;
    }
    let out: Vec<String> = items
        .into_iter()
        .map(|(id, item)| match item {
            Item::Stdout(b) => format!("[{id},\"o\",\"{}\"]", base64_encode(&b)),
            Item::Stderr(b) => format!("[{id},\"e\",\"{}\"]", base64_encode(&b)),
            Item::Message(m) => format!("[{id},\"m\",{}]", json::quote(&m)),
            Item::Disconnected => format!("[{id},\"d\"]"),
            Item::Exited(code) => format!("[{id},\"x\",{code}]"),
        })
        .collect();
    if std::env::var_os("LF_TRACE_NODE").is_some() {
        eprintln!("node: {} events for the page", out.len());
    }
    Some(format!("[{}]", out.join(",")))
}

/// Ends every program the pages started (the host's end, a page replaced).
pub fn stop_all() {
    let running = with_queue(|q| q.running.clone());
    if let Some(pipes) = crate::jsbridge::node_pipes() {
        for id in running {
            // SAFETY: ids of the bridge's.
            unsafe { (pipes.stop)(id) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without a JS bridge (this crate's tests load none), the page is told there is no runtime and nothing starts.
    #[test]
    fn without_a_bridge_nothing_starts_and_nothing_is_given() {
        if crate::jsbridge::node_pipes().is_some() {
            return;
        }
        assert_eq!(operate("node.available", "", None).as_deref(), Some(r#"{"available":false}"#));
        let refused = operate("node.start", r#"{"main":"a.js"}"#, None).unwrap();
        assert!(refused.contains("no Node runtime"), "{refused}");
        assert_eq!(operate("node.write", "7 aGk=", None).as_deref(), Some("0"));
        assert_eq!(operate("node.send", "7 {}", None).as_deref(), Some("0"));
        assert_eq!(operate("node.kill", "7", None).as_deref(), Some("1"));
        assert_eq!(operate("node.other", "", None), None);
    }

    /// Arguments that are not what an operation takes are refused (None: the page's call answers nothing).
    #[test]
    fn malformed_arguments_are_refused() {
        assert_eq!(operate("node.write", "7", None), None, "no bytes");
        assert_eq!(operate("node.write", "x aGk=", None), None, "no id");
        assert_eq!(operate("node.write", "7 not*base64", None), None);
        assert_eq!(operate("node.send", "7 {not json", None), None, "only JSON reaches a program");
        assert_eq!(operate("node.end", "-1", None), None);
        assert_eq!(operate("node.kill", "", None), None);
    }

    /// The batch the page reads: kinds by letter, bytes as base64, messages as JSON strings, in order.
    #[test]
    fn the_page_is_given_each_programs_events_in_order() {
        with_queue(|q| {
            q.items.clear();
            q.items.push((3, Item::Stdout(b"hi".to_vec())));
            q.items.push((3, Item::Message("{\"a\":1}".into())));
            q.items.push((4, Item::Stderr(vec![0xff])));
            q.items.push((3, Item::Disconnected));
            q.items.push((3, Item::Exited(2)));
        });
        assert!(pending());
        assert_eq!(take_events().unwrap(), r#"[[3,"o","aGk="],[3,"m","{\"a\":1}"],[4,"e","/w=="],[3,"d"],[3,"x",2]]"#);
        assert!(!pending());
        assert_eq!(take_events(), None);
    }
}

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
//!
//! A program is its page's (`Owner`, one per page's scripts: `new_owner`): only that page reaches it and hears from
//! it (another view of the process, the next page of the same view, is told there is no such program), and it ends
//! with that page (`stop_owned`, when the page's scripts are dropped: the view destroyed, the page replaced).

use crate::files::{base64_decode, base64_encode};
use crate::json;
use std::ffi::c_void;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The page a program is for (its scripts' token, `new_owner`).
pub type Owner = u64;

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

/// A token of its own for a page's scripts: the programs it starts are its.
pub fn new_owner() -> Owner {
    NEXT_OWNER.fetch_add(1, Ordering::Relaxed)
}

/// What a program gave, for the page.
enum Item {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    Message(String),
    Disconnected,
    Exited(i32),
}

/// What the programs gave since their pages last took it, in order, and the programs that run, each with its page.
#[derive(Default)]
struct Queue {
    items: Vec<(Owner, u32, Item)>,
    running: Vec<(u32, Owner)>,
}

impl Queue {
    fn owner_of(&self, id: u32) -> Option<Owner> {
        self.running.iter().find(|r| r.0 == id).map(|r| r.1)
    }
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
        let kept = with_queue(|q| {
            // A program whose page is gone (stopped, its end coming) gives nobody anything.
            let Some(owner) = q.owner_of(id) else { return false };
            // Bytes written in many small writes reach the page as one chunk.
            if let Some((_, last, prev)) = q.items.last_mut()
                && *last == id
            {
                match (prev, &item) {
                    (Item::Stdout(p), Item::Stdout(more)) | (Item::Stderr(p), Item::Stderr(more)) => {
                        p.extend_from_slice(more);
                        return true;
                    }
                    _ => {}
                }
            }
            q.items.push((owner, id, item));
            true
        });
        if kept {
            crate::pty::wake_host_loop();
        }
    });
}

/// A program's end, on its own thread.
unsafe extern "C" fn on_exit(_: *mut c_void, id: u32, code: i32) {
    let _ = std::panic::catch_unwind(|| {
        let kept = with_queue(|q| {
            let owner = q.owner_of(id)?;
            q.running.retain(|r| r.0 != id);
            q.items.push((owner, id, Item::Exited(code)));
            Some(())
        });
        if kept.is_some() {
            crate::pty::wake_host_loop();
        }
    });
}

/// A host operation `node.*` of page `owner` (`site`: the page's site folder, for relative paths); None for one it
/// does not know.
pub fn operate(op: &str, arg: &str, site: Option<&Path>, owner: Owner) -> Option<String> {
    match op {
        "node.available" => Some(format!("{{\"available\":{}}}", crate::jsbridge::node_pipes().is_some())),
        "node.start" => Some(start(arg, site, owner).unwrap_or_else(|e| format!("{{\"e\":{}}}", json::quote(&e)))),
        "node.write" => {
            let (id, data) = arg.split_once(' ')?;
            Some(give(owner, id.parse().ok()?, IN_STDIN, &base64_decode(data)?).to_string())
        }
        "node.end" => Some(give(owner, arg.trim().parse().ok()?, IN_STDIN_END, &[]).to_string()),
        "node.send" => {
            let (id, message) = arg.split_once(' ')?;
            // Only JSON reaches the program (its `process.on('message')` parses it).
            json::parse(message)?;
            Some(give(owner, id.parse().ok()?, IN_MESSAGE, message.as_bytes()).to_string())
        }
        "node.disconnect" => Some(give(owner, arg.trim().parse().ok()?, IN_DISCONNECT, &[]).to_string()),
        "node.kill" => {
            let id: u32 = arg.trim().parse().ok()?;
            if with_queue(|q| q.owner_of(id) == Some(owner))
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

/// Gives program `id` of page `owner` an input; whether it took it (1) or no such program of the page's runs (0).
fn give(owner: Owner, id: u32, kind: i32, bytes: &[u8]) -> u8 {
    let Some(pipes) = crate::jsbridge::node_pipes() else { return 0 };
    if with_queue(|q| q.owner_of(id)) != Some(owner) {
        return 0;
    }
    // SAFETY: the bytes are alive for the call; the bridge copies them.
    (unsafe { (pipes.input)(id, kind, bytes.as_ptr(), bytes.len()) } == 1) as u8
}

fn start(arg: &str, site: Option<&Path>, owner: Owner) -> Result<String, String> {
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
    // (Its callbacks wait for the lock, so nothing of it came yet: it is recorded before it can give or end.)
    guard.get_or_insert_with(Queue::default).running.push((id, owner));
    Ok(format!("{{\"id\":{id}}}"))
}

/// Whether a program of page `owner` has something for it: the host takes it at its next frame.
pub fn pending(owner: Owner) -> bool {
    with_queue(|q| q.items.iter().any(|i| i.0 == owner))
}

/// What page `owner`'s programs gave since the last call, as its `__lily_node` reads it; None when there is nothing.
pub fn take_events(owner: Owner) -> Option<String> {
    let items: Vec<(Owner, u32, Item)> = with_queue(|q| {
        let (mine, others) = std::mem::take(&mut q.items).into_iter().partition(|i| i.0 == owner);
        q.items = others;
        mine
    });
    if items.is_empty() {
        return None;
    }
    let out: Vec<String> = items
        .into_iter()
        .map(|(_, id, item)| match item {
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

/// Ends page `owner`'s programs, when its scripts are dropped (its view destroyed, the page replaced): forgotten at
/// once (what they gave and give, their ends, reach nobody), then stopped. Their ids answer 0 to any page afterwards.
pub fn stop_owned(owner: Owner) {
    let ids: Vec<u32> = with_queue(|q| {
        q.items.retain(|i| i.0 != owner);
        let ids = q.running.iter().filter(|r| r.1 == owner).map(|r| r.0).collect();
        q.running.retain(|r| r.1 != owner);
        ids
    });
    if ids.is_empty() {
        return;
    }
    if std::env::var_os("LF_TRACE_NODE").is_some() {
        eprintln!("node: page {owner} gone, its programs stopped: {ids:?}");
    }
    // (Outside the lock: a program ending calls back into it.)
    if let Some(pipes) = crate::jsbridge::node_pipes() {
        for id in ids {
            // SAFETY: ids of the bridge's (an ended one is ignored).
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
        let page = new_owner();
        assert_eq!(operate("node.available", "", None, page).as_deref(), Some(r#"{"available":false}"#));
        let refused = operate("node.start", r#"{"main":"a.js"}"#, None, page).unwrap();
        assert!(refused.contains("no Node runtime"), "{refused}");
        assert_eq!(operate("node.write", "7 aGk=", None, page).as_deref(), Some("0"));
        assert_eq!(operate("node.send", "7 {}", None, page).as_deref(), Some("0"));
        assert_eq!(operate("node.kill", "7", None, page).as_deref(), Some("1"));
        assert_eq!(operate("node.other", "", None, page), None);
    }

    /// Arguments that are not what an operation takes are refused (None: the page's call answers nothing).
    #[test]
    fn malformed_arguments_are_refused() {
        let page = new_owner();
        assert_eq!(operate("node.write", "7", None, page), None, "no bytes");
        assert_eq!(operate("node.write", "x aGk=", None, page), None, "no id");
        assert_eq!(operate("node.write", "7 not*base64", None, page), None);
        assert_eq!(operate("node.send", "7 {not json", None, page), None, "only JSON reaches a program");
        assert_eq!(operate("node.end", "-1", None, page), None);
        assert_eq!(operate("node.kill", "", None, page), None);
    }

    /// The batch the page reads: kinds by letter, bytes as base64, messages as JSON strings, in order.
    #[test]
    fn the_page_is_given_each_programs_events_in_order() {
        let page = new_owner();
        with_queue(|q| {
            q.items.push((page, 3, Item::Stdout(b"hi".to_vec())));
            q.items.push((page, 3, Item::Message("{\"a\":1}".into())));
            q.items.push((page, 4, Item::Stderr(vec![0xff])));
            q.items.push((page, 3, Item::Disconnected));
            q.items.push((page, 3, Item::Exited(2)));
        });
        assert!(pending(page));
        assert_eq!(take_events(page).unwrap(), r#"[[3,"o","aGk="],[3,"m","{\"a\":1}"],[4,"e","/w=="],[3,"d"],[3,"x",2]]"#);
        assert!(!pending(page));
        assert_eq!(take_events(page), None);
    }

    /// Each page hears its own programs only, reaches its own only, and forgets them when it goes: another view of the
    /// process, or the next page of the same view, finds nothing of them.
    #[test]
    fn a_page_hears_and_reaches_its_own_programs_only_and_they_go_with_it() {
        let (a, b) = (new_owner(), new_owner());
        with_queue(|q| {
            q.running.push((901, a));
            q.running.push((902, b));
            q.items.push((a, 901, Item::Stdout(b"a".to_vec())));
            q.items.push((b, 902, Item::Stdout(b"b".to_vec())));
        });
        assert_eq!(take_events(b).unwrap(), r#"[[902,"o","Yg=="]]"#);
        assert!(pending(a), "b took its own, a's are kept");
        // (Without a bridge, `give` answers 0 before it looks: who owns what is checked through kill's lookup.)
        assert!(with_queue(|q| q.owner_of(901)) == Some(a) && with_queue(|q| q.owner_of(902)) == Some(b));
        stop_owned(a);
        assert!(!pending(a), "what a's programs gave is forgotten with it");
        assert_eq!(with_queue(|q| q.owner_of(901)), None, "its programs are no one's");
        assert_eq!(with_queue(|q| q.owner_of(902)), Some(b), "b's are b's still");
        // A gone program's late output and end reach nobody.
        unsafe { on_output(std::ptr::null_mut(), 901, OUT_STDOUT, b"late".as_ptr(), 4) };
        unsafe { on_exit(std::ptr::null_mut(), 901, 143) };
        assert!(!pending(a) && !pending(b));
        stop_owned(b);
    }
}

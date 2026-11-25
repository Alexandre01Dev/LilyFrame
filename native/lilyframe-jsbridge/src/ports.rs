//! Message ports between the realms of a world that hold no object of each other's: a page and its workers' scopes, a
//! worker and its nested workers (C2, audit 2026-11-25). A worker's realm runs its own copy of the DOM's script on a
//! native DOM of its own; what passes between the realms is a string (a message serialized by 0865-workers.js) through
//! these operations, the realm that asks known by the engine (lilyjs_calling_realm), never by the message.
//!
//! A port is an id (random, 64 bits, as text), owned by one realm, entangled with one other port. The operations:
//! - `lily.port.pair` -> `[a, b]`, two entangled ports owned by the caller.
//! - `lily.port.post` `{"from": a, "transfer": [ids], "tainted": bool, "modules": [tokens]}`, a newline, the message:
//!   queued for `from`'s peer; the caller must own `from` and every port it transfers (they leave it: owned by none until
//!   the message is taken). `tainted` and `modules` are written by the sending realm's bridge, out of the message's text
//!   (the check of lily/wasm-canvas, N2 and N3): whether a bitmap in it may not be read back (the receiving bridge then
//!   taints every bitmap of the message, whatever its text says), and the tokens of the WebAssembly Modules it carries,
//!   parked natively (v8world.rs): a message dropped here (its peer closed, its port closed before it was taken) gives
//!   them back (`take_released`).
//! - `lily.port.take` -> `[[to, [ids transferred], length(, tainted(, [tokens]))], …]`, a newline, the messages one after
//!   the other (`length` UTF-16 units each, as JavaScript counts them): what waits for the ports the caller owns, in
//!   order; the ports transferred are the caller's now.
//! - `lily.port.give` `a`: the caller hands a port it owns to a realm it makes (a worker's own end), owned by none until
//!   that realm takes it with `lily.port.adopt` `a` (an id only the two know).
//! - `lily.port.close` `a`: the port and what waits for it dropped; its peer receives nothing more.
//! - `lily.port.pending` -> how many messages wait for the caller.
//!
//! Bounded: at most 64 MiB and 100 000 messages wait in a world at once; a post beyond that is refused
//! (`DataCloneError`), never queued.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};

const MAX_BYTES: usize = 64 << 20;
const MAX_MESSAGES: usize = 100_000;

struct Port {
    /// The realm that owns it (lilyjs_calling_realm's id), None while it is being transferred or handed over.
    owner: Option<i32>,
    peer: u64,
    handed: bool,
}

struct Message {
    to: u64,
    transfer: Vec<u64>,
    data: String,
    tainted: bool,
    modules: Vec<String>,
}

#[derive(Default)]
pub struct Ports {
    inner: RefCell<Inner>,
}

#[derive(Default)]
struct Inner {
    ports: HashMap<u64, Port>,
    queue: VecDeque<Message>,
    bytes: usize,
    /// The Modules' tokens of the messages dropped since the engine last took them (take_released).
    released: Vec<String>,
}

/// The tokens of the Modules of the messages dropped since the last call: the engine forgets what they parked
/// (v8world.rs).
pub fn take_released(ports: &Ports) -> Vec<String> {
    std::mem::take(&mut ports.inner.borrow_mut().released)
}

/// The ports a realm owns, each with its peer (tests).
#[cfg(test)]
pub fn owned_by(ports: &Ports, realm: i32) -> Vec<(u64, u64)> {
    ports.inner.borrow().ports.iter().filter(|(_, p)| p.owner == Some(realm)).map(|(&id, p)| (id, p.peer)).collect()
}

/// A port's id no other realm can guess (the process's random hasher keys, a counter).
fn fresh_id(inner: &Inner) -> u64 {
    loop {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_usize(inner.ports.len());
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        let id = h.finish() & 0x001F_FFFF_FFFF_FFFF; // (exact in a JavaScript number, though it is passed as text)
        if id != 0 && !inner.ports.contains_key(&id) {
            return id;
        }
    }
}

fn parse_id(text: &str) -> Option<u64> {
    text.trim().trim_matches('"').parse().ok()
}

/// A `lily.port.*` operation from realm `realm`.
pub fn op(ports: &Ports, realm: i32, op: &str, arg: &str) -> Result<String, String> {
    let mut inner = ports.inner.borrow_mut();
    let owned = |inner: &Inner, id: u64| inner.ports.get(&id).is_some_and(|p| p.owner == Some(realm));
    match op {
        "lily.port.pair" => {
            let a = fresh_id(&inner);
            inner.ports.insert(a, Port { owner: Some(realm), peer: 0, handed: false });
            let b = fresh_id(&inner);
            inner.ports.insert(b, Port { owner: Some(realm), peer: a, handed: false });
            inner.ports.get_mut(&a).unwrap().peer = b;
            Ok(format!("[\"{a}\",\"{b}\"]"))
        }
        "lily.port.post" => {
            let (head, data) = arg.split_once('\n').unwrap_or((arg, ""));
            let head = crate::json::Json::parse(head).map_err(|_| "DataCloneError: a malformed message".to_string())?;
            let from = head.get("from").and_then(|v| v.str()).and_then(parse_id).ok_or("InvalidStateError: no port")?;
            if !owned(&inner, from) {
                return Err("InvalidStateError: the port is not this realm's".into());
            }
            let transfer: Vec<u64> = head.get("transfer").map(|t| t.array().iter().filter_map(|v| v.str().and_then(parse_id)).collect()).unwrap_or_default();
            if transfer.iter().any(|&t| t == from || !owned(&inner, t)) {
                return Err("DataCloneError: a port transferred is not this realm's".into());
            }
            if inner.queue.len() >= MAX_MESSAGES || inner.bytes + data.len() > MAX_BYTES {
                return Err("DataCloneError: too many messages wait for the other realms".into());
            }
            let tainted = head.get("tainted").and_then(|v| v.bool()).unwrap_or(false);
            let modules: Vec<String> = head.get("modules").map(|t| t.array().iter().filter_map(|v| v.str().map(str::to_string)).collect()).unwrap_or_default();
            let to = inner.ports[&from].peer;
            if !inner.ports.contains_key(&to) {
                // (Its peer was closed: nothing is delivered, as a browser drops it; its Modules are given back.)
                inner.released.extend(modules);
                return Ok(String::new());
            }
            for t in &transfer {
                if let Some(p) = inner.ports.get_mut(t) {
                    p.owner = None;
                }
            }
            inner.bytes += data.len();
            inner.queue.push_back(Message { to, transfer, data: data.to_string(), tainted, modules });
            Ok(String::new())
        }
        "lily.port.take" => {
            let mut head = Vec::new();
            let mut body = String::new();
            let mut keep = VecDeque::new();
            let queue = std::mem::take(&mut inner.queue);
            for m in queue {
                if inner.ports.get(&m.to).is_some_and(|p| p.owner == Some(realm)) {
                    let mut pairs = Vec::new();
                    for t in &m.transfer {
                        if let Some(p) = inner.ports.get_mut(t) {
                            p.owner = Some(realm);
                            pairs.push(format!("\"{t}\""));
                        }
                    }
                    inner.bytes -= m.data.len();
                    let mut entry = format!("[\"{}\",[{}],{}", m.to, pairs.join(","), m.data.encode_utf16().count());
                    if m.tainted || !m.modules.is_empty() {
                        entry.push_str(if m.tainted { ",true" } else { ",false" });
                    }
                    if !m.modules.is_empty() {
                        let tokens: Vec<String> = m.modules.iter().map(|t| crate::json::quote(t)).collect();
                        entry.push_str(&format!(",[{}]", tokens.join(",")));
                    }
                    entry.push(']');
                    head.push(entry);
                    body.push_str(&m.data);
                } else {
                    keep.push_back(m);
                }
            }
            inner.queue = keep;
            if head.is_empty() {
                return Ok(String::new());
            }
            Ok(format!("[{}]\n{body}", head.join(",")))
        }
        "lily.port.give" => {
            let id = parse_id(arg).ok_or("InvalidStateError: no port")?;
            if !owned(&inner, id) {
                return Err("InvalidStateError: the port is not this realm's".into());
            }
            let p = inner.ports.get_mut(&id).unwrap();
            p.owner = None;
            p.handed = true;
            Ok(String::new())
        }
        "lily.port.adopt" => {
            let id = parse_id(arg).ok_or("InvalidStateError: no port")?;
            match inner.ports.get_mut(&id) {
                Some(p) if p.handed && p.owner.is_none() => {
                    p.owner = Some(realm);
                    p.handed = false;
                    Ok(String::new())
                }
                _ => Err("InvalidStateError: the port was not handed to this realm".into()),
            }
        }
        "lily.port.close" => {
            let id = parse_id(arg).ok_or("InvalidStateError: no port")?;
            if owned(&inner, id) {
                inner.ports.remove(&id);
                let mut freed = 0;
                let mut released = Vec::new();
                inner.queue.retain_mut(|m| {
                    let keep = m.to != id;
                    if !keep {
                        freed += m.data.len();
                        released.append(&mut m.modules);
                    }
                    keep
                });
                inner.bytes -= freed;
                inner.released.append(&mut released);
            }
            Ok(String::new())
        }
        "lily.port.pending" => {
            let n = inner.queue.iter().filter(|m| inner.ports.get(&m.to).is_some_and(|p| p.owner == Some(realm))).count();
            Ok(n.to_string())
        }
        _ => Err(format!("NotSupportedError: no bridge operation {op}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str) -> (String, String) {
        let v: Vec<&str> = text.trim_matches(['[', ']']).split(',').map(|s| s.trim_matches('"')).collect();
        (v[0].to_string(), v[1].to_string())
    }

    #[test]
    fn messages_go_to_the_realm_owning_the_peer_and_a_realm_cannot_post_from_or_take_anothers_ports() {
        let ports = Ports::default();
        let (page, worker) = (0, 3);
        let (a, b) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &b).unwrap();
        assert!(op(&ports, 5, "lily.port.post", &format!("{{\"from\":\"{b}\"}}\nhi")).is_err(), "not adopted yet");
        op(&ports, worker, "lily.port.adopt", &b).unwrap();
        assert!(op(&ports, 5, "lily.port.adopt", &b).is_err(), "adopted once");
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nhello é")).unwrap();
        assert_eq!(op(&ports, page, "lily.port.take", "").unwrap(), "", "the page owns not b");
        assert_eq!(op(&ports, worker, "lily.port.pending", "").unwrap(), "1");
        assert_eq!(op(&ports, worker, "lily.port.take", "").unwrap(), format!("[[\"{b}\",[],7]]\nhello é"));
        // Another realm cannot post from a port it does not own, nor transfer one.
        assert!(op(&ports, 7, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nforged")).is_err());
        let (c, d) = ids(&op(&ports, worker, "lily.port.pair", "").unwrap());
        assert!(op(&ports, worker, "lily.port.post", &format!("{{\"from\":\"{b}\",\"transfer\":[\"{a}\"]}}\nx")).is_err(), "a is the page's");
        // A port transferred with a message becomes the taker's.
        op(&ports, worker, "lily.port.post", &format!("{{\"from\":\"{b}\",\"transfer\":[\"{d}\"]}}\nport")).unwrap();
        assert!(op(&ports, worker, "lily.port.post", &format!("{{\"from\":\"{d}\"}}\nx")).is_err(), "d left the worker");
        assert_eq!(op(&ports, page, "lily.port.take", "").unwrap(), format!("[[\"{a}\",[\"{d}\"],4]]\nport"));
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{d}\"}}\nback")).unwrap();
        assert_eq!(op(&ports, worker, "lily.port.take", "").unwrap(), format!("[[\"{c}\",[],4]]\nback"));
        // Closed: nothing more for it.
        op(&ports, worker, "lily.port.close", &b).unwrap();
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nlost")).unwrap();
        assert_eq!(op(&ports, worker, "lily.port.take", "").unwrap(), "");
    }

    /// N2 and N3 of the check of lily/wasm-canvas: a message's taint and its Modules' tokens go beside it, as the
    /// sending bridge wrote them, and the tokens come back (take_released) when the message is dropped: its peer closed
    /// when it is posted, or its port closed before it was taken.
    #[test]
    fn a_messages_taint_and_modules_go_beside_it_and_come_back_when_it_is_dropped() {
        let ports = Ports::default();
        let (page, worker) = (0, 3);
        let (a, b) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &b).unwrap();
        op(&ports, worker, "lily.port.adopt", &b).unwrap();
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\",\"tainted\":true,\"modules\":[\"t1\"]}}\nhi")).unwrap();
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\",\"tainted\":false}}\nok")).unwrap();
        assert_eq!(op(&ports, worker, "lily.port.take", "").unwrap(), format!("[[\"{b}\",[],2,true,[\"t1\"]],[\"{b}\",[],2]]\nhiok"));
        assert!(take_released(&ports).is_empty(), "taken: nothing to give back");
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\",\"modules\":[\"t2\",\"t3\"]}}\nwaits")).unwrap();
        op(&ports, worker, "lily.port.close", &b).unwrap();
        assert_eq!(take_released(&ports), ["t2", "t3"]);
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\",\"modules\":[\"t4\"]}}\nlost")).unwrap();
        assert_eq!(take_released(&ports), ["t4"]);
        assert!(take_released(&ports).is_empty());
    }
}

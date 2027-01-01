//! Message ports between realms that hold no object of each other's: a page and its workers' scopes, a worker and its
//! nested workers (C2, audit 2026-11-25). A worker runs in a world of its own on a thread of its own (workers.rs): its
//! copy of the DOM's script on a native DOM of its own; what passes between the realms is a string (a message serialized
//! by 0865-workers.js) through these operations, the realm that asks known by the engine (lilyjs_calling_realm) and its
//! world by the bridge, never by the message.
//!
//! The ports of a page's world and of the workers it makes (and theirs) are one table, a `Hub`, shared by those worlds
//! only (and by its iframes' pages' worlds, with theirs, when the host makes them in it: lfjs_new_in_port_hub) and locked: each world's thread posts and takes there. A port is an id (random, 53 bits, as text), owned by one
//! realm of one world, entangled with one other port. A message posted to a port of another world wakes that world's
//! thread (its `Waker`: a worker's thread waiting for its next task, or the host's loop for a page). The operations:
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
//!   that realm takes it with `lily.port.adopt` `a` (an id only the two know; only the worlds of the hub can adopt).
//! - `lily.port.close` `a`: the port and what waits for it dropped; its peer receives nothing more.
//! - `lily.port.pending` -> how many messages wait for the caller.
//!
//! Bounded: at most 64 MiB and 100 000 messages wait in a hub at once; a post beyond that is refused
//! (`DataCloneError`), never queued.

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::sync::{Arc, Mutex};

const MAX_BYTES: usize = 64 << 20;
const MAX_MESSAGES: usize = 100_000;

/// A realm of a world: the world's id (World::id, never reused) and the realm's id in it (lilyjs_calling_realm's).
pub type Owner = (u64, i32);

/// Wakes a world's thread (thread-safe): a message, or a request of one of its workers, waits for it.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

struct Port {
    /// The realm that owns it, None while it is being transferred or handed over.
    owner: Option<Owner>,
    peer: u64,
    handed: bool,
    /// The realm that handed it over, while no realm has adopted it: it may still close it (a Worker terminated before
    /// its world was asked for; the security audit of 2026-11-25, W4).
    giver: Option<Owner>,
}

struct Message {
    to: u64,
    transfer: Vec<u64>,
    data: String,
    tainted: bool,
    modules: Vec<String>,
}

/// The ports of a page's world and of its workers' worlds.
pub struct Hub {
    /// What the hub is known by (never reused, and apart from the worlds' ids): Web Crypto keys in transit from one of
    /// its worlds to another are stored under it (crypto/mod.rs, `transit`).
    pub id: u64,
    inner: Mutex<Inner>,
    wakers: Mutex<HashMap<u64, Waker>>,
    /// The workers alive under the page (workers.rs: at most MAX_WORKERS).
    pub live_workers: std::sync::atomic::AtomicUsize,
    /// The page's worlds sharing it (not their workers'): the one that made it, and its iframes' pages that joined it
    /// (lfjs_new_in_port_hub). What is in transit between them is let go when the last one goes (lib.rs's lfjs_free).
    pages: std::sync::atomic::AtomicUsize,
}

static NEXT_HUB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Default for Hub {
    fn default() -> Hub {
        Hub {
            // (High bits set: never a world's id, which counts from 1.)
            id: (1 << 62) | NEXT_HUB.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            inner: Mutex::default(),
            wakers: Mutex::default(),
            live_workers: std::sync::atomic::AtomicUsize::new(0),
            pages: std::sync::atomic::AtomicUsize::new(1),
        }
    }
}

/// The hubs a host asked for by id (`lfjs_port_hub`), to make its iframes' pages' worlds in their page's
/// (`lfjs_new_in_port_hub`):
/// held weakly, a hub goes with its last world.
static HUBS: Mutex<Vec<(u64, std::sync::Weak<Hub>)>> = Mutex::new(Vec::new());

/// The hub known by `id` from then on (its dead neighbours forgotten).
pub fn register(hub: &Arc<Hub>) {
    let mut hubs = HUBS.lock().unwrap_or_else(|e| e.into_inner());
    hubs.retain(|(_, w)| w.strong_count() > 0);
    if !hubs.iter().any(|(id, _)| *id == hub.id) {
        hubs.push((hub.id, Arc::downgrade(hub)));
    }
}

/// The live hub registered under `id`.
pub fn find(id: u64) -> Option<Arc<Hub>> {
    HUBS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(h, _)| *h == id).and_then(|(_, w)| w.upgrade())
}

/// A world's view of its hub (its slot): a page's world makes one; a worker's world shares the one of the world that
/// made it (workers.rs).
#[derive(Default)]
pub struct Ports {
    pub hub: Arc<Hub>,
}

impl Ports {
    pub fn shared(hub: Arc<Hub>) -> Ports {
        Ports { hub }
    }
}

impl Hub {
    /// Another world of the page shares it (an iframe's page): its ports and the page's are one table, a port posted
    /// from one to the other adopted there (the HTML standard's postMessage between a window and its frames).
    pub fn join_page(&self) {
        self.pages.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }

    /// One of the page's worlds goes: true when it was the last (what is in transit between them can go).
    pub fn leave_page(&self) -> bool {
        self.pages.fetch_sub(1, std::sync::atomic::Ordering::AcqRel) <= 1
    }

    /// How world `world` is woken when a message arrives for one of its realms (none: it looks when it pumps).
    pub fn set_waker(&self, world: u64, waker: Option<Waker>) {
        let mut wakers = self.wakers.lock().unwrap_or_else(|e| e.into_inner());
        match waker {
            Some(w) => {
                wakers.insert(world, w.clone());
                // (What came for it before it could be woken.)
                drop(wakers);
                if self.pending_for(world) > 0 {
                    w();
                }
            }
            None => {
                wakers.remove(&world);
            }
        }
    }

    fn wake(&self, world: u64) {
        let waker = self.wakers.lock().unwrap_or_else(|e| e.into_inner()).get(&world).cloned();
        if let Some(w) = waker {
            w();
        }
    }

    /// How many messages wait for any realm of world `world` (the host's loop: whether the page has news).
    pub fn pending_for(&self, world: u64) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.queue.iter().filter(|m| inner.ports.get(&m.to).and_then(|p| p.owner).is_some_and(|o| o.0 == world)).count()
    }

    /// A port handed to a realm that never adopted it closed, with what was posted to it (a worker ended before its
    /// scope started, or refused: nobody would ever take what its page posted there, 1 MiB a worker made and
    /// terminated at once until the hub was full; the security audit of 2026-11-25, W4). One adopted meanwhile is its
    /// owner's: left alone.
    pub fn close_unadopted(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.ports.get(&id).is_some_and(|p| p.handed && p.owner.is_none()) {
            close_port(&mut inner, id);
        }
    }

    /// How many ports realms of other worlds than `world` own or wait to adopt, and the bytes waiting in the hub (tests).
    #[cfg(test)]
    pub fn others_and_bytes(&self, world: u64) -> (usize, usize) {
        let inner = self.inner.lock().unwrap();
        (inner.ports.values().filter(|p| p.owner.is_none_or(|o| o.0 != world)).count(), inner.bytes)
    }

    /// Realm `realm` of one of the worlds `from` is a page of its own from now on, world `to`: its ports are that one's, and what waits for
    /// them. (An iframe's empty page that its page wrote in: a worker its script had made was never heard.)
    pub fn moves(&self, realm: i32, from: &[u64], to: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for port in inner.ports.values_mut() {
            for owner in [&mut port.owner, &mut port.giver].into_iter().flatten() {
                if owner.1 == realm && from.contains(&owner.0) {
                    owner.0 = to;
                }
            }
        }
    }

    /// Every port a world's realms own closed, and what waits for them dropped (the world is gone).
    pub fn forget_world(&self, world: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let gone: Vec<u64> = inner.ports.iter().filter(|(_, p)| p.owner.is_some_and(|o| o.0 == world)).map(|(&id, _)| id).collect();
        for id in gone {
            close_port(&mut inner, id);
        }
        drop(inner);
        self.set_waker(world, None);
    }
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
    std::mem::take(&mut ports.hub.inner.lock().unwrap_or_else(|e| e.into_inner()).released)
}

/// The ports a realm owns, each with its peer (tests).
#[cfg(test)]
pub fn owned_by(ports: &Ports, realm: Owner) -> Vec<(u64, u64)> {
    ports.hub.inner.lock().unwrap().ports.iter().filter(|(_, p)| p.owner == Some(realm)).map(|(&id, p)| (id, p.peer)).collect()
}

/// The realm that owns a port, when one does (tests).
#[cfg(test)]
pub fn owner_of(ports: &Ports, id: u64) -> Option<Owner> {
    ports.hub.inner.lock().unwrap().ports.get(&id).and_then(|p| p.owner)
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

/// A port closed: what waited for it dropped, the Modules of those messages given back (`take_released`).
fn close_port(inner: &mut Inner, id: u64) {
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

/// A `lily.port.*` operation from realm `realm` (its world and its id).
pub fn op(ports: &Ports, realm: Owner, op: &str, arg: &str) -> Result<String, String> {
    let hub = &ports.hub;
    let mut inner = hub.inner.lock().unwrap_or_else(|e| e.into_inner());
    let owned = |inner: &Inner, id: u64| inner.ports.get(&id).is_some_and(|p| p.owner == Some(realm));
    match op {
        "lily.port.pair" => {
            let a = fresh_id(&inner);
            inner.ports.insert(a, Port { owner: Some(realm), peer: 0, handed: false, giver: None });
            let b = fresh_id(&inner);
            inner.ports.insert(b, Port { owner: Some(realm), peer: a, handed: false, giver: None });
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
            let Some(receiver) = inner.ports.get(&to).map(|p| p.owner) else {
                // (Its peer was closed: nothing is delivered, as a browser drops it; its Modules are given back.)
                inner.released.extend(modules);
                return Ok(String::new());
            };
            for t in &transfer {
                if let Some(p) = inner.ports.get_mut(t) {
                    p.owner = None;
                }
            }
            inner.bytes += data.len();
            inner.queue.push_back(Message { to, transfer, data: data.to_string(), tainted, modules });
            drop(inner);
            // The receiving world's thread woken (not this one's: it takes its own at its next pump).
            if let Some((world, _)) = receiver.filter(|o| o.0 != realm.0) {
                hub.wake(world);
            }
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
            p.giver = Some(realm);
            Ok(String::new())
        }
        "lily.port.adopt" => {
            let id = parse_id(arg).ok_or("InvalidStateError: no port")?;
            match inner.ports.get_mut(&id) {
                Some(p) if p.handed && p.owner.is_none() => {
                    p.owner = Some(realm);
                    p.handed = false;
                    p.giver = None;
                    // What was posted to it before (the page's first messages to its worker) wakes its new owner.
                    let waiting = inner.queue.iter().any(|m| m.to == id);
                    drop(inner);
                    if waiting {
                        hub.wake(realm.0);
                    }
                    Ok(String::new())
                }
                _ => Err("InvalidStateError: the port was not handed to this realm".into()),
            }
        }
        "lily.port.close" => {
            let id = parse_id(arg).ok_or("InvalidStateError: no port")?;
            // (Its owner's to close; or, handed over and adopted by no realm yet, the realm's that handed it.)
            let handed_back = inner.ports.get(&id).is_some_and(|p| p.handed && p.owner.is_none() && p.giver == Some(realm));
            if owned(&inner, id) || handed_back {
                close_port(&mut inner, id);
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
        // The page's realm, a worker's (another world), and realms of neither.
        let (page, worker) = ((1, 0), (2, 0));
        let (a, b) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &b).unwrap();
        assert!(op(&ports, (3, 0), "lily.port.post", &format!("{{\"from\":\"{b}\"}}\nhi")).is_err(), "not adopted yet");
        op(&ports, worker, "lily.port.adopt", &b).unwrap();
        assert!(op(&ports, (3, 0), "lily.port.adopt", &b).is_err(), "adopted once");
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nhello é")).unwrap();
        assert_eq!(op(&ports, page, "lily.port.take", "").unwrap(), "", "the page owns not b");
        assert_eq!(op(&ports, worker, "lily.port.pending", "").unwrap(), "1");
        assert_eq!(ports.hub.pending_for(2), 1);
        assert_eq!(op(&ports, (2, 5), "lily.port.take", "").unwrap(), "", "another realm of the worker's world");
        assert_eq!(op(&ports, worker, "lily.port.take", "").unwrap(), format!("[[\"{b}\",[],7]]\nhello é"));
        // Another realm cannot post from a port it does not own, nor transfer one; nor can a realm of the same id in
        // another world.
        assert!(op(&ports, (1, 7), "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nforged")).is_err());
        assert!(op(&ports, (9, 0), "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nforged")).is_err());
        let (c, d) = ids(&op(&ports, worker, "lily.port.pair", "").unwrap());
        assert!(op(&ports, worker, "lily.port.post", &format!("{{\"from\":\"{b}\",\"transfer\":[\"{a}\"]}}\nx")).is_err(), "a is the page's");
        // A port transferred with a message becomes the taker's.
        op(&ports, worker, "lily.port.post", &format!("{{\"from\":\"{b}\",\"transfer\":[\"{d}\"]}}\nport")).unwrap();
        assert!(op(&ports, worker, "lily.port.post", &format!("{{\"from\":\"{d}\"}}\nx")).is_err(), "d left the worker");
        // (In transit, it is no one's to adopt: only a port handed over by `give` is.)
        assert!(op(&ports, (3, 0), "lily.port.adopt", &d).is_err(), "a port in transit adopted");
        assert!(op(&ports, worker, "lily.port.adopt", &d).is_err(), "a port in transit adopted by its sender");
        assert_eq!(op(&ports, page, "lily.port.take", "").unwrap(), format!("[[\"{a}\",[\"{d}\"],4]]\nport"));
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{d}\"}}\nback")).unwrap();
        assert_eq!(op(&ports, worker, "lily.port.take", "").unwrap(), format!("[[\"{c}\",[],4]]\nback"));
        // Closed: nothing more for it.
        op(&ports, worker, "lily.port.close", &b).unwrap();
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nlost")).unwrap();
        assert_eq!(op(&ports, worker, "lily.port.take", "").unwrap(), "");
    }

    /// A port handed over that no realm has adopted yet is still the realm's that handed it, to close (a Worker
    /// terminated before its world was asked for; the security audit of 2026-11-25, W4): not another realm's, though it
    /// names it; closed, it cannot be adopted, and what was posted to it is dropped. One adopted is its owner's alone.
    #[test]
    fn a_port_handed_over_and_not_adopted_is_closed_by_the_realm_that_handed_it_only() {
        let ports = Ports::default();
        let (page, frame, worker) = ((1, 0), (1, 4), (2, 0));
        let (a, b) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &b).unwrap();
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\",\"modules\":[\"t1\"]}}\nwaits")).unwrap();
        // Another realm, of the same world or not, closes nothing.
        op(&ports, frame, "lily.port.close", &b).unwrap();
        op(&ports, worker, "lily.port.close", &b).unwrap();
        assert_eq!(ports.hub.others_and_bytes(0).1, 5, "the message still waits");
        // The realm that handed it does: the message dropped (its Modules given back), no adoption after.
        op(&ports, page, "lily.port.close", &b).unwrap();
        assert_eq!(ports.hub.others_and_bytes(0).1, 0);
        assert_eq!(take_released(&ports), ["t1"]);
        assert!(op(&ports, worker, "lily.port.adopt", &b).is_err(), "a port closed by the realm that handed it, adopted");
        // Adopted: the realm that handed it closes it no more.
        let (c, d) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &d).unwrap();
        op(&ports, worker, "lily.port.adopt", &d).unwrap();
        op(&ports, page, "lily.port.close", &d).unwrap();
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{c}\"}}\nhi")).unwrap();
        assert_eq!(op(&ports, worker, "lily.port.pending", "").unwrap(), "1", "a port adopted, closed by the realm that had handed it");
        // close_unadopted (a worker's thread ended without adopting): the same, and nothing of an adopted one.
        let (e, g) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &g).unwrap();
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{e}\"}}\nwaits")).unwrap();
        ports.hub.close_unadopted(d.parse().unwrap());
        assert_eq!(op(&ports, worker, "lily.port.pending", "").unwrap(), "1");
        ports.hub.close_unadopted(g.parse().unwrap());
        assert!(op(&ports, worker, "lily.port.adopt", &g).is_err());
        assert_eq!(ports.hub.others_and_bytes(0).1, 2, "only the adopted port's message waits");
    }

    #[test]
    fn a_message_to_another_worlds_port_wakes_that_world_and_a_world_gone_leaves_no_port() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let ports = Ports::default();
        let woken = Arc::new(AtomicUsize::new(0));
        let w = woken.clone();
        ports.hub.set_waker(
            2,
            Some(Arc::new(move || {
                w.fetch_add(1, Ordering::SeqCst);
            })),
        );
        let (page, worker) = ((1, 0), (2, 0));
        let (a, b) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &b).unwrap();
        // Posted before the worker adopted its end: its adoption wakes it.
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nearly")).unwrap();
        assert_eq!(woken.load(Ordering::SeqCst), 0);
        op(&ports, worker, "lily.port.adopt", &b).unwrap();
        assert_eq!(woken.load(Ordering::SeqCst), 1);
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nlater")).unwrap();
        assert_eq!(woken.load(Ordering::SeqCst), 2);
        // The worker posting to the page wakes no one here (the page has no waker); its own posts never wake itself.
        op(&ports, worker, "lily.port.post", &format!("{{\"from\":\"{b}\"}}\nto the page")).unwrap();
        assert_eq!(woken.load(Ordering::SeqCst), 2);
        assert_eq!(ports.hub.pending_for(1), 1);
        // The worker's world gone: its port closed, what waited for it dropped, its waker forgotten.
        ports.hub.forget_world(2);
        assert_eq!(ports.hub.pending_for(2), 0);
        op(&ports, page, "lily.port.post", &format!("{{\"from\":\"{a}\"}}\nlost")).unwrap();
        assert_eq!(woken.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn ports_are_shared_by_threads_without_losing_a_message() {
        let ports = Arc::new(Ports::default());
        let (page, worker) = ((1, 0), (2, 0));
        let (a, b) = ids(&op(&ports, page, "lily.port.pair", "").unwrap());
        op(&ports, page, "lily.port.give", &b).unwrap();
        op(&ports, worker, "lily.port.adopt", &b).unwrap();
        let p = ports.clone();
        let poster = std::thread::spawn(move || {
            for i in 0..2000 {
                op(&p, worker, "lily.port.post", &format!("{{\"from\":\"{b}\"}}\n{i}")).unwrap();
            }
        });
        let mut got = 0;
        while got < 2000 {
            let taken = op(&ports, page, "lily.port.take", "").unwrap();
            if let Some((head, _)) = taken.split_once('\n') {
                got += head.matches(&format!("[\"{a}\"")).count();
            }
        }
        poster.join().unwrap();
        assert_eq!(got, 2000);
    }

    /// N2 and N3 of the check of lily/wasm-canvas: a message's taint and its Modules' tokens go beside it, as the
    /// sending bridge wrote them, and the tokens come back (take_released) when the message is dropped: its peer closed
    /// when it is posted, or its port closed before it was taken.
    #[test]
    fn a_messages_taint_and_modules_go_beside_it_and_come_back_when_it_is_dropped() {
        let ports = Ports::default();
        let (page, worker) = ((1, 0), (1, 3));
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

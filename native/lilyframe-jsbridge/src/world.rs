//! A world's native side: what its host granted (`caps.rs`) and the bridge's own host operations, answered here before
//! the host is asked. `lfjs_new` gives the engine `shim` as the host callback, with a `World` as its user pointer; the
//! host's own callback and pointer are kept in it and called for every other operation, so a host sees nothing new.
//!
//! The bridge's operations, by the prefix of their name (`native_op`; the host never receives them):
//! - `lily.*`: `lily.capabilities` (the grants as JSON; reading them seals them; a worker's or an iframe's realm reads
//!   none), `lily.port.*` (the message ports between realms that share no object: `ports.rs`).
//! - `net.*`: the network (`net/`): fetch, XMLHttpRequest and WebSocket over the system's HTTP stack.
//!
//! Every other operation is checked first (`trust.rs`: the capabilities of the realm asking, the user's gesture) and
//! then given to the host.
//!
//! A module of the bridge that needs state of its own per world (the network's requests, a store) keeps it in
//! `World::slot::<T>()`, made on first use and dropped with the world, rather than adding a field here.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::caps::Capabilities;
use crate::{Lfjs, LfjsHost};

pub struct World {
    /// What the world is known by in the bridge's tables (Web Crypto's keys and jobs): never reused, unlike its
    /// engine's address, which a world made on another thread may get as soon as this one is freed (the integration's
    /// F3-e: `lfjs_set_capabilities` gave -2 to such a world, which had found the freed one's World by its address).
    pub id: u64,
    host: LfjsHost,
    user: *mut c_void,
    caps: RefCell<Capabilities>,
    /// The page's scripts read the grants: they no longer change.
    sealed: Cell<bool>,
    slots: RefCell<Vec<Box<dyn Any>>>,
    /// The engine's world, for a module that calls back into it (none yet).
    pub js: Cell<*mut Lfjs>,
    /// The user's last gesture, as the host gave it (`__lily_event`, trust.rs), and whether the call in progress is the
    /// user's own paste or copy.
    pub activation_at: Cell<Option<std::time::Instant>>,
    pub paste: Cell<bool>,
    pub copy: Cell<bool>,
    /// The page is one from the web whose network is its app's main process (the host's `__lily_load` says `network`
    /// for an http(s) address, lilyframe-host's electron.rs): its navigations to the web stay in the app (trust.rs).
    pub network_page: Cell<bool>,
    /// Such a page's origin, from the address the host gave (`null`: an opaque one): what its requests of the bridge's
    /// own network are from, and CORS's to let through (net/cors.rs). None for any other page, and for a
    /// window whose app turned web security off.
    pub web_origin: RefCell<Option<String>>,
    /// The Content-Security-Policies it is held to, as the host said them with the page (`policies`; net/csp.rs).
    pub policies: RefCell<crate::net::csp::Policies>,
    /// A worker's world (workers.rs): what links it to the world that made it, on another thread; None for a page's.
    /// Its realm is a worker's (`crate::calling_realm`): trust.rs checks it as one, and it is granted nothing.
    pub link: RefCell<Option<std::sync::Arc<crate::workers::Link>>>,
    /// While this world's thread serves a request of one of its workers (workers.rs): the realm that asks, as the host
    /// reads it (`lfjs_calling_realm`: a worker's), and the host's answer (`lfjs_result`), kept for the worker.
    pub serving: Cell<Option<(i32, i32)>>,
    /// Whether that worker's origin is opaque whatever its page's (`trust::REALM_WORKER_APART`).
    pub serving_apart: Cell<bool>,
    pub served: RefCell<Option<String>>,
    /// The engine's memory limit and stack size the world was made with (the limit as a grant raised it): its workers
    /// get the same.
    pub limits: Cell<(usize, usize)>,
    /// The memory it shares with its page's other worlds against one limit (memory.rs): a page's own, a worker's its
    /// page's. Set before its engine is made (`new_world`, a worker's setup) and never replaced after: the engine's
    /// allocator holds it by its address.
    pub memory: RefCell<std::sync::Arc<crate::memory::Family>>,
    /// The world's own page's World, for an iframe's page that lives in the same engine's world (`lfjs_new_page`); null for
    /// a world's own page.
    pub first: Cell<*const World>,
    /// Those iframes' pages, by their numbers (the world's own page's alone keeps them).
    pub pages: RefCell<Vec<(c_int, *mut World)>>,
    /// The page is gone (`let_go`): its scripts that still run, held by another page of its world, ask the host nothing.
    pub left: Cell<bool>,
    /// How deep the host's entries into the world are (`lfjs_call`, `lfjs_run_jobs`): a worker's requests are served at
    /// the outermost only, never inside a host call.
    pub entries: Cell<u32>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl World {
    pub fn new(host: LfjsHost, user: *mut c_void) -> *mut World {
        // Nothing until the host declares (the environment's override only narrows a declaration: `declare`).
        Box::into_raw(Box::new(World {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            host,
            user,
            caps: RefCell::new(Capabilities::default()),
            sealed: Cell::new(false),
            slots: RefCell::new(Vec::new()),
            js: Cell::new(std::ptr::null_mut()),
            activation_at: Cell::new(None),
            paste: Cell::new(false),
            copy: Cell::new(false),
            network_page: Cell::new(false),
            web_origin: RefCell::new(None),
            policies: Default::default(),
            link: RefCell::new(None),
            serving: Cell::new(None),
            serving_apart: Cell::new(false),
            served: RefCell::new(None),
            limits: Cell::new((0, 0)),
            memory: RefCell::new(crate::memory::Family::new(0)),
            first: Cell::new(std::ptr::null()),
            pages: RefCell::new(Vec::new()),
            left: Cell::new(false),
            entries: Cell::new(0),
        }))
    }

    /// The World of its engine's world's own page, when this is an iframe's page in it.
    pub fn beside(&self) -> Option<&'static World> {
        // SAFETY: the world's own page's World goes after the pages' (`free_world`).
        unsafe { self.first.get().as_ref() }
    }

    /// Whether this is a worker's world (workers.rs).
    pub fn is_worker(&self) -> bool {
        self.link.borrow().is_some()
    }

    /// Calls the host's callback for `op` as the engine would (workers.rs serves a worker's request this way).
    pub fn call_host(&self, js: *mut Lfjs, op: &str, arg: &[u8]) -> c_int {
        match self.host {
            // SAFETY: the host's callback with its own pointer, as it gave them to lfjs_new; (pointer, length) pairs.
            Some(host) => unsafe { host(self.user, js, op.as_ptr().cast(), op.len(), arg.as_ptr().cast(), arg.len()) },
            None => 0,
        }
    }

    /// Keeps its engine's pointer (the engine keeps the world as its user pointer: `of`).
    pub fn register(world: *mut World, js: *mut Lfjs) {
        // SAFETY: a live world made by `new`.
        unsafe { (*world).js.set(js) };
    }

    /// The world of an engine's pointer: the engine's own user pointer, the World `lfjs_new` gave it. No table by
    /// address: a world made at the address of one just freed never meets the freed one's World.
    pub fn of(js: *mut Lfjs) -> Option<&'static World> {
        if js.is_null() {
            return None;
        }
        // SAFETY: every engine world is made by lfjs_new with its World as the user pointer, which lives until
        // lfjs_free has freed the engine's world (`take`, `release`); the host never uses `js` after.
        let w = unsafe { crate::lilyjs_user(js) } as *const World;
        (!w.is_null()).then(|| unsafe { &*w })
    }

    /// The world of an engine's pointer, taken before the engine's world is freed (`lfjs_free`), released after it.
    pub fn take(js: *mut Lfjs) -> *mut World {
        if js.is_null() { std::ptr::null_mut() } else { unsafe { crate::lilyjs_user(js) as *mut World } }
    }

    /// Drops a world taken (its engine's world freed: nothing calls back into it any more).
    pub fn release(world: *mut World) {
        if !world.is_null() {
            // SAFETY: made by `new`; its engine is gone, so no one else holds it.
            drop(unsafe { Box::from_raw(world) });
        }
    }

    /// Drops a world that never got an engine.
    pub fn discard(world: *mut World) {
        // SAFETY: made by `new`, not registered.
        drop(unsafe { Box::from_raw(world) });
    }

    pub fn caps(&self) -> std::cell::Ref<'_, Capabilities> {
        self.caps.borrow()
    }

    /// A capability the bridge takes away after the host declared it (`Capabilities::withdraw`): whether it was granted.
    pub fn withdraw(&self, name: &str) -> bool {
        self.caps.borrow_mut().withdraw(name)
    }

    /// Tests only: capabilities granted after the seal, as no host can (a guard's test with the other guard taken away).
    #[cfg(test)]
    pub fn declare_after_seal_for_tests(&self, text: &str) {
        self.caps.borrow_mut().merge(Capabilities::parse(text).expect("capabilities"));
    }

    /// The host's declaration (`lfjs_set_capabilities`): 0 taken, -1 malformed, -2 too late (sealed).
    pub fn declare(&self, text: &str) -> c_int {
        if self.sealed.get() {
            return -2;
        }
        let env = std::env::var_os("LFJS_CAPABILITIES").and_then(|t| t.into_string().ok());
        match Capabilities::parse(text) {
            Ok(mut declared) => {
                restrict_by_override(&mut declared, env.as_deref());
                *self.caps.borrow_mut() = declared;
                // (`capability scripts memory=…`: the world's and its workers' limit raised.)
                crate::memory::apply(self);
                0
            }
            Err(e) => {
                eprintln!("lilyframe_jsbridge: capabilities refused: {e}");
                -1
            }
        }
    }

    /// No declaration is taken any more (audit F8): from the first entry point the host calls (eval, call), or the first
    /// operation of the bridge's own a script makes.
    pub fn seal(&self) {
        self.sealed.set(true);
    }

    /// A module's state in this world, made on first use, dropped with the world.
    pub fn slot<T: Default + 'static>(&self) -> &T {
        {
            let slots = self.slots.borrow();
            if let Some(s) = slots.iter().find_map(|s| s.downcast_ref::<T>()) {
                // SAFETY: a slot's box is never removed nor replaced while the world lives: its contents stay put when the
                // vector grows.
                return unsafe { &*(s as *const T) };
            }
        }
        let boxed: Box<dyn Any> = Box::new(T::default());
        let p = boxed.downcast_ref::<T>().unwrap() as *const T;
        self.slots.borrow_mut().push(boxed);
        // SAFETY: as above.
        unsafe { &*p }
    }

    /// A module's state given before its first use (a worker's world shares the ports of the world that made it):
    /// ignored when the slot is made already.
    pub fn put_slot<T: 'static>(&self, value: T) {
        let mut slots = self.slots.borrow_mut();
        if !slots.iter().any(|s| s.is::<T>()) {
            slots.push(Box::new(value));
        }
    }

    /// The modules' states, out of a world that uses them no more.
    pub fn take_slots(&self) -> Vec<Box<dyn Any>> {
        self.slots.try_borrow_mut().map(|mut slots| std::mem::take(&mut *slots)).unwrap_or_default()
    }

    /// A module's state if it was made (none made here).
    pub fn slot_if_made<T: 'static>(&self) -> Option<&T> {
        let slots = self.slots.borrow();
        let p = slots.iter().find_map(|s| s.downcast_ref::<T>())? as *const T;
        // SAFETY: as in `slot`.
        Some(unsafe { &*p })
    }

    /// The bridge's own operations, asked by realm `realm` of kind `kind`: None when `op` is the host's.
    fn native_op(&self, realm: i32, kind: i32, op: &str, arg: &str, body: crate::net::Body) -> Option<Result<String, String>> {
        let (prefix, _) = op.split_once('.')?;
        if prefix == "lily" || prefix == "net" {
            self.seal();
        }
        match prefix {
            "lily" => Some(match op {
                // A worker's or an iframe's realm is granted nothing (trust.rs): what it reads says so.
                "lily.capabilities" if kind != crate::trust::REALM_MAIN => Ok("{}".into()),
                "lily.capabilities" => {
                    self.sealed.set(true);
                    Ok(self.caps.borrow().to_json())
                }
                // Whether a text of the page's markup is run: why not, for its console, '' when it is. `script` or `attribute` or
                // `address`, whether a script put it in (`1`), its nonce as JSON, a line each, then the text.
                "lily.text" => {
                    let mut lines = arg.splitn(4, '\n');
                    let (kind, put_in, nonce, text) = (lines.next(), lines.next() == Some("1"), lines.next().unwrap_or_default(), lines.next().unwrap_or_default());
                    let nonce = crate::json::Json::parse(nonce).ok().and_then(|n| n.str().map(str::to_owned)).unwrap_or_default();
                    use crate::net::csp::Text;
                    let what = match kind {
                        Some("attribute") => Text::Attribute,
                        Some("address") => Text::Address,
                        _ => Text::Script { nonce: &nonce, put_in },
                    };
                    Ok(self.policies.borrow().refuses_text(what, text).unwrap_or_default())
                }
                op if op.starts_with("lily.port.") => crate::ports::op(self.slot::<crate::ports::Ports>(), (self.id, realm), op, arg),
                // Workers on threads of their own (workers.rs).
                op if op.starts_with("lily.worker.") => crate::workers::op(self, realm, op, arg),
                _ => Err(format!("NotSupportedError: no bridge operation {op}")),
            }),
            // The network is the page's capability: a worker's or an iframe's realm is refused it, naming it.
            "net" if kind != crate::trust::REALM_MAIN => Some(Err(crate::caps::refusal("net", "A worker's or an iframe's request to another origin"))),
            "net" => Some(crate::net::op(self, op, arg, body)),
            _ => None,
        }
    }
}

/// The engine's host callback: `serve`, whose panic is the operation refused (panics.rs).
///
/// # Safety
/// Called by the engine with the `World` given to it and valid (pointer, length) pairs.
pub unsafe extern "C" fn shim(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    // SAFETY: as the caller says.
    crate::panics::caught("shim", || unsafe { serve(user, js, op, op_length, arg, arg_length) }).unwrap_or_else(|| {
        // SAFETY: inside the engine's host call: the result is copied.
        unsafe { crate::lfjs_result(js, crate::panics::MESSAGE.as_ptr().cast(), crate::panics::MESSAGE.len()) };
        1
    })
}

/// The bridge's operations here, the rest checked (trust.rs) and given to the host's own callback.
///
/// # Safety
/// As `shim`.
unsafe fn serve(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    // SAFETY: the engine passes back the world it was given; it lives as long as the engine's world.
    let world = unsafe { &*(user as *const World) };
    let op_bytes = unsafe { std::slice::from_raw_parts(op as *const u8, op_length) };
    let arg_bytes = if arg.is_null() || arg_length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(arg as *const u8, arg_length) } };
    let answer = |text: &str, status: c_int| {
        // SAFETY: inside the engine's host call: the result is copied.
        unsafe { crate::lfjs_result(js, text.as_ptr().cast(), text.len()) };
        status
    };
    if world.left.get() {
        return 0;
    }
    // Which realm asks, as the engine knows it (the context the call comes from).
    let (realm, kind) = crate::calling_realm(js);
    let Ok(op_text) = std::str::from_utf8(op_bytes) else { return answer("NotSupportedError: an operation's name", 1) };
    if op_text.starts_with("lily.") || op_text.starts_with("net.") {
        // The bytes a poll told, an ArrayBuffer (net/mod.rs): the page's realm only, as every operation of the network.
        if op_text == "net.bytes" && kind == crate::trust::REALM_MAIN {
            return match crate::net::take_bytes(world) {
                // SAFETY: inside the engine's host call.
                Some(bytes) => unsafe {
                    crate::lilyjs_result_bytes(js, crate::ResultBytes::Own(bytes));
                    0
                },
                None => answer("InvalidStateError: no bytes wait", 1),
            };
        }
        // A request's body follows its head's line as bytes, never made text.
        let line = if op_text == "net.send" { arg_bytes.iter().position(|&b| b == b'\n').unwrap_or(arg_length) } else { arg_length };
        let body = arg_bytes.get(line + 1..).unwrap_or_default();
        // (Its pieces, when they were given as an array: read where they are, copied nowhere.)
        #[cfg(feature = "v8")]
        // SAFETY: inside the engine's host call.
        let pieces = if op_text == "net.send" { unsafe { crate::lilyjs_body(js) } } else { None };
        #[cfg(not(feature = "v8"))]
        let pieces: Option<crate::net::Body> = None;
        let body = pieces.unwrap_or_else(|| body.to_vec().into());
        let arg_text = String::from_utf8_lossy(&arg_bytes[..line]);
        if let Some(result) = world.native_op(realm, kind, op_text, &arg_text, body) {
            return match result {
                Ok(t) => answer(&t, 0),
                Err(e) => answer(&e, 1),
            };
        }
    }
    match crate::trust::check(world, kind, op_text, arg_bytes) {
        Err(refused) => return answer(&refused, 1),
        // (Answered with nothing: an operation a worker has no use for.)
        Ok(false) => return 0,
        Ok(true) => {}
    }
    let Some(host) = world.host else { return 0 };
    // SAFETY: the host's callback with its own pointer, as it gave them to lfjs_new.
    let ask = || unsafe { host(world.user, js, op, op_length, arg, arg_length) };
    if op_text == "message" { crate::waiting(ask) } else { ask() }
}

/// `LFJS_CAPABILITIES` over a host's declaration: it may only narrow it (audit M1), and says so on the error stream.
fn restrict_by_override(declared: &mut Capabilities, env: Option<&str>) {
    let Some(text) = env.filter(|t| !t.trim().is_empty()) else { return };
    match Capabilities::parse(text) {
        Ok(by) => {
            declared.restrict(&by);
            eprintln!("lilyframe_jsbridge: LFJS_CAPABILITIES narrows what the host declared");
        }
        Err(e) => eprintln!("lilyframe_jsbridge: LFJS_CAPABILITIES ignored: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Worlds made and freed on four threads at once (the integration's F3-e: `lfjs_set_capabilities` gave -2 on a new
    /// world under V8, in parallel), with the DOM and without. A new world's pointer may be the one another thread has
    /// just freed: it must still take its own declaration, and see its own capabilities only (the engine's view of them,
    /// and the bridge's), never those of the world that had its address before; and its id is its own.
    #[test]
    fn worlds_made_and_freed_on_four_threads_never_see_one_another() {
        use crate::*;
        static IDS: std::sync::Mutex<Vec<(u64, usize)>> = std::sync::Mutex::new(Vec::new());
        fn round(flags: u32, per_thread: usize) -> Vec<String> {
            let threads: Vec<_> = (0..4)
                .map(|t| {
                    std::thread::spawn(move || {
                        let mut failures = Vec::new();
                        for i in 0..per_thread {
                            unsafe {
                                let js = lfjs_new(None, std::ptr::null_mut(), 32 << 20, 0, flags);
                                assert!(!js.is_null());
                                let mine = format!("https://t{t}-w{i}-f{flags}.test");
                                let text = format!("capability net {mine}");
                                let status = lfjs_set_capabilities(js, text.as_ptr().cast(), text.len());
                                if status != 0 {
                                    failures.push(format!("thread {t}, world {i}, flags {flags}: its declaration gave {status}"));
                                }
                                let want = format!(r#"{{"net":{{"allow":["{mine}"]}}}}"#);
                                let code = if flags & LFJS_DOM == 0 { c"__lily_host('lily.capabilities')" } else { c"1" };
                                assert_eq!(lfjs_eval(js, code.as_ptr(), code.to_bytes().len(), c"race.js".as_ptr(), 0), LFJS_OK);
                                if flags & LFJS_DOM == 0 {
                                    let mut n = 0usize;
                                    let p = lfjs_text(js, &mut n);
                                    let seen = String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned();
                                    if seen != want {
                                        failures.push(format!("thread {t}, world {i}: its script saw {seen}"));
                                    }
                                }
                                // (an id never reused, whatever the address)
                                let id = crate::world::World::of(js).unwrap().id;
                                IDS.lock().unwrap().push((id, js as usize));
                                let native = crate::world::World::of(js).map(|w| w.caps().to_json());
                                if native.as_deref() != Some(want.as_str()) {
                                    failures.push(format!("thread {t}, world {i}, flags {flags}: the bridge has {native:?}"));
                                }
                                lfjs_free(js);
                            }
                        }
                        failures
                    })
                })
                .collect();
            threads.into_iter().flat_map(|h| h.join().unwrap()).collect()
        }
        let mut failures = round(0, if cfg!(feature = "v8") { 300 } else { 3000 });
        failures.extend(round(LFJS_DOM, if cfg!(feature = "v8") { 15 } else { 40 }));
        let seen = IDS.lock().unwrap().clone();
        let made = seen.len();
        let mut ids: Vec<u64> = seen.iter().map(|s| s.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), made, "a world's id was given twice");
        // (how often a world got the address of one freed before: what the ids are for)
        let mut addresses: Vec<usize> = seen.iter().map(|s| s.1).collect();
        addresses.sort_unstable();
        addresses.dedup();
        eprintln!("worlds: {made} made, {} of them at the address of an earlier one, each with an id of its own", made - addresses.len());
        assert!(failures.is_empty(), "{} worlds: {:?}", failures.len(), &failures[..failures.len().min(8)]);
    }

    /// Audit M1 and P9: the environment never widens, and a host's `off` stands.
    #[test]
    fn the_environments_override_narrows_and_never_widens() {
        let mut d = Capabilities::parse("capability net off").unwrap();
        restrict_by_override(&mut d, Some("capability net * localNetwork=true"));
        assert_eq!(d.to_json(), "{}");
        let mut d = Capabilities::parse("capability net https://a.test").unwrap();
        restrict_by_override(&mut d, Some("capability net * localNetwork=true\ncapability storage"));
        assert_eq!(d.to_json(), r#"{"net":{"allow":["https://a.test"]}}"#);
        let mut d = Capabilities::parse("capability net *").unwrap();
        restrict_by_override(&mut d, Some("capability net off"));
        assert_eq!(d.to_json(), "{}");
    }

    /// Storage: "memory": true is the narrower; the environment may keep a host's disk storage in memory, never write a
    /// host's memory-only storage to the disk, nor move it elsewhere.
    #[test]
    fn the_environment_keeps_storage_in_memory_never_on_the_disk() {
        let mut d = Capabilities::parse(r#"{"storage":{"memory":true,"app":"A"}}"#).unwrap();
        restrict_by_override(&mut d, Some(r#"{"storage":{"memory":false,"dir":"C:/elsewhere"}}"#));
        assert_eq!(d.to_json(), r#"{"storage":{"memory":true,"app":"A"}}"#);
        let mut d = Capabilities::parse(r#"{"storage":{"app":"A","quota":1000}}"#).unwrap();
        restrict_by_override(&mut d, Some(r#"{"storage":{"memory":true,"quota":10}}"#));
        assert_eq!(d.to_json(), r#"{"storage":{"app":"A","quota":10,"memory":true}}"#);
        let mut d = Capabilities::parse(r#"{"storage":{"app":"A"}}"#).unwrap();
        restrict_by_override(&mut d, Some("capability storage off"));
        assert_eq!(d.to_json(), "{}");
    }

    /// A host that declares no quota grants the default one (512 MB): the environment may lower it (the smaller of the
    /// two, the counter-verification's remark), never raise it; a quota that does not read leaves no storage.
    #[test]
    fn the_environment_lowers_a_default_quota_never_raises_it() {
        let quota = |host: &str, env: &str| {
            let mut d = Capabilities::parse(host).unwrap();
            restrict_by_override(&mut d, Some(env));
            crate::idb::storage_from(d.get("storage").unwrap()).map(|s| s.quota)
        };
        assert_eq!(quota(r#"{"storage":{"app":"A"}}"#, r#"{"storage":{"quota":2}}"#), Ok(2));
        assert_eq!(quota("capability storage", "capability storage quota=65536"), Ok(65536));
        assert_eq!(quota(r#"{"storage":{"app":"A"}}"#, r#"{"storage":{"quota":1e18}}"#), Ok(crate::idb::DEFAULT_QUOTA));
        assert_eq!(quota(r#"{"storage":{"app":"A","quota":1000}}"#, r#"{"storage":{"quota":1e18}}"#), Ok(1000));
        assert_eq!(quota(r#"{"storage":{"memory":true}}"#, r#"{"storage":{"quota":"lots"}}"#), Err(()));
        assert_eq!(quota(r#"{"storage":{"memory":true}}"#, r#"{"storage":{"memory":"no"}}"#), Ok(crate::idb::DEFAULT_QUOTA));
    }
}

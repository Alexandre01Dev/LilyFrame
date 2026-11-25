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
use std::sync::Mutex;

use crate::caps::Capabilities;
use crate::{Lfjs, LfjsHost};

pub struct World {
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
}

/// Worlds by their engine's pointer (`lfjs_set_capabilities`, `lfjs_free`).
static WORLDS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

impl World {
    pub fn new(host: LfjsHost, user: *mut c_void) -> *mut World {
        // Nothing until the host declares (the environment's override only narrows a declaration: `declare`).
        Box::into_raw(Box::new(World {
            host,
            user,
            caps: RefCell::new(Capabilities::default()),
            sealed: Cell::new(false),
            slots: RefCell::new(Vec::new()),
            js: Cell::new(std::ptr::null_mut()),
            activation_at: Cell::new(None),
            paste: Cell::new(false),
            copy: Cell::new(false),
        }))
    }

    /// Keeps the world for its engine's pointer.
    pub fn register(world: *mut World, js: *mut Lfjs) {
        // SAFETY: a live world made by `new`.
        unsafe { (*world).js.set(js) };
        WORLDS.lock().unwrap().push((js as usize, world as usize));
    }

    /// The world of an engine's pointer.
    pub fn of(js: *mut Lfjs) -> Option<&'static World> {
        let worlds = WORLDS.lock().unwrap();
        let &(_, w) = worlds.iter().find(|(j, _)| *j == js as usize)?;
        // SAFETY: registered worlds live until `free`, which the host calls once it no longer uses the engine's world.
        Some(unsafe { &*(w as *const World) })
    }

    /// Frees the world of an engine's pointer (after the engine's own world).
    pub fn free(js: *mut Lfjs) {
        if let Some(w) = Self::take(js) {
            Self::drop_taken(w);
        }
    }

    /// Takes the world of an engine's pointer out of the registry (before the engine's world is freed: a world made
    /// meanwhile at the same address is never taken for it); `drop_taken` frees it once the engine's world is gone.
    pub fn take(js: *mut Lfjs) -> Option<usize> {
        let mut worlds = WORLDS.lock().unwrap();
        let i = worlds.iter().position(|(j, _)| *j == js as usize)?;
        Some(worlds.swap_remove(i).1)
    }

    /// Frees a world `take` gave.
    pub fn drop_taken(w: usize) {
        // SAFETY: made by `new`, taken out of the registry: no one else holds it.
        drop(unsafe { Box::from_raw(w as *mut World) });
    }

    /// Drops a world that never got an engine.
    pub fn discard(world: *mut World) {
        // SAFETY: made by `new`, not registered.
        drop(unsafe { Box::from_raw(world) });
    }

    pub fn caps(&self) -> std::cell::Ref<'_, Capabilities> {
        self.caps.borrow()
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

    /// The bridge's own operations, asked by realm `realm` of kind `kind`: None when `op` is the host's.
    fn native_op(&self, realm: i32, kind: i32, op: &str, arg: &str) -> Option<Result<String, String>> {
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
                op if op.starts_with("lily.port.") => crate::ports::op(self.slot::<crate::ports::Ports>(), realm, op, arg),
                _ => Err(format!("NotSupportedError: no bridge operation {op}")),
            }),
            // The network is the page's capability: a worker's or an iframe's realm is refused it, naming it.
            "net" if kind != crate::trust::REALM_MAIN => Some(Err(crate::caps::refusal("net", "A worker's or an iframe's request to another origin"))),
            "net" => Some(crate::net::op(self, op, arg)),
            _ => None,
        }
    }
}

/// The engine's host callback: the bridge's operations here, the rest checked (trust.rs) and given to the host's own
/// callback.
///
/// # Safety
/// Called by the engine with the `World` given to it and valid (pointer, length) pairs.
pub unsafe extern "C" fn shim(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    // SAFETY: the engine passes back the world it was given; it lives as long as the engine's world.
    let world = unsafe { &*(user as *const World) };
    let op_bytes = unsafe { std::slice::from_raw_parts(op as *const u8, op_length) };
    let arg_bytes = if arg.is_null() || arg_length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(arg as *const u8, arg_length) } };
    let answer = |text: &str, status: c_int| {
        // SAFETY: inside the engine's host call: the result is copied.
        unsafe { crate::lfjs_result(js, text.as_ptr().cast(), text.len()) };
        status
    };
    // Which realm asks, as the engine knows it (the context the call comes from).
    let (realm, kind) = crate::calling_realm(js);
    let Ok(op_text) = std::str::from_utf8(op_bytes) else { return answer("NotSupportedError: an operation's name", 1) };
    if op_text.starts_with("lily.") || op_text.starts_with("net.") {
        let arg_text = String::from_utf8_lossy(arg_bytes);
        if let Some(result) = world.native_op(realm, kind, op_text, &arg_text) {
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
    match world.host {
        // SAFETY: the host's callback with its own pointer, as it gave them to lfjs_new.
        Some(host) => unsafe { host(world.user, js, op, op_length, arg, arg_length) },
        None => 0,
    }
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

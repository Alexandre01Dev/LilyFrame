//! A world's native side: what its host granted (`caps.rs`) and the bridge's own host operations, answered here before
//! the host is asked. `lfjs_new` gives the engine `shim` as the host callback, with a `World` as its user pointer; the
//! host's own callback and pointer are kept in it and called for every other operation, so a host sees nothing new.
//!
//! The bridge's operations, by the prefix of their name (`native_op`; the host never receives them):
//! - `lily.*`: `lily.capabilities` (the grants as JSON; reading them seals them).
//! - `net.*`: the network (`net/`): fetch, XMLHttpRequest and WebSocket over the system's HTTP stack.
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
    #[allow(dead_code)]
    slots: RefCell<Vec<Box<dyn Any>>>,
    /// The engine's world, for a module that calls back into it (none yet).
    pub js: Cell<*mut Lfjs>,
}

/// Worlds by their engine's pointer (`lfjs_set_capabilities`, `lfjs_free`).
static WORLDS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

impl World {
    pub fn new(host: LfjsHost, user: *mut c_void) -> *mut World {
        let mut caps = Capabilities::default();
        // A developer's override from the environment (both hosts have it), merged over what the host declares.
        if let Some(text) = std::env::var_os("LFJS_CAPABILITIES").and_then(|t| t.into_string().ok()) {
            match Capabilities::parse(&text) {
                Ok(c) => caps.merge(c),
                Err(e) => eprintln!("lilyframe_jsbridge: LFJS_CAPABILITIES ignored: {e}"),
            }
        }
        Box::into_raw(Box::new(World {
            host,
            user,
            caps: RefCell::new(caps),
            sealed: Cell::new(false),
            slots: RefCell::new(Vec::new()),
            js: Cell::new(std::ptr::null_mut()),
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
        let w = {
            let mut worlds = WORLDS.lock().unwrap();
            let Some(i) = worlds.iter().position(|(j, _)| *j == js as usize) else { return };
            worlds.swap_remove(i).1
        };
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

    /// The host's declaration (`lfjs_set_capabilities`): 0 taken, -1 malformed, -2 too late.
    pub fn declare(&self, text: &str) -> c_int {
        if self.sealed.get() {
            return -2;
        }
        match Capabilities::parse(text) {
            Ok(mut declared) => {
                // The environment's override stays over the host's.
                if let Some(env) = std::env::var_os("LFJS_CAPABILITIES").and_then(|t| t.into_string().ok())
                    && let Ok(c) = Capabilities::parse(&env)
                {
                    declared.merge(c);
                }
                *self.caps.borrow_mut() = declared;
                0
            }
            Err(e) => {
                eprintln!("lilyframe_jsbridge: capabilities refused: {e}");
                -1
            }
        }
    }

    /// A module's state in this world, made on first use, dropped with the world.
    #[allow(dead_code)]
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

    /// The bridge's own operations: None when `op` is the host's.
    fn native_op(&self, op: &str, arg: &str) -> Option<Result<String, String>> {
        let (prefix, _) = op.split_once('.')?;
        match prefix {
            "lily" => Some(match op {
                "lily.capabilities" => {
                    self.sealed.set(true);
                    Ok(self.caps.borrow().to_json())
                }
                _ => Err(format!("NotSupportedError: no bridge operation {op}")),
            }),
            "net" => Some(crate::net::op(self, op, arg)),
            _ => None,
        }
    }
}

/// The engine's host callback: the bridge's operations here, the rest to the host's own callback.
///
/// # Safety
/// Called by the engine with the `World` given to it and valid (pointer, length) pairs.
pub unsafe extern "C" fn shim(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    // SAFETY: the engine passes back the world it was given; it lives as long as the engine's world.
    let world = unsafe { &*(user as *const World) };
    let op_bytes = unsafe { std::slice::from_raw_parts(op as *const u8, op_length) };
    if (op_bytes.starts_with(b"lily.") || op_bytes.starts_with(b"net."))
        && let Ok(op_text) = std::str::from_utf8(op_bytes)
    {
        let arg_bytes = if arg.is_null() || arg_length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(arg as *const u8, arg_length) } };
        let arg_text = String::from_utf8_lossy(arg_bytes);
        if let Some(answer) = world.native_op(op_text, &arg_text) {
            let (status, text) = match answer {
                Ok(t) => (0, t),
                Err(e) => (1, e),
            };
            // SAFETY: inside the engine's host call: the result is copied.
            unsafe { crate::lfjs_result(js, text.as_ptr().cast(), text.len()) };
            return status;
        }
    }
    match world.host {
        // SAFETY: the host's callback with its own pointer, as it gave them to lfjs_new.
        Some(host) => unsafe { host(world.user, js, op, op_length, arg, arg_length) },
        None => 0,
    }
}

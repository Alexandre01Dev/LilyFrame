//! Whether the screen has room for another picture of the window, waited for by a thread in place of the loop's.
//!
//! macOS: a window's Metal layer has three drawables. When all are on their way to the screen, `nextDrawable`, which the
//! engine calls as a frame's drawing starts, waits for one: 15 ms in 16 where the window server takes a picture every other
//! beat (a busy screen: a window that only fills itself with a colour waits as long), and the page's timers and what the
//! user types waited there too. So a thread asks for the drawable and keeps it, and the engine is given that one when it
//! asks: the layer is made of a class of its own, whose `nextDrawable` looks there first. (The layer cannot say
//! beforehand: `isDrawableAvailable`, which is not documented, says no for a tenth of a second while `nextDrawable` gives
//! one at once. A drawable asked for and given back is lost until the screen's next beat: half the pictures.) Asked only
//! soon after a picture, by a thread made the first time: a page at rest asks for none, and one kept for a picture that
//! was not drawn in the end goes with the layer's spares, when the engine shrinks them (`take`: made for another size).
//!
//! Windows: a swap chain's Present waited for the screen's next beat, 12 ms in 16 of a page that moves, and a page's timers
//! ran once a picture there, one opening in two. The chain says by a handle when it takes another (`engine_window_room`), and
//! the loop, which waits for its messages by handles already, waits for this one with them: no thread.
#![cfg_attr(not(target_os = "macos"), allow(unused_variables))]
use std::ffi::c_void;
use std::time::Duration;

#[derive(Default)]
pub struct ScreenRoom {
    /// None before the first question, or for a window without a Metal layer.
    #[cfg(target_os = "macos")]
    layer: Option<std::sync::Arc<mac::Layer>>,
}

#[cfg(windows)]
thread_local! {
    /// The window's (one a process), of the loop's thread: what draws while Windows resizes the window finds it here too.
    static CHAIN: chain::Room = chain::Room::default();
}

/// A picture goes to the screen: the room it takes is taken, waited for here by one that did not wait before (a capture's,
/// a measure's, one drawn as the window is resized), as presenting it did.
#[cfg(windows)]
pub fn takes() {
    CHAIN.with(|c| {
        c.within(Duration::from_millis(100));
        c.here.set(false);
    });
}

/// Whether the window's spare drawables may be given back now (`engine_trim_working_set`); the one kept here for the next
/// picture is then let go of first. The engine asks the layer for as many as it may have beside the one on screen: with one
/// kept here none was left for the last, and the layer had the loop wait a whole second for it, the page and its input with
/// it. Not while pictures are shown one after the other either: they are all in use, and each is waited for.
pub fn may_give_back() -> bool {
    #[cfg(target_os = "macos")]
    return mac::may_give_back();
    #[cfg(not(target_os = "macos"))]
    true
}

/// The window's swap chain's room (Windows).
#[cfg(windows)]
mod chain {
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::time::Duration;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
    }

    #[derive(Default)]
    pub struct Room {
        /// The engine's, once asked for; null for a window without one.
        pub handle: Cell<Option<*mut c_void>>,
        /// The chain said there is room, and no picture has taken it since. (Said once a picture: a wait takes it.)
        pub here: Cell<bool>,
    }

    impl Room {
        pub fn known(&self) -> Option<*mut c_void> {
            self.handle.get().filter(|h| !h.is_null())
        }

        pub fn within(&self, time: Duration) -> bool {
            let Some(handle) = self.known() else { return true };
            // SAFETY: the engine's handle, open for as long as the window has its chain (`ScreenRoom::forget`).
            self.here.get() || unsafe { WaitForSingleObject(handle, time.as_millis() as u32) } == 0 && !self.here.replace(true)
        }
    }
}

impl ScreenRoom {
    /// Asked, unless it is already: `wake` is called, on the thread, when there is room.
    #[cfg(not(windows))]
    pub fn ask(&mut self, glfw: *mut c_void, wake: Option<unsafe extern "C" fn()>) {
        #[cfg(target_os = "macos")]
        {
            if self.layer.is_none() {
                self.layer = mac::start(glfw, wake);
            }
            if let Some(layer) = &self.layer {
                layer.ask();
            }
        }
    }

    /// The window's chain asked for its room (Windows), from the first picture that may wait for it.
    #[cfg(windows)]
    pub fn ask_chain(&self, engine: &crate::engine::Engine, window: i32) {
        CHAIN.with(|c| {
            if c.handle.get().is_none() {
                // SAFETY: the engine's export, on the loop's thread.
                c.handle.set(Some(engine.optional.engine_window_room.map_or(std::ptr::null_mut(), |room| unsafe { room(window) })));
            }
        });
    }

    /// The graphics device is let go of, the chain and its handle with it.
    #[cfg(windows)]
    pub fn forget(&self) {
        CHAIN.with(|c| {
            c.handle.set(None);
            c.here.set(false);
        });
    }

    /// `sys::wait_for_input`, ended by the room too; false for a window that has none to wait for (nothing waited).
    #[cfg(windows)]
    pub fn wait_with_input(&self, ms: u32) -> bool {
        CHAIN.with(|c| {
            let Some(handle) = c.known().filter(|_| !c.here.get()) else { return false };
            if crate::sys::wait_for_input_or(ms, handle) {
                c.here.set(true);
            }
            true
        })
    }

    /// Whether there is room, the answer waited for `time` at most (one that is there comes in some 50 µs).
    pub fn free_within(&self, time: Duration) -> bool {
        #[cfg(windows)]
        return CHAIN.with(|c| c.within(time));
        #[cfg(not(windows))]
        self.free_of_layer(time)
    }

    #[cfg(not(windows))]
    fn free_of_layer(&self, time: Duration) -> bool {
        #[cfg(target_os = "macos")]
        if let Some(layer) = &self.layer {
            return layer.free_within(time);
        }
        true
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use crate::view_surface::objc::{autoreleased, class, msg, sel_registerName, CGSize, Id, Sel};
    use std::ffi::{c_char, c_void};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    type Next = unsafe extern "C" fn(Id, Sel) -> Id;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn object_getClass(object: Id) -> Id;
        fn object_setClass(object: Id, class: Id) -> Id;
        fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
        fn objc_registerClassPair(class: Id);
        fn class_addMethod(class: Id, name: Sel, method: Next, types: *const c_char) -> bool;
        fn class_getMethodImplementation(class: Id, name: Sel) -> Option<Next>;
    }
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, priority: i32) -> i32;
    }

    #[derive(PartialEq)]
    enum Asked {
        No,
        Waiting,
        /// Asked for, and let go of before it came: given back as it comes.
        Unwanted,
        /// There is room: the drawable kept (retained; null when none came).
        Kept(usize),
    }

    pub struct Layer {
        layer: usize,
        /// CAMetalLayer's own `nextDrawable`.
        next: Next,
        asked: Mutex<Asked>,
        changed: Condvar,
        /// When the engine last took a drawable, for a picture.
        taken: Mutex<Option<Instant>>,
    }

    /// Pictures further apart than this are not shown one after the other: each is on screen before the next.
    const APART: Duration = Duration::from_millis(100);

    pub fn may_give_back() -> bool {
        let Some(layer) = LAYER.lock().unwrap().clone() else { return true };
        layer.taken.lock().unwrap().is_none_or(|t| t.elapsed() >= APART) && layer.let_go()
    }

    /// The window's layer, whose `nextDrawable` is ours (one window a process; another's keeps its own way).
    static LAYER: Mutex<Option<Arc<Layer>>> = Mutex::new(None);

    impl Layer {
        pub fn ask(&self) {
            let mut asked = self.asked.lock().unwrap();
            match *asked {
                Asked::No => {
                    *asked = Asked::Waiting;
                    self.changed.notify_all();
                }
                // (On its way still: wanted again.)
                Asked::Unwanted => *asked = Asked::Waiting,
                _ => {}
            }
        }

        /// The one kept is let go of. Whether none is asked for any more: one still on its way is given back as it comes.
        fn let_go(&self) -> bool {
            let mut asked = self.asked.lock().unwrap();
            match *asked {
                Asked::Kept(drawable) => {
                    *asked = Asked::No;
                    give_back(drawable as Id);
                }
                Asked::Waiting => *asked = Asked::Unwanted,
                _ => {}
            }
            *asked == Asked::No
        }

        pub fn free_within(&self, time: Duration) -> bool {
            let asked = self.asked.lock().unwrap();
            !matches!(*self.changed.wait_timeout_while(asked, time, |a| *a == Asked::Waiting).unwrap().0, Asked::Waiting | Asked::Unwanted)
        }

        /// The drawable kept, for the engine: none when the layer's size or format changed since (let go then).
        fn take(&self) -> Option<Id> {
            let kept = {
                let mut asked = self.asked.lock().unwrap();
                let Asked::Kept(drawable) = *asked else { return None };
                *asked = Asked::No;
                drawable as Id
            };
            if kept.is_null() {
                return None;
            }
            // (Given as `nextDrawable` gives one: for as long as the caller's pool lasts.)
            let kept = msg![Id; kept, "autorelease"];
            let (texture, layer) = (msg![Id; kept, "texture"], self.layer as Id);
            let size = msg![CGSize; layer, "drawableSize"];
            let made = [msg![usize; texture, "width"], msg![usize; texture, "height"], msg![usize; texture, "pixelFormat"]];
            (made == [size.w as usize, size.h as usize, msg![usize; layer, "pixelFormat"]]).then_some(kept)
        }
    }

    /// A drawable kept goes back to its layer now, not with some pool of the caller's.
    fn give_back(drawable: Id) {
        if !drawable.is_null() {
            autoreleased(|| msg![(); drawable, "release"]);
        }
    }

    /// `nextDrawable` of the window's layer.
    unsafe extern "C" fn next_drawable(this: Id, name: Sel) -> Id {
        let layer = LAYER.lock().unwrap().clone().filter(|l| l.layer == this as usize);
        match layer {
            Some(layer) => {
                let drawable = layer.take().unwrap_or_else(|| unsafe { (layer.next)(this, name) });
                // (Not the spares the engine asks for to let them go, a pixel each.)
                if msg![CGSize; this, "drawableSize"].w > 1.0 {
                    *layer.taken.lock().unwrap() = Some(Instant::now());
                }
                drawable
            }
            // SAFETY: the class ours was made from has the method.
            None => unsafe {
                let parent = msg![Id; object_getClass(this), "superclass"];
                class_getMethodImplementation(parent, name).map_or(std::ptr::null_mut(), |next| next(this, name))
            },
        }
    }

    pub fn start(glfw: *mut c_void, wake: Option<unsafe extern "C" fn()>) -> Option<Arc<Layer>> {
        /// QOS_CLASS_USER_INTERACTIVE, the loop's own.
        const INTERACTIVE: u32 = 0x21;
        let view = msg![Id; crate::window_motion::mac::ns_window(glfw)?, "contentView"];
        let object = if view.is_null() { view } else { msg![Id; view, "layer"] };
        if object.is_null() || !msg![bool; object, "isKindOfClass:", class(c"CAMetalLayer") => Id] {
            return None;
        }
        // SAFETY: the runtime's own functions, on the thread that draws with the layer. The class adds a method and no
        // field, so that the object is one of its already; `nextDrawable` takes nothing and gives an object.
        let next = unsafe {
            let name = sel_registerName(c"nextDrawable".as_ptr());
            let parent = object_getClass(object);
            let next = class_getMethodImplementation(parent, name)?;
            let mut ours = objc_allocateClassPair(parent, c"LilyScreenLayer".as_ptr(), 0);
            if ours.is_null() {
                // (Made for the window before this one.)
                ours = class(c"LilyScreenLayer");
                if ours.is_null() || msg![Id; ours, "superclass"] != parent {
                    return None;
                }
            } else {
                class_addMethod(ours, name, next_drawable, c"@@:".as_ptr());
                objc_registerClassPair(ours);
            }
            object_setClass(object, ours);
            next
        };
        // (Kept for the thread, which lasts as long as the program.)
        let layer = msg![Id; object, "retain"] as usize;
        let layer = Arc::new(Layer { layer, next, asked: Mutex::new(Asked::No), changed: Condvar::new(), taken: Mutex::new(None) });
        *LAYER.lock().unwrap() = Some(layer.clone());
        let shared = layer.clone();
        std::thread::Builder::new()
            .name("lilyframe-screen".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                // SAFETY: this thread's own class.
                unsafe { pthread_set_qos_class_self_np(INTERACTIVE, 0) };
                loop {
                    drop(shared.changed.wait_while(shared.asked.lock().unwrap(), |a| *a != Asked::Waiting).unwrap());
                    // (A second at most: none comes for a window nobody sees, and the loop then waits as it did.)
                    let kept = autoreleased(|| {
                        // SAFETY: the method's own implementation, on its object.
                        let drawable = unsafe { (shared.next)(shared.layer as Id, sel_registerName(c"nextDrawable".as_ptr())) };
                        if drawable.is_null() { drawable } else { msg![Id; drawable, "retain"] }
                    });
                    let mut asked = shared.asked.lock().unwrap();
                    if *asked == Asked::Unwanted {
                        *asked = Asked::No;
                        drop(asked);
                        give_back(kept);
                        continue;
                    }
                    *asked = Asked::Kept(kept as usize);
                    drop(asked);
                    shared.changed.notify_all();
                    if let Some(wake) = wake {
                        // SAFETY: the engine's export, made for other threads than the loop's.
                        unsafe { wake() };
                    }
                }
            })
            .ok()?;
        Some(layer)
    }
}

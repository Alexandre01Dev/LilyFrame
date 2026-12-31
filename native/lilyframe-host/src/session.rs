//! A live page's session, the same for every host: the user's input given to the page's scripts first, as a browser
//! gives it to its DOM (they may cancel it), the view getting what they did not take; and, for a host without a loop
//! of FrogLight's, the scripts' turn before each frame (`LiveScripts`, the C ABI's `lfh_view_open_site`). FrogLight's
//! loop calls `script_input` for each event and does the same turn in its own order (CSS events, form inputs, the
//! viewport, the scripts' frame or their start after the view's first frame), which `LiveScripts::before_frame` repeats.

use std::time::Instant;

use crate::bytecode::Bytecode;
use crate::composing::Composing;
use crate::grants::Grants;
use crate::input::{Pointer, PointerKind, keys};
use crate::keyboard::Named;
use crate::scripts::{Dom, JsWorld, KeyInput, Scripts};
use crate::view::{Host, View};

/// How far a notch of the wheel scrolls, in CSS pixels, as the page's scripts hear it (FrogLight's and Chromium's on
/// Windows at 100 %).
pub const WHEEL_PIXELS: f64 = 100.0;

// The pointer modifiers travel with the press through nested frame views.
// Keep its source separate from GLFW's modifier bits and the device's capabilities.
pub(crate) const TOUCH_CONTACT: i32 = 1 << 30;

/// The user's input, as the page's DOM gets it.
#[derive(Clone, Copy, Debug)]
pub enum Input {
    /// The pointer moved there (the modifiers held).
    Move((f32, f32), i32),
    /// A button pressed or released there (GLFW's button: 0 left, 1 right, 2 middle).
    Button(PointerKind, (f32, f32), u32, i32),
    /// The wheel there, in CSS pixels right and down (a trackpad's gesture has both; a wheel's notches, the second
    /// alone, or the first on a wheel that tilts).
    Wheel((f32, f32), (f64, f64), i32),
    /// A trackpad's pinch there: the scale the fingers made since the last one (above 1 apart), the modifiers held.
    /// Chromium gives it to the page as a wheel with Ctrl held (`touchpad_pinch_event_queue.cc`), which a page cancels to
    /// zoom something of its own (VS Code's editor, maps): the page is magnified only when it did not.
    Pinch((f32, f32), f64, i32),
    /// A key (GLFW's key, action, modifiers), the character it types when it types one, and whether it is the keyboard's
    /// (on the user's layout; a scripted key is named by its US place).
    Key(i32, i32, i32, Option<char>, bool),
    /// A character typed.
    Text(u32),
    /// The pointer left the window, from where it last was: what it was over is over no more (the DOM's pointerleave
    /// and mouseleave, up the tree).
    Leave((f32, f32), i32),
}

/// Gives the page's scripts the user's input, as a browser makes events of it (the DOM's pointer and text input,
/// lilyframe_jsbridge 09-host.js); true when the page took it (cancelled it, or its default action did something).
/// The pointer is at a point of the window: the page hears it in its own client area (`clientX`, `clientY` from the
/// corner of the view's `bounds`), which is the window's for the window's page and is not for a WebContentsView's page
/// drawn at its view's bounds (`view_pages.rs`).
/// Where the page's window (or its view in it, in a page host) is on the screen, in points: a script's `screenX` and
/// `screenY`, and its pointer events'. (0, 0) until the host says it.
pub fn screen_origin() -> (f32, f32) {
    let at = SCREEN_ORIGIN.load(std::sync::atomic::Ordering::Relaxed);
    (f32::from_bits((at >> 32) as u32), f32::from_bits(at as u32))
}

pub fn set_screen_origin(x: f32, y: f32) {
    SCREEN_ORIGIN.store((x.to_bits() as u64) << 32 | y.to_bits() as u64, std::sync::atomic::Ordering::Relaxed);
}

static SCREEN_ORIGIN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn script_input(w: &mut dyn JsWorld, s: &mut Scripts, view: &mut View, input: Input) -> bool {
    // (What a script's last change put in has its boxes from here on.)
    if !matches!(input, Input::Key(..) | Input::Text(..)) {
        view.doc.settle();
    }
    // The window's point as the page lays it out: undone the pinch's magnifying and the view's zoom, as the view's own
    // pointer does (`View::page_point`). Taken as page units, a tap on a phone's desktop-scaled page (zoom 0.32) or a
    // click on a page zoomed with Ctrl + hit what lay under the point's numbers in the page, not what was drawn there.
    let client = |at: (f32, f32), view: &View| {
        let at = view.page_point(at.0, at.1);
        (at.0 - view.bounds.x, at.1 - view.bounds.y)
    };
    let node_at = |at: (f32, f32), view: &View| {
        let at = view.page_point(at.0, at.1);
        view.node_at(at.0, at.1)
    };
    // Over an iframe showing a page of ours, or pressed in one until the release, the pointer is that page's alone (the
    // view hands it to the frame, `iframe_pointer`): a browser gives the page around it nothing of it but that the
    // pointer left it (Chromium routes it to the frame's widget and tells the page's a mouse leave), and the press as
    // the user's gesture (HTML's activation goes to the frames around the one pressed in). This page heard each move,
    // press and release in its frame at the frame's element: a challenge in a frame of another origin was clicked in
    // with the page around it hearing every click, as no browser lets it. (A press this page heard keeps the pointer
    // its own until the release, over a frame too: the drag of a slider or of a sash.)
    if let Input::Move(at, mods) | Input::Button(_, at, _, mods) = input {
        if !view.page_pressed && view.pointer_in_frame(at.0, at.1) {
            if matches!(input, Input::Button(PointerKind::Down, ..)) {
                s.activated_by_frame();
                s.focus_frame(w, view, at);
            }
            if !std::mem::replace(&mut view.pointer_left_for_frame, true) {
                s.pointer_input(w, view, "leave", None, client(at, view), 0, mods, (0.0, 0.0));
            }
            return false;
        }
        view.pointer_left_for_frame = false;
        if let Input::Button(kind, at, ..) = input {
            view.page_pressed = kind == PointerKind::Down;
            // FROG_TRACE_POINTER: a press the page hears, not a frame's: where the frames were (a press meant for a
            // frame's page that the page around it hears instead closes a dialog whose backdrop it lands on).
            if kind == PointerKind::Down && std::env::var_os("FROG_TRACE_POINTER").is_some() {
                eprintln!("pointer down at ({:.0}, {:.0}) heard by the page: {}", at.0, at.1, view.frames_traced(at));
            }
        }
    }
    // (Before anything hears of the key: dropped whole, with the text it types.)
    if matches!(input, Input::Key(_, action, ..) if action != keys::RELEASE) || matches!(input, Input::Text(..)) {
        // (An iframe's page left by the Tab before it: this one is for what has the focus since.)
        s.pass_focus(w, view);
        if !s.focus_agrees(w, view) {
            return true;
        }
    }
    // With the focus in an iframe showing a page of ours, the keys and the text are that page's alone (the view hands
    // them to it, `iframe_key`): a browser gives the page around it nothing of them but the user's gesture.
    if matches!(input, Input::Key(..) | Input::Text(..)) && view.frame_focused() {
        if matches!(input, Input::Key(key, action, ..) if key != keys::ESCAPE && action != keys::RELEASE) {
            s.activated_by_frame();
        }
        return false;
    }
    match input {
        Input::Move(at, mods) => {
            let node = node_at(at, view);
            let at = client(at, view);
            s.pointer_input(w, view, "move", node, at, 0, mods, (0.0, 0.0))
        }
        Input::Button(kind, at, button, mods) => {
            let node = node_at(at, view);
            // The DOM's buttons: 0 left, 1 middle, 2 right.
            let button = match button {
                1 => 2,
                2 => 1,
                b => b,
            };
            let kind = if kind == PointerKind::Down { "down" } else { "up" };
            let at = client(at, view);
            s.pointer_input(w, view, kind, node, at, button, mods, (0.0, 0.0))
        }
        Input::Wheel(at, (dx, dy), mods) => {
            let node = node_at(at, view);
            // Over an iframe showing a page of ours, the wheel is that page's: a browser gives the page around it none
            // of it, and the view hands it to the frame (its scripts, then its scrolling; the page around it scrolls when
            // the frame cannot). Given to this page first, VS Code took it and an extension's README never scrolled.
            if !view.pointer_lock && node.is_some_and(|n| view.native_frame(n)) {
                return false;
            }
            // Shift turns the wheel sideways, as Chromium does; a gesture that is sideways already keeps its own.
            let delta = if dx == 0.0 && mods & keys::MOD_SHIFT != 0 { (dy, 0.0) } else { (dx, dy) };
            let taken = s.pointer_input(w, view, "wheel", node, client(at, view), 0, mods, delta);
            if taken && delta != (0.0, 0.0) {
                view.note_scroll_activity();
            }
            taken
        }
        Input::Pinch(at, scale, mods) => {
            let node = node_at(at, view);
            if node.is_some_and(|n| view.native_frame(n)) || !(scale > 0.0) || scale == 1.0 {
                return false;
            }
            // Chromium's numbers: deltaY -100 ln(scale) in CSS pixels (negative apart, as the wheel up), Ctrl held.
            s.pointer_input(w, view, "pinch", node, client(at, view), 0, mods | keys::MOD_CONTROL, (0.0, -100.0 * scale.ln()))
        }
        Input::Leave(at, mods) => s.pointer_input(w, view, "leave", None, client(at, view), 0, mods, (0.0, 0.0)),
        Input::Key(key, action, mods, typed, keyboard) => {
            let (name, key_code) = named_key(key, mods, typed, keyboard);
            let kind = if action == keys::RELEASE { "keyup" } else { "keydown" };
            let k = KeyInput { kind, key: &name, code: keys::code(key), key_code, repeat: action == keys::REPEAT, mods };
            let taken = s.key_event(w, view, &k);
            s.pass_focus(w, view);
            taken
        }
        Input::Text(cp) => {
            let Some(c) = char::from_u32(cp).filter(|&c| (c as u32) >= 0x20 && c != '\u{7F}') else { return false };
            s.text_input(w, view, &c.to_string())
        }
    }
}

/// The pointer that a page locked (`View::holds_pointer`), held at a point of the window, went that far: its movement
/// alone, the page's scripts hear it as a move. (Nothing else of the page follows it.)
pub fn held_move(w: &mut dyn JsWorld, s: &mut Scripts, view: &mut View, at: (f32, f32), by: (f64, f64), mods: i32) {
    crate::pointer_lock::moved(w, s, view, at, by, mods);
}

/// The host takes the pointer back from the page that locked it: Escape (which the page is not given), the window left.
pub fn end_pointer_lock(w: &mut dyn JsWorld, s: &mut Scripts, view: &mut View) {
    crate::pointer_lock::ended(w, s, view);
}

/// Gives the page's scripts what an input method did, as `script_input` the rest; true when the page took it.
pub fn script_compose(w: &mut dyn JsWorld, s: &mut Scripts, view: &mut View, c: &Composing) -> bool {
    s.pass_focus(w, view);
    if !s.focus_agrees(w, view) {
        return true;
    }
    if view.frame_focused() {
        s.activated_by_frame();
        return false;
    }
    match c {
        // (keyCode 229, as browsers tell a key an input method had: Windows' VK_PROCESSKEY.)
        &Composing::Key { key, action, mods } => {
            let (name, _) = named_key(key, mods, None, true);
            let k = KeyInput { kind: "keydown", key: &name, code: keys::code(key), key_code: 229, repeat: action == keys::REPEAT, mods };
            s.key_event(w, view, &k)
        }
        Composing::Mark { text, from, count } => s.compose_input(w, view, "mark", text, *from, *count),
        Composing::Commit { text } => s.compose_input(w, view, "commit", text, 0, 0),
        Composing::Replace { text, from, count } => s.compose_input(w, view, "replace", text, *from, *count),
        Composing::Correct { text, start, count } => s.compose_input(w, view, "correct", text, *start, *count),
    }
}

/// A GLFW key as the DOM names it: KeyboardEvent.key and keyCode. `typed`: the character it typed, when known;
/// `keyboard`: the user's keyboard sent it, whose layout names it (a scripted key is named by its character already).
pub(crate) fn named_key(key: i32, mods: i32, typed: Option<char>, keyboard: bool) -> (String, u32) {
    let on_layout = if keys::printable(key) && keyboard { layout_key(key, mods) } else { None };
    let (key_code, on_layout) = on_layout.unwrap_or((keys::key_code(key), None));
    let name = match (typed, on_layout) {
        (Some(c), _) => c.to_string(),
        (None, Some(Named::Dead)) => "Dead".into(),
        (None, Some(Named::Char(c))) if mods & keys::MOD_SHIFT != 0 => c.to_uppercase().collect(),
        (None, Some(Named::Char(c))) => c.to_lowercase().collect(),
        _ => keys::name(key, mods),
    };
    (name, key_code)
}

/// A printable key on the user's keyboard layout: its virtual key (KeyboardEvent.keyCode, as browsers give it on
/// Windows) and the character it types without Shift (KeyboardEvent.key for Ctrl+A on an AZERTY keyboard is "a",
/// though GLFW names the key by its US place, Q). GLFW's keys are places: their scan codes (set 1) on the layout.
/// On macOS, with the modifiers held (`keyboard.rs`).
pub fn layout_key(key: i32, mods: i32) -> Option<(u32, Option<Named>)> {
    #[cfg(windows)]
    {
        let _ = mods;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MapVirtualKeyW(code: u32, map: u32) -> u32;
        }
        const LETTERS: [u32; 26] = [
            0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F,
            0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C,
        ];
        let scan = match key {
            k @ 65..=90 => LETTERS[(k - 65) as usize],
            48 => 0x0B,
            k @ 49..=57 => (k - 49 + 2) as u32,
            39 => 0x28,
            44 => 0x33,
            45 => 0x0C,
            46 => 0x34,
            47 => 0x35,
            59 => 0x27,
            61 => 0x0D,
            91 => 0x1A,
            92 => 0x2B,
            93 => 0x1B,
            96 => 0x29,
            161 | 162 => 0x56,
            _ => return None,
        };
        // SAFETY: plain lookups in the current keyboard layout.
        let vk = unsafe { MapVirtualKeyW(scan, 1) };
        if vk == 0 {
            return None;
        }
        let ch = unsafe { MapVirtualKeyW(vk, 2) };
        // (A dead key has its top bit set: it types nothing by itself.)
        let typed = (ch & 0x8000_0000 == 0).then(|| char::from_u32(ch & 0xFFFF)).flatten().filter(|c| !c.is_control());
        Some((vk, typed.map(Named::Char)))
    }
    #[cfg(not(windows))]
    {
        crate::keyboard::named(key, mods)
    }
}

/// A live page's scripts for a host that has no loop of FrogLight's (the C ABI): the world (none when the page has no
/// script or the host gave no bridge), the scripts once started after the view's first frame, and what the loop keeps
/// between frames.
pub struct LiveScripts {
    world: Option<Box<dyn JsWorld>>,
    scripts: Option<Scripts>,
    /// Given to the world when the scripts start, then given back.
    dom: Option<Dom>,
    bytecode: Vec<Bytecode>,
    live: Option<crate::live::LiveSite>,
    grants: Grants,
    /// The viewport the scripts last heard.
    viewport: Option<(f64, f64)>,
    /// A key the page took: the character it types is not given to the view.
    swallow_char: bool,
    /// The pointer's last move, given to the page's scripts once before anything else (one per frame at most).
    pending_move: Option<((f32, f32), i32)>,
    /// The modifiers of the last key or button (a move's are those).
    mods: i32,
    /// A script run before the page's own, its DOM there (an Electron page's preload: unbound-electron's runtime and
    /// the app's), with the name its stack traces give it.
    preload: Option<(String, String)>,
    /// Whether the page took the pinch under way (decided at its first step, as FrogLight's loop decides for a
    /// window's page), None between pinches.
    pinch_taken: Option<bool>,
}

impl LiveScripts {
    /// A page's session: `world` runs its scripts (None: they do not run), what it was granted (`grants`, which its world
    /// was declared too).
    pub fn new(
        world: Option<Box<dyn JsWorld>>,
        dom: Option<Dom>,
        bytecode: Vec<Bytecode>,
        live: Option<crate::live::LiveSite>,
        grants: Grants,
    ) -> LiveScripts {
        LiveScripts {
            world,
            scripts: None,
            dom,
            bytecode,
            live,
            grants,
            viewport: None,
            swallow_char: false,
            pending_move: None,
            mods: 0,
            preload: None,
            pinch_taken: None,
        }
    }

    /// A script run before the page's own when they start (`name` in its stack traces): an Electron page's preload.
    pub fn with_preload(mut self, name: &str, code: String) -> LiveScripts {
        self.preload = Some((name.to_owned(), code));
        self
    }

    /// Whether the page's scripts run (a world was made for them).
    pub fn has_world(&self) -> bool {
        self.world.is_some()
    }

    /// Whether they started (after the view's first frame).
    pub fn started(&self) -> bool {
        self.scripts.is_some()
    }

    /// `Scripts::reads_page`, once they started.
    pub fn reads_page(&self) -> bool {
        self.scripts.as_ref().is_some_and(|s| s.reads_page())
    }

    /// `Scripts::visibility_changed`, once they started: whether they were told.
    pub fn visibility_changed(&mut self, view: &mut View, hidden: bool) -> bool {
        let (Some(w), Some(s)) = (self.world.as_mut(), self.scripts.as_mut()) else { return false };
        s.visibility_changed(w.as_mut(), view, hidden);
        true
    }

    /// The page at rest: its scripts' sources given back (`Scripts::trim_idle`); their garbage goes in steps (`trim_step`).
    pub fn trim_idle(&mut self) {
        if let Some(s) = self.scripts.as_mut() {
            s.trim_idle();
        }
    }

    /// A step of `JsWorld::trim_step`, once the scripts started: how long to wait for the next, None when none is left.
    pub fn trim_step(&mut self, milliseconds: u32) -> Option<std::time::Duration> {
        self.scripts.as_ref()?;
        self.world.as_mut()?.trim_step(milliseconds)
    }

    /// What the page's world was granted.
    pub fn grants(&self) -> &Grants {
        &self.grants
    }

    fn input(&mut self, view: &mut View, input: Input) -> bool {
        match (self.world.as_deref_mut(), self.scripts.as_mut()) {
            (Some(w), Some(s)) => script_input(w, s, view, input),
            _ => false,
        }
    }

    /// The pointer's pending move, to the scripts now (before another input, or the frame).
    fn flush_move(&mut self, view: &mut View) {
        if let Some((at, mods)) = self.pending_move.take() {
            self.input(view, Input::Move(at, mods));
        }
    }

    /// The scripts' turn before a frame of `size` (CSS pixels), in FrogLight's order: the pointer's last move, the CSS
    /// animations' and transitions' events, the values the user gave controls, the viewport, the timers due (or the
    /// scripts started, once the view has drawn a frame: scripts asking for boxes get them).
    pub fn before_frame(&mut self, view: &mut View, size: (f64, f64)) {
        let Some(w) = self.world.as_deref_mut() else {
            // Without scripts, nobody hears them.
            view.take_css_events();
            view.take_form_inputs();
            view.take_field_inputs();
            return;
        };
        if self.scripts.is_none() && w.runs_host_scripts() {
            view.frames_follow_scripts();
        }
        match self.scripts.as_mut() {
            Some(s) => {
                if let Some((at, mods)) = self.pending_move.take() {
                    script_input(w, s, view, Input::Move(at, mods));
                }
                let events = view.take_css_events();
                s.css_events(w, view, &events);
                // (A Froglet page's logic hears what was typed into its fields; a JS page reads the field when it asks.)
                for (n, value) in view.take_field_inputs() {
                    if !w.runs_host_scripts() {
                        s.text_field_input(w, view, n, &value);
                    }
                }
                for (n, value) in view.take_form_inputs() {
                    s.form_input(w, view, n, &value);
                }
                if self.viewport != Some(size) {
                    if self.viewport.is_some() {
                        s.viewport(w, view, size.0, size.1);
                    }
                    self.viewport = Some(size);
                }
                s.frame(w, view);
            }
            None if view.frames >= 1 => {
                let Some(dom) = self.dom.take() else { return };
                let preload = self.preload.take();
                let s = Scripts::start_with_preload(
                    w,
                    view,
                    &dom,
                    &self.bytecode,
                    size,
                    self.live.take(),
                    "",
                    self.grants.clone(),
                    preload.as_ref().map(|(name, code)| (name.as_str(), code.as_str())),
                );
                w.set_budget(crate::scripts::ENTRY_MS);
                // The DOM's JSON and the bytecode are in the world now: given back.
                self.bytecode = Vec::new();
                self.viewport = Some(size);
                self.scripts = Some(s);
            }
            None => {}
        }
    }

    /// The pointer (window coordinates in CSS pixels): `kind` as the view's, `notches` the wheel's (positive down),
    /// `mods` GLFW's modifier bits. The page's scripts first; the view gets what they did not cancel.
    pub fn pointer(&mut self, view: &mut View, host: &mut dyn Host, p: Pointer, mods: i32) {
        let at = (p.x, p.y);
        view.pointer_mods = mods;
        match p.kind {
            PointerKind::Move => {
                view.pointer(host, p);
                self.pending_move = Some((at, self.mods));
            }
            PointerKind::Down | PointerKind::Up => {
                self.mods = mods;
                self.flush_move(view);
                let cancelled = self.input(view, Input::Button(p.kind, at, p.button, mods));
                // A press the page cancelled: no focus, no selection (a release always ends what the view had going).
                if cancelled && p.kind == PointerKind::Down {
                    view.cancel_selection_drag();
                } else {
                    view.pointer(host, p);
                }
            }
            PointerKind::Scroll => {
                self.flush_move(view);
                // A wheel the page cancelled (VS Code scrolls its lists and editors itself) does not scroll the view.
                if !self.input(view, Input::Wheel(at, (0.0, p.notches as f64 * WHEEL_PIXELS), mods)) {
                    view.pointer(host, p);
                }
            }
            _ => {
                view.pointer(host, p);
            }
        }
    }

    /// A completed single-finger tap. The host already excluded drags and pinches.
    /// True only when the page suppressed activation, so the host must not follow the link.
    pub fn touch_tap(&mut self, view: &mut View, host: &mut dyn Host, at: (f32, f32)) -> bool {
        self.flush_move(view);
        let previous = std::mem::replace(&mut view.pointer_mods, TOUCH_CONTACT);
        let mut prevented = false;
        for kind in [PointerKind::Down, PointerKind::Up] {
            let cancelled = self.input(view, Input::Button(kind, at, 0, TOUCH_CONTACT));
            if cancelled && kind == PointerKind::Down {
                // Preventing the compatibility mousedown blocks focus, but the
                // click can still be dispatched and activate a link.
                view.cancel_selection_drag();
                continue;
            }
            if cancelled {
                prevented = true;
                // Release selection and controls normally without also activating
                // a native anchor (including an in-page fragment).
                if view.pressed.take().is_some() {
                    view.hover(None);
                }
            }
            view.pointer(host, Pointer { kind, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false });
        }
        view.pointer_mods = previous;
        prevented
    }

    /// A trackpad's scroll at `at` (a point of the window), in pixels right and down, with its phase and momentum: the
    /// page's wheel event first, the view scrolled when the page did not cancel it (told of the gesture all the same,
    /// so that its phases keep their count), as FrogLight's loop gives it to the window's page.
    pub fn precise_scroll(&mut self, view: &mut View, host: &mut dyn Host, at: (f32, f32), delta: (f64, f64), phase: u8, momentum: u8, mods: i32) {
        self.flush_move(view);
        let cancelled = delta != (0.0, 0.0) && self.input(view, Input::Wheel(at, delta, mods));
        let (right, down) = if cancelled { (0.0, 0.0) } else { delta };
        view.precise_scroll(host, at.0, at.1, right as f32, down as f32, phase, momentum);
    }

    /// The wheel's notches at `at` (GLFW's: positive up and left), both ways, as FrogLight's loop gives them to a
    /// window's page: the page's wheel event first (in pixels, positive down and right), the view scrolled sideways and
    /// down when the page did not cancel it.
    pub fn wheel(&mut self, view: &mut View, host: &mut dyn Host, at: (f32, f32), notches: (f64, f64), mods: i32) {
        self.flush_move(view);
        let delta = (-notches.0 * WHEEL_PIXELS, -notches.1 * WHEEL_PIXELS);
        if delta != (0.0, 0.0) && self.input(view, Input::Wheel(at, delta, mods)) {
            return;
        }
        if notches.0 != 0.0 {
            view.wheel_sideways(-notches.0 as f32);
        }
        if notches.1 != 0.0 {
            let shift = mods & keys::MOD_SHIFT != 0;
            view.pointer(host, Pointer { kind: PointerKind::Scroll, x: at.0, y: at.1, button: 0, notches: -notches.1 as f32, shift });
        }
    }

    /// A pinch step at `at` (`scale` this step's, `phases` lilyframe-host's `pinch_phase` bits), as FrogLight's loop
    /// gives it to a window's page: the page hears it first (Chromium's wheel with Ctrl held), and one that cancels its
    /// first step zooms what it likes for the whole pinch; otherwise the view is magnified, its layout kept (when
    /// `magnify`: a page whose host does not draw its magnification only hears it).
    pub fn pinch(&mut self, view: &mut View, at: (f32, f32), scale: f64, phases: u8, mods: i32, magnify: bool) {
        use crate::input::pinch_phase::{BEGAN, CHANGED, ENDED};
        self.flush_move(view);
        if phases & BEGAN != 0 {
            self.pinch_taken = None;
        }
        if phases & CHANGED != 0 {
            let taken = self.input(view, Input::Pinch(at, scale, mods));
            self.pinch_taken.get_or_insert(taken);
        }
        if magnify && self.pinch_taken != Some(true) {
            view.pinch(scale as f32, at.0, at.1, phases);
        }
        if phases & ENDED != 0 {
            self.pinch_taken = None;
        }
    }

    /// The pointer left the page (the window, or the page's part of it), from `at`: what it hovered is hovered no more.
    pub fn leave(&mut self, view: &mut View, at: (f32, f32)) {
        self.pending_move = None;
        self.input(view, Input::Leave(at, self.mods));
        view.pointer_left();
    }

    /// A key as GLFW reports it, and the character it types when the host knows it (GLFW gives it right after the key);
    /// true when the page took it.
    pub fn key(&mut self, view: &mut View, host: &mut dyn Host, key: i32, action: i32, mods: i32, typed: Option<char>) -> bool {
        self.mods = mods;
        self.flush_move(view);
        let taken = self.input(view, Input::Key(key, action, mods, typed, true));
        self.swallow_char = taken && action != keys::RELEASE;
        if !taken {
            view.key(host, key, action, mods);
        }
        taken
    }

    /// What an input method did (`composing.rs`): the scripts' first, then the view's.
    pub fn compose(&mut self, view: &mut View, host: &mut dyn Host, c: &Composing) {
        self.flush_move(view);
        let taken = match (self.world.as_deref_mut(), self.scripts.as_mut()) {
            (Some(w), Some(s)) => script_compose(w, s, view, c),
            _ => false,
        };
        if !taken {
            view.compose(host, c);
        }
    }

    /// A character typed (after its key): nothing when the page took the key.
    pub fn text(&mut self, view: &mut View, host: &mut dyn Host, codepoint: u32) {
        if std::mem::take(&mut self.swallow_char) {
            return;
        }
        if !self.input(view, Input::Text(codepoint)) {
            view.text(host, codepoint);
        }
    }

    /// The system's theme changed: the page restyled for it, its scripts told.
    pub fn color_scheme(&mut self, view: &mut View, dark: bool) {
        view.set_color_scheme(dark);
        if let Some(live) = self.live.as_mut() {
            live.set_color_scheme(dark);
        }
        if let (Some(w), Some(s)) = (self.world.as_deref_mut(), self.scripts.as_mut()) {
            s.color_scheme(w, view, dark);
        }
    }

    /// `Scripts::asked_to_go`, once they started.
    pub fn asked_to_go(&mut self, view: &mut View, own: bool) {
        if let (Some(w), Some(s)) = (self.world.as_deref_mut(), self.scripts.as_mut()) {
            s.asked_to_go(w, view, own);
        }
    }

    /// `Scripts::page_left`, once they started.
    pub fn page_left(&mut self, view: &mut View, until: Instant) {
        if let (Some(w), Some(s)) = (self.world.as_deref_mut(), self.scripts.as_mut()) {
            s.page_left(w, view, until);
        }
    }

    /// The window changed otherwise than in size (its screen, an app's buttons): its scripts told.
    pub fn window_changed(&mut self, view: &mut View) {
        if let (Some(w), Some(s)) = (self.world.as_deref_mut(), self.scripts.as_mut()) {
            s.window_changed(w, view);
        }
    }

    /// When the scripts want their next turn (a timer), and whether their shells have output coming.
    pub fn next_wake(&self) -> Option<Instant> {
        self.scripts.as_ref().and_then(|s| s.next_wake())
    }

    pub fn io_pending(&self) -> bool {
        self.scripts.as_ref().is_some_and(|s| s.io_pending())
    }

    /// Where the page asked to go since the last call.
    pub fn take_navigation(&mut self) -> Option<String> {
        self.scripts.as_mut().and_then(|s| s.take_navigation())
    }

    /// The addresses the page asked to open outside the app (on a gesture or with `open-external`, `external::allowed`).
    pub fn take_opened(&mut self) -> Vec<String> {
        self.scripts.as_mut().map(|s| s.take_opened()).unwrap_or_default()
    }

    /// The site's folder, for a page compiled from one.
    pub fn site_root(&self) -> Option<String> {
        self.scripts.as_ref().and_then(|s| s.site_root())
    }

    /// The page's scripts, once started.
    pub fn scripts(&self) -> Option<&Scripts> {
        self.scripts.as_ref()
    }

    /// Calls one of the page's functions by name (a test's), what it changes applied; None before the scripts start.
    pub fn call_function(&mut self, view: &mut View, name: &str, arg: &str) -> Option<String> {
        let (Some(w), Some(s)) = (self.world.as_deref_mut(), self.scripts.as_mut()) else { return None };
        Some(s.call_function(w, view, name, arg))
    }
}

/// A page of the site the page asked to go to (`location`), as the page's path in the site's folder `root` with its
/// query or fragment: None for an address outside the site (another site or a mail is the host's rules' only, through
/// `take_opened`), a share or a device path.
pub fn page_in_site(url: &str, root: &str) -> Option<String> {
    let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
    if matches!(scheme.as_str(), "http" | "https" | "mailto") {
        return None;
    }
    let (address, rest) = url.find(['?', '#']).map_or((url, ""), |i| url.split_at(i));
    let path = crate::files::path_of(address).to_string_lossy().replace('\\', "/");
    let root = root.replace('\\', "/");
    let root = root.trim_end_matches('/');
    if root.is_empty() || path.starts_with("//") {
        return None;
    }
    let inside = path.len() > root.len()
        && path.as_bytes()[..root.len()].eq_ignore_ascii_case(root.as_bytes())
        && path.as_bytes()[root.len()] == b'/';
    if !inside {
        return None;
    }
    let page = path[root.len() + 1..].trim_start_matches('/');
    // No way out of the folder by its parents, nor by a link or a junction of the site leading out of it (the host-live
    // audit's M1: `location.href = 'link/secret.html'` had the host open a page outside the site as the site's).
    if page.split('/').any(|part| part == "..") || page.is_empty() || !crate::files::page_of_site(root, page) {
        return None;
    }
    Some(format!("{page}{rest}"))
}

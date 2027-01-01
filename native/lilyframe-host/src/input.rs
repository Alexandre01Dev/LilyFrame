//! A view's input (the C# host's LilyFrameView pointer, keyboard, selection and field handlers): the wheel, the
//! scrollbar, presses that focus and click (links to `#id` scroll), text selected by dragging, double and triple
//! presses, fields edited, Tab and Shift+Tab, Enter and Space, the scrolling keys, Ctrl+A and Ctrl+C, and the cursor.

use std::time::Instant;

use crate::page::Control;
use crate::scrollbar::Geometry;
use crate::selection::{Line, Place, TextSelection};
use crate::style::{
    DISPLAY_FLEX, DISPLAY_GRID, DISPLAY_INLINE, DISPLAY_INLINE_BLOCK, DISPLAY_INLINE_FLEX, DISPLAY_INLINE_GRID,
    DISPLAY_INLINE_TABLE, DISPLAY_NONE, DISPLAY_TABLE, DISPLAY_TABLE_FOOTER_GROUP, DISPLAY_TABLE_HEADER_GROUP, DISPLAY_TABLE_ROW,
    DISPLAY_TABLE_ROW_GROUP, POSITION_ABSOLUTE,
};
use crate::view::{CURSOR_POINTER, CURSOR_TEXT, CursorShape, Host, View};
use lilyframe_compiler::press::Press;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Move,
    Down,
    Up,
    /// The wheel: `notches` positive scroll down.
    Scroll,
    /// A precise scroll (a trackpad, a Magic Mouse): `notches` is pixels, positive scroll down, applied at once and
    /// never animated (the system's momentum carries it on). See `View::precise_scroll`.
    Pixels,
}

/// The scroller a precise gesture is latched to, from its first movement to the next gesture (macOS latches a gesture,
/// its momentum included, to the scroller it began over).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollLatch {
    Window,
    Field(usize),
}

/// A pinch's phases as bits (`View::pinch`): the fingers began, moved, lifted.
pub mod pinch_phase {
    pub const BEGAN: u8 = 1;
    pub const CHANGED: u8 = 2;
    pub const ENDED: u8 = 4;
}

/// window_scroll_event's phase codes (the fingers' gesture and the momentum's).
pub mod scroll_phase {
    pub const NONE: u8 = 0;
    pub const MAY_BEGIN: u8 = 1;
    pub const BEGAN: u8 = 2;
    pub const CHANGED: u8 = 3;
    pub const STATIONARY: u8 = 4;
    pub const ENDED: u8 = 5;
    pub const CANCELLED: u8 = 6;
}

/// A pointer event in window coordinates.
#[derive(Debug, Clone, Copy)]
pub struct Pointer {
    pub kind: PointerKind,
    pub x: f32,
    pub y: f32,
    /// 0 left, 1 right, 2 middle.
    pub button: u32,
    pub notches: f32,
    pub shift: bool,
}

/// GLFW's key codes and modifiers, as the engine passes them.
pub mod keys {
    pub const SPACE: i32 = 32;
    pub const A: i32 = 65;
    pub const C: i32 = 67;
    pub const V: i32 = 86;
    pub const X: i32 = 88;
    pub const Y: i32 = 89;
    pub const Z: i32 = 90;
    pub const ESCAPE: i32 = 256;
    pub const ENTER: i32 = 257;
    pub const TAB: i32 = 258;
    pub const BACKSPACE: i32 = 259;
    pub const DELETE: i32 = 261;
    pub const RIGHT: i32 = 262;
    pub const LEFT: i32 = 263;
    pub const DOWN: i32 = 264;
    pub const UP: i32 = 265;
    pub const PAGE_UP: i32 = 266;
    pub const PAGE_DOWN: i32 = 267;
    pub const HOME: i32 = 268;
    pub const END: i32 = 269;
    pub const F4: i32 = 293;
    pub const KP_ENTER: i32 = 335;
    pub const MOD_SHIFT: i32 = 1;
    pub const MOD_CONTROL: i32 = 2;
    pub const MOD_ALT: i32 = 4;
    pub const MOD_SUPER: i32 = 8;
    pub const RELEASE: i32 = 0;
    pub const PRESS: i32 = 1;
    pub const REPEAT: i32 = 2;

    /// A key as the DOM names it (KeyboardEvent.key) on a US layout: what a printable key types (a host with the user's
    /// layout gives its own: `printable`), the name of any other.
    pub fn name(key: i32, mods: i32) -> String {
        if let Some(named) = named(key) {
            return named.into();
        }
        let shift = mods & MOD_SHIFT != 0;
        match key {
            k if (65..=90).contains(&k) => {
                let c = k as u8 as char;
                if shift { c.to_string() } else { c.to_ascii_lowercase().to_string() }
            }
            k => match us_printable(k) {
                Some((plain, shifted)) => (if shift { shifted } else { plain }).to_string(),
                None => "Unidentified".into(),
            },
        }
    }

    /// Whether a key types a character (a letter, a digit, punctuation, space, the keypad's digits and signs).
    pub fn printable(key: i32) -> bool {
        key == SPACE || (65..=90).contains(&key) || us_printable(key).is_some() || (320..=334).contains(&key) && key != 335
    }

    /// The name of a key that types nothing (KeyboardEvent.key), or a keypad key's.
    fn named(key: i32) -> Option<&'static str> {
        Some(match key {
            ENTER | KP_ENTER => "Enter",
            ESCAPE => "Escape",
            TAB => "Tab",
            BACKSPACE => "Backspace",
            260 => "Insert",
            DELETE => "Delete",
            LEFT => "ArrowLeft",
            RIGHT => "ArrowRight",
            UP => "ArrowUp",
            DOWN => "ArrowDown",
            HOME => "Home",
            END => "End",
            PAGE_UP => "PageUp",
            PAGE_DOWN => "PageDown",
            SPACE => " ",
            280 => "CapsLock",
            281 => "ScrollLock",
            282 => "NumLock",
            283 => "PrintScreen",
            284 => "Pause",
            340 | 344 => "Shift",
            341 | 345 => "Control",
            342 | 346 => "Alt",
            343 | 347 => "Meta",
            348 => "ContextMenu",
            k @ 290..=313 => F_KEYS[(k - 290) as usize],
            _ => return None,
        })
    }

    const F_KEYS: [&str; 24] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15", "F16", "F17", "F18",
        "F19", "F20", "F21", "F22", "F23", "F24",
    ];

    /// What a punctuation or digit key types on a US layout, without and with Shift; the keypad's.
    fn us_printable(key: i32) -> Option<(&'static str, &'static str)> {
        Some(match key {
            39 => ("'", "\""),
            44 => (",", "<"),
            45 => ("-", "_"),
            46 => (".", ">"),
            47 => ("/", "?"),
            48 => ("0", ")"),
            49 => ("1", "!"),
            50 => ("2", "@"),
            51 => ("3", "#"),
            52 => ("4", "$"),
            53 => ("5", "%"),
            54 => ("6", "^"),
            55 => ("7", "&"),
            56 => ("8", "*"),
            57 => ("9", "("),
            59 => (";", ":"),
            61 => ("=", "+"),
            91 => ("[", "{"),
            92 => ("\\", "|"),
            93 => ("]", "}"),
            96 => ("`", "~"),
            162 => ("\\", "|"),
            k @ 320..=329 => (DIGITS[(k - 320) as usize], DIGITS[(k - 320) as usize]),
            330 => (".", "."),
            331 => ("/", "/"),
            332 => ("*", "*"),
            333 => ("-", "-"),
            334 => ("+", "+"),
            336 => ("=", "="),
            _ => return None,
        })
    }

    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

    /// The physical key (KeyboardEvent.code), as the DOM names its place on a US layout.
    pub fn code(key: i32) -> &'static str {
        match key {
            k @ 65..=90 => LETTER_CODES[(k - 65) as usize],
            k @ 48..=57 => DIGIT_CODES[(k - 48) as usize],
            k @ 320..=329 => NUMPAD_CODES[(k - 320) as usize],
            k @ 290..=313 => F_KEYS[(k - 290) as usize],
            SPACE => "Space",
            39 => "Quote",
            44 => "Comma",
            45 => "Minus",
            46 => "Period",
            47 => "Slash",
            59 => "Semicolon",
            61 => "Equal",
            91 => "BracketLeft",
            92 => "Backslash",
            93 => "BracketRight",
            96 => "Backquote",
            161 | 162 => "IntlBackslash",
            ESCAPE => "Escape",
            ENTER => "Enter",
            TAB => "Tab",
            BACKSPACE => "Backspace",
            260 => "Insert",
            DELETE => "Delete",
            RIGHT => "ArrowRight",
            LEFT => "ArrowLeft",
            DOWN => "ArrowDown",
            UP => "ArrowUp",
            PAGE_UP => "PageUp",
            PAGE_DOWN => "PageDown",
            HOME => "Home",
            END => "End",
            280 => "CapsLock",
            281 => "ScrollLock",
            282 => "NumLock",
            283 => "PrintScreen",
            284 => "Pause",
            330 => "NumpadDecimal",
            331 => "NumpadDivide",
            332 => "NumpadMultiply",
            333 => "NumpadSubtract",
            334 => "NumpadAdd",
            335 => "NumpadEnter",
            336 => "NumpadEqual",
            340 => "ShiftLeft",
            341 => "ControlLeft",
            342 => "AltLeft",
            343 => "MetaLeft",
            344 => "ShiftRight",
            345 => "ControlRight",
            346 => "AltRight",
            347 => "MetaRight",
            348 => "ContextMenu",
            _ => "",
        }
    }

    const LETTER_CODES: [&str; 26] = [
        "KeyA", "KeyB", "KeyC", "KeyD", "KeyE", "KeyF", "KeyG", "KeyH", "KeyI", "KeyJ", "KeyK", "KeyL", "KeyM", "KeyN", "KeyO",
        "KeyP", "KeyQ", "KeyR", "KeyS", "KeyT", "KeyU", "KeyV", "KeyW", "KeyX", "KeyY", "KeyZ",
    ];
    const DIGIT_CODES: [&str; 10] = ["Digit0", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9"];
    const NUMPAD_CODES: [&str; 10] =
        ["Numpad0", "Numpad1", "Numpad2", "Numpad3", "Numpad4", "Numpad5", "Numpad6", "Numpad7", "Numpad8", "Numpad9"];

    /// The key's KeyboardEvent.keyCode on a US layout (Windows' virtual key, as browsers give it); 0 for none.
    pub fn key_code(key: i32) -> u32 {
        match key {
            k @ (48..=57 | 65..=90) => k as u32,
            k @ 320..=329 => 96 + (k - 320) as u32,
            k @ 290..=313 => 112 + (k - 290) as u32,
            SPACE => 32,
            39 => 222,
            44 => 188,
            45 => 189,
            46 => 190,
            47 => 191,
            59 => 186,
            61 => 187,
            91 => 219,
            92 => 220,
            93 => 221,
            96 => 192,
            161 | 162 => 226,
            ESCAPE => 27,
            ENTER | KP_ENTER => 13,
            TAB => 9,
            BACKSPACE => 8,
            260 => 45,
            DELETE => 46,
            RIGHT => 39,
            LEFT => 37,
            DOWN => 40,
            UP => 38,
            PAGE_UP => 33,
            PAGE_DOWN => 34,
            HOME => 36,
            END => 35,
            280 => 20,
            281 => 145,
            282 => 144,
            283 => 44,
            284 => 19,
            330 => 110,
            331 => 111,
            332 => 106,
            333 => 109,
            334 => 107,
            340 | 344 => 16,
            341 | 345 => 17,
            342 | 346 => 18,
            343 => 91,
            347 => 92,
            348 => 93,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SelectionPoint {
    place: Place,
    past_end: bool,
    inert: bool,
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

impl View {
    /// A point of the window as the page has it: magnified by a pinch, then zoomed (the window's corner fixed).
    pub(crate) fn page_point(&self, x: f32, y: f32) -> (f32, f32) {
        let (mut x, mut y) = (x, y);
        let origin = (self.bounds.x * self.zoom, self.bounds.y * self.zoom);
        if self.pinch.magnified() {
            let at = self.pinch.unmagnify((x - origin.0, y - origin.1));
            (x, y) = (origin.0 + at.0, origin.1 + at.1);
        }
        if self.zoom != 1.0 {
            x = self.bounds.x + (x - self.bounds.x * self.zoom) / self.zoom;
            y = self.bounds.y + (y - self.bounds.y * self.zoom) / self.zoom;
        }
        (x, y)
    }

    /// A pointer event; returns whether the view used it. `cursor` is what the pointer looks like afterwards.
    pub fn pointer(&mut self, host: &mut dyn Host, e: Pointer) -> bool {
        let dom_release = e.kind == PointerKind::Up && e.button == 0 && std::mem::take(&mut self.dom_release);
        self.doc.settle();
        // Magnified by a pinch, then zoomed: the pointer in the page's units (the window's corner fixed). The window's
        // own bars are not magnified: they read where it is before the magnification (`window_pointer`).
        let mut e = e;
        self.window_pointer = (e.x, e.y);
        if !self.scripted && matches!(e.kind, PointerKind::Down | PointerKind::Up) {
            self.ask_menu(e.kind, e.button, 0, (e.x, e.y), None);
        }
        (e.x, e.y) = self.page_point(e.x, e.y);
        // Ctrl and the wheel: the next zoom level (as Chromium; the page does not scroll).
        if e.kind == PointerKind::Scroll && self.ctrl && self.options.zoom_enabled && self.options.wheel_zoom && e.notches != 0.0 {
            self.zoom_step(if e.notches < 0.0 { 1 } else { -1 });
            return true;
        }
        // The text's lines for a press, a release or a drag (a move over the page needs none: the text cursor is found from
        // the text commands' boxes; measuring every line of a big page at each move brought all of it back in memory).
        // Nor does the wheel, which only scrolls (a text area under it measures its own text, `field_wheel`): each notch
        // painted the whole page to measure its lines, and its band again at the next frame, 250 to 600 ms a notch on
        // the worst page's 57,000 nodes.
        if matches!(e.kind, PointerKind::Down | PointerKind::Up) || self.selecting || self.field_selecting {
            self.measure_lines();
        }
        let local = (e.x - self.bounds.x, e.y - self.bounds.y);
        if e.kind == PointerKind::Up && e.button == 0 {
            self.states_active = None;
            self.states_drawn[1] = None;
        }
        // Where the page's cursor is worked out again from when what is under the pointer changes (`update_cursor`),
        // whatever the event: Chromium's last known mouse position. None over what has a cursor of its own (a bar, a
        // date picker, a web view's iframe).
        (self.cursor_point, self.cursor_key) = (Some((e.x, e.y)), None);
        // An open date picker first: it is over everything, and the wheel scrolls it, not the page.
        if self.date_picker_pointer(host, &e) {
            self.cursor_point = None;
            return true;
        }
        if self.field_wheel(&e, local) {
            return true;
        }
        // A scrolling box's bars: their thumbs dragged, their arrows and tracks pressed.
        if self.box_bar_pointer(&e) {
            self.cursor_point = None;
            return true;
        }
        // The wheel scrolls the innermost page under the pointer that can scroll that way: an iframe's first.
        if e.kind == PointerKind::Scroll && self.iframe_pointer(host, &e, local) {
            return true;
        }
        // Then a box of the page that scrolls (overflow: auto, scroll), the innermost that can go that way.
        if matches!(e.kind, PointerKind::Scroll | PointerKind::Pixels) && self.box_wheel(local, e.notches as f64, e.kind == PointerKind::Pixels, false) {
            return true;
        }
        if self.scroll_pointer(&e, local) {
            self.states_at = None;
            self.cursor_point = None;
            return true;
        }
        self.states_at = Some(local);
        if e.kind == PointerKind::Down && e.button == 0 && self.options.states {
            self.states_active = self.deepest_at(local.0, local.1);
            self.states_drawn[1] = self.drawn_element_at(self.states_active, local.0, local.1);
        }
        // (Before the nodes below are found: a tick may give the page another tree.)
        let ticks_itself = e.button == 0 && matches!(e.kind, PointerKind::Down | PointerKind::Up) && self.tick_pointer(e.kind == PointerKind::Down, local);
        // Over an iframe showing a page of ours (or pressed in one): its page's.
        if self.iframe_pointer(host, &e, local) {
            return true;
        }
        let over = self.hit_at(local.0, local.1);
        // Where the keys scroll from: the node pressed, up to the page (Chromium's scroller of the last click).
        if e.kind == PointerKind::Down && e.button == 0 {
            self.keys_scroll_from = self.deepest_at(local.0, local.1);
        }
        // Over an iframe the host shows itself (a web view): its page's pointer.
        if let Some(frame) = self.deepest_at(local.0, local.1)
            && self.page.nodes[frame].tag.as_deref() == Some("iframe")
            && host.frame_pointer(frame, &e)
        {
            self.cursor_point = None;
            return true;
        }
        // (A press in a text control whose page's scripts have it: they placed its caret, `script_field` shows it. The
        // view's own went where the scripts, which type, never heard of it: what was typed next went to the old place.)
        if e.kind == PointerKind::Down && self.press_edits && self.field_node_of(over).is_some_and(|n| self.fields.contains_key(&n)) {
            (self.press_edits, self.selecting) = (false, false);
            self.selection.clear();
            self.show_caret();
            self.cursor = CursorShape::Keyword(CURSOR_TEXT);
            return true;
        }
        if self.field_pointer(host, &e, (e.x, e.y), over) {
            return true;
        }
        if e.kind == PointerKind::Down && e.button == 0 && self.date_press(local.0, local.1) {
            self.cursor_point = None;
            return true;
        }
        self.slider_pointer(&e, local, over);
        // (A text selection: its drag keeps the I-beam, `update_cursor` waits for its release.)
        if self.select_pointer(&e, local, over) {
            return true;
        }
        match e.kind {
            PointerKind::Move => {
                self.hover(over);
                self.video_pointed(over);
            }
            PointerKind::Down if e.button == 0 => {
                self.hover(over);
                self.pressed = over;
                let f = self.focusable_at(local.0, local.1);
                self.doc.focus(&self.page, f, false);
                if let Some(o) = over
                    && self.page.nodes[o].pressed_rgba != 0
                {
                    let rgba = self.page.nodes[o].pressed_rgba;
                    self.doc.set_background(o, rgba);
                }
            }
            PointerKind::Up if e.button == 0 => {
                let pressed = self.pressed.take();
                if let Some(p) = pressed {
                    let rgba = self.background(p, p == over.unwrap_or(usize::MAX));
                    self.doc.set_background(p, rgba);
                    // A label gives its control the focus (where a page's DOM does not do it).
                    if Some(p) == over && !dom_release && let Some(control) = self.labelled(p) {
                        self.doc.focus(&self.page, Some(control), false);
                    }
                    // Preserve native press cleanup, but never flip a DOM checkbox a second time, nor choose a list's row again.
                    let ticked = (dom_release || ticks_itself) && self.toggle_of(p).is_some();
                    if Some(p) == over && !ticked && !(dom_release && self.page.nodes[p].control == Control::ListOption) {
                        if let Some(player) = self.audio_player(p) {
                            player.audio_click(e.x, e.y);
                        } else if !self.play_wanted(p) {
                            self.activate(p);
                        }
                    }
                }
            }
            _ => {}
        }
        self.cursor = self.cursor_for(over, (e.x, e.y));
        true
    }

    /// The cursor where the pointer rests, worked out again when what is under it may have changed since (a state, a
    /// script's style, class or stylesheet, a page compiled again, a scroll, an iframe's page): Chromium's
    /// EventHandler::UpdateCursor, which ScheduleCursorUpdate runs 50 ms after a style changed a cursor
    /// (LayoutObject::StyleDidChange), hit-testing the last mouse position with no move. Here at the end of each frame.
    /// Over a page of ours in an iframe, its cursor (its own frame, drawn in this one, worked it out): the view under the
    /// pointer owns it, as Chromium's CursorManager shows the cursor of the widget under the mouse.
    pub(crate) fn update_cursor(&mut self) {
        let Some(p) = self.cursor_point else { return };
        // A text selection dragged, a field's text: the I-beam the drag's moves give (Chromium's SelectCursor keeps it
        // while a selection is dragged).
        if self.selecting && self.held || self.field_selecting {
            return;
        }
        let local = (p.0 - self.bounds.x, p.1 - self.bounds.y);
        let cursor = if let Some(frame) = self.frame_under(p, local) {
            match self.iframes.get(&frame).and_then(|f| f.view.as_ref()) {
                Some(view) => view.cursor,
                None => return,
            }
        } else {
            let key = (p, self.states_key, self.doc.revision(), self.page_serial, self.cursor_generation);
            if self.cursor_key == Some(key) {
                return;
            }
            self.cursor_key = Some(key);
            let over = self.hit_at(local.0, local.1);
            // The hover with it, drawn at the next frame: a button whose click opens a dialog over it is hovered no more,
            // and is again once the dialog closes, with no move (measured in Chromium).
            if over != self.hovered && self.pressed.is_none() {
                self.hover(over);
                self.wake_now();
            }
            self.cursor_for(over, p)
        };
        if cursor != self.cursor {
            static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *TRACE.get_or_init(|| std::env::var_os("FROG_TRACE_CURSOR").is_some()) {
                eprintln!("update_cursor: {:?} -> {cursor:?} at ({:.0}, {:.0}), no move", self.cursor, p.0, p.1);
            }
            self.cursor = cursor;
        }
    }

    fn background(&self, n: usize, hovered: bool) -> u32 {
        let node = &self.page.nodes[n];
        if hovered && node.hover_rgba != 0 { node.hover_rgba } else { node.style.rgba() }
    }

    pub(crate) fn hover(&mut self, over: Option<usize>) {
        if over == self.hovered {
            return;
        }
        if let Some(h) = self.hovered
            && Some(h) != self.pressed
        {
            let rgba = self.background(h, false);
            self.doc.set_background(h, rgba);
        }
        self.hovered = over;
        if let Some(o) = over
            && Some(o) != self.pressed
        {
            let rgba = self.background(o, true);
            self.doc.set_background(o, rgba);
        }
    }

    /// A list box's option chosen: the only one (a click), or added or taken away (`toggle`, Ctrl on a multiple one);
    /// the chosen ones white on #767676, or near black on #C3C3C3 where the list is dark, the others in the list's colour
    /// (Edge 159). For a page without scripts: theirs choose it (0895-select.js), and its rules say how it looks.
    pub fn choose_list_option(&mut self, option: usize, toggle: bool) {
        let mut list = self.page.nodes[option].parent;
        while let Some(l) = list.filter(|&l| self.page.nodes[l].control != Control::ListBox) {
            list = self.page.nodes[l].parent;
        }
        let Some(list) = list else { return };
        if self.page.nodes[option].disabled || self.page.nodes[list].disabled {
            return;
        }
        let multiple = self.page.nodes[list].multiple;
        let text_rgba = self.page.nodes[list].list_text_rgba;
        let (chosen_rgba, chosen_text) = if self.page.nodes[list].control_dark { (0xC3C3C3FF, 0x101010FF) } else { (0x767676FF, 0xFFFFFFFF) };
        // The list's subtree: the nodes after it in preorder while they are under it.
        let mut options = Vec::new();
        let mut stack = vec![list];
        while let Some(n) = stack.pop() {
            if self.page.nodes[n].control == Control::ListOption {
                options.push(n);
            }
            stack.extend(self.page.nodes[n].children.iter().rev());
        }
        for other in options {
            let was = self.page.nodes[other].checked;
            let chosen = if toggle && multiple { if other == option { !was } else { was } } else { other == option };
            if chosen == was && other != option {
                continue;
            }
            self.page.nodes[other].checked = chosen;
            // Its own background too: the pointer leaving it puts that back.
            let rgba = if chosen { chosen_rgba } else { 0 };
            self.page.nodes[other].style.set_rgba(rgba);
            self.doc.set_background(other, rgba);
            if let Some(leaf) = self.page.nodes[other].children.iter().copied().find(|&c| self.page.nodes[c].text.is_some()) {
                self.page.nodes[leaf].text_style.rgba = if chosen { chosen_text } else { text_rgba };
                self.doc.text_changed(&self.page, leaf);
            }
        }
    }

    /// The arrows in a focused list box: the option after or before the chosen one, alone.
    fn list_box_key(&mut self, key: i32) -> bool {
        use keys::*;
        if !matches!(key, DOWN | UP | HOME | END) {
            return false;
        }
        let Some(list) = self.doc.focused().0.filter(|&f| self.page.nodes[f].control == Control::ListBox) else { return false };
        let mut options = Vec::new();
        let mut stack = vec![list];
        while let Some(n) = stack.pop() {
            if self.page.nodes[n].control == Control::ListOption && !self.page.nodes[n].disabled {
                options.push(n);
            }
            stack.extend(self.page.nodes[n].children.iter().rev());
        }
        if options.is_empty() {
            return true;
        }
        let at = options.iter().rposition(|&o| self.page.nodes[o].checked);
        let next = match key {
            DOWN => at.map_or(0, |a| (a + 1).min(options.len() - 1)),
            UP => at.map_or(0, |a| a.saturating_sub(1)),
            HOME => 0,
            _ => options.len() - 1,
        };
        self.choose_list_option(options[next], false);
        true
    }

    /// A click on a button or a link: its counter counts; a `#id` link scrolls to its target.
    pub fn activate(&mut self, n: usize) {
        if self.page.nodes[n].control == Control::ListOption {
            let toggle = self.ctrl;
            self.choose_list_option(n, toggle);
            return;
        }
        // A checkbox toggles, a radio button is checked (the others of its group unchecked); a label does it to its
        // control (its for attribute's, else the one in it), as a browser does.
        if let Some(t) = self.toggle_of(n).filter(|&t| !self.page.nodes[t].disabled) {
            if self.page.nodes[t].control == Control::Checkbox {
                self.page.nodes[t].checked = !self.page.nodes[t].checked;
            } else if !self.page.nodes[t].checked {
                let group = self.page.nodes[t].form.as_ref().and_then(|f| f.radio.clone());
                if let Some(group) = group {
                    for node in self.page.nodes.iter_mut() {
                        if node.control == Control::Radio && node.form.as_ref().and_then(|f| f.radio.as_deref()) == Some(group.as_str()) {
                            node.checked = false;
                        }
                    }
                }
                self.page.nodes[t].checked = true;
            }
        }
        if let Some(counter) = self.page.nodes[n].counter.clone() {
            let clicks = self.clicks.entry(n).or_insert(0);
            *clicks += 1;
            let text = if *clicks == 1 { counter.one.clone() } else { counter.many.replace("{n}", &clicks.to_string()) };
            if let Some(label) = counter.label {
                self.page.nodes[label].text = Some(text);
                self.doc.text_changed(&self.page, label);
            }
        }
        // (A page's scripts go there themselves, as its DOM's click has it, or not when it was cancelled: 07-window.js.)
        if let Some(href) = self.page.nodes[n].href.clone().filter(|_| !self.scripted)
            && let Some(id) = href.strip_prefix('#')
        {
            self.scroll_to_id(&percent_decode(id));
        }
    }

    /// The checkbox or radio button a click on `n` acts on: itself, or a label's (its `for`'s, else the one in it).
    fn toggle_of(&self, n: usize) -> Option<usize> {
        let node = &self.page.nodes[n];
        if node.is_toggle() {
            return Some(n);
        }
        self.labelled(n).filter(|&control| self.page.nodes[control].is_toggle())
    }

    /// The control of the label `n`: its `for`'s, else the first in it (HTML's « labeled control »).
    fn labelled(&self, n: usize) -> Option<usize> {
        let nodes = &self.page.nodes;
        if nodes[n].tag.as_deref() != Some("label") {
            return None;
        }
        let labelable = |node: &crate::page::Node| node.is_toggle() || node.field.is_some() || node.control == Control::Button;
        if let Some(id) = nodes[n].form.as_ref().and_then(|f| f.label_for.as_deref()) {
            return nodes.iter().position(|o| o.name.as_deref() == Some(id) && labelable(o));
        }
        let mut stack = vec![n];
        while let Some(m) = stack.pop() {
            if labelable(&nodes[m]) {
                return Some(m);
            }
            stack.extend(nodes[m].children.iter().rev().copied());
        }
        None
    }

    /// Whether a point of the window is over the page's selectable text: its lines when they are current, otherwise its
    /// text commands' boxes (the C# LilyTextSelection.Over).
    fn over_text(&self, x: f32, y: f32) -> bool {
        let origin = (self.bounds.x, self.bounds.y);
        if self.selection.is_current(self.doc.paint_read(), origin) {
            return self.selection.over(&self.page, (x, y), |leaf| self.across(leaf));
        }
        self.doc.paint.iter().any(|c| {
            if c.kind != crate::core::PAINT_TEXT {
                return false;
            }
            let leaf = self.doc.node_of(c.node).map(|n| self.page.stands_for(n).unwrap_or(n));
            let Some(leaf) = leaf.filter(|&n| self.page.nodes[n].selectable) else { return false };
            let (left, top) = (origin.0 + c.rect.x - self.across(leaf), origin.1 + c.rect.y + self.shift(Some(leaf)));
            y >= top && y < top + c.rect.height && x >= left && x < left + c.rect.width
        })
    }

    /// The cursor at a point of the window, `over` the node there that reacts to the pointer.
    fn cursor_for(&mut self, over: Option<usize>, p: (f32, f32)) -> CursorShape {
        match self.drawn_cursor_at(p.0 - self.bounds.x, p.1 - self.bounds.y) {
            Some(keyword) => CursorShape::Keyword(keyword),
            None => self.box_cursor_for(over, p),
        }
    }

    fn box_cursor_for(&self, over: Option<usize>, p: (f32, f32)) -> CursorShape {
        // The core resolves the cursor from every box, painted or not, and works `auto` out as a browser does: VS
        // Code says `text` over the whole surface of its editor, not only over the glyphs, and the host has no node
        // of its own for a box that paints nothing. Its answer wins whenever the page named a cursor (anything but
        // `auto` and `default`); the rest is worked out below, as before.
        let (dx, dy) = ((p.0 - self.bounds.x + self.scroll_x()) as f64, (p.1 - self.bounds.y + self.scroll_y()) as f64);
        let from_core = self.doc.cursor_at(dx, dy).unwrap_or(0);
        static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *TRACE.get_or_init(|| std::env::var_os("FROG_TRACE_CURSOR").is_some()) {
            let keyword = over.map(|n| self.page.nodes[n].cursor.keyword);
            eprintln!(
                "cursor_for: over {over:?} keyword {keyword:?} field {} selection {} over_text {} click {:?}",
                self.field_node_of(over).is_some(),
                self.options.selection.enabled,
                self.over_text(p.0, p.1),
                over.map(|n| self.page.nodes[n].click),
            );
            eprintln!("cursor_for: the core says {from_core}");
        }
        // The core numbers its keywords from 1 (`auto` 1, `default` 2, `text` 11, as the engine does); CursorShape
        // numbers them from 0. Past `default` the page named a cursor of its own, and that one wins.
        if from_core > 2 {
            return CursorShape::Keyword((from_core - 1) as u8);
        }
        // Text with no node under the pointer (the host knows the boxes it tracks, not every leaf a scripted page
        // makes: VS Code's code lines are such text) still asks for the I-beam, as it does under a node.
        let Some(n) = over else {
            return if self.options.selection.enabled && self.over_text(p.0, p.1) {
                CursorShape::Keyword(CURSOR_TEXT)
            } else {
                CursorShape::Default
            };
        };
        let keyword = self.page.nodes[n].cursor.keyword;
        if keyword == 0 {
            if self.field_node_of(Some(n)).is_some()
                || self.options.selection.enabled && self.over_text(p.0, p.1)
            {
                return CursorShape::Keyword(CURSOR_TEXT);
            }
            return if self.page.nodes[n].click { CursorShape::Keyword(CURSOR_POINTER) } else { CursorShape::Default };
        }
        CursorShape::Keyword(keyword)
    }

    /// The wheel over a box that scrolls (the C# host's `BoxWheel`, 90a02fdd): the innermost under the pointer that can
    /// still go that way moves (a notch as the window's: lines, or a share of its scrollport; a precise scroll's pixels as
    /// they come), the others and the page staying; at its end, the next one out (scroll chaining, as Chromium).
    /// `across`: `amount` is sideways. A precise gesture latched to the window stays there.
    pub(crate) fn box_wheel(&mut self, local: (f32, f32), amount: f64, pixels: bool, across: bool) -> bool {
        if amount == 0.0 || pixels && self.scroll_latch == Some(ScrollLatch::Window) {
            return false;
        }
        let mut at = self.deepest_at(local.0, local.1);
        while let Some(n) = at {
            if n == self.page.root() {
                break;
            }
            at = self.page.nodes[n].parent;
            if !self.user_scrolls(n) {
                continue;
            }
            // Along the wheel's axis only: `overflow-x: auto; overflow-y: hidden` scrolls sideways, and the wheel goes
            // past it to the box around (Chromium's; Tadpole's code block, which overflows its box by a few pixels).
            let style = &self.page.nodes[n].style;
            let axis = if across { style.overflow() } else { style.overflow_y() };
            if !matches!(axis, crate::style::OVERFLOW_AUTO | crate::style::OVERFLOW_SCROLL) {
                continue;
            }
            let Some(state) = self.doc.scroll_state(n) else { continue };
            if !state.moves(true) && !state.moves(false) {
                continue;
            }
            let port = self.scrollports.get(&n).map_or(self.bounds, |p| p.0);
            // As far on the screen as the fingers (already in the page's units as shown) or the notch went, magnified or not.
            let delta = if pixels {
                amount
            } else {
                self.options.behavior.wheel_delta(amount, if across { port.w } else { port.h } as f64) / self.pinch.scale() as f64
            };
            let (x, y) = if across {
                ((state.x + delta).clamp(state.min_x, state.max_x), state.y)
            } else {
                (state.x, (state.y + delta).clamp(state.min_y, state.max_y))
            };
            if x == state.x && y == state.y {
                continue;
            }
            self.snapping.directed = !pixels;
            self.doc.scroll(n, x, y);
            if let Some((down, sideways)) = self.box_bars.get_mut(&n) {
                down.touch();
                sideways.touch();
            }
            return true;
        }
        false
    }

    /// An arrow, Page Up or Down, Home or End on a box that scrolls (the C# host's `BoxKey`, b81b94c1): the innermost
    /// around the last pressed node (or the focused one, after Tab) that can still go that way moves (a step, a page of
    /// its scrollport, to an end); false when none can.
    fn box_key(&mut self, key: i32) -> bool {
        use keys::*;
        let mut at = self.keys_scroll_from.filter(|&n| n < self.page.nodes.len()).or_else(|| self.doc.focused().0);
        while let Some(n) = at {
            if n == self.page.root() {
                break;
            }
            at = self.page.nodes[n].parent;
            if !self.user_scrolls(n) {
                continue;
            }
            let Some(state) = self.doc.scroll_state(n).filter(|s| s.moves(false)) else { continue };
            let b = &self.options.behavior;
            let page = self.scrollports.get(&n).map_or(self.bounds.h, |p| p.0.h) as f64 * b.page_fraction;
            let y = match key {
                DOWN => state.y + b.arrow_step,
                UP => state.y - b.arrow_step,
                PAGE_DOWN => state.y + page,
                PAGE_UP => state.y - page,
                HOME => state.min_y,
                _ => state.max_y,
            }
            .clamp(state.min_y, state.max_y);
            if y == state.y {
                continue;
            }
            self.snapping.directed = true;
            self.doc.scroll(n, state.x, y);
            if let Some(bars) = self.box_bars.get_mut(&n) {
                bars.0.touch();
            }
            return true;
        }
        false
    }

    /// The pointer on a scrolling box's bars, as on the window's (the C# host's `BoxBarPointer`): its thumb dragged (the
    /// box following it), an arrow a step, the track a page of the box towards the pointer; over a bar, the bar lights up
    /// and the page's hover is left.
    fn box_bar_pointer(&mut self, e: &Pointer) -> bool {
        if !matches!(e.kind, PointerKind::Down | PointerKind::Move | PointerKind::Up) {
            return false;
        }
        let p = (e.x, e.y);
        let inside = |r: &crate::draw::Rect| r.w > 0.0 && r.h > 0.0 && r.contains(p.0, p.1);
        if let Some((n, across, from, scroll)) = self.box_drag {
            if e.kind == PointerKind::Move {
                let at = self.box_geometry.iter().find(|g| g.0 == n).copied();
                if let (Some((_, upright, sideways, _)), Some(now)) = (at, self.doc.scroll_state(n)) {
                    let g = if across { sideways } else { upright };
                    let room = if across { g.bar.w - g.up.w - g.down.w - g.thumb.w } else { g.bar.h - g.up.h - g.down.h - g.thumb.h };
                    let (least, most) = now.range(across);
                    let max = most - least;
                    let to = scroll + ((if across { p.0 } else { p.1 }) - from) as f64 * if room > 0.0 { max / room as f64 } else { 0.0 };
                    self.doc.scroll(n, if across { to } else { now.x }, if across { now.y } else { to });
                    if let Some(bars) = self.box_bars.get_mut(&n) {
                        if across { bars.1.touch() } else { bars.0.touch() }
                    }
                }
            } else if e.kind == PointerKind::Up && e.button == 0 {
                if let Some(bars) = self.box_bars.get_mut(&n) {
                    (bars.0.dragging, bars.1.dragging) = (false, false);
                }
                self.box_drag = None;
            }
            return true;
        }
        // The bar under the pointer: the last drawn over it.
        let mut hit = None;
        for &(n, upright, sideways, port) in &self.box_geometry {
            if upright.shown && inside(&upright.bar) {
                hit = Some((n, false, upright, port));
            } else if sideways.shown && inside(&sideways.bar) {
                hit = Some((n, true, sideways, port));
            }
        }
        if e.kind == PointerKind::Move {
            for (&n, (down, sideways)) in self.box_bars.iter_mut() {
                let on = hit.filter(|h| h.0 == n);
                let over_down = on.is_some_and(|h| !h.1);
                let over_across = on.is_some_and(|h| h.1);
                let arrow = |g: &Geometry| if inside(&g.up) { -1 } else if inside(&g.down) { 1 } else { 0 };
                (down.hot, down.over_thumb) = (over_down, over_down && on.is_some_and(|h| inside(&h.2.thumb)));
                (sideways.hot, sideways.over_thumb) = (over_across, over_across && on.is_some_and(|h| inside(&h.2.thumb)));
                down.over_arrow = if over_down { on.map_or(0, |h| arrow(&h.2)) } else { 0 };
                sideways.over_arrow = if over_across { on.map_or(0, |h| arrow(&h.2)) } else { 0 };
                if over_down {
                    down.touch();
                } else if over_across {
                    sideways.touch();
                }
            }
            if hit.is_none() {
                return false;
            }
            self.hover(None);
            self.cursor = CursorShape::Default;
            return true;
        }
        let Some((n, across, g, port)) = hit else { return false };
        if e.kind == PointerKind::Down
            && e.button == 0
            && let Some(state) = self.doc.scroll_state(n)
        {
            let along = if across { p.0 } else { p.1 };
            let from = if across { state.x } else { state.y };
            if inside(&g.thumb) {
                if let Some(bars) = self.box_bars.get_mut(&n) {
                    if across { bars.1.dragging = true } else { bars.0.dragging = true }
                }
                self.box_drag = Some((n, across, along, from));
                return true;
            }
            let delta = if inside(&g.up) || inside(&g.down) {
                (if inside(&g.up) { -1.0 } else { 1.0 }) * self.options.behavior.arrow_step
            } else {
                // The track: a page of the box towards the pointer, as a browser does.
                (if along < (if across { g.thumb.x } else { g.thumb.y }) { -1.0 } else { 1.0 })
                    * (if across { port.w } else { port.h }) as f64
                    * self.options.behavior.page_fraction
            };
            self.doc.scroll(n, if across { from + delta } else { state.x }, if across { state.y } else { from + delta });
            if let Some(bars) = self.box_bars.get_mut(&n) {
                if across { bars.1.touch() } else { bars.0.touch() }
            }
        }
        true
    }

    /// The wheel, and the scrollbar's arrows, thumb and track.
    fn scroll_pointer(&mut self, e: &Pointer, local: (f32, f32)) -> bool {
        let g = self.bar_geometry();
        // The bars' units (the page's at its zoom), from where the pointer is before a pinch's magnification: the bars are
        // drawn at their own size over a magnified page, and their thumbs follow the pointer as it moves on the screen.
        let (p, local) = if self.pinch.magnified() {
            let w = self.window_pointer;
            let p = (self.bounds.x + (w.0 - self.bounds.x * self.zoom) / self.zoom, self.bounds.y + (w.1 - self.bounds.y * self.zoom) / self.zoom);
            (p, (p.0 - self.bounds.x, p.1 - self.bounds.y))
        } else {
            ((e.x, e.y), local)
        };
        let on_bar = g.shown && g.bar.contains(p.0, p.1);
        // The sideways bar (a page wider than its window).
        let gx = self.hbar_geometry();
        let on_hbar = gx.shown && gx.bar.contains(p.0, p.1) && !on_bar;
        let arrow_x = if gx.up.contains(p.0, p.1) {
            -1
        } else if gx.down.contains(p.0, p.1) {
            1
        } else {
            0
        };
        let arrow = if g.up.contains(p.0, p.1) {
            -1
        } else if g.down.contains(p.0, p.1) {
            1
        } else {
            0
        };
        match e.kind {
            PointerKind::Scroll if self.scrolls() => {
                (self.window_scrolled, self.scrolled_down) = (Some(Instant::now()), e.notches > 0.0);
                // A notch as much on the screen magnified or not (Chromium's): the magnified view moves first.
                let delta = self.options.behavior.wheel_delta(e.notches as f64, self.bounds.h as f64) as f32;
                let (_, rest) = self.pan_magnified(0.0, delta / self.pinch.scale());
                if rest != 0.0 {
                    // A trackpad's fractions of a notch follow the fingers at once (Chromium's precise deltas); whole
                    // notches ease to their target.
                    if crate::scroll::precise_notches(e.notches as f64) {
                        self.scroll_now(rest as f64);
                    } else {
                        self.scroll_by(rest as f64, true);
                    }
                }
                true
            }
            PointerKind::Pixels if self.scrolls() => {
                (self.window_scrolled, self.scrolled_down) = (Some(Instant::now()), e.notches > 0.0);
                if self.scroll_latch.is_none() {
                    self.scroll_latch = Some(ScrollLatch::Window);
                }
                // As the fingers move: at once, from where the page is (a wheel's animation still running stops), on the
                // elastic band past an end. Magnified by a pinch, the magnified view moves over the page first.
                let (_, rest) = self.pan_magnified(0.0, e.notches);
                if rest != 0.0 {
                    self.scroll_pixels(rest);
                }
                true
            }
            PointerKind::Down if e.button == 0 && on_hbar => {
                if arrow_x != 0 {
                    self.hbar.pressed_arrow = arrow_x;
                    self.arrow_pressed_x = Instant::now();
                    self.arrow_repeated_x = self.arrow_pressed_x;
                    self.set_scroll_x(self.scroll_x + arrow_x as f32 * self.options.behavior.arrow_step as f32);
                } else if gx.thumb.contains(p.0, p.1) {
                    self.hbar.dragging = true;
                    self.drag_start_x = local.0;
                    self.drag_start_scroll_x = self.scroll_x;
                } else {
                    // The track: a page to the left or the right.
                    let page = self.bounds.w * self.options.behavior.page_fraction as f32;
                    self.set_scroll_x(self.scroll_x + if p.0 < gx.thumb.x { -page } else { page });
                }
                true
            }
            PointerKind::Move if self.hbar.dragging => {
                let room = gx.bar.w - gx.up.w - gx.down.w - gx.thumb.w;
                let far = self.scroll_room_x();
                self.set_scroll_x(self.drag_start_scroll_x + (local.0 - self.drag_start_x) * if room > 0.0 { far / room } else { 0.0 });
                true
            }
            PointerKind::Up if e.button == 0 && (self.hbar.dragging || self.hbar.pressed_arrow != 0) => {
                self.hbar.dragging = false;
                self.hbar.pressed_arrow = 0;
                true
            }
            PointerKind::Down if e.button == 0 && on_bar => {
                if arrow != 0 {
                    self.bar.pressed_arrow = arrow;
                    self.arrow_pressed = Instant::now();
                    self.arrow_repeated = self.arrow_pressed;
                    self.scroll_by(arrow as f64 * self.options.behavior.arrow_step, false);
                } else if g.thumb.contains(p.0, p.1) {
                    self.motion.stop();
                    self.bar.dragging = true;
                    self.drag_start_y = local.1;
                    self.drag_start_scroll = self.scroll_y;
                } else {
                    let page = self.bounds.h as f64 * self.options.behavior.page_fraction;
                    self.scroll_by(if p.1 < g.thumb.y { -page } else { page }, false);
                }
                true
            }
            PointerKind::Move if self.bar.dragging => {
                let room = g.bar.h - g.up.h - g.down.h - g.thumb.h;
                let far = self.scroll_room_y();
                let to = (self.drag_start_scroll + (local.1 - self.drag_start_y) * if room > 0.0 { far / room } else { 0.0 })
                    .clamp(self.min_scroll_y(), self.max_scroll_y());
                self.set_scroll_y(to);
                true
            }
            PointerKind::Up if e.button == 0 && (self.bar.dragging || self.bar.pressed_arrow != 0) => {
                self.bar.dragging = false;
                self.bar.pressed_arrow = 0;
                true
            }
            PointerKind::Move => {
                self.bar.hot = on_bar;
                self.bar.over_thumb = on_bar && g.thumb.contains(p.0, p.1);
                self.bar.over_arrow = if on_bar { arrow } else { 0 };
                self.hbar.hot = on_hbar;
                self.hbar.over_thumb = on_hbar && gx.thumb.contains(p.0, p.1);
                self.hbar.over_arrow = if on_hbar { arrow_x } else { 0 };
                if on_hbar {
                    self.hbar.touch();
                }
                if on_bar || on_hbar {
                    self.bar.touch();
                    self.hover(None);
                    self.cursor = CursorShape::Default;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Selecting text as a browser does: a press outside buttons and links, Shift extends, double and triple presses.
    fn select_pointer(&mut self, e: &Pointer, local: (f32, f32), over: Option<usize>) -> bool {
        let p = (e.x, e.y);
        // A press in an editing host placed the page's caret (`Scripts::pointer_input`): its drag is the page's too.
        if e.kind == PointerKind::Down && std::mem::take(&mut self.press_edits) {
            self.selecting = false;
            return true;
        }
        match e.kind {
            PointerKind::Down
                if e.button == 0
                    && !over.is_some_and(|o| {
                        self.page.nodes[o].is_clickable()
                            || self.page.nodes[o].audio_controls()
                            || matches!(
                                self.page.nodes[o].control,
                                Control::Checkbox | Control::Radio | Control::Select | Control::ListBox | Control::ListOption | Control::Range
                            )
                            || self.page.nodes[o].tag.as_deref() == Some("label")
                    })
                    && self.options.selection.enabled =>
            {
                let now = Instant::now();
                let again = now.duration_since(self.down_at).as_secs_f64() < 0.5 && distance(p, self.down_point) < 5.0;
                self.presses = if again { self.presses % 3 + 1 } else { 1 };
                (self.down_at, self.down_point, self.drag_point, self.held) = (now, p, p, false);
                let hit = self.deepest_at(local.0, local.1).or(over).unwrap_or(self.page.root());
                // (What is selected stays, however many the presses: Blink's mouse_down_may_start_select_.)
                if !self.page.nodes[hit].selectable || self.button_of(hit).is_some() {
                    self.selecting = false;
                    let f = self.focusable_at(local.0, local.1);
                    self.doc.focus(&self.page, f, false);
                    return true;
                }
                let at = self.selection_at(p);
                let place = at.map(|a| a.place);
                match (self.presses, at) {
                    (2, Some(word)) if !word.past_end => {
                        let trailing = self.options.selection.select_trailing_whitespace;
                        self.selection.select_word(word.place, trailing);
                    }
                    (2, Some(a)) if a.inert => self.selection.clear(),
                    (2, Some(a)) => self.selection.select_break(&self.page, a.place),
                    (3, Some(a)) => self.selection.select_text(a.place),
                    _ => self.selection.set(place, e.shift),
                }
                self.pressed_text = self.selection.ends().filter(|_| self.presses > 1);
                self.selecting = true;
                let f = self.focusable_at(local.0, local.1);
                self.doc.focus(&self.page, f, false);
                true
            }
            // One elsewhere (a link, a box to tick) is between two presses that are not a double one.
            PointerKind::Down => {
                self.presses = 0;
                false
            }
            PointerKind::Move if self.selecting => {
                self.drag_point = p;
                if distance(p, self.down_point) >= 4.0 {
                    self.held = true;
                }
                if self.held {
                    // (Into the text of a button too, on which no press selects.)
                    let node = self.deepest_at(p.0 - self.bounds.x, p.1 - self.bounds.y).unwrap_or(self.page.root());
                    match (self.position_for_point(node, p).map(|a| a.place), self.pressed_text) {
                        (Some(place), Some(held)) => self.selection.extend_whole(held, place, self.presses == 2),
                        (place, None) if self.presses == 1 => self.selection.set(place, true),
                        _ => {}
                    }
                }
                self.cursor = CursorShape::Keyword(CURSOR_TEXT);
                true
            }
            PointerKind::Up if e.button == 0 && self.selecting => {
                self.selecting = false;
                true
            }
            _ => false,
        }
    }

    /// Whether `select_step` has something to do at the next frame: the word held to be selected, or the page scrolled under
    /// a drag past its edge. A press held still asks for none, its moves ask for their own.
    pub(crate) fn select_steps(&self) -> bool {
        if !self.selecting {
            return false;
        }
        let style = &self.options.selection;
        let waits = !self.held && self.presses == 1 && style.hold_selects_word && self.down_at.elapsed().as_secs_f64() <= style.hold_delay + 0.1;
        let past = self.drag_point.1 < self.bounds.y || self.drag_point.1 > self.bounds.y + self.bounds.h;
        waits || past && self.scrolls()
    }

    /// Each frame while selecting: hold still to select the word; drag past the window's edge to scroll.
    pub(crate) fn select_step(&mut self) {
        if !self.selecting {
            return;
        }
        let style = &self.options.selection;
        if !self.held
            && self.presses == 1
            && style.hold_selects_word
            && self.down_at.elapsed().as_secs_f64() >= style.hold_delay
            && let Some(held) = self.selection_at(self.down_point).filter(|a| !a.past_end)
        {
            let trailing = style.select_trailing_whitespace;
            self.selection.select_word(held.place, trailing);
            self.held = true;
        }
        let above = self.bounds.y - self.drag_point.1;
        let below = self.drag_point.1 - (self.bounds.y + self.bounds.h);
        if self.scrolls() && (above > 0.0 || below > 0.0) {
            let step = (above.max(below) / 2.0 + 2.0).min(40.0);
            let to = (self.scroll_y + if below > 0.0 { step } else { -step }).clamp(self.min_scroll_y(), self.max_scroll_y());
            self.set_scroll_y(to);
            let y = self.drag_point.1.clamp(self.bounds.y, self.bounds.y + self.bounds.h - 1.0);
            let place = self.selection_at((self.drag_point.0, y)).map(|a| a.place);
            self.selection.set(place, true);
        }
    }

    pub fn select_all(&mut self) {
        self.measure_lines();
        self.selection.select_all(&self.page);
    }

    pub fn selected_text(&self) -> String {
        self.selection.text(&self.page)
    }

    /// Selects the word at a point of the window, as a double click does.
    pub fn select_word_at(&mut self, x: f32, y: f32) {
        self.measure_lines();
        if let Some(at) = self.selection_at((x, y)) {
            if at.inert {
                self.selection.clear();
            } else if at.past_end {
                self.selection.select_break(&self.page, at.place);
            } else {
                let trailing = self.options.selection.select_trailing_whitespace;
                self.selection.select_word(at.place, trailing);
            }
        }
    }

    /// Stops an in-progress pointer text selection drag (e.g. when a page script cancels `mousemove` during its own drag).
    pub fn cancel_selection_drag(&mut self) {
        self.selecting = false;
    }

    /// A press at the first point and a drag to the second.
    pub fn select_from_to(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.measure_lines();
        let a = self.selection_at((x0, y0)).map(|a| a.place);
        self.selection.set(a, false);
        let b = self.selection_at((x1, y1)).map(|a| a.place);
        self.selection.set(b, true);
    }

    // ---- Where a point is in the text, as Blink's PositionForPoint finds it ----

    fn selection_at(&self, p: (f32, f32)) -> Option<SelectionPoint> {
        let node = self.deepest_at(p.0 - self.bounds.x, p.1 - self.bounds.y).unwrap_or(self.page.root());
        match self.button_of(node) {
            Some(n) => self.place_after(n).map(|b| SelectionPoint { inert: true, ..b }),
            None => self.position_for_point(node, p),
        }
    }

    /// The button a node is, or is in.
    fn button_of(&self, node: usize) -> Option<usize> {
        let is = |n: &usize| self.page.nodes[*n].control == Control::Button || self.page.nodes[*n].tag.as_deref() == Some("button");
        std::iter::successors(Some(node), |n| self.page.nodes[*n].parent).find(is)
    }

    fn position_for_point(&self, n: usize, p: (f32, f32)) -> Option<SelectionPoint> {
        let node = &self.page.nodes[n];
        if node.text.is_some() {
            return self.in_lines(&self.lines(n), p).or_else(|| self.place_after(n));
        }
        if self.is_inline_level(n) && !self.is_atomic_inline(n) {
            return self.position_for_point(self.containing_block(n), p);
        }
        if node.image.as_ref().is_some_and(|i| !i.is_background) || node.media.is_some() || node.field.is_some() {
            return self.place_after(n);
        }
        self.in_block(n, p)
    }

    fn lines(&self, n: usize) -> Vec<Line> {
        if self.page.nodes[n].text.is_none() {
            return Vec::new();
        }
        self.selection.lines_of(n).into_iter().cloned().collect()
    }

    fn in_block(&self, block: usize, p: (f32, f32)) -> Option<SelectionPoint> {
        let children = self.candidates(block);
        if children.is_empty() {
            return self.place_after(block);
        }
        if children.len() == 1 && children[0].node.is_none() {
            return self.in_lines(&children[0].lines, p).or_else(|| self.place_after(block));
        }
        let display = self.page.nodes[block].style.display();
        if matches!(
            display,
            DISPLAY_FLEX
                | DISPLAY_INLINE_FLEX
                | DISPLAY_GRID
                | DISPLAY_INLINE_GRID
                | DISPLAY_TABLE
                | DISPLAY_INLINE_TABLE
                | DISPLAY_TABLE_ROW_GROUP
                | DISPLAY_TABLE_HEADER_GROUP
                | DISPLAY_TABLE_FOOTER_GROUP
                | DISPLAY_TABLE_ROW
        ) {
            let nearest = children.iter().min_by(|a, b| a.distance(p).total_cmp(&b.distance(p))).unwrap();
            return self.enter(nearest, p);
        }
        for child in &children {
            if p.1 < child.bottom {
                return self.enter(child, p);
            }
        }
        self.enter(children.last().unwrap(), p)
    }

    /// `in_lines` at a point of the window: their lines are where they are without its sideways scroll.
    fn in_lines(&self, lines: &[Line], (x, y): (f32, f32)) -> Option<SelectionPoint> {
        in_lines(&self.page, lines, (x + self.across(lines.first()?.leaf), y))
    }

    fn enter(&self, child: &Candidate, p: (f32, f32)) -> Option<SelectionPoint> {
        match child.node {
            None => self.in_lines(&child.lines, p),
            Some(n) => self.position_for_point(n, p),
        }
    }

    fn candidates(&self, block: usize) -> Vec<Candidate> {
        let mut out = Vec::new();
        let mut run: Vec<Line> = Vec::new();
        let end_run = |run: &mut Vec<Line>, out: &mut Vec<Candidate>| {
            if run.is_empty() {
                return;
            }
            let lines = std::mem::take(run);
            let across = self.across(lines[0].leaf);
            let left = lines.iter().map(Line::left).fold(f32::MAX, f32::min) - across;
            let top = lines.iter().map(|l| l.top).fold(f32::MAX, f32::min);
            let right = lines.iter().map(|l| l.end).fold(f32::MIN, f32::max) - across;
            let bottom = lines.iter().map(|l| l.bottom).fold(f32::MIN, f32::max);
            out.push(Candidate { node: None, lines, left, top, right, bottom });
        };
        for &child in &self.page.nodes[block].children {
            let c = &self.page.nodes[child];
            if c.text.is_none()
                && (c.style.display() == DISPLAY_NONE
                    || c.style.position() == POSITION_ABSOLUTE
                    || c.fixed
                    || self.doc.box_of(child).is_none())
            {
                continue;
            }
            if self.is_inline_level(child) {
                if c.text.is_some() {
                    run.extend(self.lines(child));
                } else {
                    for d in child..=self.page.subtree_end(child) {
                        if self.in_flow(d) {
                            run.extend(self.lines(d));
                        }
                    }
                }
                continue;
            }
            end_run(&mut run, &mut out);
            let b = self.doc.box_of(child).unwrap();
            let left = self.bounds.x + b.x as f32 - self.across(child);
            let top = self.bounds.y + b.y as f32 + self.shift(Some(child));
            out.push(Candidate {
                node: Some(child),
                lines: Vec::new(),
                left,
                top,
                right: left + b.width as f32,
                bottom: top + b.height as f32,
            });
        }
        end_run(&mut run, &mut out);
        out
    }

    fn in_flow(&self, n: usize) -> bool {
        let mut at = Some(n);
        while let Some(x) = at {
            let node = &self.page.nodes[x];
            if node.style.position() == POSITION_ABSOLUTE || node.fixed || node.style.display() == DISPLAY_NONE {
                return false;
            }
            if !self.is_inline_level(x) {
                break;
            }
            at = node.parent;
        }
        true
    }

    fn out_of_flow_root(&self, start: usize) -> Option<usize> {
        let mut at = Some(start);
        while let Some(n) = at {
            if self.page.nodes[n].style.position() == POSITION_ABSOLUTE || self.page.nodes[n].fixed {
                return Some(n);
            }
            at = self.page.nodes[n].parent;
        }
        None
    }

    fn place_after(&self, n: usize) -> Option<SelectionPoint> {
        let mut last = None;
        let mut after = false;
        let end = self.page.subtree_end(n);
        let oof = self.out_of_flow_root(n);
        let (scan_from, scan_to) = match oof {
            Some(root) => (root, self.page.subtree_end(root) + 1),
            None => (0, self.page.nodes.len()),
        };
        for m in scan_from..scan_to.min(self.page.nodes.len()) {
            if m == n {
                after = true;
                continue;
            }
            let node = &self.page.nodes[m];
            if node.text.is_none() || !node.selectable || self.selection.lines_of(m).is_empty() {
                continue;
            }
            if oof.is_none() && self.out_of_flow_root(m).is_some() {
                continue;
            }
            if after && !(m > n && m <= end) {
                let inert = !self.in_flow_of(m);
                return Some(SelectionPoint { place: Place { leaf: m, offset: 0 }, past_end: true, inert });
            }
            if !after {
                last = Some(m);
            }
        }
        let last = last?;
        let length: usize = self.selection.lines_of(last).iter().map(|l| l.characters.len()).sum();
        Some(SelectionPoint { place: Place { leaf: last, offset: length }, past_end: true, inert: false })
    }

    fn in_flow_of(&self, text: usize) -> bool {
        let mut at = Some(text);
        while let Some(n) = at {
            if self.page.nodes[n].style.position() == POSITION_ABSOLUTE || self.page.nodes[n].fixed {
                return false;
            }
            at = self.page.nodes[n].parent;
        }
        true
    }

    fn is_inline_level(&self, n: usize) -> bool {
        let node = &self.page.nodes[n];
        node.text.is_some()
            || node.line_break
            || matches!(
                node.style.display(),
                DISPLAY_INLINE | DISPLAY_INLINE_BLOCK | DISPLAY_INLINE_FLEX | DISPLAY_INLINE_GRID | DISPLAY_INLINE_TABLE
            )
    }

    fn is_atomic_inline(&self, n: usize) -> bool {
        matches!(
            self.page.nodes[n].style.display(),
            DISPLAY_INLINE_BLOCK | DISPLAY_INLINE_FLEX | DISPLAY_INLINE_GRID | DISPLAY_INLINE_TABLE
        )
    }

    fn containing_block(&self, n: usize) -> usize {
        let mut at = self.page.nodes[n].parent;
        while let Some(p) = at {
            if !self.is_inline_level(p) || self.is_atomic_inline(p) {
                return p;
            }
            at = self.page.nodes[p].parent;
        }
        self.page.root()
    }

    // ---- Fields ----

    fn field_wheel(&mut self, e: &Pointer, local: (f32, f32)) -> bool {
        let pixels = e.kind == PointerKind::Pixels;
        if e.kind != PointerKind::Scroll && !pixels {
            return false;
        }
        // A precise gesture latched to the window, or to a field, stays there (the pointer may cross other fields).
        let latched = if pixels { self.scroll_latch } else { None };
        let n = match latched {
            Some(ScrollLatch::Window) => return false,
            Some(ScrollLatch::Field(n)) => n,
            None => {
                let Some(n) = self.field_node_of(self.deepest_at(local.0, local.1)) else { return false };
                n
            }
        };
        if !self.fields.get(&n).is_some_and(|f| f.multiline()) {
            return false;
        }
        // A text area whose overflow is hidden (or clipped) is not the user's to scroll: the wheel goes on to the box
        // around it, as in Chromium (Tadpole's code pane: a transparent text area over the highlighted block, sized to
        // it, which the page keeps at its top; the wheel stopped there).
        if matches!(self.page.nodes[n].style.overflow_y(), crate::style::OVERFLOW_HIDDEN | crate::style::OVERFLOW_CLIP) {
            return false;
        }
        // (How far it scrolls is read from its text's lines: those alone measured, the page's are not for a wheel.)
        if let Some(leaf) = self.fields.get(&n).and_then(|f| f.spec.leaf) {
            let origin = (self.bounds.x, self.bounds.y);
            let dy = self.shift(Some(leaf));
            self.selection.measure_leaf(&self.page, &mut self.doc, origin, leaf, dy);
        }
        let max = self.field_max_scroll_y(n);
        let now = self.field_scroll_y.get(&n).copied().unwrap_or(0.0);
        let height = self.field_inner(n, true).map(|r| r.h).unwrap_or(0.0);
        // As far on the screen as the fingers (already in the page's units as shown) or the notch went, magnified or not.
        let delta = if pixels { e.notches } else { self.options.behavior.wheel_delta(e.notches as f64, height as f64) as f32 / self.pinch.scale() };
        let next = (now + delta).clamp(0.0, max);
        if next == now {
            // Latched to it, the field keeps the gesture even at its end.
            return latched.is_some();
        }
        if pixels {
            self.scroll_latch = Some(ScrollLatch::Field(n));
        }
        self.field_scroll_y.insert(n, next);
        true
    }

    pub(crate) fn field_index_at(&self, n: usize, point: (f32, f32)) -> usize {
        let Some(field) = self.fields.get(&n) else { return 0 };
        let Some(leaf) = field.spec.leaf else { return 0 };
        self.field_index_in(n, point, &self.selection.lines_of(leaf))
    }

    /// The character of a field's text nearest a point of the window, `lines` its text's.
    pub(crate) fn field_index_in(&self, n: usize, point: (f32, f32), lines: &[&Line]) -> usize {
        if lines.is_empty() || self.fields.get(&n).is_none_or(|f| f.shows_placeholder()) {
            return 0;
        }
        let y = point.1 + self.field_scroll_y.get(&n).copied().unwrap_or(0.0);
        // (macOS: above a text is its start and below it its end, in a field of one line too.)
        if cfg!(target_os = "macos") {
            if lines.iter().all(|l| y < l.top) {
                return lines.iter().map(|l| l.start).min().unwrap_or(0);
            }
            if lines.iter().all(|l| y >= l.bottom) {
                return lines.iter().map(|l| l.start + l.characters.len()).max().unwrap_or(0);
            }
        }
        let line = lines
            .iter()
            .min_by(|a, b| {
                let d = |l: &&Line| {
                    if y < l.top {
                        l.top - y
                    } else if y >= l.bottom {
                        y - l.bottom + 0.001
                    } else {
                        0.0
                    }
                };
                d(a).total_cmp(&d(b))
            })
            .unwrap();
        let at = TextSelection::index_at(line, point.0 + self.across(n) + self.field_scroll.get(&n).copied().unwrap_or(0.0));
        // (Past the end of a line is before the break that ends it.)
        line.start + at.min(line.characters.len() - usize::from(line.characters.last() == Some(&'\n')))
    }

    fn field_pointer(&mut self, _host: &mut dyn Host, e: &Pointer, point: (f32, f32), over: Option<usize>) -> bool {
        match e.kind {
            PointerKind::Down if e.button == 0 => {
                let Some(n) = self.field_node_of(over).filter(|n| self.fields.get(n).is_some_and(|f| !f.spec.disabled)) else {
                    return false;
                };
                let now = Instant::now();
                let again =
                    now.duration_since(self.field_down_at).as_secs_f64() < 0.5 && distance(point, self.field_down_point) < 5.0;
                self.field_presses = if again { self.field_presses % 3 + 1 } else { 1 };
                (self.field_down_at, self.field_down_point) = (now, point);
                let editing = self.editing == Some(n);
                self.selection.clear();
                self.doc.focus(&self.page, Some(n), false);
                self.sync_field_focus();
                let index = self.field_index_at(n, point);
                let f = self.fields.get_mut(&n).unwrap();
                match self.field_presses {
                    2 => f.select_word(index),
                    3 => f.select_line(index),
                    _ => f.move_to(index, editing && e.shift),
                }
                self.field_selecting = self.field_presses == 1;
                self.show_caret();
                self.cursor = CursorShape::Keyword(CURSOR_TEXT);
                true
            }
            PointerKind::Move if self.field_selecting && self.editing.is_some() => {
                let n = self.editing.unwrap();
                let index = self.field_index_at(n, point);
                if let Some(f) = self.fields.get_mut(&n) {
                    f.move_to(index, true);
                }
                self.show_caret();
                self.cursor = CursorShape::Keyword(CURSOR_TEXT);
                true
            }
            PointerKind::Up if e.button == 0 && self.field_selecting => {
                self.field_selecting = false;
                true
            }
            _ => false,
        }
    }

    /// Characters typed (after the key that typed them): into the field being edited.
    pub fn text(&mut self, host: &mut dyn Host, codepoint: u32) {
        // An iframe with the focus: its page's.
        if self.iframe_text(host, codepoint) {
            return;
        }
        self.measure_edited(self.editing);
        if std::mem::take(&mut self.swallow_text) {
            return;
        }
        // (A script may have moved the focus since the key: at the character's keypress.)
        self.sync_typing();
        if self.editing.is_none() {
            self.sync_date_focus(false);
            if let Some(c) = char::from_u32(codepoint) {
                self.date_text(c);
            }
            return;
        }
        let Some(n) = self.editing else { return };
        let Some(c) = char::from_u32(codepoint).filter(|&c| (c as u32) >= 0x20 && c != '\u{7F}') else { return };
        if let Some(f) = self.fields.get_mut(&n)
            && f.type_text(&c.to_string())
        {
            self.field_edited(n);
        }
    }

    /// The field typed in made the one that has the focus. (On a page compiled again and not laid out yet, the one that
    /// will: `refocus`, which `adopt` found among the new nodes.)
    fn sync_typing(&mut self) {
        if let Some((n, _)) = self.refocus {
            if self.editing.is_some() && self.editing != self.field_node_of(Some(n)) {
                self.editing = None;
            }
            return;
        }
        self.sync_field_focus();
        self.sync_date_focus(false);
    }

    /// Whether Control is held, by the event that comes (the wheel's): what the last key said may be late.
    pub fn control_held(&mut self, held: bool) {
        self.ctrl = held;
    }

    /// A key, as GLFW reports it (key code, action, modifiers).
    pub fn key(&mut self, host: &mut dyn Host, key: i32, action: i32, mods: i32) {
        use keys::*;
        // An editing host of the page has the focus: the keys are its editor's, which had them first.
        let edits = self.edit_host.is_some() && self.editing.is_none();
        if !edits {
            self.measure_edited(self.editing);
        }
        // Ctrl held or not (GLFW's left and right control keys), for a list box's Ctrl+click.
        self.ctrl = if matches!(key, 341 | 345) { action != RELEASE } else { mods & MOD_CONTROL != 0 };
        // An iframe with the focus: its page's keys.
        if self.iframe_key(host, key, action, mods) {
            return;
        }
        // (A shortcut is its character's on the user's keyboard: Cmd+A is at the US Q on an AZERTY one.)
        let key = crate::keyboard::shortcut_key(key, mods);
        if action == RELEASE {
            return;
        }
        self.swallow_text = false;
        // Ctrl + and -, Ctrl 0 (Cmd on a Mac too): the page's zoom, as Chromium: whatever has the focus, a
        // field being edited too (VS Code's editor is a focused textarea).
        let zoom_keys = if cfg!(target_os = "macos") { MOD_CONTROL | MOD_SUPER } else { MOD_CONTROL };
        if self.options.zoom_enabled && mods & zoom_keys != 0 && matches!(key, 61 | 45 | 48 | 334 | 333 | 320) {
            if matches!(key, 48 | 320) {
                self.set_zoom(1.0);
            } else {
                self.zoom_step(if matches!(key, 61 | 334) { 1 } else { -1 });
            }
            return;
        }
        if self.date_picker_key(key, mods) || edits && !matches!(key, PAGE_UP | PAGE_DOWN) {
            return;
        }
        self.sync_typing();
        if self.editing.is_some() && self.field_key(host, key, action, mods) {
            return;
        }
        if self.date_key(key, mods) {
            return;
        }
        if self.list_box_key(key) || self.slider_key(key) {
            return;
        }
        if mods & (MOD_CONTROL | MOD_ALT | MOD_SUPER) == 0
            && let Some(n) = self.doc.focused().0
            && let Some(player) = self.audio_player(n)
            && player.audio_key(key, action == PRESS)
        {
            self.swallow_text = true;
            return;
        }
        let shift = mods & MOD_SHIFT != 0;
        let command = mods & (MOD_CONTROL | MOD_SUPER) != 0;
        match key {
            // (With Control, Option or Command, a shortcut that moves nothing, as in the page's own handling of it.)
            TAB if mods & (MOD_CONTROL | MOD_ALT | MOD_SUPER) == 0 => {
                self.keys_scroll_from = None;
                self.tab_step(shift);
                self.sync_date_focus(shift);
            }
            ENTER | KP_ENTER | SPACE if action == PRESS => {
                let (focused, _) = self.doc.focused();
                if let Some(Press::Tick(control)) = focused.and_then(|f| self.key_at(f)) {
                    if key == SPACE {
                        self.tick(control);
                    }
                    self.swallow_text = true;
                } else if let Some(f) = focused.filter(|&f| self.page.nodes[f].is_clickable()) {
                    self.activate(f);
                    self.swallow_text = true;
                } else if key == SPACE && self.scrolls() {
                    let page = self.bounds.h as f64 * self.options.behavior.page_fraction;
                    self.scroll_by(if shift { -page } else { page }, false);
                    self.swallow_text = true;
                }
            }
            // A box that scrolls, around the focus or the last press, before the page.
            DOWN | UP | PAGE_DOWN | PAGE_UP | HOME | END if self.box_key(key) => {}
            DOWN | UP | PAGE_DOWN | PAGE_UP | HOME | END if self.scrolls() => {
                let from = if self.motion.running { self.motion.target() } else { self.scroll_y as f64 };
                let b = &self.options.behavior;
                let page = self.bounds.h as f64 * b.page_fraction;
                let delta = match key {
                    DOWN => b.arrow_step,
                    UP => -b.arrow_step,
                    PAGE_DOWN => page,
                    PAGE_UP => -page,
                    HOME => self.min_scroll_y() as f64 - from,
                    _ => self.max_scroll_y() as f64 - from,
                };
                self.scroll_by(delta, false);
            }
            ESCAPE => self.doc.focus(&self.page, None, false),
            A if command && self.options.selection.enabled => {
                self.measure_lines();
                self.selection.select_all(&self.page);
                self.swallow_text = true;
            }
            C if command && !self.selection.is_empty() => {
                let text = self.selection.text(&self.page);
                host.clipboard_set(&text);
                self.swallow_text = true;
            }
            _ => {}
        }
    }

    fn field_key(&mut self, host: &mut dyn Host, key: i32, action: i32, mods: i32) -> bool {
        use keys::*;
        let n = self.editing.unwrap();
        let mac = cfg!(target_os = "macos");
        let shift = mods & MOD_SHIFT != 0;
        let command = if mac { mods & MOD_SUPER != 0 } else { mods & MOD_CONTROL != 0 };
        let word = if mac { mods & MOD_ALT != 0 } else { mods & MOD_CONTROL != 0 };
        if key == TAB {
            return false;
        }
        if (key == UP || key == DOWN) && self.fields.get(&n).is_some_and(|f| f.multiline()) {
            self.move_line(n, if key == UP { -1 } else { 1 }, shift);
            self.seen = Some(crate::in_view::Seen::Moved);
            self.show_caret();
            return true;
        }
        let Some(f) = self.fields.get_mut(&n) else { return false };
        let was = f.caret;
        match key {
            LEFT | RIGHT => {
                let d = if key == LEFT { -1 } else { 1 };
                if mac && command { f.move_to_line_edge(d, shift) } else { f.move_by(d, word, shift) }
            }
            HOME | END => {
                let d = if key == HOME { -1 } else { 1 };
                if command || mac { f.move_to_edge(d, shift) } else { f.move_to_line_edge(d, shift) }
            }
            UP | DOWN if mac => f.move_to_edge(if key == UP { -1 } else { 1 }, shift),
            BACKSPACE => {
                f.backspace(word);
            }
            DELETE => {
                f.delete(word);
            }
            A if command => f.select_all(),
            C if command => {
                if f.has_selection() && f.spec.kind != crate::page::FieldKind::Password {
                    host.clipboard_set(&f.selected_text());
                }
            }
            X if command => {
                if f.has_selection() && f.spec.kind != crate::page::FieldKind::Password {
                    host.clipboard_set(&f.selected_text());
                    f.insert("");
                }
            }
            V if command => {
                if let Some(pasted) = host.clipboard_get().filter(|p| !p.is_empty()) {
                    f.insert(&pasted);
                }
            }
            Z if command => {
                if shift {
                    f.redo();
                } else {
                    f.undo();
                }
            }
            Y if command && !mac => {
                f.redo();
            }
            ENTER | KP_ENTER => {
                if f.multiline() {
                    f.type_text("\n");
                } else if action == PRESS {
                    eprintln!("field submitted: {}", f.spec.name);
                }
            }
            _ => {}
        }
        if command {
            self.swallow_text = true;
        }
        if self.fields.get(&n).is_some_and(|f| f.changed) {
            self.field_edited(n);
        } else if self.fields.get(&n).is_some_and(|f| f.caret != was) {
            self.seen = Some(crate::in_view::Seen::Moved);
        }
        self.show_caret();
        true
    }

    fn move_line(&mut self, n: usize, direction: i32, extend: bool) {
        let Some(leaf) = self.fields.get(&n).and_then(|f| f.spec.leaf) else { return };
        // (The field edited may be another one since the key: `sync_typing`.)
        self.measure_edited(Some(n));
        let Some(caret) = self.caret_place(n) else { return };
        let lines: Vec<Line> = self.selection.lines_of(leaf).into_iter().cloned().collect();
        let f = self.fields.get_mut(&n).unwrap();
        let at = lines
            .iter()
            .position(|l| f.caret >= l.start && f.caret < l.start + l.characters.len())
            .unwrap_or(lines.len().saturating_sub(1));
        let target = at as i32 + direction;
        if target < 0 {
            f.move_to_edge(-1, extend);
        } else if target as usize >= lines.len() {
            f.move_to_edge(1, extend);
        } else {
            let l = &lines[target as usize];
            f.move_to(l.start + TextSelection::index_at(l, caret.0), extend);
        }
    }

    /// Focuses a field by its node's name and types into it (for captures).
    pub fn edit(&mut self, name: &str, text: &str) -> bool {
        self.measure_lines();
        let Some(n) = (0..self.page.nodes.len())
            .find(|&n| self.page.nodes[n].name.as_deref() == Some(name) && self.fields.contains_key(&n))
        else {
            return false;
        };
        self.doc.focus(&self.page, Some(n), false);
        self.sync_field_focus();
        for c in text.chars() {
            if let Some(f) = self.fields.get_mut(&n) {
                f.type_text(&c.to_string());
            }
        }
        self.field_edited(n);
        true
    }

    /// The field being edited, if any: its node.
    pub fn editing_field(&self) -> Option<usize> {
        self.editing
    }

    /// Types into the field being edited (for captures).
    pub fn type_text(&mut self, text: &str) {
        self.measure_edited(self.editing);
        if self.editing.is_none() {
            self.sync_date_focus(false);
            for c in text.chars() {
                self.date_text(c);
            }
            return;
        }
        let Some(n) = self.editing else { return };
        for c in text.chars() {
            if let Some(f) = self.fields.get_mut(&n) {
                f.type_text(&c.to_string());
            }
        }
        self.field_edited(n);
    }
}

struct Candidate {
    node: Option<usize>,
    lines: Vec<Line>,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Candidate {
    fn distance(&self, p: (f32, f32)) -> f32 {
        let dx = if p.0 < self.left {
            self.left - p.0
        } else if p.0 > self.right {
            p.0 - self.right
        } else {
            0.0
        };
        let dy = if p.1 < self.top {
            self.top - p.1
        } else if p.1 > self.bottom {
            p.1 - self.bottom
        } else {
            0.0
        };
        dx * dx + dy * dy
    }
}

/// Blink's PositionForPointWithInlineChildren over these lines.
fn in_lines(page: &crate::page::Page, all: &[Line], p: (f32, f32)) -> Option<SelectionPoint> {
    let mut lines: Vec<&Line> = all.iter().collect();
    lines.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.left().total_cmp(&b.left())));
    if lines.is_empty() {
        return None;
    }
    let first = lines
        .iter()
        .find(|l| p.1 < l.bottom)
        .copied()
        .unwrap_or_else(|| lines.iter().max_by(|a, b| a.bottom.total_cmp(&b.bottom)).copied().unwrap());
    let mut band: Vec<&Line> = lines.iter().filter(|l| l.top < first.bottom && l.bottom > first.top).copied().collect();
    band.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let line =
        if p.0 < band[0].left() { band[0] } else { band.iter().rev().find(|l| p.0 >= l.left()).copied().unwrap_or(band[0]) };
    if !page.nodes[line.leaf].selectable {
        return None;
    }
    Some(SelectionPoint {
        place: Place { leaf: line.leaf, offset: line.start + TextSelection::index_at(line, p.0) },
        past_end: p.0 >= line.end,
        inert: false,
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 3 <= bytes.len()
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

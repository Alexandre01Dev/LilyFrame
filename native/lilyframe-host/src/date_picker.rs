//! A date or time input's picker, as Edge 158 opens it (a click on its indicator, Alt+Down, F4 or Space), the C# host's
//! `LilyFrameView.DatePicker`: Edge's own picker page (`lilyframe_compiler::picker::DatePicker`) compiled like an
//! iframe's srcdoc and drawn by a view of its own over the page, 4 px under the input (over it when the window has no room
//! below; aligned on its right when it would pass the window's right), as picker_common.js places Edge's popup. The
//! pointer hovers it (its :hover styles), a click acts on what it hits (by its id); the keys go to it while it is open;
//! a press outside closes it. Each choice is the input's at once (its fields, its value, the scripts' input and change
//! events), as Edge's pickers set it.

use lilyframe_compiler::picker::{DatePicker, Outcome};

use crate::draw::{DrawList, Rect};
use crate::frames::{Frame, FrameSite};
use crate::input::{Pointer, PointerKind, keys};
use crate::page::Iframe;
use crate::view::{Host, View};

/// The open picker: its input, its state, the frame showing its page, where it is in the window.
pub(crate) struct OpenPicker {
    input: usize,
    picker: DatePicker,
    frame: Option<Frame>,
    pub(crate) rect: Rect,
    stale: bool,
    // Where the pointer is over it; the frames left to show its hover again on a page compiled anew (2, then 1).
    pointer: Option<(f32, f32)>,
    replay: u8,
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}

impl OpenPicker {
    /// On its input's new place, when the page's nodes changed (`View::take_hands`).
    pub(crate) fn moved(mut self: Box<Self>, place: &dyn Fn(usize) -> Option<usize>) -> Option<Box<Self>> {
        self.input = place(self.input)?;
        Some(self)
    }

    pub(crate) fn input(&self) -> usize {
        self.input
    }
}

impl View {
    /// Whether a date or time input's picker is open.
    pub fn date_picker_open(&self) -> bool {
        self.date_picker.is_some()
    }

    pub(crate) fn open_date_picker_for(&mut self, input: usize) {
        let node = &self.page.nodes[input];
        let Some(date) = node.date_input.as_deref().filter(|d| !d.read_only && !node.disabled) else { return };
        let language = &lilyframe_compiler::dates::platform_formats().0;
        let picker = DatePicker::new(&date.ty, &date.value, lilyframe_compiler::picker::local_today(), language);
        self.date_picker = Some(Box::new(OpenPicker { input, picker, frame: None, rect: Rect::default(), stale: true, pointer: None, replay: 0 }));
    }

    pub(crate) fn close_date_picker(&mut self) {
        self.date_picker = None;
    }

    /// Whether the open picker wants another frame (its hover shown again on its page compiled anew).
    pub(crate) fn date_picker_settling(&self) -> bool {
        self.date_picker.as_ref().is_some_and(|p| p.replay > 0)
    }

    /// The input the open picker is for.
    pub(crate) fn date_picker_input(&self) -> Option<usize> {
        self.date_picker.as_ref().map(|p| p.input)
    }

    /// What a key or a click in the picker did.
    fn date_picker_did(&mut self, outcome: Outcome) {
        let Some(open) = self.date_picker.as_mut() else { return };
        match outcome {
            Outcome::Close => self.close_date_picker(),
            Outcome::Commit => {
                self.take_date_picker_value();
                self.close_date_picker();
            }
            Outcome::Changed => {
                open.stale = true;
                self.take_date_picker_value();
            }
            Outcome::Redraw => open.stale = true,
            Outcome::None => {}
        }
    }

    // The picker's choice into the input's fields (its value, the scripts told).
    fn take_date_picker_value(&mut self) {
        let Some(open) = self.date_picker.as_ref() else { return };
        let (n, value) = (open.input, open.picker.value());
        let Some(date) = self.page.nodes[n].date_input.as_deref_mut() else { return };
        date.set_from_value(&value);
        self.date_typing.forget();
        self.date_changed(n);
    }

    /// The keys while a picker is open: all of them are its.
    pub(crate) fn date_picker_key(&mut self, key: i32, mods: i32) -> bool {
        use keys::*;
        let Some(open) = self.date_picker.as_mut() else { return false };
        let name = match key {
            LEFT => Some("ArrowLeft"),
            RIGHT => Some("ArrowRight"),
            UP => Some("ArrowUp"),
            DOWN => Some("ArrowDown"),
            PAGE_UP => Some("PageUp"),
            PAGE_DOWN => Some("PageDown"),
            ENTER | KP_ENTER => Some("Enter"),
            ESCAPE => Some("Escape"),
            TAB => Some("Tab"),
            _ => None,
        };
        // Alt+Up, F4: closed again (Chromium's toggle).
        if key == F4 || key == UP && mods & MOD_ALT != 0 {
            self.date_picker_did(Outcome::Close);
        } else if let Some(name) = name {
            let outcome = open.picker.key(name);
            self.date_picker_did(outcome);
        }
        self.swallow_text = true;
        true
    }

    /// The pointer while a picker is open: over it, its page's (hover, a click by what it hits); a press outside closes
    /// it. True when the picker took it.
    pub(crate) fn date_picker_pointer(&mut self, host: &mut dyn Host, e: &Pointer) -> bool {
        let Some(open) = self.date_picker.as_mut() else { return false };
        let Some(view) = open.frame.as_mut().and_then(|f| f.view.as_mut()) else { return false };
        if !inside(open.rect, e.x, e.y) {
            if e.kind == PointerKind::Down {
                // A press outside closes it; on its indicator, it does not open it again.
                let input = open.input;
                self.close_date_picker();
                return self.date_indicator(input).and_then(|i| self.doc.box_of(i).map(|b| (i, b))).is_some_and(|(i, b)| {
                    let r = Rect::new(self.bounds.x + b.x as f32 - self.across(i), self.bounds.y + b.y as f32 + self.shift(Some(i)), b.width as f32, b.height as f32);
                    inside(r, e.x, e.y)
                });
            }
            if e.kind == PointerKind::Move {
                view.pointer_left();
                open.pointer = None;
            }
            return e.kind != PointerKind::Move;
        }
        open.pointer = Some((e.x, e.y));
        view.pointer(host, *e);
        self.cursor = view.cursor;
        let id = id_at(view, e.x - open.rect.x, e.y - open.rect.y);
        let outcome = match e.kind {
            PointerKind::Up if e.button == 0 && id.is_some() => open.picker.click(id.as_deref().unwrap_or_default()),
            PointerKind::Scroll if e.notches != 0.0 => open.picker.wheel(id.as_deref(), if e.notches > 0.0 { 1 } else { -1 }),
            _ => Outcome::None,
        };
        self.date_picker_did(outcome);
        true
    }

    /// Draws the open picker over everything, its page compiled again when its state changed.
    pub(crate) fn paint_date_picker(&mut self, host: &mut dyn Host, list: &mut DrawList, scale: f32) {
        let Some(mut open) = self.date_picker.take() else { return };
        let Some(b) = self.doc.box_of(open.input) else {
            self.date_picker = Some(open);
            return;
        };
        let (w, h) = open.picker.size();
        let (w, h) = (w as f32, h as f32);
        let shift = self.shift(Some(open.input));
        let (x, y, bw, bh) = (b.x as f32 - self.across(open.input), b.y as f32, b.width as f32, b.height as f32);
        let mut left = (self.bounds.x + x).round();
        let mut top = (self.bounds.y + y + bh + shift).round() + 4.0;
        let above = (self.bounds.y + y + shift).round() - 4.0 - h;
        let v = self.bounds;
        // picker_common.js: below when it fits or has more room there, else above; on the right of the input when it
        // passes the window's.
        if top + h > v.y + v.h && above >= v.y && above - v.y > v.y + v.h - top {
            top = above;
        }
        let right = (self.bounds.x + x + bw).round();
        if left + w > v.x + v.w && right - w >= v.x {
            left = right - w;
        }
        open.rect = Rect::new(left, top, w, h);
        if open.stale || open.frame.is_none() {
            open.stale = false;
            // (the host's own page: no sandbox, its origin known)
            let iframe = Iframe { srcdoc: Some(open.picker.html()), no_scrolling: true, opaque: Some(false), ..Default::default() };
            let mut f = Frame::new(iframe, Default::default());
            f.content = open.rect;
            // A srcdoc of its own: the page's site when it has one (it is not read: the picker's page names no file).
            let site = self.frame_site.clone();
            if site.is_none() {
                self.frame_site = Some(FrameSite { root: ".".into(), directory: ".".into() });
            }
            self.start_frame(usize::MAX, &mut f);
            self.frame_site = site;
            if f.view.is_none() {
                self.date_picker = Some(open);
                return;
            }
            open.frame = Some(f);
            open.replay = 2;
        }
        if let Some(f) = open.frame.as_mut() {
            f.content = open.rect;
            self.draw_frame(host, list, usize::MAX, f, scale);
            // A page compiled anew (another month, another choice): what the pointer is over hovered again once it is laid out.
            if open.replay > 0 {
                open.replay -= 1;
                if open.replay == 1
                    && let (Some((x, y)), Some(view)) = (open.pointer, f.view.as_mut())
                    && inside(open.rect, x, y)
                {
                    view.pointer(host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false });
                }
            }
        }
        self.date_picker = Some(open);
    }
}

// The id of the element under a point of a view (the nearest element with one, from what is there: not a text nor an
// anonymous box, such as a button's #button-content).
fn id_at(view: &View, x: f32, y: f32) -> Option<String> {
    let mut n = view.deepest_at(x, y);
    while let Some(i) = n {
        let node = &view.page.nodes[i];
        if node.text.is_none()
            && let Some(tag) = node.tag.as_deref()
            && let Some(name) = node.name.as_deref().filter(|s| !s.is_empty() && *s != tag)
        {
            return Some(name.to_string());
        }
        n = node.parent;
    }
    None
}

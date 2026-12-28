//! What an input method does before a character is final (a dead key's accent, a phrase being chosen, an accent picked
//! for a letter held), from the window that hears it (FrogEngine's `window_text_input` on macOS) to the page that has
//! the keys: its scripts first, whose DOM tells it as composition events (0898-composition.js), then its view, which
//! takes the text alone once it is final. And back: where the caret is, which places the input method's window.

use crate::draw::Rect;
use crate::input::keys;
use crate::json::{self, Json};
use crate::page::FieldKind;
use crate::view::{Host, View};

#[derive(Clone, Debug, PartialEq)]
pub enum Composing {
    /// A key the input method had (GLFW's key, action, modifiers): the page hears it as browsers tell such a key
    /// (keyCode 229), and it does nothing itself.
    Key { key: i32, action: i32, mods: i32 },
    /// `text` is being composed at the caret, `count` UTF-16 units of it from `from` selected; empty: given up.
    Mark { text: String, from: u32, count: u32 },
    /// `text` is final, in place of what was composed.
    Commit { text: String },
    /// `text` is typed in place of the `count` units that start `from` before the caret.
    Replace { text: String, from: u32, count: u32 },
    /// `text` is chosen in place of a word (a spelling's suggestion), the `count` UTF-16 units from `start` in a field's
    /// value; in an editing host, in place of what is selected.
    Correct { text: String, start: u32, count: u32 },
}

impl Composing {
    /// As the engine tells it (FrogEngine's `FrogTextInput`); None for what says nothing of a text.
    pub fn from_engine(what: i32, text: String, a: i32, b: i32) -> Option<Composing> {
        let (from, count) = (a.max(0) as u32, b.max(0) as u32);
        Some(match what {
            0 => Composing::Mark { text, from, count },
            1 => Composing::Commit { text },
            2 => Composing::Replace { text, from, count },
            _ => return None,
        })
    }

    /// As a page host is sent it (`view_link::Input`), with when it was sent.
    pub fn to_json(&self, sent: u64) -> String {
        let (what, more) = match self {
            Composing::Key { key, action, mods } => ("key", format!("\"k\":{key},\"a\":{action},\"m\":{mods}")),
            Composing::Mark { text, from, count } => ("mark", format!("\"x\":{},\"f\":{from},\"n\":{count}", json::quote(text))),
            Composing::Commit { text } => ("commit", format!("\"x\":{}", json::quote(text))),
            Composing::Replace { text, from, count } => ("replace", format!("\"x\":{},\"f\":{from},\"n\":{count}", json::quote(text))),
            Composing::Correct { text, start, count } => ("correct", format!("\"x\":{},\"f\":{start},\"n\":{count}", json::quote(text))),
        };
        format!("{{\"e\":\"compose\",\"w\":\"{what}\",{more},\"t\":{sent}}}")
    }

    pub fn parse(j: &Json) -> Option<Composing> {
        let i = |k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite()).map(|v| v as i32);
        let n = |k: &str| i(k).unwrap_or(0).max(0) as u32;
        let text = || j.get("x").and_then(Json::str).map(String::from);
        Some(match j.get("w").and_then(Json::str)? {
            "key" => Composing::Key { key: i("k")?, action: i("a")?, mods: i("m").unwrap_or(0) },
            "mark" => Composing::Mark { text: text()?, from: n("f"), count: n("n") },
            "commit" => Composing::Commit { text: text()? },
            "replace" => Composing::Replace { text: text()?, from: n("f"), count: n("n") },
            "correct" => Composing::Correct { text: text()?, start: n("f"), count: n("n") },
            _ => return None,
        })
    }
}

/// The caret of what has the keys, and what it is in (its own number while it has them: a composition does not go from
/// one to another).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextCaret {
    pub place: Rect,
    pub owner: u32,
}

impl TextCaret {
    /// `kind::CARET`'s text; no caret is an empty object.
    pub fn to_json(at: Option<TextCaret>) -> String {
        at.map_or("{}".into(), |c| {
            let r = c.place;
            format!("{{\"x\":{},\"y\":{},\"w\":{},\"h\":{},\"n\":{}}}", r.x, r.y, r.w, r.h, c.owner)
        })
    }

    pub fn parse(text: &str) -> Option<TextCaret> {
        let j = json::parse(text)?;
        let f = |k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite()).map(|v| v as f32);
        Some(TextCaret { place: Rect::new(f("x")?, f("y")?, f("w")?.max(0.0), f("h")?.max(0.0)), owner: f("n")? as u32 })
    }

    pub fn moved(self, x: f32, y: f32) -> TextCaret {
        TextCaret { place: Rect::new(self.place.x + x, self.place.y + y, self.place.w, self.place.h), ..self }
    }
}

impl View {
    /// The caret of what has the keys in this page (a field, an editing host, one of an iframe's page), in the window's
    /// points; None when nothing here takes text, or a password: no input method is to hold what is typed there.
    pub fn text_caret(&mut self) -> Option<TextCaret> {
        let (n, place) = match self.frame_text_caret() {
            Some((n, inner)) => (n, inner.map(|c| (c.place, c.owner))),
            None => {
                let n = self.editing.or(self.edit_host)?;
                if self.editing.is_some_and(|n| self.fields.get(&n).is_some_and(|f| f.spec.kind == FieldKind::Password)) {
                    return None;
                }
                let line = if self.editing.is_some() { self.caret_place(n) } else { self.edit_caret_place() };
                // (A selection has no caret drawn, but text typed replaces it: the input method is at its box then.)
                let place = line.map(|(x, top, bottom)| Rect::new(x - self.across(n), top, 1.0, bottom - top)).or_else(|| {
                    let b = self.doc.box_of(n)?;
                    Some(Rect::new(self.bounds.x + b.x as f32 - self.across(n), self.bounds.y + b.y as f32 + self.shift(Some(n)), 1.0, (b.height as f32).min(24.0)))
                });
                (n, place.map(|p| (p, 0)))
            }
        };
        let (place, inner) = place?;
        let z = self.zoom();
        let place = Rect::new(place.x * z, place.y * z, place.w * z, place.h * z);
        Some(TextCaret { place, owner: inner.wrapping_mul(31).wrapping_add(n as u32 + 1) & 0xFF_FFFF })
    }

    /// What an input method did, in a page with no script that took it: the final text alone, as typed.
    pub fn compose(&mut self, host: &mut dyn Host, c: &Composing) {
        if self.iframe_compose(host, c) {
            return;
        }
        let text = match c {
            Composing::Key { .. } | Composing::Mark { .. } => return,
            Composing::Commit { text } => text,
            Composing::Replace { text, from, count } => {
                if from == count && self.editing.is_some() {
                    for _ in 0..(*count).min(16) {
                        self.key(host, keys::BACKSPACE, keys::PRESS, 0);
                    }
                }
                text
            }
            Composing::Correct { text, start, count } => {
                if let Some(n) = self.editing
                    && let Some(f) = self.fields.get_mut(&n)
                {
                    (f.anchor, f.caret) = (f.rank(*start as usize), f.rank((*start + *count) as usize));
                    if f.insert(text) {
                        self.field_edited(n);
                    }
                }
                return;
            }
        };
        for c in text.chars() {
            self.text(host, c as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_input_method_did_is_sent_and_read_back() {
        for c in [
            Composing::Key { key: 69, action: 1, mods: 0 },
            Composing::Mark { text: "日本\"".into(), from: 0, count: 2 },
            Composing::Mark { text: String::new(), from: 0, count: 0 },
            Composing::Commit { text: "ê".into() },
            Composing::Replace { text: "é".into(), from: 1, count: 1 },
            Composing::Correct { text: "grenouille".into(), start: 4, count: 10 },
        ] {
            let sent = c.to_json(7);
            assert_eq!(Composing::parse(&json::parse(&sent).unwrap()), Some(c), "{sent}");
        }
        for odd in ["{}", "{\"w\":\"mark\"}", "{\"w\":\"key\",\"k\":1}", "{\"w\":\"other\",\"x\":\"a\"}"] {
            assert_eq!(Composing::parse(&json::parse(odd).unwrap()), None, "{odd}");
        }
        let odd = json::parse("{\"w\":\"replace\",\"x\":\"a\",\"f\":-5,\"n\":1e99}").unwrap();
        assert_eq!(Composing::parse(&odd), Some(Composing::Replace { text: "a".into(), from: 0, count: i32::MAX as u32 }));
        assert_eq!(Composing::from_engine(0, "^".into(), 1, 0), Some(Composing::Mark { text: "^".into(), from: 1, count: 0 }));
        assert_eq!(Composing::from_engine(3, String::new(), 0, 0), None, "a key kept, nothing said of the text");
        let caret = TextCaret { place: Rect::new(1.5, 2.0, 1.0, 18.0), owner: 3 };
        assert_eq!(TextCaret::parse(&TextCaret::to_json(Some(caret))), Some(caret));
        assert_eq!(TextCaret::parse(&TextCaret::to_json(None)), None);
    }

    /// A page with no script: a field takes the final text, an accent in place of the letter held, nothing of what is
    /// still being composed; its caret is known while it has the keys, by its own number.
    #[test]
    fn a_field_of_a_page_without_scripts_takes_the_final_text() {
        use crate::draw::DrawList;
        use crate::input::{Pointer, PointerKind};
        use crate::test_host::FakeHost;
        let dir = std::env::temp_dir().join(format!("lilyframe-host-composing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let html = "<!doctype html><body style='margin:0'><input id=a value=ab style='display:block;width:200px;height:20px'><input id=b style='display:block;width:200px;height:20px'><input id=c type=password style='display:block;width:200px;height:20px'></body>";
        std::fs::write(dir.join("index.html"), html).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        let view = &mut opened.view;
        let turn = |view: &mut View, press: Option<f32>| {
            if let Some(y) = press {
                for kind in [PointerKind::Down, PointerKind::Up] {
                    view.pointer(&mut FakeHost, Pointer { kind, x: 190.0, y, button: 0, notches: 0.0, shift: false });
                }
            }
            view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        };
        turn(view, None);
        assert_eq!(view.text_caret(), None, "nothing has the keys");
        turn(view, Some(10.0));
        let first = view.text_caret().expect("a caret");
        assert!(first.place.h > 5.0 && first.place.y < 20.0, "{first:?}");
        let text = |view: &View| view.editing_field().map(|n| view.fields[&n].value_string());
        view.compose(&mut FakeHost, &Composing::Key { key: 91, action: 1, mods: 0 });
        view.compose(&mut FakeHost, &Composing::Mark { text: "^".into(), from: 1, count: 0 });
        assert_eq!(text(view).as_deref(), Some("ab"));
        view.compose(&mut FakeHost, &Composing::Commit { text: "ê".into() });
        view.compose(&mut FakeHost, &Composing::Replace { text: "é".into(), from: 1, count: 1 });
        assert_eq!(text(view).as_deref(), Some("abé"));
        turn(view, Some(30.0));
        let second = view.text_caret().expect("a caret");
        assert!(second.owner != first.owner && second.place.y >= 20.0, "{second:?}");
        // A password: typed as ever, its caret told to no input method (which would keep what is typed).
        turn(view, Some(65.0));
        assert!(view.editing_field().is_some());
        assert_eq!(view.text_caret(), None);
        for c in "ok".chars() {
            view.text(&mut FakeHost, c as u32);
        }
        assert_eq!(text(view).as_deref(), Some("ok"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

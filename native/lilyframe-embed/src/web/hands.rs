//! What the user does over a page of the web, as its page host takes it: froglight's own input, GLFW's keys and signs.

use std::time::{Duration, Instant};

use lilyframe_host::composing::Composing;
use lilyframe_host::keys;
use lilyframe_host::view_link::Input;

use crate::view::{Command, PointerAt};

/// A trackpad's scroll that starts again after this is another gesture.
const GESTURE: Duration = Duration::from_millis(150);

/// What the page host was told is down, or under way.
#[derive(Default)]
pub struct Hands {
    /// The modifier keys down.
    held: Vec<i32>,
    /// The key before typed nothing by itself: its character may come apart (`lfe_view_text`).
    apart: bool,
    composing: bool,
    /// The last scroll in pixels: when, and which way.
    scrolled: Option<(Instant, f32, f32)>,
}

impl Hands {
    /// `shortcut`: the key's place on the user's keyboard. `paste`: the text the application gave for a paste.
    pub fn of(&mut self, command: Command, now: Instant, paste: impl FnOnce() -> Option<String>) -> Vec<Input> {
        let apart = std::mem::take(&mut self.apart);
        let moved = |x: f32, y: f32| Input::Move { x: f64::from(x), y: f64::from(y) };
        match command {
            Command::Pointer { at: PointerAt::Leave, .. } => vec![Input::Leave],
            Command::Pointer { at, x, y, button, mods } => {
                let mut out = vec![moved(x, y)];
                if at != PointerAt::Move {
                    let action = if at == PointerAt::Down { keys::PRESS } else { keys::RELEASE };
                    out.push(Input::Button { button: button as i32, action, mods });
                }
                out
            }
            Command::Wheel { x, y, dx, dy, pixels, mods } => {
                let mut out = vec![moved(x, y)];
                if pixels {
                    self.scroll(&mut out, now, (dx, dy), mods);
                } else {
                    // (GLFW's sign: positive up and left.)
                    out.push(Input::Scroll { dx: -f64::from(dx), dy: -f64::from(dy), mods });
                }
                out
            }
            Command::Key { action, key, mods, text, place } => self.key((action, key, place), mods, &text, paste),
            // (Said as the key's own character, so that a page which took the key takes it too.)
            Command::Text(text) if apart && !self.composing && text.chars().count() == 1 => {
                text.chars().map(|c| Input::Char { codepoint: u32::from(c) }).collect()
            }
            Command::Text(text) => {
                self.composing = false;
                vec![Input::Compose(Composing::Commit { text })]
            }
            Command::Compose { text, from, count } => {
                self.composing = !text.is_empty();
                vec![Input::Compose(Composing::Mark { text, from, count })]
            }
            // The keys held as the keyboard goes elsewhere are let go there.
            Command::Focus(false) => {
                let released = |key| Input::Key { key, action: keys::RELEASE, mods: 0, typed: None };
                std::mem::take(&mut self.held).into_iter().map(released).collect()
            }
            _ => Vec::new(),
        }
    }

    /// A scroll in pixels. No phase of a gesture comes with it: froglight is told of the start of one, which chooses what
    /// scrolls and which way, then moves by it as a momentum, whose end nobody has to tell (an elastic end comes back alone).
    fn scroll(&mut self, out: &mut Vec<Input>, now: Instant, (dx, dy): (f32, f32), mods: i32) {
        use lilyframe_host::scroll_phase::{BEGAN, CHANGED, NONE};
        let turned = |a: f32, b: f32| a * b < 0.0;
        let same =
            |(at, x, y): (Instant, f32, f32)| now.saturating_duration_since(at) < GESTURE && !turned(x, dx) && !turned(y, dy);
        if !self.scrolled.is_some_and(same) {
            out.push(Input::Precise { dx: 0.0, dy: 0.0, phase: BEGAN, momentum: NONE, mods });
        }
        self.scrolled = Some((now, dx, dy));
        out.push(Input::Precise { dx: f64::from(dx), dy: f64::from(dy), phase: NONE, momentum: CHANGED, mods });
    }

    fn key(
        &mut self,
        (action, key, place): (i32, i32, i32),
        mods: i32,
        text: &str,
        paste: impl FnOnce() -> Option<String>,
    ) -> Vec<Input> {
        if (340..=347).contains(&key) {
            self.held.retain(|&held| held != key);
            if action != keys::RELEASE {
                self.held.push(key);
            }
        }
        let typed = crate::keys::typed(text, mods);
        let mut characters = typed.chars();
        let one = characters.next().filter(|_| characters.next().is_none()).map(u32::from);
        if action == keys::RELEASE {
            return vec![Input::Key { key: place, action, mods, typed: None }];
        }
        let mut out = vec![Input::Key { key: place, action, mods, typed: one }];
        if one.is_none() && !typed.is_empty() {
            out.push(Input::Compose(Composing::Commit { text: typed }));
            return out;
        }
        self.apart = one.is_none() && keys::printable(key) && mods & (keys::MOD_CONTROL | keys::MOD_SUPER) == 0;
        // Its wall closes the system's clipboard to the page host: what the application gave is typed in its place.
        let command = if cfg!(target_os = "macos") { keys::MOD_SUPER } else { keys::MOD_CONTROL };
        let pastes = text.eq_ignore_ascii_case("v") || text == "\u{16}" || (text.is_empty() && key == keys::V);
        if mods & command != 0
            && pastes
            && let Some(text) = paste().filter(|t| !t.is_empty())
        {
            out.push(Input::Compose(Composing::Commit { text }));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(hands: &mut Hands, command: Command) -> Vec<Input> {
        hands.of(command, Instant::now(), || Some("held".to_owned()))
    }

    fn key(action: i32, key: i32, mods: i32, text: &str) -> Command {
        Command::Key { action, key, mods, text: text.to_owned(), place: key }
    }

    fn commit(text: &str) -> Input {
        Input::Compose(Composing::Commit { text: text.to_owned() })
    }

    #[test]
    fn the_pointer_goes_there_before_it_presses() {
        let mut hands = Hands::default();
        let at = |at| Command::Pointer { at, x: 3.0, y: 4.0, button: 0, mods: 1 };
        assert_eq!(of(&mut hands, at(PointerAt::Move)), [Input::Move { x: 3.0, y: 4.0 }]);
        assert_eq!(
            of(&mut hands, at(PointerAt::Down)),
            [Input::Move { x: 3.0, y: 4.0 }, Input::Button { button: 0, action: keys::PRESS, mods: 1 }]
        );
        assert_eq!(of(&mut hands, at(PointerAt::Up))[1], Input::Button { button: 0, action: keys::RELEASE, mods: 1 });
        assert_eq!(of(&mut hands, at(PointerAt::Leave)), [Input::Leave]);
    }

    #[test]
    fn a_wheel_turns_to_the_end_of_the_page() {
        let wheel = |dy, pixels| Command::Wheel { x: 1.0, y: 2.0, dx: 0.0, dy, pixels, mods: 0 };
        let mut hands = Hands::default();
        assert_eq!(of(&mut hands, wheel(2.0, false))[1], Input::Scroll { dx: -0.0, dy: -2.0, mods: 0 });
        let now = Instant::now();
        let mut begins = |dy, later| {
            let out = hands.of(wheel(dy, true), now + Duration::from_millis(later), || None);
            let last = Input::Precise { dx: 0.0, dy: f64::from(dy), phase: 0, momentum: 3, mods: 0 };
            assert_eq!(out.last(), Some(&last));
            out.len() == 3
        };
        // Again after a pause, and when it turns back.
        assert_eq!(
            [begins(5.0, 0), begins(7.0, 16), begins(-7.0, 32), begins(-1.0, 40), begins(-1.0, 400)],
            [true, false, true, false, true]
        );
    }

    #[test]
    fn a_key_goes_with_what_it_types() {
        let mut hands = Hands::default();
        let pressed = |key, mods, typed: Option<char>| Input::Key { key, action: keys::PRESS, mods, typed: typed.map(u32::from) };
        assert_eq!(of(&mut hands, key(keys::PRESS, 65, 0, "a")), [pressed(65, 0, Some('a'))]);
        assert_eq!(of(&mut hands, key(keys::PRESS, 65, 0, "ae")), [pressed(65, 0, None), commit("ae")]);
        assert_eq!(of(&mut hands, key(keys::PRESS, 257, 0, "\r")), [pressed(257, 0, None)]);
        // Its character told apart is the key's own, once.
        assert_eq!(of(&mut hands, key(keys::PRESS, 65, 0, "")), [pressed(65, 0, None)]);
        assert_eq!(of(&mut hands, Command::Text("é".into())), [Input::Char { codepoint: 0xE9 }]);
        assert_eq!(of(&mut hands, Command::Text("é".into())), [commit("é")]);
        // A composition's end is a text, whatever the keys were.
        of(&mut hands, Command::Compose { text: "に".into(), from: 0, count: 0 });
        of(&mut hands, key(keys::PRESS, 65, 0, ""));
        assert_eq!(of(&mut hands, Command::Text("日".into())), [commit("日")]);
    }

    #[test]
    fn a_paste_is_the_applications_text() {
        let mut hands = Hands::default();
        let mods = if cfg!(target_os = "macos") { keys::MOD_SUPER } else { keys::MOD_CONTROL };
        assert_eq!(of(&mut hands, key(keys::PRESS, keys::V, mods, "v"))[1], commit("held"));
        assert_eq!(of(&mut hands, key(keys::PRESS, keys::V, mods, "")).len(), 2);
        assert_eq!(of(&mut hands, key(keys::PRESS, keys::V, 0, "v")).len(), 1);
        assert_eq!(of(&mut hands, key(keys::PRESS, keys::C, mods, "c")).len(), 1);
        assert_eq!(hands.of(key(keys::PRESS, keys::V, mods, "v"), Instant::now(), || None).len(), 1);
    }

    #[test]
    fn the_keys_held_go_up_with_the_focus() {
        let mut hands = Hands::default();
        of(&mut hands, key(keys::PRESS, 340, 1, ""));
        of(&mut hands, key(keys::PRESS, 343, 9, ""));
        of(&mut hands, key(keys::RELEASE, 340, 8, ""));
        assert_eq!(of(&mut hands, Command::Focus(false)), [Input::Key { key: 343, action: 0, mods: 0, typed: None }]);
        assert!(of(&mut hands, Command::Focus(false)).is_empty() && of(&mut hands, Command::Focus(true)).is_empty());
    }
}

//! The channel `sites` between a native Froglet page and the program that shows it, where the page's maker granted it
//! `web-views`: which pages of the web stand in the window and where, and what they have to say. Words only: the pages are
//! the program's (FrogLight's sites.rs).
//!
//! The page sends one JSON object a message, its `do` among `stand`, `go`, `back`, `ahead`, `again`, `shut`, `away` and
//! `whole`. It hears `{id, url, title, back, ahead, busy, compiled, failed, focus}` on the same channel.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::draw::Rect;
use crate::json::{self, Json};
use crate::view_pages::Turn;

/// More messages than any frame has a use for: past it the oldest go.
const MOST_ASKED: usize = 1024;
/// The most pages of the web at once: each is a process.
pub const MOST: usize = 16;
/// The longest name of a page, and the longest message.
const LONGEST_NAME: usize = 64;
const LONGEST: usize = 256 << 10;

static HEARS: AtomicBool = AtomicBool::new(false);
static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());

/// Where one stands: its bounds in the page's points, its turn about its centre (None: it faces us and takes the hand), how
/// much of it is seen (0 to 1) and its corners' radius.
#[derive(Debug, Clone, PartialEq)]
pub struct Stand {
    pub id: String,
    pub url: String,
    pub bounds: Rect,
    pub turn: Option<Turn>,
    pub seen: f32,
    pub round: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    /// All that stand, the furthest first.
    Stand(Vec<Stand>),
    Go(String, String),
    /// Back (-1), ahead (1), or the same again (0).
    Step(String, i32),
    Shut(String),
    /// None is left.
    Away,
    /// All of the field the user is in is selected.
    Whole,
}

/// Whether the program shows pages of the web for the page's own logic.
pub fn hears_its_page(on: bool) {
    HEARS.store(on, Ordering::Relaxed);
}

/// What the page's own logic sends on the channel. False: nobody shows pages here, and the message goes where the others go.
pub fn ask(message: &str) -> bool {
    if !HEARS.load(Ordering::Relaxed) {
        return false;
    }
    if let Some(asked) = read(message) {
        let mut all = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        // (Where they stand is said at each frame: the last word is the one that counts, when nothing else was said since.)
        if matches!((&asked, all.last()), (Asked::Stand(_), Some(Asked::Stand(_)))) {
            all.pop();
        }
        if all.len() >= MOST_ASKED {
            all.remove(0);
        }
        all.push(asked);
    }
    true
}

/// What was asked since the last time, in its order.
pub fn asked() -> Vec<Asked> {
    std::mem::take(&mut *ASKED.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn pending() -> bool {
    HEARS.load(Ordering::Relaxed) && !ASKED.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

fn read(message: &str) -> Option<Asked> {
    if message.len() > LONGEST {
        return None;
    }
    let said = json::parse(message)?;
    let id = || name(&said);
    Some(match said.get("do")?.str()? {
        "stand" => {
            let mut all: Vec<Stand> = Vec::new();
            for one in said.get("list")?.array().iter().filter_map(stand) {
                if all.len() < MOST && all.iter().all(|other| other.id != one.id) {
                    all.push(one);
                }
            }
            Asked::Stand(all)
        }
        "go" => Asked::Go(id()?, said.get("url")?.str()?.to_owned()),
        "back" => Asked::Step(id()?, -1),
        "ahead" => Asked::Step(id()?, 1),
        "again" => Asked::Step(id()?, 0),
        "shut" => Asked::Shut(id()?),
        "away" => Asked::Away,
        "whole" => Asked::Whole,
        _ => return None,
    })
}

/// A page's name, a text or a number, as it is written in JSON: said back to the page's logic as it said it.
fn name(said: &Json) -> Option<String> {
    let text = match said.get("id")? {
        Json::String(text) if !text.is_empty() => json::quote(text),
        Json::Number(number) if number.is_finite() => number.to_string(),
        _ => return None,
    };
    (text.len() <= LONGEST_NAME).then_some(text)
}

fn stand(one: &Json) -> Option<Stand> {
    let number = |key: &str| one.get(key).and_then(Json::num).filter(|n| n.is_finite()).map(|n| n as f32);
    let turn = one.get("turn").map(Json::array).filter(|t| t.len() == 16).and_then(|t| {
        let mut turn: Turn = [0.0; 16];
        for (to, from) in turn.iter_mut().zip(t) {
            *to = from.num().filter(|n| n.is_finite())? as f32;
        }
        Some(turn)
    });
    let bounds = Rect::new(number("x")?, number("y")?, number("w")?.max(1.0), number("h")?.max(1.0));
    let (seen, round) = (number("seen").unwrap_or(1.0).clamp(0.0, 1.0), number("round").unwrap_or(0.0).max(0.0));
    Some(Stand { id: name(one)?, url: one.get("url")?.str()?.to_owned(), bounds, turn, seen, round })
}

/// What a page of the web says, for the page's logic: its name (`Stand::id`), then its members, all in JSON as they are given.
pub fn told(id: &str, members: &BTreeMap<&str, String>) -> String {
    let mut text = format!("{{\"id\":{id}");
    for (name, value) in members {
        text.push_str(&format!(",{}:{value}", json::quote(name)));
    }
    text.push('}');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_page_asks_is_read_and_bounded() {
        let one = r#"{"id":"a","url":"https://a.example/","x":1,"y":2,"w":30,"h":0,"seen":4,"round":-1}"#;
        let Some(Asked::Stand(all)) = read(&format!(r#"{{"do":"stand","list":[{one},{one},{{"id":"b"}},7]}}"#)) else { panic!() };
        assert_eq!(all.len(), 1, "the same twice is one; what says no place is none");
        assert_eq!((all[0].bounds, all[0].turn, all[0].seen, all[0].round), (Rect::new(1.0, 2.0, 30.0, 1.0), None, 1.0, 0.0));
        let turned = |numbers: &str| match read(&format!(
            r#"{{"do":"stand","list":[{{"id":3,"url":"","x":0,"y":0,"w":1,"h":1,"turn":[{numbers}]}}]}}"#
        )) {
            Some(Asked::Stand(all)) => all[0].clone(),
            _ => panic!(),
        };
        let turn = turned("1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1");
        assert!(turn.turn.is_some() && turn.id == "3");
        assert!(turned("1,2").turn.is_none());
        let many: Vec<String> = (0..40).map(|n| one.replace("\"a\"", &format!("\"{n}\""))).collect();
        let Some(Asked::Stand(all)) = read(&format!(r#"{{"do":"stand","list":[{}]}}"#, many.join(","))) else { panic!() };
        assert_eq!(all.len(), MOST);
        assert_eq!(read(r#"{"do":"back","id":"a"}"#), Some(Asked::Step("\"a\"".into(), -1)));
        assert_eq!(read(r#"{"do":"go","id":"a","url":"x"}"#), Some(Asked::Go("\"a\"".into(), "x".into())));
        for nothing in ["", "7", "{}", r#"{"do":"open"}"#, r#"{"do":"shut"}"#, r#"{"do":"shut","id":""}"#] {
            assert_eq!(read(nothing), None, "{nothing}");
        }
        let busy = BTreeMap::from([("busy", "true".to_owned())]);
        assert_eq!([told(&turn.id, &busy), told(&all[0].id, &busy)], [r#"{"id":3,"busy":true}"#, r#"{"id":"0","busy":true}"#]);
    }

    #[test]
    fn nobody_hears_until_the_program_says_so() {
        assert!(!ask(r#"{"do":"away"}"#) && asked().is_empty());
        hears_its_page(true);
        let stand = |x: i32| format!(r#"{{"do":"stand","list":[{{"id":"a","url":"u","x":{x},"y":0,"w":1,"h":1}}]}}"#);
        assert!(ask(&stand(1)) && ask(&stand(2)) && ask(r#"{"do":"away"}"#) && ask(&stand(3)) && ask("not a word of it"));
        hears_its_page(false);
        let all = asked();
        assert_eq!(all.len(), 3, "{all:?}");
        assert!(matches!(&all[0], Asked::Stand(list) if list[0].bounds.x == 2.0) && all[1] == Asked::Away);
        assert!(asked().is_empty());
    }
}

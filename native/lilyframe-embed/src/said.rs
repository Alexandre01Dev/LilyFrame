//! One line of what a page says to the application, by js/messages.js, by the bridge `frog embed` makes, or by whatever a page
//! puts in their place: read and checked whole. A page of the web's is read on the thread that hears its process: a turn takes
//! what is read already, however long it is.

use crate::json;

#[derive(Debug, PartialEq)]
pub enum Line {
    /// A message, as it is written.
    Message(String),
    /// A value it writes.
    Value { name: String, json: String },
    /// It calls a function of the application's. `ask`: its own number for the answer, when it waits for one.
    Call { name: String, arguments: String, ask: Option<u32> },
    /// The answer to a call of the application's, by its number.
    Answer(u32, Result<String, String>),
    /// A call of its that nobody can run, and why.
    Refused { why: String, ask: Option<u32> },
    /// Anything else that cannot be read: what it was.
    Lost(String),
}

/// The most parts one has.
const PARTS: usize = 8;
const UNREAD: &str = "it is not JSON, or it is nested past 128 levels";

impl Line {
    pub fn read(line: String) -> Line {
        match line.split_once(' ').filter(|(channel, _)| channel.starts_with("lf:")) {
            Some((channel, payload)) => {
                Line::of(channel, payload).unwrap_or_else(|| Line::Lost(format!("a message on {} is lost", shown(channel))))
            }
            None if json::is(&line) => Line::Message(line),
            None => Line::Lost(format!("a message of the page's is lost: {UNREAD}")),
        }
    }

    /// What a bridge says on the channel `lf:value`, `lf:app`, `lf:return` or `lf:throw`; None: it is another.
    pub fn of(channel: &str, payload: &str) -> Option<Line> {
        let parts = json::few(payload, PARTS).unwrap_or_default();
        let text = |i: usize| parts.get(i).and_then(|part| json::string(part));
        let value = |i: usize| parts.get(i).and_then(|part| json::compact(part));
        // (Of what cannot be read whole, its beginning may be.)
        let name = || json::first(payload).and_then(json::string).unwrap_or_default();
        let number = || json::first(payload).and_then(|n| n.parse().ok());
        Some(match channel {
            "lf:value" => match (text(0), value(1)) {
                (Some(name), Some(json)) => Line::Value { name, json },
                _ => Line::Lost(format!("the value {} the page wrote is lost: {UNREAD}", shown(&name()))),
            },
            "lf:app" => match (text(0), value(1)) {
                (Some(name), Some(arguments)) if arguments.starts_with('[') => {
                    Line::Call { name, arguments, ask: parts.get(2).and_then(|n| n.parse().ok()) }
                }
                (read, arguments) => {
                    let why = if arguments.is_some() { "its arguments are no array" } else { UNREAD };
                    let why = format!("the call of {} is lost: {why}", shown(&read.unwrap_or_else(name)));
                    let last = payload.trim_end().strip_suffix(']').and_then(|p| p.rsplit_once(','));
                    Line::Refused { why, ask: last.and_then(|(_, n)| n.trim().parse().ok()) }
                }
            },
            "lf:return" => match number() {
                Some(number) if parts.is_empty() => Line::Answer(number, Err(format!("its answer is lost: {UNREAD}"))),
                Some(number) => Line::Answer(number, Ok(value(1).unwrap_or_else(|| "null".to_owned()))),
                None => Line::Lost("an answer without the number of its call is lost".to_owned()),
            },
            "lf:throw" => match number() {
                Some(number) => {
                    let text = |i: usize| text(i).unwrap_or_default();
                    let line = parts.get(4).copied().unwrap_or("0");
                    Line::Answer(number, Err(thrown(&text(1), &text(2), &text(3), line)))
                }
                None => Line::Lost("an error without the number of its call is lost".to_owned()),
            },
            _ => return None,
        })
    }
}

fn thrown(code: &str, message: &str, file: &str, line: &str) -> String {
    let place = if file.is_empty() || line == "0" { String::new() } else { format!("{file}:{line}: ") };
    if code.is_empty() || message.starts_with(code) { format!("{place}{message}") } else { format!("{place}{code}: {message}") }
}

/// A name a page says, for a sentence.
pub fn shown(name: &str) -> &str {
    &name[..name.floor_char_boundary(60)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Line {
        Line::read(line.to_owned())
    }

    fn deep(levels: usize) -> String {
        "[".repeat(levels) + &"]".repeat(levels)
    }

    #[test]
    fn what_a_page_says_is_read_whole() {
        assert_eq!(read(r#"{ "a": 1 }"#), Line::Message(r#"{ "a": 1 }"#.into()));
        assert_eq!(read(r#"lf:value ["health", { "a": 1 }]"#), Line::Value { name: "health".into(), json: r#"{"a":1}"#.into() });
        let call = |ask| Line::Call { name: "use".into(), arguments: r#"["Sword",1]"#.into(), ask };
        assert_eq!(
            (read(r#"lf:app ["use",["Sword", 1],7]"#), read(r#"lf:app ["use",["Sword",1]]"#)),
            (call(Some(7)), call(None))
        );
        // (A number of its own that is none is not said back to it.)
        assert_eq!(read(r#"lf:app ["use",["Sword",1],"7,0]"]"#), call(None));
        assert_eq!(read("lf:return [3,[1, 2]]"), Line::Answer(3, Ok("[1,2]".into())));
        assert_eq!(read("lf:return [3]"), Line::Answer(3, Ok("null".into())));
        assert_eq!(read(r#"lf:throw [3,"","no","",0]"#), Line::Answer(3, Err("no".into())));
        assert_eq!(read(r#"lf:throw [3,"FLET1","no","a.flet",12]"#), Line::Answer(3, Err("a.flet:12: FLET1: no".into())));
    }

    #[test]
    fn a_message_is_json_and_nothing_else() {
        for no in
            ["", "+1", ".5", "01", "1.", "\"a\nb\"", "\"a\0b\"", "\"\\u+123\"", "nul", "[1,]", "1 2", "lf:value", "lf:other [1]"]
        {
            assert!(matches!(read(no), Line::Lost(_)), "{no:?}");
        }
        assert!(matches!(read(&deep(128)), Line::Message(_)) && matches!(read(&deep(129)), Line::Lost(_)));
    }

    #[test]
    fn who_waits_for_what_cannot_be_read_is_answered() {
        // (Its arguments have the level of their array.)
        let app = |levels: usize| read(&format!("lf:app [\"f\",[{}],7]", deep(levels)));
        assert!(matches!(app(127), Line::Call { ask: Some(7), .. }));
        for line in [app(128), read("lf:app [\"f\",7,7]"), read("lf:app [\"f\",{\"a\":[]},7]"), read("lf:app [\"f\",nothing,7]")]
        {
            let Line::Refused { why, ask: Some(7) } = &line else { panic!("{line:?}") };
            assert!(why.starts_with("the call of f is lost: "), "{why}");
        }
        assert!(matches!(read(&format!("lf:app [\"f\",[{}]]", deep(128))), Line::Refused { ask: None, .. }));
        let back = |levels: usize| read(&format!("lf:return [7,{}]", deep(levels)));
        assert!(matches!(back(128), Line::Answer(7, Ok(_))) && matches!(back(129), Line::Answer(7, Err(_))));
        assert!(matches!(read("lf:throw [7,"), Line::Answer(7, Err(_))));
        for lost in [format!("lf:value [\"health\",{}]", deep(129)), "lf:value [\"health\"]".into()] {
            let Line::Lost(what) = read(&lost) else { panic!("{lost}") };
            assert!(what.starts_with("the value health the page wrote is lost: "), "{what}");
        }
    }
}

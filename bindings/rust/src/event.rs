//! What a page says.

use std::fmt;

use crate::json::{FromJson, Value};
use crate::native::RawEvent;

/// What a page says, from [`View::poll`](crate::View::poll).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Event {
    /// A picture is ready.
    Frame {
        /// The page moves on its own: more pictures come.
        moving: bool,
    },
    /// The page is there.
    Loaded {
        /// Its title.
        title: String,
        /// It was there before: its files were saved (`ViewOptions::watch`).
        again: bool,
    },
    /// The page could not be read or compiled; or the process of a page of the web ended: its last picture stays.
    LoadFailed {
        /// Why.
        why: String,
    },
    /// The page's title.
    Title(String),
    /// The pointer's look, as CSS names it: "default", "pointer", "text"...
    Cursor(String),
    /// The JSON the page posted with `lilyframe.postMessage`.
    Message(String),
    /// The address in its site the page goes to, the whole address for a page of the web: the view loads it itself.
    Navigate(String),
    /// The page of the web in the picture is another, or its address is. What the application says from here on goes to it.
    Address {
        /// Whose page it is, to be shown to the user; `""`: one of the application's own took its place.
        address: String,
        /// [`Go::Back`](crate::Go::Back) leads somewhere.
        back: bool,
        /// [`Go::Forward`](crate::Go::Forward) leads somewhere.
        forward: bool,
    },
    /// A web or mail address the user asked to open: the application decides.
    Open(String),
    /// What the user copied or cut: for the system's clipboard.
    Clipboard(String),
    /// The caret of the field being typed in; None: there is none.
    Caret(Option<Caret>),
    /// A line of the page's console.
    Console {
        /// How serious it is.
        level: Level,
        /// The line.
        text: String,
    },
    /// The page changed a value ([`Page::on_value`](crate::Page::on_value) is called for it too).
    Value {
        /// Its name.
        name: String,
        /// Its last value, in JSON.
        json: String,
    },
    /// The page called a function the application has not given ([`Page::define`](crate::Page::define)).
    Call {
        /// Its name.
        name: String,
        /// The arguments, a JSON array.
        arguments: String,
        /// The number [`Page::answer`](crate::Page::answer) takes; None: the page wants no answer.
        ask: Option<u32>,
    },
    /// The answer to this call ([`Page::start`](crate::Page::start)) is there.
    Returned(u32),
    /// What the build of a page says.
    Diagnostic(Diagnostic),
    /// A fault ended the page: the view is to be dropped.
    Dead {
        /// Which fault.
        why: String,
    },
    /// An event this crate does not know, by its number.
    Other(u32),
}

/// Where a caret is, in CSS pixels: an input method shows its window there.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub struct Caret {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// How serious a line of the console is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Level {
    Log,
    Warning,
    Error,
}

/// What the build of a page says of one of its files. Shown, it is `file:line:column: code message`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(missing_docs)]
#[non_exhaustive]
pub struct Diagnostic {
    /// An error, else a warning.
    pub error: bool,
    pub code: String,
    pub message: String,
    pub file: String,
    /// From 1; 0 when it is not known.
    pub line: u32,
    /// From 1; 0 when it is not known.
    pub column: u32,
    /// What may be done about it.
    pub help: String,
}

impl Diagnostic {
    fn read(error: bool, json: &str) -> Diagnostic {
        fn field<T: FromJson + Default>(said: &Value, name: &str) -> T {
            said.get(name).and_then(T::from_json).unwrap_or_default()
        }
        let said = &Value::parse(json).unwrap_or(Value::Null);
        Diagnostic {
            error,
            code: field(said, "code"),
            message: field(said, "message"),
            file: field(said, "file"),
            line: field(said, "line"),
            column: field(said, "column"),
            help: field(said, "help"),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if !self.file.is_empty() {
            write!(f, "{}:{}:{}: ", self.file, self.line, self.column)?;
        }
        write!(f, "{} {}", self.code, self.message)?;
        if self.help.is_empty() { Ok(()) } else { write!(f, " ({})", self.help) }
    }
}

/// The two parts of `health=83`.
fn parts(text: &str) -> (String, String) {
    let (name, json) = text.split_once('=').unwrap_or((text, "null"));
    (name.to_owned(), json.to_owned())
}

impl Event {
    pub(crate) fn from(raw: &RawEvent, text: String) -> Event {
        match raw.kind {
            1 => Event::Frame { moving: raw.value != 0 },
            2 => Event::Loaded { title: text, again: raw.value != 0 },
            3 => Event::LoadFailed { why: text },
            4 => Event::Title(text),
            5 => Event::Cursor(text),
            6 => Event::Message(text),
            7 => Event::Navigate(text),
            8 => Event::Open(text),
            9 => Event::Clipboard(text),
            10 => Event::Caret((raw.value != 0).then_some(Caret { x: raw.x, y: raw.y, width: raw.width, height: raw.height })),
            11 => {
                let level = match raw.value {
                    0 => Level::Log,
                    1 => Level::Warning,
                    _ => Level::Error,
                };
                Event::Console { level, text }
            }
            12 => Event::Dead { why: text },
            13 => {
                let (name, json) = parts(&text);
                Event::Value { name, json }
            }
            14 => {
                let (name, arguments) = parts(&text);
                Event::Call { name, arguments, ask: u32::try_from(raw.value).ok().filter(|ask| *ask != 0) }
            }
            15 => Event::Returned(raw.value.cast_unsigned()),
            16 => Event::Diagnostic(Diagnostic::read(raw.value == 2, &text)),
            17 => Event::Address { address: text, back: raw.value & 1 != 0, forward: raw.value & 2 != 0 },
            other => Event::Other(other),
        }
    }

    /// `Address`'s number.
    pub(crate) const ADDRESS: u32 = 17;

    /// Whether it tells of the page there, and of no other that comes after it. (That one did not come is not of it.)
    pub(crate) fn is_of_a_page(&self) -> bool {
        use Event::{Address, Call, Loaded, Message, Title, Value};
        matches!(self, Message(_) | Value { .. } | Call { .. } | Address { .. } | Loaded { .. } | Title(_))
    }
}

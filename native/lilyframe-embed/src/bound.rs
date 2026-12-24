//! What the application and its page share: values either may set, functions each calls of the other's, the styles the
//! application changes. The application's side is here, for any thread; the page's side is its bridge (made by
//! `frog embed`) or `js/bound.js`, which speak on channels named `lf:…` (Froglet's Docs/froglet/embed.md).

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_char, c_void};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::describe::{Description, unknown};
use crate::error::{Answer, Failure, Status};
use crate::json;
use crate::view::{self, Command, Event, EventKind, Shared, State};

/// The most values, calls whose answer is not taken, and questions of the page's not answered.
const MAX_VALUES: usize = 4096;
const MAX_CALLS: usize = 4096;
const MAX_ASKS: usize = 4096;

/// A function of the application's (the header's lfe_function).
pub type AppFn = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, u32, *mut Reply);

/// How a call into the page went.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    /// Asked of the page of this load.
    Waiting(u64),
    /// The same, and nobody waits for its answer: only its failure is told.
    Unwanted(u64),
    Done(Result<String, String>),
}

/// A value, in JSON.
struct Kept {
    json: String,
    /// The application set it or the page changed it: it is not what the page starts with.
    touched: bool,
}

/// What a page that is loaded again is given back, and what is said of what it cannot take.
#[derive(Default)]
pub struct Again {
    /// Names and their JSON.
    pub values: Vec<(String, String)>,
    /// Custom properties and their CSS values.
    pub styles: Vec<(String, String)>,
    pub lost: Vec<String>,
}

#[derive(Default)]
pub struct Bound {
    /// Which load the page is of: what an earlier one still says is nothing to the application any more.
    pub epoch: u64,
    /// It is Froglet's: its description comes with its first build, when it has none yet.
    froglet: bool,
    pub description: Option<Arc<Description>>,
    /// The last value of each name.
    values: BTreeMap<String, Kept>,
    /// The styles the application gave, by the names it knows them by.
    styles: BTreeMap<String, String>,
    calls: HashMap<u32, Call>,
    /// The page's questions, by the number the application has: which load, and the page's own number.
    asks: HashMap<u32, (u64, String)>,
    next: u32,
    functions: HashMap<String, (AppFn, usize)>,
}

impl Bound {
    fn number(&mut self) -> u32 {
        // (Never 0, which is no number, and never negative in an event's value.)
        self.next = if self.next >= 0x7FFF_FFFE { 1 } else { self.next + 1 };
        self.next
    }

    /// Another page is asked for: nothing of the one before is kept but the application's functions.
    pub fn renew(&mut self, epoch: u64, froglet: bool, description: Option<Arc<Description>>) {
        // (Its calls wait until that page is gone, and are told so then. What was set before any page is for the first one.)
        if self.epoch != 0 {
            self.values.clear();
            self.styles.clear();
        }
        (self.epoch, self.froglet, self.description) = (epoch, froglet, description);
        self.asks.clear();
    }

    /// The page is loaded again, as `description` now says it is: the values and the styles to give it back, and what is
    /// said of those that cannot be kept. The others start as the new page says.
    pub fn again(&mut self, description: Option<Arc<Description>>) -> Again {
        self.asks.clear();
        let Again { mut styles, mut lost, .. } = Again::default();
        self.values.retain(|name, kept| {
            let fits = match description.as_deref() {
                Some(d) => d
                    .values
                    .get(name)
                    .map_or_else(|| Err(format!("the page has no value {name} any more")), |t| d.check(&kept.json, t, name)),
                None => Ok(()),
            };
            if let Err(why) = &fits
                && kept.touched
            {
                lost.push(format!("a value was not kept: {why}"));
            }
            kept.touched && fits.is_ok()
        });
        self.styles.retain(|name, value| {
            let property = match description.as_deref() {
                _ if name.starts_with("--") => Some(name),
                Some(d) => d.styles.get(name).and_then(Option::as_ref),
                None => None,
            };
            match property {
                Some(property) => styles.push((property.clone(), value.clone())),
                None => lost.push(format!("a style was not kept: the page has no {name} to change any more")),
            }
            property.is_some()
        });
        self.description = description;
        Again { values: self.values.iter().map(|(n, k)| (n.clone(), k.json.clone())).collect(), styles, lost }
    }

    fn description(&self) -> Option<&Description> {
        self.description.as_deref()
    }
}

fn fits(answer: Result<(), String>) -> Answer {
    answer.map_err(Failure::argument)
}

/// A name a value, a function or a style may have.
fn named(name: &str, what: &str) -> Answer {
    let good = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '-');
    if name.is_empty() || name.len() > 256 || !name.chars().all(good) {
        return Err(Failure::argument(format!("{what} is not a name: letters, digits, _ $ . and -")));
    }
    Ok(())
}

fn compact(text: &str, what: &str) -> Answer<String> {
    json::compact(text).ok_or_else(|| {
        let shown: String = text.chars().take(60).collect();
        Failure::argument(format!("{what} is not JSON: {shown}"))
    })
}

impl Shared {
    // ---- What the application asks. ----

    pub fn set(&self, name: &str, value: &str) -> Answer {
        named(name, "the value's name")?;
        let value = compact(value, name)?;
        {
            let mut s = self.state();
            if let Some(d) = s.bound.description() {
                let wanted = d.values.get(name).ok_or_else(|| Failure::argument(unknown("value", name, d.values.keys())))?;
                fits(d.check(&value, wanted, name))?;
            }
            if s.bound.values.get(name).is_some_and(|k| k.touched && k.json == value) {
                return Ok(());
            }
            if s.bound.values.len() >= MAX_VALUES && !s.bound.values.contains_key(name) {
                return Err(Failure::new(Status::TooMany, format!("a page has at most {MAX_VALUES} values")));
            }
            // (Both at once: the page may change it right after.)
            s.queue(Command::Set { name: name.to_owned(), value: value.clone() })?;
            s.bound.values.insert(name.to_owned(), Kept { json: value, touched: true });
        }
        self.nudge();
        Ok(())
    }

    pub fn get<R>(&self, name: &str, f: impl FnOnce(&str) -> Answer<R>) -> Answer<R> {
        let s = self.state();
        match s.bound.values.get(name) {
            Some(value) => f(&value.json),
            None => Err(match s.bound.description() {
                Some(d) if !d.values.contains_key(name) => Failure::argument(unknown("value", name, d.values.keys())),
                _ => Failure::nothing(),
            }),
        }
    }

    pub fn describe<R>(&self, f: impl FnOnce(&str) -> Answer<R>) -> Answer<R> {
        match &self.state().bound.description {
            Some(d) => f(&d.text),
            None => Err(Failure::nothing()),
        }
    }

    /// Calls the page's function `name`; the number its answer is taken by, 0 when it is not `wanted`.
    pub fn call(&self, name: &str, arguments: &str, wanted: bool) -> Answer<u32> {
        named(name, "the function's name")?;
        let arguments = compact(arguments, "the arguments")?;
        if !arguments.starts_with('[') {
            return Err(Failure::argument("the arguments are a JSON array"));
        }
        let number = {
            let mut s = self.state();
            if let Some(d) = s.bound.description() {
                fits(d.check_call(name, &arguments))?;
            }
            if s.bound.calls.len() >= MAX_CALLS {
                return Err(Failure::new(Status::TooMany, "too many calls whose answers are not taken (lfe_view_result)"));
            }
            let number = s.bound.number();
            let epoch = s.bound.epoch;
            s.bound.calls.insert(number, if wanted { Call::Waiting(epoch) } else { Call::Unwanted(epoch) });
            number
        };
        let sent = self.send(Command::Tell("lf:call", format!("[{number},{},{arguments}]", json::quote(name))));
        if sent.is_err() {
            self.state().bound.calls.remove(&number);
        }
        sent.map(|()| if wanted { number } else { 0 })
    }

    /// Takes the answer of the call `number`, waiting for it `time` at most; it stays when `f` does not take it.
    pub fn result<R>(&self, number: u32, time: Duration, mut f: impl FnMut(&str) -> Answer<R>) -> Answer<R> {
        let mut take = |s: &mut State| -> Option<Answer<R>> {
            match s.bound.calls.get(&number) {
                Some(Call::Waiting(_)) => match &s.dead {
                    Some(why) => Some(Err(Failure::new(Status::Panic, format!("the page has ended: {why}")))),
                    None => None,
                },
                Some(Call::Done(answer)) => {
                    let given = match answer {
                        Ok(value) => f(value),
                        Err(why) => Err(Failure::new(Status::CallFailed, why.clone())),
                    };
                    if !given.as_ref().is_err_and(|e| e.status == Status::BufferTooSmall) {
                        s.bound.calls.remove(&number);
                        s.forget(|e| e.kind == EventKind::Returned && e.value == number as i32);
                    }
                    Some(given)
                }
                Some(Call::Unwanted(_)) | None => {
                    Some(Err(Failure::argument(format!("no call waits under the number {number}"))))
                }
            }
        };
        if let Some(answer) = take(&mut self.state()) {
            return answer;
        }
        if time.is_zero() {
            return Err(Failure::new(Status::Timeout, "the page has not answered yet"));
        }
        self.answered(Instant::now() + time, "the page has not answered in the time given", take)
    }

    /// The application's answer to a question of the page's (LFE_EVENT_CALL).
    pub fn answer(&self, ask: u32, answer: Result<&str, &str>) -> Answer {
        let answer = match answer {
            Ok(value) => Ok(compact(value, "the answer")?),
            Err(why) => Err(why),
        };
        let (epoch, of_page) = {
            let mut s = self.state();
            s.bound.asks.remove(&ask).ok_or_else(|| Failure::argument(format!("the page does not wait for an answer {ask}")))?
        };
        if epoch != self.state().bound.epoch {
            return Ok(());
        }
        self.send(Command::Tell(
            "lf:answer",
            match answer {
                Ok(value) => format!("[{of_page},{value}]"),
                Err(why) => format!("[{of_page},null,{}]", json::quote(why)),
            },
        ))
    }

    /// Sets a style of the page: a MOSS token by its name, or a CSS custom property (`--name`); an empty value takes it back.
    pub fn style(&self, name: &str, value: &str) -> Answer {
        named(name, "the style's name")?;
        if value.len() > 4096 || value.contains([';', '{', '}', '\0']) {
            return Err(Failure::argument(format!("{name}: a style's value is one CSS value")));
        }
        let property = if name.starts_with("--") {
            name.to_owned()
        } else {
            let s = self.state();
            match s.bound.description() {
                Some(d) => match d.styles.get(name) {
                    Some(Some(property)) => property.clone(),
                    Some(None) => {
                        return Err(Failure::argument(format!(
                            "{name} was compiled away: it cannot be changed while the page runs"
                        )));
                    }
                    None => return Err(Failure::argument(unknown("style", name, d.styles.keys()))),
                },
                // (The page is being built for the first time: MOSS's own rule for the property's name.)
                None if s.bound.froglet => format!("--lf-{}", name.replace('.', "-")),
                None => return Err(Failure::argument(format!("{name}: a page of CSS has custom properties, --{name}"))),
            }
        };
        // (Known before it is sent: a page loaded again in between is given it twice, not never.)
        {
            let styles = &mut self.state().bound.styles;
            match value {
                "" => styles.remove(name),
                _ => styles.insert(name.to_owned(), value.to_owned()),
            };
        }
        self.send(Command::Tell("lf:style", format!("[{},{}]", json::quote(&property), json::quote(value))))
    }

    pub fn define(&self, name: &str, function: Option<(AppFn, usize)>) -> Answer {
        named(name, "the function's name")?;
        {
            let mut s = self.state();
            match function {
                Some(f) => s.bound.functions.insert(name.to_owned(), f),
                None => s.bound.functions.remove(name),
            };
        }
        // (The one it replaces may be running on the page's thread: its context is the application's again once this returns.)
        if !inside_a_call() {
            drop(self.calling.lock());
        }
        Ok(())
    }

    // ---- What the page says, on its thread, inside its turn. ----

    /// The page calls the application. `ask`: the page's own number for an answer that may come later, else None.
    /// The answer, when it is there already.
    pub fn called(&self, epoch: u64, name: &str, arguments: &str, ask: Option<&str>) -> Option<Result<String, String>> {
        // (Held from before it is found: one taken back is not called after.)
        let running = self.calling.lock();
        let function = self.state().bound.functions.get(name).copied();
        let later = |s: &mut State| {
            let number = s.bound.number();
            if s.bound.asks.len() < MAX_ASKS {
                s.bound.asks.insert(number, (epoch, ask.unwrap_or_default().to_owned()));
            }
            number
        };
        let Some((function, context)) = function else {
            // (An application without a function for it finds the call among its events.)
            let mut s = self.state();
            let number = if ask.is_some() { later(&mut s) } else { 0 };
            s.tell(Event { value: number as i32, ..Event::text(EventKind::Called, format!("{name}={arguments}")) });
            return None;
        };
        let mut reply =
            Reply { answer: None, later: None, may_wait: ask.is_some(), ask: &mut || later(&mut self.state()) as u32 };
        let (c_name, c_arguments) = (format!("{name}\0"), format!("{arguments}\0"));
        CALLING.with(|c| c.set(c.get() + 1));
        // SAFETY: the application's function and its context, which it keeps until it takes them back or ends the view; two
        // texts that end with a NUL, and the reply, good until it returns.
        unsafe {
            function(
                context as *mut c_void,
                c_name.as_ptr().cast(),
                c_arguments.as_ptr().cast(),
                arguments.len() as u32,
                (&raw mut reply).cast(),
            );
        }
        CALLING.with(|c| c.set(c.get() - 1));
        drop(running);
        match (reply.answer, reply.later) {
            (_, Some(_)) => None,
            (Some(answer), None) => Some(answer),
            (None, None) => Some(Ok("null".to_owned())),
        }
    }

    /// The page's bridge speaks (`lf:…`), on the page's thread, inside its turn.
    pub fn spoken(&self, epoch: u64, channel: &str, payload: &str) {
        if channel != "lf:app" {
            return self.heard_bound(epoch, channel, payload);
        }
        let parts = json::items(payload).unwrap_or_default();
        let (Some(name), Some(arguments)) = (parts.first().and_then(|n| json::string(n)), parts.get(1)) else { return };
        let ask = parts.get(2).copied();
        match (self.called(epoch, &name, arguments, ask), ask) {
            (Some(Ok(value)), Some(ask)) => drop(self.send(Command::Tell("lf:answer", format!("[{ask},{value}]")))),
            (Some(Err(why)), Some(ask)) => {
                drop(self.send(Command::Tell("lf:answer", format!("[{ask},null,{}]", json::quote(&why)))))
            }
            (Some(Err(why)), None) => {
                self.state().tell(Event { value: 2, ..Event::text(EventKind::Console, format!("{name}: {why}")) })
            }
            _ => {}
        }
    }

    /// A message of the page's bridge.
    fn heard_bound(&self, epoch: u64, channel: &str, payload: &str) {
        let mut s = self.state();
        if epoch != s.bound.epoch {
            return;
        }
        let parts = json::items(payload).unwrap_or_default();
        let text = |i: usize| parts.get(i).and_then(|t| json::string(t)).unwrap_or_default();
        let warn = |value: i32, text: String| Event { value, ..Event::text(EventKind::Console, text) };
        match channel {
            "lf:ready" => {
                let values = json::members(payload)
                    .and_then(|m| m.into_iter().find(|(n, _)| n == "values"))
                    .and_then(|(_, v)| json::members(v));
                for (name, value) in values.unwrap_or_default().into_iter().take(MAX_VALUES) {
                    // (What the application set since it asked for the page is on its way there.)
                    if let Some(value) = json::compact(value) {
                        s.bound.values.entry(name).or_insert(Kept { json: value, touched: false });
                    }
                }
            }
            "lf:value" => {
                let (name, Some(value)) = (text(0), parts.get(1).and_then(|v| json::compact(v))) else { return };
                if name.is_empty() || s.sets(&name) || s.bound.values.len() >= MAX_VALUES && !s.bound.values.contains_key(&name) {
                    return;
                }
                let before = s.bound.values.insert(name.clone(), Kept { json: value.clone(), touched: true });
                if before.is_none_or(|k| k.json != value) {
                    s.tell(Event::text(EventKind::Value, format!("{name}={value}")));
                }
            }
            "lf:return" | "lf:throw" => {
                let Some(number) = parts.first().and_then(|n| n.parse::<u32>().ok()) else { return };
                let answer = if channel == "lf:return" {
                    Ok(parts.get(1).and_then(|v| json::compact(v)).unwrap_or_else(|| "null".to_owned()))
                } else {
                    Err(thrown(&text(1), &text(2), &text(3), parts.get(4).copied().unwrap_or("0")))
                };
                s.answered(number, answer);
            }
            "lf:fault" => {
                if text(0) == "set" {
                    s.bound.values.remove(&text(1));
                }
                let said = format!("{} {}: {}", text(0), text(1), text(2));
                s.tell(warn(2, said));
            }
            _ => s.tell(warn(1, format!("a message of an unknown kind came from the page's bridge: {channel}"))),
        }
    }

    /// The page is gone, replaced by the one of the load `epoch`: the calls it had will have no answer. `again`: also those
    /// of the same load, whose page was loaded again.
    pub fn abandon(&self, epoch: u64, again: bool) {
        let why = if epoch == u64::MAX { "no page is there to answer" } else { "the page was replaced before it answered" };
        let mut s = self.state();
        let gone = |c: &Call| matches!(c, Call::Waiting(e) | Call::Unwanted(e) if *e < epoch || again);
        let waiting: Vec<u32> = s.bound.calls.iter().filter(|(_, c)| gone(c)).map(|(n, _)| *n).collect();
        for number in waiting {
            s.answered(number, Err(why.to_owned()));
        }
    }
}

fn thrown(code: &str, message: &str, file: &str, line: &str) -> String {
    let place = if file.is_empty() || line == "0" { String::new() } else { format!("{file}:{line}: ") };
    if code.is_empty() || message.starts_with(code) { format!("{place}{message}") } else { format!("{place}{code}: {message}") }
}

impl State {
    fn answered(&mut self, number: u32, answer: Result<String, String>) {
        match self.bound.calls.get_mut(&number) {
            Some(call @ Call::Waiting(_)) => {
                *call = Call::Done(answer);
                self.tell(Event::value(EventKind::Returned, number as i32));
            }
            Some(Call::Unwanted(_)) => {
                self.bound.calls.remove(&number);
                if let Err(why) = answer {
                    self.tell(Event { value: 2, ..Event::text(EventKind::Console, why) });
                }
            }
            _ => {}
        }
    }
}

// ---- The application's function, while it answers. ----

/// What a function of the application's answers with (the header's lfe_reply): good until it returns.
#[repr(C)]
pub struct Reply<'a> {
    answer: Option<Result<String, String>>,
    later: Option<u32>,
    may_wait: bool,
    ask: &'a mut dyn FnMut() -> u32,
}

impl Reply<'_> {
    pub fn give(&mut self, answer: Result<&str, &str>) -> Answer {
        if self.later.is_some() {
            return Err(Failure::argument("this call is answered later, by lfe_view_answer"));
        }
        if self.answer.is_some() {
            return Err(Failure::argument("this call is answered already"));
        }
        self.answer = Some(match answer {
            Ok(value) => Ok(compact(value, "the answer")?),
            Err(why) => Err(why.to_owned()),
        });
        Ok(())
    }

    /// The number to answer by later.
    pub fn later(&mut self) -> Answer<u32> {
        if !self.may_wait {
            return Err(Failure::new(
                Status::Unsupported,
                "the page waits for this answer: it is given before the function returns",
            ));
        }
        let number = *self.later.get_or_insert_with(&mut self.ask);
        Ok(number)
    }
}

thread_local! {
    /// How many functions of the application's run on this thread, called by pages.
    static CALLING: Cell<u32> = const { Cell::new(0) };
}

/// Whether a page's turn is under way on this thread, waiting for a function of the application's.
pub fn inside_a_call() -> bool {
    CALLING.with(Cell::get) > 0
}

/// The page `view` of the load `epoch` asks the application for `name(arguments)` and waits: `=` and the answer's JSON, or
/// `!` and why there is none.
pub fn ask_now(view: u64, epoch: u64, asked: &str) -> String {
    let parts = json::items(asked).unwrap_or_default();
    let (Some(name), Some(arguments)) = (parts.first().and_then(|n| json::string(n)), parts.get(1)) else {
        return "!the page's bridge asked for nothing".to_owned();
    };
    let Ok(shared) = view::find(view) else { return "!the view has ended".to_owned() };
    if !shared.state().bound.functions.contains_key(&name) {
        return format!("!the application has no function {name} (lfe_view_define)");
    }
    match shared.called(epoch, &name, arguments, None) {
        Some(Ok(value)) => format!("={value}"),
        Some(Err(why)) => format!("!{why}"),
        None => format!("!the application did not answer {name}"),
    }
}

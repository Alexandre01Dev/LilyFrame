//! A script of the application's in Froglet, without a page: game rules, tools, mods. Its library or its bytecode runs with
//! this library as the host of std.dom's table, which gives it timers, messages, the console and the application's
//! functions, and nothing of a page or of the machine.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::logic::{DomCall, DomResult, HostFn, Program, Running, SEND, Side};

const MAX_TIMERS: usize = 4096;
const MAX_LISTENERS: usize = 64;
const MAX_LINES: usize = 1024;
/// A program's repeated timer runs no faster (as a page's).
const SHORTEST: Duration = Duration::from_millis(4);

struct Timer {
    id: i64,
    due: Instant,
    every: Option<Duration>,
    listener: i64,
}

/// What the script's calls to its host change: borrowed for one of them at a time, never while the script runs.
struct Host {
    side: Rc<Side>,
    timers: RefCell<Vec<Timer>>,
    next: Cell<i64>,
    listeners: RefCell<Vec<i64>>,
    /// Functions nothing names any more, let go between two calls.
    gone: RefCell<Vec<i64>>,
    lines: RefCell<Vec<(i32, String)>>,
    answer: RefCell<String>,
}

pub struct Script {
    // (Ended before its host.)
    running: Running,
    host: Box<Host>,
}

/// The handles of what a script may name.
const DOCUMENT: i64 = 1;
const ROOT: i64 = 2;
const WINDOW: i64 = 3;

impl Host {
    fn answer(&self, call: &DomCall) -> DomResult {
        let refused = |why: &str| {
            *self.answer.borrow_mut() = why.to_owned();
            DomResult::text(1, &self.answer.borrow())
        };
        if let Some(answer) = self.side.attribute(call, &self.answer) {
            return answer;
        }
        // SAFETY: the script's call, during it.
        let (first, second) = unsafe { call.texts() };
        match call.op {
            1 => DomResult::value(DOCUMENT),
            7 => DomResult::value(WINDOW),
            15 => DomResult::value(ROOT),
            SEND => {
                self.side.send(first, second);
                DomResult::NOTHING
            }
            2 | 3 => {
                let mut timers = self.timers.borrow_mut();
                if timers.len() >= MAX_TIMERS {
                    return refused("too many timers at once");
                }
                self.next.set(self.next.get() + 1);
                let after = Duration::from_millis(call.number.clamp(0, i64::from(i32::MAX)) as u64);
                let every = (call.op == 3).then(|| after.max(SHORTEST));
                timers.push(Timer {
                    id: self.next.get(),
                    due: Instant::now() + every.unwrap_or(after),
                    every,
                    listener: call.other,
                });
                DomResult::value(self.next.get())
            }
            4 => {
                let mut timers = self.timers.borrow_mut();
                if let Some(at) = timers.iter().position(|t| t.id == call.other) {
                    self.gone.borrow_mut().push(timers.swap_remove(at).listener);
                }
                DomResult::NOTHING
            }
            6 => {
                let mut listeners = self.listeners.borrow_mut();
                if listeners.len() >= MAX_LISTENERS {
                    return refused("too many message listeners");
                }
                listeners.push(call.other);
                DomResult::NOTHING
            }
            150 | 151 => {
                self.line(if call.op == 151 { 2 } else { 0 }, first);
                DomResult::NOTHING
            }
            // (std.trace: nothing listens.)
            180..=183 => DomResult::NOTHING,
            _ => refused("a script has no page: this needs one"),
        }
    }

    fn line(&self, value: i32, text: String) {
        let mut lines = self.lines.borrow_mut();
        if lines.len() < MAX_LINES {
            lines.push((value, text));
        }
    }
}

unsafe extern "C" fn answer(context: *mut c_void, call: *const DomCall, result: *mut DomResult) {
    // SAFETY: the script's host, which outlives its runtime; the call, and where its answer is read.
    let (host, call) = unsafe { (&*context.cast::<Host>(), &*call) };
    let answer = catch_unwind(AssertUnwindSafe(|| host.answer(call)))
        .unwrap_or_else(|_| DomResult::text(1, "the application's side failed on this call"));
    // SAFETY: as above.
    unsafe { result.write(answer) };
}

impl Script {
    /// The script with its top level run and its bridge started.
    pub fn open(program: &Program, side: &Rc<Side>) -> Result<Script, String> {
        let running = Running::start(program)?;
        let host = Box::new(Host {
            side: side.clone(),
            timers: RefCell::default(),
            next: Cell::new(0),
            listeners: RefCell::default(),
            gone: RefCell::default(),
            lines: RefCell::default(),
            answer: RefCell::default(),
        });
        let script = Script { running, host };
        let context: *const Host = &raw const *script.host;
        // SAFETY: `answer` takes a Host; this one lives, unmoved, longer than the runtime (the fields' order).
        unsafe { script.running.attach(answer as HostFn, context.cast_mut().cast())? };
        script.running.begin()?;
        Ok(script)
    }

    /// A message to its bridge, or to its own listeners.
    pub fn tell(&self, channel: &str, payload: &str) {
        let listeners = self.host.listeners.borrow().clone();
        for listener in listeners {
            if let Err(why) = self.running.message(listener, channel, payload) {
                self.host.line(2, why);
            }
        }
        self.tidy();
    }

    /// The timers whose time has come.
    pub fn run_timers(&self, now: Instant) {
        let mut due: Vec<(Instant, i64)> =
            self.host.timers.borrow().iter().filter(|t| t.due <= now).map(|t| (t.due, t.id)).collect();
        due.sort_unstable();
        for (_, id) in due {
            let listener = {
                let mut timers = self.host.timers.borrow_mut();
                // (One that ran before it may have cleared it.)
                let Some(at) = timers.iter().position(|t| t.id == id) else { continue };
                match timers[at].every {
                    Some(every) => {
                        timers[at].due = now + every;
                        timers[at].listener
                    }
                    None => {
                        let once = timers.swap_remove(at).listener;
                        self.host.gone.borrow_mut().push(once);
                        once
                    }
                }
            };
            if let Err(why) = self.running.dispatch(listener) {
                self.host.line(2, why);
            }
        }
        self.tidy();
    }

    fn tidy(&self) {
        for listener in std::mem::take(&mut *self.host.gone.borrow_mut()) {
            self.running.forget(listener);
        }
    }

    pub fn next_timer(&self) -> Option<Instant> {
        self.host.timers.borrow().iter().map(|t| t.due).min()
    }

    pub fn take_lines(&self) -> Vec<(i32, String)> {
        std::mem::take(&mut *self.host.lines.borrow_mut())
    }
}

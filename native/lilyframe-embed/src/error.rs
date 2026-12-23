//! What a call answers: a status (the header's numbers), and a sentence for the thread's last failure.

use std::borrow::Cow;
use std::cell::RefCell;

/// The header's LFE_* statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Status {
    Ok = 0,
    InvalidArgument = 1,
    BufferTooSmall = 2,
    Nothing = 3,
    Timeout = 4,
    InvalidView = 5,
    Unsupported = 6,
    LoadFailed = 7,
    Panic = 8,
    TooMany = 9,
    AbiMismatch = 10,
    AlreadySet = 11,
    WrongThread = 12,
    Busy = 13,
    CallFailed = 14,
}

/// Every status and what it means, for `lfe_status_text`.
const TEXTS: [&std::ffi::CStr; 15] = [
    c"done",
    c"an argument is wrong",
    c"the buffer is too small",
    c"nothing to take",
    c"the time given has passed",
    c"no view has this number",
    c"not available on this machine or in this build",
    c"the page could not be loaded",
    c"a fault inside the library ended the page",
    c"too many at once",
    c"the library is of another ABI than the header",
    c"set already",
    c"called from another thread than the page's",
    c"the page is running already",
    c"the function that was called failed",
];

pub fn status_text(status: u32) -> &'static std::ffi::CStr {
    TEXTS.get(status as usize).copied().unwrap_or(c"an unknown status")
}

/// Why a call did not do what was asked.
#[derive(Debug, Clone)]
pub struct Failure {
    pub status: Status,
    pub why: Cow<'static, str>,
}

impl Failure {
    pub fn new(status: Status, why: impl Into<Cow<'static, str>>) -> Failure {
        Failure { status, why: why.into() }
    }

    pub fn argument(why: impl Into<Cow<'static, str>>) -> Failure {
        Failure::new(Status::InvalidArgument, why)
    }

    /// Not a mistake of the caller's: it is answered without touching the last failure's sentence.
    pub fn nothing() -> Failure {
        Failure::new(Status::Nothing, "")
    }
}

pub type Answer<T = ()> = Result<T, Failure>;

thread_local! {
    static LAST: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The answer as the interface gives it, its sentence kept for `lfe_last_error`.
pub fn said(answer: Answer) -> u32 {
    match answer {
        Ok(()) => Status::Ok as u32,
        Err(f) => {
            if !f.why.is_empty() {
                // (A thread that is ending keeps no sentence.)
                let _ = LAST.try_with(|l| *l.borrow_mut() = f.why.into_owned());
            }
            f.status as u32
        }
    }
}

pub fn last<R>(f: impl FnOnce(&str) -> R) -> R {
    let last = LAST.try_with(|l| l.borrow().clone()).unwrap_or_default();
    f(&last)
}

/// What a panic said.
pub fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    let text = payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    text.unwrap_or("a panic without a text").to_owned()
}

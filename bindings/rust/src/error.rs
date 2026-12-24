//! Why a call failed.

use std::fmt;

/// What kind of failure an [`Error`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Status {
    /// The native library was not found, or could not be loaded.
    NoLibrary,
    /// A size out of bounds, a number that is not one, a text with a NUL where there can be none.
    InvalidArgument,
    /// The native library asked for more room than it said it needs.
    BufferTooSmall,
    /// [`Page::run`](crate::Page::run): no page of the web is there, or one of another site.
    Nothing,
    /// [`View::wait_loaded`](crate::View::wait_loaded) or `wait_idle`: the time given has passed.
    Timeout,
    /// The view has been closed.
    InvalidView,
    /// This machine or this build of the library does not have it.
    Unsupported,
    /// The page could not be read or compiled.
    LoadFailed,
    /// A fault inside the library ended the page: the view is dead, the others go on.
    Panic,
    /// Too many views, pictures held, or too much input waiting.
    TooMany,
    /// The native library is of another version of the interface than this crate.
    AbiMismatch,
    /// [`init`](crate::init): called before, or too late.
    AlreadySet,
    /// The page belongs to another thread.
    WrongThread,
    /// Called from inside a wake, or from a function that a page is calling.
    Busy,
    /// The page's function that was called failed: the sentence says why, and where.
    CallFailed,
    /// A status this crate does not know.
    Other(u32),
}

impl From<u32> for Status {
    fn from(status: u32) -> Status {
        match status {
            1 => Status::InvalidArgument,
            2 => Status::BufferTooSmall,
            3 => Status::Nothing,
            4 => Status::Timeout,
            5 => Status::InvalidView,
            6 => Status::Unsupported,
            7 => Status::LoadFailed,
            8 => Status::Panic,
            9 => Status::TooMany,
            10 => Status::AbiMismatch,
            11 => Status::AlreadySet,
            12 => Status::WrongThread,
            13 => Status::Busy,
            14 => Status::CallFailed,
            other => Status::Other(other),
        }
    }
}

/// A call that failed: its status, and the library's sentence about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    status: Status,
    message: String,
}

impl Error {
    pub(crate) fn new(status: Status, message: impl Into<String>) -> Error {
        Error { status, message: message.into() }
    }

    /// What kind of failure it is.
    pub fn status(&self) -> Status {
        self.status
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} ({:?})", self.message, self.status)
    }
}

impl std::error::Error for Error {}

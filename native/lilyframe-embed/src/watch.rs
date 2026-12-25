//! The files of the pages under development: one thread for the whole library looks at them, and tells a view that some of
//! its own changed.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::describe::Stamp;

const EVERY: Duration = Duration::from_millis(200);

/// Which of a view's pages: the one there, or the one asked for last, which did not come.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Which {
    There,
    Wanted,
}

/// Those whose files changed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Edited {
    pub there: bool,
    pub wanted: bool,
}

struct Watch {
    files: Vec<(u64, Which, Vec<Stamp>)>,
    looking: bool,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch { files: Vec::new(), looking: false });

/// Watches `files` for that page of the view, in place of those watched for it before; none ends it.
pub fn set(view: u64, which: Which, files: Vec<Stamp>) {
    let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    watch.files.retain(|(v, w, _)| (*v, *w) != (view, which));
    if files.is_empty() {
        return;
    }
    watch.files.push((view, which, files));
    if !watch.looking {
        watch.looking = std::thread::Builder::new().name("lilyframe watch".into()).spawn(look).is_ok();
    }
}

/// Ends it for both.
pub fn end(view: u64) {
    set(view, Which::There, Vec::new());
    set(view, Which::Wanted, Vec::new());
}

fn look() {
    loop {
        std::thread::sleep(EVERY);
        let mut changed = Vec::new();
        {
            let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
            for (view, which, files) in &mut watch.files {
                let mut any = false;
                for file in files.iter_mut().filter(|f| f.changed()) {
                    any = true;
                    if let Some(now) = Stamp::now(file.path.clone()) {
                        *file = now;
                    }
                }
                if any {
                    changed.push((*view, *which));
                }
            }
            if watch.files.is_empty() {
                watch.looking = false;
                return;
            }
        }
        for (view, which) in changed {
            if let Ok(shared) = crate::view::find(view) {
                match (&mut shared.state().edited, which) {
                    (edited, Which::There) => edited.there = true,
                    (edited, Which::Wanted) => edited.wanted = true,
                }
                shared.news();
            }
        }
    }
}

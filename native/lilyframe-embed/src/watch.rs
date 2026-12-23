//! The files of the pages under development: one thread for the whole library looks at them, and tells a view that some of
//! its own changed.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::describe::Stamp;

const EVERY: Duration = Duration::from_millis(200);

struct Watch {
    files: Vec<(u64, Vec<Stamp>)>,
    looking: bool,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch { files: Vec::new(), looking: false });

/// Watches `files` for the view, in place of those watched for it before; none ends it.
pub fn set(view: u64, files: Vec<Stamp>) {
    let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    watch.files.retain(|(v, _)| *v != view);
    if files.is_empty() {
        return;
    }
    watch.files.push((view, files));
    if !watch.looking {
        watch.looking = std::thread::Builder::new().name("lilyframe watch".into()).spawn(look).is_ok();
    }
}

fn look() {
    loop {
        std::thread::sleep(EVERY);
        let mut changed = Vec::new();
        {
            let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
            for (view, files) in &mut watch.files {
                let mut any = false;
                for file in files.iter_mut().filter(|f| f.changed()) {
                    any = true;
                    if let Some(now) = Stamp::now(file.path.clone()) {
                        *file = now;
                    }
                }
                if any {
                    changed.push(*view);
                }
            }
            if watch.files.is_empty() {
                watch.looking = false;
                return;
            }
        }
        for view in changed {
            if let Ok(shared) = crate::view::find(view) {
                shared.state().edited = true;
                shared.news();
            }
        }
    }
}

//! The line the views wait in. The engine keeps one screen scale, one colour scheme, one window colour and one user's
//! gesture for the whole process, so one page runs at a time: first come, first served. A view waits for one turn of each
//! other at most, however busy their pages are.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long the place of an application's page is kept in the line between two of its updates.
const KEPT: Duration = Duration::from_millis(100);

struct Place {
    view: u64,
    /// Nobody waits here for it: it comes back before this, or its place goes.
    until: Option<Instant>,
}

struct Line {
    running: bool,
    /// The last view that ran.
    last: u64,
    waiting: VecDeque<Place>,
}

static LINE: Mutex<Line> = Mutex::new(Line { running: false, last: 0, waiting: VecDeque::new() });
static MOVED: Condvar = Condvar::new();

fn line() -> MutexGuard<'static, Line> {
    LINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The turn of one view: the others wait until it is dropped.
pub struct Turn {
    /// Another view ran since this one's last turn.
    pub others_ran: bool,
}

impl Drop for Turn {
    fn drop(&mut self) {
        line().running = false;
        MOVED.notify_all();
    }
}

/// Waits for the turn of `view`, for `patience` at most: past it, its place is kept for its next call.
pub fn take(view: u64, patience: Option<Duration>) -> Option<Turn> {
    let mut l = line();
    match l.waiting.iter_mut().find(|p| p.view == view) {
        Some(place) => place.until = None,
        None => l.waiting.push_back(Place { view, until: None }),
    }
    let leave = patience.map(|p| Instant::now() + p);
    loop {
        let now = Instant::now();
        l.waiting.retain(|p| p.until.is_none_or(|u| u > now));
        if !l.running && l.waiting.front().is_some_and(|p| p.view == view) {
            l.waiting.pop_front();
            l.running = true;
            let others_ran = std::mem::replace(&mut l.last, view) != view;
            return Some(Turn { others_ran });
        }
        if leave.is_some_and(|t| t <= now) {
            if let Some(place) = l.waiting.iter_mut().find(|p| p.view == view) {
                place.until = Some(now + KEPT);
            }
            return None;
        }
        let first = l.waiting.front().and_then(|p| p.until);
        l = match leave.into_iter().chain(first).min() {
            Some(t) => MOVED.wait_timeout(l, t.saturating_duration_since(now)).unwrap_or_else(PoisonError::into_inner).0,
            None => MOVED.wait(l).unwrap_or_else(PoisonError::into_inner),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_view_does_not_keep_the_others_waiting() {
        // (Numbers no view of another test has.)
        let (busy, driven) = (u64::MAX - 1, u64::MAX - 2);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ended = stop.clone();
        let thread = std::thread::spawn(move || {
            while !ended.load(std::sync::atomic::Ordering::Relaxed) {
                let turn = take(busy, None);
                std::thread::sleep(Duration::from_millis(20));
                drop(turn);
            }
        });
        std::thread::sleep(Duration::from_millis(5));
        for _ in 0..5 {
            let start = Instant::now();
            // As an engine's loop does: it never waits long, and it comes back.
            while take(driven, Some(Duration::from_millis(1))).is_none() {
                std::thread::sleep(Duration::from_millis(4));
            }
            assert!(start.elapsed() < Duration::from_millis(200), "{:?}", start.elapsed());
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        thread.join().expect("the busy one");
    }
}

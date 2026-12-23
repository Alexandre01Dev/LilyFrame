//! The memory a page that moves without rest gives back. The at-rest trim waits for two seconds without a frame of an
//! animation: a chat with a spinner, an animated face or a playing video never gave anything back, and Discord's page
//! held 500 MB after two hours. What no frame makes again is given back here instead, a part a turn of the loop, once
//! nobody has touched the page for a while.

use std::time::{Duration, Instant};

/// One part of what is given back: each short enough to fit between two frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The scripts' garbage, collected in small steps (`lfjs_collect_soon`).
    Scripts,
    /// The styles nothing shows any more.
    Styles,
    /// The room the last batches and layouts worked in.
    Layout,
    /// The pixels already on the GPU.
    Pictures,
    /// The textures and targets the last frame did not draw.
    Textures,
    /// The fetched files and the allocator's free pages, on a thread of their own.
    Process,
}

const PARTS: [Part; 6] = [Part::Scripts, Part::Styles, Part::Layout, Part::Pictures, Part::Textures, Part::Process];
/// Without an input for this long, nor a frame that worked.
const UNTOUCHED: Duration = Duration::from_secs(3);
/// A page whose frames never stop working is waited for this long past its time, not for ever.
const PATIENCE: Duration = Duration::from_secs(20);
/// Between two parts: the frames between them are drawn on time.
const APART: Duration = Duration::from_millis(120);
/// Between two passes.
const EVERY: Duration = Duration::from_secs(45);

/// How long after a frame what it built again since the trim is given back.
const REST_AGAIN: Duration = Duration::from_millis(1500);

/// When that is: once no frame came for that long, or none was drawn. (A page whose timer wakes it every 60 ms and
/// changes nothing drew once after its trim, and kept that frame's targets and its second surface, 35 MB, for good.)
pub fn rest_again_at(last_frame: Instant, last_drawn: Option<Instant>) -> Instant {
    last_drawn.unwrap_or(last_frame).min(last_frame) + REST_AGAIN
}

/// Without a frame for this long, a page at rest has its scripts' garbage given back: a script's animation frames, which
/// the at-rest trim does not see, come sooner.
const STILL: Duration = Duration::from_millis(50);

/// When the next step of what stops a page may come, due at `step`: not in the moments after a frame (`last_frame`), nor
/// while a film or a sound plays.
pub fn step_at(step: Instant, last_frame: Instant, playing: bool, now: Instant) -> Instant {
    let step = step.max(last_frame + STILL);
    if playing { step.max(now + Duration::from_secs(1)) } else { step }
}

pub struct MovingRest {
    /// The last input, and the last frame that worked.
    touched: Instant,
    worked: Instant,
    /// The next part of the pass, and when it may come.
    next: usize,
    at: Instant,
    /// This pass was waited for long enough: its other parts wait for the user only.
    late: bool,
}

impl MovingRest {
    pub fn new(now: Instant) -> Self {
        MovingRest { touched: now, worked: now, next: 0, at: now, late: false }
    }

    /// The user did something: the page is in use.
    pub fn touched(&mut self, now: Instant) {
        self.touched = now;
    }

    /// A frame took long: the page has something to do.
    pub fn worked(&mut self, now: Instant) {
        self.worked = now;
    }

    /// The page came to rest and gave everything back: the next pass is counted from there.
    pub fn rested(&mut self, now: Instant) {
        self.next = 0;
        self.at = now + EVERY;
    }

    /// The part to give back now, if one is due.
    pub fn due(&mut self, now: Instant) -> Option<Part> {
        let long_since = |t: Instant| now.saturating_duration_since(t) >= UNTOUCHED;
        if now < self.at || !long_since(self.touched) {
            return None;
        }
        self.late |= now >= self.at + PATIENCE;
        if !self.late && !long_since(self.worked) {
            return None;
        }
        let part = PARTS[self.next];
        self.next = (self.next + 1) % PARTS.len();
        self.late &= self.next != 0;
        self.at = now + if self.next == 0 { EVERY } else { APART };
        Some(part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_frame_drew_after_the_trim_is_given_back_whatever_timers_wake_the_page() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(rest_again_at(at(100), None), at(1600), "a frame that drew nothing: once no other comes");
        assert_eq!(rest_again_at(at(100), Some(at(100))), at(1600));
        // Woken every 60 ms from then on, nothing drawn: 1.5 s after the frame that was.
        let given_back = (100..5000).step_by(60).find(|&ms| at(ms) >= rest_again_at(at(ms), Some(at(100))));
        assert_eq!(given_back, Some(1600));
    }

    #[test]
    fn what_stops_a_page_waits_for_its_animation_frames_and_its_film() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        // An animation frame every 16 ms: looked at right after each and just before the next.
        for ms in (0..5000).step_by(16) {
            assert!(step_at(at(0), at(ms), false, at(ms)) > at(ms) && step_at(at(0), at(ms), false, at(ms + 15)) > at(ms + 15), "{ms}");
        }
        assert_eq!(step_at(at(0), at(100), false, at(200)), at(150), "a caret's blink, then nothing");
        assert_eq!(step_at(at(0), at(100), true, at(9000)), at(10_000), "a film: asked again a second later");
    }

    /// A page animated for two minutes, a frame every 8 ms: what it gave back, and when.
    fn run(mut each: impl FnMut(u64, &mut MovingRest, Instant)) -> Vec<(u64, Part)> {
        let start = Instant::now();
        let mut rest = MovingRest::new(start);
        let mut given = Vec::new();
        for ms in (0..120_000).step_by(8) {
            let now = start + Duration::from_millis(ms);
            each(ms, &mut rest, now);
            given.extend(rest.due(now).map(|p| (ms, p)));
        }
        given
    }

    #[test]
    fn every_part_comes_once_a_pass_and_never_two_in_a_frame() {
        let given = run(|_, _, _| {});
        assert_eq!(given.iter().map(|g| g.1).collect::<Vec<_>>(), [PARTS, PARTS, PARTS].concat());
        assert_eq!(given[0].0, 3000, "three seconds after the start");
        assert!(given.windows(2).all(|w| w[1].0 - w[0].0 >= 120), "{given:?}");
        assert!(given[6].0 - given[5].0 >= 45_000);
    }

    #[test]
    fn a_page_in_use_gives_nothing_back() {
        assert_eq!(run(|ms, rest, now| if ms % 2000 == 0 { rest.touched(now) }), []);
        // Touched in the middle of a pass: the rest of it waits, and is not started over.
        let given = run(|ms, rest, now| if ms == 3200 { rest.worked(now) });
        assert_eq!(given[1].1, Part::Styles);
        assert_eq!(given[2], (6200, Part::Layout));
    }

    #[test]
    fn a_page_that_works_without_end_gives_back_all_the_same() {
        let given = run(|ms, rest, now| if ms % 1000 == 0 { rest.worked(now) });
        assert_eq!(given[0], (20_000, Part::Scripts));
        assert!(given.len() >= PARTS.len(), "{given:?}");
    }

    #[test]
    fn a_page_that_rested_waits_for_the_next_pass() {
        let given = run(|ms, rest, now| if ms == 2000 { rest.rested(now) });
        assert_eq!(given[0], (47_000, Part::Scripts));
    }
}

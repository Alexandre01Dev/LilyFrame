//! One picture a beat of the screen, at most. What moves by itself (a CSS animation, a film), and what the pointer moves,
//! asked for the next picture as soon as one was sent: two or three went in a beat, of which the screen shows one, until the
//! window had no drawable left; the loop then waited three beats for one (25 ms), and what moved stood still. A page's
//! animation frames have had their beats all along (`Scripts::beat_after`): these are the same, or, for a page without
//! scripts, a grid of its own.

use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Beats {
    /// Where the grid of a page without animation frames starts: its first picture.
    origin: Option<Instant>,
    /// When the last picture sent was begun.
    begun: Option<Instant>,
}

impl Beats {
    /// A picture begun at `begun` was sent to the screen.
    pub fn sent(&mut self, begun: Instant) {
        self.origin.get_or_insert(begun);
        self.begun = Some(begun);
    }

    /// The first beat after `at`, `step` apart from the grid's start.
    fn after(&self, at: Instant, step: Duration) -> Instant {
        let from = self.origin.unwrap_or(at);
        let past = at.saturating_duration_since(from).as_secs_f64() / step.as_secs_f64();
        // (Two instants of the same beat a rounding apart are of the same beat.)
        from + step.mul_f64((past + 1e-6).floor() + 1.0)
    }

    /// How long until the beat after the last picture's: None when it is here, for the next picture to be begun. `page`: the
    /// first beat of the page's own after an instant, when it has some.
    pub fn wait(&self, now: Instant, step: Duration, page: impl FnOnce(Instant) -> Option<Instant>) -> Option<Duration> {
        let begun = self.begun?;
        let next = page(begun).unwrap_or_else(|| self.after(begun, step));
        // (Less than a third of a millisecond: not worth a wait. Never more than two beats, whatever the clocks say.)
        next.checked_duration_since(now).filter(|w| *w >= Duration::from_micros(300)).map(|w| w.min(step * 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_micros(8_000);

    #[test]
    fn a_beat_has_one_picture() {
        let t0 = Instant::now();
        let at = |us: u64| t0 + Duration::from_micros(us);
        let mut beats = Beats::default();
        let none = |_| None;
        assert_eq!(beats.wait(at(0), STEP, none), None, "the first picture waits for nothing");
        beats.sent(at(0));
        assert_eq!(beats.wait(at(1_000), STEP, none), Some(Duration::from_micros(7_000)));
        assert_eq!(beats.wait(at(7_900), STEP, none), None, "about due");
        assert_eq!(beats.wait(at(8_000), STEP, none), None);
        // Begun late in its beat: the next beat all the same, not a step later.
        beats.sent(at(14_500));
        assert_eq!(beats.wait(at(15_000), STEP, none), Some(Duration::from_micros(1_000)));
        // After a rest, at once: an input's picture waits for nothing.
        assert_eq!(beats.wait(at(900_100), STEP, none), None);
        // Longer than a beat to make: the next is late already.
        beats.sent(at(904_000));
        assert_eq!(beats.wait(at(916_500), STEP, none), None);
        // Begun on a beat: the next one, whatever the rounding.
        beats.sent(at(920_000));
        assert_eq!(beats.wait(at(920_500), STEP, none), Some(Duration::from_micros(7_500)));
    }

    #[test]
    fn a_page_with_beats_of_its_own_has_those() {
        let t0 = Instant::now();
        let mut beats = Beats::default();
        beats.sent(t0);
        let page = |after: Instant| Some(after + Duration::from_micros(3_000));
        assert_eq!(beats.wait(t0 + Duration::from_micros(1_000), STEP, page), Some(Duration::from_micros(2_000)));
        // (A clock gone wrong does not hold the window.)
        assert_eq!(beats.wait(t0, STEP, |at| Some(at + Duration::from_secs(9))), Some(STEP * 2));
    }
}

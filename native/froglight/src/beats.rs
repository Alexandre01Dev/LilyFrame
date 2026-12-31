//! One picture a beat of the screen, at most. What moves by itself (a CSS animation, a film), and what the pointer moves,
//! asked for the next picture as soon as one was sent: two went 4 ms apart, the window had no drawable left, and the loop
//! waited 11 to 30 ms for one: a page of twelve moving masks had a picture in 57 beats of 100 at most. A page's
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

    /// The window moved to a screen of another rate, or its own changed: the next picture has the new one's beat.
    #[test]
    fn the_beats_follow_the_screen() {
        let t0 = Instant::now();
        let at = |us: u64| t0 + Duration::from_micros(us);
        let mut beats = Beats::default();
        let none = |_| None;
        let slow = STEP * 2;
        beats.sent(at(0));
        beats.sent(at(24_000));
        assert_eq!(beats.wait(at(25_000), STEP, none), Some(Duration::from_micros(7_000)));
        assert_eq!(beats.wait(at(25_000), slow, none), Some(Duration::from_micros(7_000)), "the grid's 32 ms, of both");
        beats.sent(at(32_000));
        assert_eq!(beats.wait(at(33_000), slow, none), Some(Duration::from_micros(15_000)), "one picture in two of the old beats");
        beats.sent(at(48_000));
        assert_eq!(beats.wait(at(49_000), STEP, none), Some(Duration::from_micros(7_000)));
        for (rate, step) in [(60, Duration::from_nanos(16_666_667)), (24, Duration::from_nanos(41_666_667)), (120, Duration::from_nanos(8_333_333))] {
            let mut beats = Beats::default();
            let (mut now, mut sent) = (t0, 0);
            while now < t0 + Duration::from_secs(1) {
                match beats.wait(now, step, none) {
                    Some(wait) => now += wait,
                    None => {
                        beats.sent(now);
                        sent += 1;
                        now += Duration::from_millis(1);
                    }
                }
            }
            assert!((rate..=rate + 1).contains(&sent), "{sent} pictures in a second of a screen of {rate}");
        }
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

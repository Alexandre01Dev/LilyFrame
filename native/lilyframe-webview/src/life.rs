//! The lazy life cycle of one web view: the platform's view starts the first time the view is really shown; hidden (or
//! left idle, when asked) it is suspended, then unloaded, its last picture, address and scroll kept, and started again
//! when shown; the host carries out the commands with its backend. Pure logic over a clock the host gives (seconds, any
//! monotonic origin): no thread, no timer, no allocation but the remembered address.

/// Where the platform's view is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum State {
    /// Never started: nothing was shown yet.
    Cold = 0,
    /// Running and drawing.
    Live = 1,
    /// Asked to suspend, the backend's answer awaited.
    Suspending = 2,
    /// Frozen at low memory (its process kept, its scripts and timers stopped); the last picture shown.
    Suspended = 3,
    /// Gone (its process ended), the last picture, address and scroll kept to start it again.
    Unloaded = 4,
}

/// What the host must do now with its backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Command {
    None = 0,
    /// Start the platform's view and show the page.
    Create = 1,
    /// Suspend it (WebView2: `TrySuspendAsync` with `MemoryUsageTargetLevel` low) and report the answer with
    /// `Event::Suspended` or `Event::SuspendFailed`.
    Suspend = 2,
    /// Wake it up again.
    Resume = 3,
    /// End it, keeping the last picture; remember its address and scroll first.
    Unload = 4,
    /// Start it again at the remembered address and scroll (the session, cookies and storage, are the profile's).
    Restore = 5,
}

/// What happened, as the host tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Event {
    /// The user's pointer or keys reached the view.
    Input = 1,
    /// A new picture came (the page moves).
    Frame = 2,
    /// The suspension asked for succeeded.
    Suspended = 3,
    /// It failed (WebView2 refuses while the page plays sound, for one): tried again later.
    SuspendFailed = 4,
    /// The host showed another page, or called the page (a script, a message): it must run.
    Navigate = 5,
}

/// The delays, in seconds; a negative one never happens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// Hidden this long: suspended.
    pub suspend_after: f64,
    /// Hidden this long: unloaded.
    pub unload_after: f64,
    /// Shown without input nor a new picture this long: suspended (off by default: a page's clock would stop).
    pub idle_after: f64,
    /// Never suspended nor unloaded (a call, music).
    pub keep_alive: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { suspend_after: 5.0, unload_after: 60.0, idle_after: -1.0, keep_alive: false }
    }
}

/// What happened over the view's life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Stats {
    pub created: u32,
    pub suspended: u32,
    pub suspend_failures: u32,
    pub resumed: u32,
    pub unloaded: u32,
    pub restored: u32,
}

/// One web view's life cycle.
#[derive(Clone, Debug)]
pub struct Life {
    config: Config,
    state: State,
    /// When the view was last seen hidden, since it is hidden; None while shown.
    hidden_since: Option<f64>,
    last_activity: f64,
    /// Suspended while shown (for idleness): it wakes on input, not on being shown.
    idle_suspension: bool,
    woken: bool,
    retry_at: f64,
    address: String,
    scroll: (f64, f64),
    stats: Stats,
}

impl Life {
    pub fn new(config: Config) -> Self {
        Life {
            config,
            state: State::Cold,
            hidden_since: None,
            last_activity: 0.0,
            idle_suspension: false,
            woken: false,
            retry_at: f64::NEG_INFINITY,
            address: String::new(),
            scroll: (0.0, 0.0),
            stats: Stats::default(),
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn config(&self) -> Config {
        self.config
    }

    pub fn configure(&mut self, config: Config) {
        self.config = config;
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Where the page was (its address and scroll in CSS pixels), told by the host when they change and before unloading.
    pub fn remember(&mut self, address: &str, scroll_x: f64, scroll_y: f64) {
        address.clone_into(&mut self.address);
        self.scroll = (scroll_x, scroll_y);
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn scroll(&self) -> (f64, f64) {
        self.scroll
    }

    /// Whether the host must keep checking whether the view is shown (it runs, or sleeps, and may be put further away).
    pub fn watching(&self) -> bool {
        matches!(self.state, State::Live | State::Suspending | State::Suspended)
    }

    pub fn note(&mut self, now: f64, event: Event) {
        match event {
            Event::Input | Event::Navigate => {
                self.last_activity = now;
                if self.state == State::Suspended || self.state == State::Suspending {
                    self.woken = true;
                }
            }
            Event::Frame => self.last_activity = now,
            Event::Suspended => {
                if self.state == State::Suspending {
                    self.state = State::Suspended;
                    self.stats.suspended += 1;
                }
            }
            Event::SuspendFailed => {
                if self.state == State::Suspending {
                    self.state = State::Live;
                    self.idle_suspension = false;
                    self.woken = false;
                    self.stats.suspend_failures += 1;
                    self.retry_at = now + self.config.suspend_after.max(1.0);
                }
            }
        }
    }

    /// The view at `now`, shown or not: what the host must do (at most one command; call again after doing it).
    pub fn step(&mut self, now: f64, visible: bool) -> Command {
        if visible {
            self.hidden_since = None;
        } else {
            if self.hidden_since.is_none() {
                self.hidden_since = Some(now);
            }
            self.idle_suspension = false;
        }
        let hidden_for = self.hidden_since.map(|since| now - since);
        let due = |delay: f64, elapsed: Option<f64>| delay >= 0.0 && elapsed.is_some_and(|e| e >= delay);
        match self.state {
            State::Cold => {
                if !visible {
                    return Command::None;
                }
                self.state = State::Live;
                self.last_activity = now;
                self.stats.created += 1;
                Command::Create
            }
            State::Live => {
                if self.config.keep_alive {
                    return Command::None;
                }
                if due(self.config.unload_after, hidden_for) {
                    return self.unload();
                }
                let suspend = if visible {
                    due(self.config.idle_after, Some(now - self.last_activity))
                } else {
                    due(self.config.suspend_after, hidden_for)
                };
                if suspend && now >= self.retry_at {
                    self.state = State::Suspending;
                    self.idle_suspension = visible;
                    self.woken = false;
                    return Command::Suspend;
                }
                Command::None
            }
            // The backend's answer first.
            State::Suspending => Command::None,
            State::Suspended => {
                if !self.config.keep_alive && due(self.config.unload_after, hidden_for) {
                    return self.unload();
                }
                if self.config.keep_alive || self.woken || (visible && !self.idle_suspension) {
                    self.state = State::Live;
                    self.idle_suspension = false;
                    self.woken = false;
                    self.last_activity = now;
                    self.stats.resumed += 1;
                    return Command::Resume;
                }
                Command::None
            }
            State::Unloaded => {
                if !visible {
                    return Command::None;
                }
                self.state = State::Live;
                self.last_activity = now;
                self.stats.restored += 1;
                Command::Restore
            }
        }
    }

    fn unload(&mut self) -> Command {
        self.state = State::Unloaded;
        self.idle_suspension = false;
        self.woken = false;
        self.stats.unloaded += 1;
        Command::Unload
    }

    /// When `step` will next have something to do if nothing else changes (the view stays as shown or hidden as it is):
    /// the host wakes its loop then. None: only being shown, input or the backend's answer moves it.
    pub fn deadline(&self) -> Option<f64> {
        if self.config.keep_alive {
            return None;
        }
        let after = |since: f64, delay: f64| (delay >= 0.0).then_some(since + delay);
        let earliest = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        match (self.state, self.hidden_since) {
            (State::Live, Some(since)) => earliest(
                after(since, self.config.unload_after),
                after(since, self.config.suspend_after).map(|t| t.max(self.retry_at)),
            ),
            (State::Live, None) => after(self.last_activity, self.config.idle_after).map(|t| t.max(self.retry_at)),
            (State::Suspended, Some(since)) => after(since, self.config.unload_after),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quick() -> Config {
        Config { suspend_after: 5.0, unload_after: 60.0, idle_after: -1.0, keep_alive: false }
    }

    #[test]
    fn it_starts_only_when_first_shown() {
        let mut life = Life::new(quick());
        assert_eq!(life.step(0.0, false), Command::None);
        assert_eq!(life.step(100.0, false), Command::None);
        assert_eq!(life.state(), State::Cold);
        assert_eq!(life.deadline(), None);
        assert_eq!(life.step(101.0, true), Command::Create);
        assert_eq!(life.state(), State::Live);
        assert_eq!(life.step(102.0, true), Command::None);
    }

    #[test]
    fn hidden_it_is_suspended_then_unloaded_and_shown_it_comes_back() {
        let mut life = Life::new(quick());
        life.step(0.0, true);
        life.remember("https://example.com/a", 0.0, 420.0);
        assert_eq!(life.step(10.0, false), Command::None);
        assert_eq!(life.deadline(), Some(15.0));
        assert_eq!(life.step(14.9, false), Command::None);
        assert_eq!(life.step(15.0, false), Command::Suspend);
        assert_eq!(life.state(), State::Suspending);
        assert_eq!(life.step(16.0, false), Command::None);
        life.note(16.0, Event::Suspended);
        assert_eq!(life.state(), State::Suspended);
        assert_eq!(life.deadline(), Some(70.0));
        // Shown again before the unloading: woken up.
        assert_eq!(life.step(30.0, true), Command::Resume);
        assert_eq!(life.state(), State::Live);
        // Hidden again, for good.
        life.step(40.0, false);
        assert_eq!(life.step(45.0, false), Command::Suspend);
        life.note(45.0, Event::Suspended);
        assert_eq!(life.step(99.9, false), Command::None);
        assert_eq!(life.step(100.0, false), Command::Unload);
        assert_eq!(life.state(), State::Unloaded);
        assert_eq!(life.deadline(), None);
        assert_eq!(life.step(500.0, false), Command::None);
        assert_eq!(life.step(501.0, true), Command::Restore);
        assert_eq!(life.address(), "https://example.com/a");
        assert_eq!(life.scroll(), (0.0, 420.0));
        let stats = life.stats();
        assert_eq!((stats.created, stats.suspended, stats.resumed, stats.unloaded, stats.restored), (1, 2, 1, 1, 1));
    }

    #[test]
    fn a_refused_suspension_is_tried_again_later_and_the_unloading_still_comes() {
        let mut life = Life::new(quick());
        life.step(0.0, true);
        life.step(1.0, false);
        assert_eq!(life.step(6.0, false), Command::Suspend);
        life.note(6.5, Event::SuspendFailed);
        assert_eq!(life.state(), State::Live);
        assert_eq!(life.step(7.0, false), Command::None);
        assert_eq!(life.deadline(), Some(11.5));
        assert_eq!(life.step(11.5, false), Command::Suspend);
        life.note(11.5, Event::SuspendFailed);
        assert_eq!(life.step(61.0, false), Command::Unload);
        assert_eq!(life.stats().suspend_failures, 2);
    }

    #[test]
    fn unloading_sooner_than_suspending_skips_the_suspension() {
        let mut life = Life::new(Config { suspend_after: 30.0, unload_after: 10.0, ..quick() });
        life.step(0.0, true);
        life.step(1.0, false);
        assert_eq!(life.deadline(), Some(11.0));
        assert_eq!(life.step(11.0, false), Command::Unload);
    }

    #[test]
    fn left_idle_while_shown_it_sleeps_until_touched() {
        let mut life = Life::new(Config { idle_after: 20.0, ..quick() });
        life.step(0.0, true);
        life.note(5.0, Event::Frame);
        assert_eq!(life.deadline(), Some(25.0));
        assert_eq!(life.step(24.0, true), Command::None);
        assert_eq!(life.step(25.0, true), Command::Suspend);
        life.note(25.1, Event::Suspended);
        // Still shown: it stays asleep (its last picture on screen) until the user touches it.
        assert_eq!(life.step(40.0, true), Command::None);
        life.note(41.0, Event::Input);
        assert_eq!(life.step(41.0, true), Command::Resume);
        assert_eq!(life.step(42.0, true), Command::None);
    }

    #[test]
    fn an_idle_sleeper_put_away_and_shown_again_wakes_up() {
        let mut life = Life::new(Config { idle_after: 20.0, ..quick() });
        life.step(0.0, true);
        assert_eq!(life.step(20.0, true), Command::Suspend);
        life.note(20.0, Event::Suspended);
        assert_eq!(life.step(21.0, false), Command::None);
        assert_eq!(life.step(22.0, true), Command::Resume);
    }

    #[test]
    fn input_while_the_suspension_is_pending_wakes_it_right_after() {
        let mut life = Life::new(Config { idle_after: 20.0, ..quick() });
        life.step(0.0, true);
        assert_eq!(life.step(20.0, true), Command::Suspend);
        life.note(20.1, Event::Input);
        life.note(20.2, Event::Suspended);
        assert_eq!(life.step(20.3, true), Command::Resume);
    }

    #[test]
    fn kept_alive_it_never_sleeps() {
        let mut life = Life::new(Config { keep_alive: true, ..quick() });
        life.step(0.0, true);
        life.step(1.0, false);
        assert_eq!(life.step(1000.0, false), Command::None);
        assert_eq!(life.deadline(), None);
        // Asked to keep alive while asleep: woken up.
        let mut sleeper = Life::new(quick());
        sleeper.step(0.0, true);
        sleeper.step(1.0, false);
        sleeper.step(6.0, false);
        sleeper.note(6.0, Event::Suspended);
        sleeper.configure(Config { keep_alive: true, ..quick() });
        assert_eq!(sleeper.step(7.0, false), Command::Resume);
    }

    #[test]
    fn negative_delays_never_happen() {
        let mut life = Life::new(Config { suspend_after: -1.0, unload_after: -1.0, idle_after: -1.0, keep_alive: false });
        life.step(0.0, true);
        life.step(1.0, false);
        assert_eq!(life.step(1e9, false), Command::None);
        assert_eq!(life.deadline(), None);
    }
}

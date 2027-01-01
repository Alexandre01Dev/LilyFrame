//! A host's memory budget, governed by frog-memory: one node for the app (the budget), one for each window, and in
//! each window one account a kind of memory the host can give back and build again on demand ([`Kind`]), plus one
//! for the rest of the process (what no releaser gives back: the core's retained documents, the engine's driver), so
//! that a window's sum is the process's private bytes, the measure of FrogLight's memory targets.
//!
//! The host pushes the accounts' usage from its loop ([`Budget::update`], on the UI thread: the stores it measures
//! are the loop's) and runs the governor there ([`Budget::govern`]): past the soft limit (80 % of the budget),
//! frog-memory asks the releasers in its order (hidden before visible, cheap before expensive, the largest first), so
//! the caches go before the script heap. Releasers and the governor's passes run on the UI thread only, inside
//! [`Budget::govern`], where the host lends its stores ([`Holder`]); a pass asked from another thread (the OS's
//! pressure watch) only wakes the loop.
//!
//! Going past the budget is never an error: no window node has a stop callback, the app never stops for memory. Each
//! crossing, release and pressure is printed and given to the black box (`frog_trace_*`) when the engine has one.
//!
//! The budget: `--memory-budget <MB>`, then `FROG_MEMORY_BUDGET_MB`, then the saved setting, then the device's default
//! ([`default_budget_mb`]); 0 turns it off (the accounts still count, nothing is given back but on the system's
//! pressure).

pub use frog_memory::Pressure;
use frog_memory::{Account, Cost, Governor, Job, Node, Visibility};
/// A bench's hard ceiling on the process (a Job Object on Windows): for benches only, never a user's run.
pub use frog_memory::bench_hard_limit;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// What a window's host can give back and build again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Glyph atlases and maps of the faces the last frame did not draw (rasterized again when drawn).
    Glyphs,
    /// Decoded images kept for pages that may show them again (the web image cache).
    Images,
    /// Shadow and clip textures (made again when drawn).
    Shadows,
    /// Rebuildable style tables (the kept compilation's trimmed tables).
    Styles,
    /// GPU layer targets unused by the last frame, and the engine's upload rings and working set.
    Gpu,
    /// The script heap (a full collection: `low_memory_notification`), last: the page's scripts pause for it.
    Js,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Glyphs, Kind::Images, Kind::Shadows, Kind::Styles, Kind::Gpu, Kind::Js];

    /// What it holds lives on the GPU (the images' count has their files too).
    pub fn on_the_gpu(self) -> bool {
        matches!(self, Kind::Glyphs | Kind::Images | Kind::Shadows | Kind::Gpu)
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Glyphs => "glyphs",
            Kind::Images => "images",
            Kind::Shadows => "shadows",
            Kind::Styles => "styles",
            Kind::Gpu => "gpu",
            Kind::Js => "js",
        }
    }

    /// What frog-memory orders releases by: all hidden (nothing the user sees changes, it is made again when drawn);
    /// the script heap expensive (a full collection pauses the page), so it comes after every cache.
    fn cost(self) -> Cost {
        if self == Kind::Js { Cost::Expensive } else { Cost::Cheap }
    }
}

/// The stores a host lends to the budget while it governs: how much each kind holds, and giving some back.
pub trait Holder {
    /// Bytes the kind holds now (an estimate where the store keeps no count).
    fn usage(&self, kind: Kind) -> u64;
    /// Gives back at most about `max` bytes of the kind; returns what was given back (0 when nothing could be).
    /// `pressed`: past the budget itself, or under the system's pressure, not only past the soft limit. A store on the
    /// GPU gives back only then: Direct3D 11's driver kept the memory of the textures given back and took more to make
    /// them again (scalpel's write-combined memory 42 -> 64-77 MB, its private bytes up as much).
    fn release(&mut self, kind: Kind, max: u64, pressed: bool) -> u64;
    /// The pass is over. `level`: the system's pressure when it answered one (the governor tells it only then), None for
    /// the budget's own limits. What a store gives back once that is known; returns how much each did.
    fn finish(&mut self, _level: Option<Pressure>) -> Vec<(Kind, u64)> {
        Vec::new()
    }
    /// The process's private bytes (the remainder account is this less the kinds' sum).
    fn private_bytes(&self) -> u64 {
        frog_memory::process_memory().map_or(0, |m| m.private_bytes)
    }
}

thread_local! {
    /// The holder lent for the duration of [`Budget::govern`] on this thread (a releaser outside it gives nothing).
    static HOLDER: std::cell::Cell<Option<*mut (dyn Holder + 'static)>> = const { std::cell::Cell::new(None) };
    /// This thread is the UI thread of a budget (its jobs run here, at once).
    static UI: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The pass running is past the budget or under the system's pressure (`Holder::release`'s `pressed`).
    static PRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The holder lent, for a releaser.
fn with_holder<R>(f: impl FnOnce(&mut dyn Holder) -> R) -> Option<R> {
    let p = HOLDER.with(|h| h.get())?;
    // SAFETY: set by `Budget::govern` from a `&mut dyn Holder` that outlives the call and cleared before it returns;
    // only this thread reads it, and releasers are never called reentrantly (frog-memory), so no two borrows overlap.
    Some(f(unsafe { &mut *p }))
}

/// The UI thread's frog-memory thread label.
pub const UI_THREAD: u32 = 1;

/// What the budget saw, for a host's report (`lfh_memory_stats`, FrogLight's `--memory` lines).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub budget: u64,
    pub usage: u64,
    pub peak: u64,
    pub soft_limit: u64,
    pub soft_overs: u64,
    pub hard_overs: u64,
    pub released: u64,
    pub pressure_events: u64,
    /// Each kind's usage and what it gave back, in [`Kind::ALL`]'s order.
    pub kinds: Vec<(Kind, u64, u64)>,
}

/// A window's accounts.
struct Window {
    node: Node,
    accounts: Vec<(Kind, Account)>,
    rest: Account,
}

/// Counters the governor's events feed.
#[derive(Default)]
struct Seen {
    pressure: u64,
    /// The highest level of the pass under way (`Pressure`'s number).
    level: i32,
    /// The last release events in the order they came (kind, bytes given back), at most `RELEASES_KEPT`: the order
    /// tests read it (all of them would grow without end: every pass past the soft limit has some).
    releases: std::collections::VecDeque<(String, i64)>,
}

/// How many release events [`Budget::releases`] keeps.
pub const RELEASES_KEPT: usize = 64;

/// One process's budget.
pub struct Budget {
    gov: Governor,
    budget: u64,
    window: Window,
    /// A pass asked (a threshold crossed, the system's pressure): the loop governs at its next turn.
    asked: Arc<AtomicBool>,
    /// Jobs posted from another thread for the UI thread.
    jobs: Arc<Mutex<Vec<Job>>>,
    seen: Arc<Mutex<Seen>>,
    /// No pass before this (`PASS_EVERY` after one that gave back, doubling up to `PASS_BACKOFF_MAX` after one that
    /// gave nothing): over the soft limit with nothing to give, frog-memory asks a pass again at once, and the loop ran
    /// them back to back (120 000 empty releases in 30 s of scalpel at rest, a core busy). A new crossing asks at once.
    not_before: std::cell::Cell<std::time::Instant>,
    backoff: std::cell::Cell<std::time::Duration>,
    /// The highest usage pushed (frog-memory's peak is taken at its passes only), the last pushed, and that at the
    /// last pass.
    peak: std::cell::Cell<u64>,
    usage: std::cell::Cell<u64>,
    usage_at_pass: std::cell::Cell<u64>,
    /// The system's pressure events counted at the last pass.
    pressure_at_pass: std::cell::Cell<u64>,
    /// What each kind gave back after the passes (`Holder::finish`), which the governor does not count.
    finished: std::cell::Cell<[u64; Kind::ALL.len()]>,
}

/// The least time between two passes, and the most a pass that gave nothing back is followed by.
pub const PASS_EVERY: std::time::Duration = std::time::Duration::from_millis(250);
pub const PASS_BACKOFF_MAX: std::time::Duration = std::time::Duration::from_secs(5);

impl Budget {
    /// A budget of `budget_bytes` (0: off) for one window. `wake` is called from any thread when the loop should come
    /// round soon (it must only post: FrogLight's `js::wake`). Call it on the UI thread.
    pub fn new(budget_bytes: u64, wake: impl Fn() + Send + Sync + 'static) -> Result<Budget, frog_memory::Error> {
        UI.with(|u| u.set(true));
        let gov = Governor::new(budget_bytes)?;
        let asked = Arc::new(AtomicBool::new(false));
        let jobs: Arc<Mutex<Vec<Job>>> = Arc::new(Mutex::new(Vec::new()));
        let wake = Arc::new(wake);
        {
            let (jobs, wake) = (jobs.clone(), wake.clone());
            gov.set_dispatcher(move |_thread, job| {
                // On the UI thread (inside a pass), at once; else posted for the loop's next turn.
                if UI.with(|u| u.get()) {
                    let _ = job.run();
                } else {
                    jobs.lock().unwrap_or_else(|e| e.into_inner()).push(job);
                    wake();
                }
            })?;
        }
        {
            let (asked, wake) = (asked.clone(), wake.clone());
            gov.set_wake(move || {
                asked.store(true, Ordering::Release);
                wake();
            })?;
        }
        let seen: Arc<Mutex<Seen>> = Arc::default();
        {
            let seen = seen.clone();
            gov.set_events(move |e| event(&seen, e))?;
        }
        let root = gov.root();
        let node = root.create_child("window", frog_memory::Limits::share(100), UI_THREAD)?;
        let mut accounts = Vec::new();
        for kind in Kind::ALL {
            let acc = node.create_account(kind.name(), UI_THREAD)?;
            gov.set_releaser(acc, kind.cost(), Visibility::Hidden, move |acc, max| {
                with_holder(|h| {
                    let got = h.release(kind, max, PRESSED.with(|p| p.get()));
                    let _ = acc.set(h.usage(kind));
                    got
                })
                .unwrap_or(0)
            })?;
            accounts.push((kind, acc));
        }
        let rest = node.create_account("rest", UI_THREAD)?;
        Ok(Budget {
            gov,
            budget: budget_bytes,
            window: Window { node, accounts, rest },
            asked,
            jobs,
            seen,
            not_before: std::cell::Cell::new(std::time::Instant::now()),
            backoff: std::cell::Cell::new(PASS_EVERY),
            peak: std::cell::Cell::new(0),
            usage: std::cell::Cell::new(0),
            usage_at_pass: std::cell::Cell::new(0),
            pressure_at_pass: std::cell::Cell::new(0),
            finished: Default::default(),
        })
    }

    /// Watches the system's memory pressure (Windows: CreateMemoryResourceNotification; Linux: PSI and cgroup).
    pub fn watch_os(&self) -> Result<(), frog_memory::Error> {
        self.gov.watch_os(0)
    }

    /// The mobile OS's warnings (`onTrimMemory`, `didReceiveMemoryWarning`) and tests.
    pub fn os_pressure(&self, level: Pressure) -> Result<(), frog_memory::Error> {
        self.gov.os_pressure(level)
    }

    pub fn budget(&self) -> u64 {
        self.budget
    }

    /// A new size, governed at the loop's next turn: the pass is asked at once, whatever the last ones waited (the
    /// limits are the governor's from that pass on).
    pub fn set_budget(&mut self, budget_bytes: u64) -> Result<(), frog_memory::Error> {
        self.gov.set_budget(budget_bytes)?;
        self.budget = budget_bytes;
        self.asked.store(true, Ordering::Release);
        self.not_before.set(std::time::Instant::now());
        self.backoff.set(PASS_EVERY);
        Ok(())
    }

    /// Pushes each account's usage (on the UI thread): the kinds as the holder measures them, the rest of the
    /// process as its private bytes less their sum. True when a threshold was crossed (a pass is then asked).
    pub fn update(&self, holder: &dyn Holder) -> bool {
        let mut sum = 0u64;
        let mut crossed = false;
        for &(kind, acc) in &self.window.accounts {
            let used = holder.usage(kind);
            sum = sum.saturating_add(used);
            crossed |= acc.set(used).unwrap_or(false);
        }
        let private = holder.private_bytes();
        crossed |= self.window.rest.set(private.saturating_sub(sum)).unwrap_or(false);
        let usage = private.max(sum);
        self.peak.set(self.peak.get().max(usage));
        if crossed {
            self.asked.store(true, Ordering::Release);
            // (Grown by more than a twentieth of the budget since the last pass: a pass at once, whatever it gave.)
            if usage > self.usage_at_pass.get().saturating_add(self.budget / 20) {
                self.not_before.set(std::time::Instant::now());
                self.backoff.set(PASS_EVERY);
            }
        }
        self.usage.set(usage);
        crossed
    }

    /// Whether the loop should govern now: jobs posted for this thread, or a pass asked and its time come.
    pub fn due(&self) -> bool {
        !self.jobs.lock().map_or(true, |j| j.is_empty())
            || (self.asked.load(Ordering::Acquire) && std::time::Instant::now() >= self.not_before.get())
    }

    /// When an asked pass may run, if it waits (for the loop's sleep).
    pub fn next_pass(&self) -> Option<std::time::Instant> {
        let at = self.not_before.get();
        (self.asked.load(Ordering::Acquire) && at > std::time::Instant::now()).then_some(at)
    }

    /// Runs the jobs posted for this thread and a pass of the governor, with the host's stores lent to the
    /// releasers. Call it on the UI thread, from the loop.
    pub fn govern(&self, holder: &mut dyn Holder) {
        // Called again from inside a pass (a releaser that governs): nothing, the holder lent once.
        if HOLDER.with(|h| h.get().is_some()) {
            return;
        }
        let now = std::time::Instant::now();
        let pass = self.asked.load(Ordering::Acquire) && now >= self.not_before.get();
        if pass {
            self.asked.store(false, Ordering::Release);
        }
        // SAFETY (lifetime): the pointer lives in HOLDER only until this function returns (`Lent` clears it, a panic
        // included); see `with_holder`.
        let p: *mut (dyn Holder + '_) = holder;
        let p: *mut (dyn Holder + 'static) = unsafe { std::mem::transmute(p) };
        struct Lent;
        impl Drop for Lent {
            fn drop(&mut self) {
                HOLDER.with(|h| h.set(None));
            }
        }
        HOLDER.with(|h| h.set(Some(p)));
        let _lent = Lent;
        let jobs = std::mem::take(&mut *self.jobs.lock().unwrap_or_else(|e| e.into_inner()));
        for job in jobs {
            let _ = job.run();
        }
        if !pass {
            return;
        }
        let before = self.window.node.stats().map_or(0, |s| s.released);
        // Past the budget, or the system's pressure since the last pass: the GPU's stores give back too.
        let pressure = self.seen.lock().map_or(0, |s| s.pressure);
        let pressed = (self.budget > 0 && self.usage.get() > self.budget) || pressure > self.pressure_at_pass.get();
        self.pressure_at_pass.set(pressure);
        PRESSED.with(|p| p.set(pressed));
        let _ = self.gov.govern();
        PRESSED.with(|p| p.set(false));
        let level = match self.seen.lock().map_or(0, |mut s| std::mem::take(&mut s.level)) {
            0 => None,
            1 => Some(Pressure::Low),
            2 => Some(Pressure::Moderate),
            _ => Some(Pressure::Critical),
        };
        let mut gave = self.window.node.stats().map_or(0, |s| s.released).saturating_sub(before);
        for (kind, bytes) in with_holder(|h| h.finish(level)).unwrap_or_default() {
            gave += bytes;
            self.finished.set(std::array::from_fn(|i| self.finished.get()[i] + if Kind::ALL[i] == kind { bytes } else { 0 }));
            if bytes > 0 && std::env::var_os("FROG_TRACE_MEMORY").is_some() {
                eprintln!("memory: {} gave back {:.2} MB after the pass", kind.name(), bytes as f64 / 1048576.0);
            }
        }
        let wait = if gave > 0 { PASS_EVERY } else { (self.backoff.get() * 2).min(PASS_BACKOFF_MAX) };
        self.backoff.set(wait);
        self.usage_at_pass.set(self.usage.get());
        self.not_before.set(std::time::Instant::now() + wait);
    }

    /// What the budget saw.
    pub fn stats(&self) -> Stats {
        let node = self.window.node.stats().ok();
        let root = self.gov.root().stats().ok();
        let kinds = self
            .window
            .accounts
            .iter()
            .zip(self.finished.get())
            .map(|(&(kind, acc), finished)| {
                let s = acc.stats().ok();
                (kind, s.as_ref().map_or(0, |s| s.usage), s.as_ref().map_or(0, |s| s.released) + finished)
            })
            .collect();
        Stats {
            budget: self.budget,
            usage: node.as_ref().map_or(0, |n| n.usage),
            peak: node.as_ref().map_or(0, |n| n.peak).max(self.peak.get()),
            soft_limit: root.as_ref().map_or(0, |n| n.soft_limit),
            soft_overs: root.as_ref().map_or(0, |n| n.soft_overs),
            hard_overs: root.as_ref().map_or(0, |n| n.hard_overs),
            released: node.as_ref().map_or(0, |n| n.released) + self.finished.get().iter().sum::<u64>(),
            pressure_events: self.seen.lock().map_or(0, |s| s.pressure),
            kinds,
        }
    }

    /// The last releases (at most `RELEASES_KEPT`) in the order they came: (account, bytes given back).
    pub fn releases(&self) -> Vec<(String, i64)> {
        self.seen.lock().map_or_else(|_| Vec::new(), |s| s.releases.iter().cloned().collect())
    }
}

/// The governor's events: printed, counted, and given to the black box.
fn event(seen: &Mutex<Seen>, e: &frog_memory::Event) {
    const SOFT_OVER: u32 = 1;
    const HARD_OVER: u32 = 3;
    const RELEASE: u32 = 4;
    const STOP: u32 = 5;
    const PRESSURE: u32 = 6;
    const UNDERFLOW: u32 = 7;
    const JOB_LOST: u32 = 8;
    const NO_DISPATCHER: u32 = 9;
    let mb = |b: i64| b as f64 / (1024.0 * 1024.0);
    let text = match e.kind {
        SOFT_OVER => Some(format!("memory: {} past its soft limit, {:.1} MB of {:.1}", e.name, mb(e.bytes), mb(e.limit))),
        HARD_OVER => Some(format!("memory: {} past its budget, {:.1} MB of {:.1} (going on: never a stop)", e.name, mb(e.bytes), mb(e.limit))),
        RELEASE => {
            if let Ok(mut s) = seen.lock() {
                if s.releases.len() >= RELEASES_KEPT {
                    s.releases.pop_front();
                }
                s.releases.push_back((e.name.clone(), e.bytes));
            }
            // (One that gave nothing is counted, not said.)
            (e.bytes > 0).then(|| format!("memory: {} gave back {:.2} MB of {:.2} asked", e.name, mb(e.bytes), mb(e.limit)))
        }
        STOP => Some(format!("memory: {} would be stopped, {:.1} MB of {:.1}", e.name, mb(e.bytes), mb(e.limit))),
        PRESSURE => {
            if let Ok(mut s) = seen.lock() {
                s.pressure += 1;
                s.level = s.level.max(e.level);
            }
            Some(format!("memory: the system's memory pressure, level {}", e.level))
        }
        UNDERFLOW | JOB_LOST | NO_DISPATCHER => Some(format!("memory: event {} on {}", e.kind, e.name)),
        _ => None,
    };
    if let Some(text) = text {
        if std::env::var_os("FROG_TRACE_MEMORY").is_some() || matches!(e.kind, HARD_OVER | PRESSURE | STOP) {
            eprintln!("{text}");
        }
        let cat = crate::blackbox::memory();
        crate::blackbox::instant(cat, c"memory", Some(&text));
        if e.kind != RELEASE {
            crate::blackbox::counter(cat, c"memory MB", mb(e.bytes));
        }
    }
}

/// The device's default budget in MB when nothing chose one: an eighth of the machine's memory on a desktop, between
/// 256 MB and 1 GB; a sixteenth on a phone, between 96 and 256 MB. 0 when the machine's memory is unknown.
pub fn default_budget_mb(total_mb: u64) -> u64 {
    if total_mb == 0 {
        return 0;
    }
    if cfg!(any(target_os = "android", target_os = "ios")) {
        (total_mb / 16).clamp(96, 256)
    } else {
        (total_mb / 8).clamp(256, 1024)
    }
}

/// The budget of the pages an application embeds, in MB: this device's default, a Mac's and an iPhone's too (`machine_memory_mb` does not
/// know theirs); the least there is where the machine's memory is unknown.
pub fn device_budget_mb() -> u64 {
    #[cfg(target_vendor = "apple")]
    let total = {
        unsafe extern "C" {
            fn sysctlbyname(name: *const std::ffi::c_char, old: *mut std::ffi::c_void, old_len: *mut usize, new: *const std::ffi::c_void, new_len: usize) -> i32;
        }
        let (mut bytes, mut len) = (0u64, size_of::<u64>());
        // SAFETY: the system's call, which writes at most `len` bytes at `bytes`.
        let said = unsafe { sysctlbyname(c"hw.memsize".as_ptr(), (&raw mut bytes).cast(), &mut len, std::ptr::null(), 0) };
        if said == 0 { bytes >> 20 } else { 0 }
    };
    #[cfg(not(target_vendor = "apple"))]
    let total = machine_memory_mb();
    default_budget_mb(total.max(1))
}

/// The machine's physical memory in MB (0 when unknown): Windows' GlobalMemoryStatusEx, Linux's and Android's
/// /proc/meminfo.
pub fn machine_memory_mb() -> u64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct MemoryStatusEx {
            length: u32,
            memory_load: u32,
            total_phys: u64,
            avail_phys: u64,
            total_page_file: u64,
            avail_page_file: u64,
            total_virtual: u64,
            avail_virtual: u64,
            avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
        }
        // SAFETY: a zeroed MEMORYSTATUSEX with its length set, as the call asks.
        let mut s: MemoryStatusEx = unsafe { std::mem::zeroed() };
        s.length = std::mem::size_of::<MemoryStatusEx>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut s) } != 0 { s.total_phys >> 20 } else { 0 }
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|t| {
                let line = t.lines().find(|l| l.starts_with("MemTotal:"))?;
                line.split_whitespace().nth(1)?.parse::<u64>().ok()
            })
            .map_or(0, |kb| kb >> 10)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
    {
        0
    }
}

/// The budget in bytes: `--memory-budget <MB>` in `args`, `FROG_MEMORY_BUDGET_MB`, the `saved` setting (MB), then
/// [`default_budget_mb`] of `total_mb`. An invalid value is said and turns the budget off.
pub fn budget_from(args: &[String], saved: Option<&str>, total_mb: u64) -> u64 {
    let given = args.iter().any(|a| a == "--memory-budget" || a.starts_with("--memory-budget="))
        || std::env::var_os("FROG_MEMORY_BUDGET_MB").is_some()
        || saved.is_some_and(|s| !s.trim().is_empty());
    if !given {
        return default_budget_mb(total_mb) << 20;
    }
    match Governor::budget_from_config(args, saved) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("memory: --memory-budget or FROG_MEMORY_BUDGET_MB invalid ({e}): the budget is off");
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A holder of made-up stores: each kind holds `held[kind]` bytes and gives back what it is asked.
    struct Fake {
        held: Vec<(Kind, u64)>,
        private: u64,
        order: Vec<Kind>,
        pressed: Vec<bool>,
        finished: Vec<Option<Pressure>>,
        /// What the scripts give back once a pass is over.
        late: u64,
        /// What they held at first.
        first: Vec<(Kind, u64)>,
    }

    impl Holder for Fake {
        fn usage(&self, kind: Kind) -> u64 {
            self.held.iter().find(|(k, _)| *k == kind).map_or(0, |(_, b)| *b)
        }
        fn release(&mut self, kind: Kind, max: u64, pressed: bool) -> u64 {
            self.order.push(kind);
            self.pressed.push(pressed);
            let slot = self.held.iter_mut().find(|(k, _)| *k == kind).unwrap();
            let got = slot.1.min(max);
            slot.1 -= got;
            self.private -= got;
            got
        }
        fn finish(&mut self, level: Option<Pressure>) -> Vec<(Kind, u64)> {
            self.finished.push(level);
            vec![(Kind::Js, self.late)]
        }
        fn private_bytes(&self) -> u64 {
            self.private
        }
    }

    impl Fake {
        fn given(&self, kind: Kind) -> u64 {
            self.first.iter().find(|(k, _)| *k == kind).map_or(0, |(_, b)| *b) - self.usage(kind)
        }
    }

    const MB: u64 = 1 << 20;

    /// A holder whose releasers govern the same budget again (with another holder), as a careless host's might.
    struct Again<'b> {
        budget: &'b Budget,
        inner: Fake,
        again: Fake,
    }

    impl Holder for Again<'_> {
        fn usage(&self, kind: Kind) -> u64 {
            self.inner.usage(kind)
        }
        fn release(&mut self, kind: Kind, max: u64, pressed: bool) -> u64 {
            self.budget.govern(&mut self.again);
            self.inner.release(kind, max, pressed)
        }
        fn private_bytes(&self) -> u64 {
            self.inner.private_bytes()
        }
    }

    #[test]
    fn a_pass_governed_again_from_a_releaser_does_nothing_more() {
        let b = Budget::new(100 * MB, || {}).unwrap();
        let mut h = Again { budget: &b, inner: fake(30 * MB), again: fake(30 * MB) };
        b.update(&h);
        b.govern(&mut h);
        assert!(!h.inner.order.is_empty(), "the pass gave back");
        assert!(h.again.order.is_empty(), "the holder governed again from inside was lent nothing: {:?}", h.again.order);
    }

    fn fake(js: u64) -> Fake {
        let held = vec![(Kind::Glyphs, 4 * MB), (Kind::Images, 8 * MB), (Kind::Shadows, 2 * MB), (Kind::Styles, MB), (Kind::Gpu, 6 * MB), (Kind::Js, js)];
        let private = held.iter().map(|(_, b)| b).sum::<u64>() + 40 * MB;
        Fake { first: held.clone(), held, private, order: Vec::new(), pressed: Vec::new(), finished: Vec::new(), late: 0 }
    }

    /// Over the soft limit with nothing left to give (scalpel's window at rest, its caches drawn): a pass that gave
    /// nothing is not followed by another before its wait, which doubles; a jump in usage asks one at once again.
    #[test]
    fn a_pass_that_gave_nothing_waits_before_the_next() {
        let mut f = fake(0);
        for slot in &mut f.held {
            slot.1 = 0;
        }
        f.private = 90 * MB;
        let b = Budget::new(100 * MB, || {}).unwrap();
        b.update(&f);
        assert!(b.due(), "past the soft limit: a pass asked");
        b.govern(&mut f);
        let after_first = b.stats();
        assert!(after_first.soft_overs >= 1);
        // Still over its soft limit, the window's next push past the pass's usage asks again (frog-memory's trip is the
        // usage itself): a small growth does not pass back to back.
        f.private = 91 * MB;
        b.update(&f);
        assert!(!b.due(), "no pass back to back");
        assert!(b.next_pass().is_some_and(|t| t > std::time::Instant::now()));
        let wait = b.next_pass().unwrap() - std::time::Instant::now();
        assert!(wait > PASS_EVERY && wait <= 2 * PASS_EVERY, "{wait:?}");
        // A twentieth of the budget exactly: still the wait.
        f.private = 95 * MB;
        b.update(&f);
        assert!(!b.due(), "a growth of budget/20 exactly waits");
        // A jump of more than a twentieth of the budget: a pass at once.
        f.private = 97 * MB;
        b.update(&f);
        assert!(b.due(), "a jump in usage passes at once");
        assert_eq!(b.stats().peak, 97 * MB);
    }

    #[test]
    fn the_rest_of_the_process_crossing_alone_asks_a_pass() {
        let mut f = fake(0);
        for slot in &mut f.held {
            slot.1 = 0;
        }
        // Under the soft limit (80 MB of 100): nothing crossed.
        f.private = 50 * MB;
        let b = Budget::new(100 * MB, || {}).unwrap();
        // (Until a first pass sets the trips, every push crosses.)
        b.update(&f);
        b.govern(&mut f);
        assert!(!b.update(&f), "the same usage again crosses nothing");
        // The kinds unchanged, the rest of the process past the soft limit: crossed.
        f.private = 95 * MB;
        assert!(b.update(&f), "the rest's crossing is one");
        assert!(b.due());
    }

    #[test]
    fn a_new_budget_is_governed_at_once_whatever_the_last_passes_waited() {
        let mut f = fake(0);
        for slot in &mut f.held {
            slot.1 = 0;
        }
        f.private = 90 * MB;
        let mut b = Budget::new(100 * MB, || {}).unwrap();
        b.update(&f);
        b.govern(&mut f);
        assert!(!b.due(), "the pass after waits");
        // Lowered under what the process holds: a pass at once, its limits the new budget's.
        b.set_budget(10 * MB).unwrap();
        assert!(b.due(), "a new budget passes at once");
        b.update(&f);
        b.govern(&mut f);
        let s = b.stats();
        assert_eq!(s.budget, 10 * MB);
        assert!(s.hard_overs >= 1, "{s:?}");
    }

    #[test]
    fn under_the_soft_limit_nothing_is_given_back() {
        let mut f = fake(10 * MB);
        // 71 MB used, a budget of 100 MB: its soft limit (80 MB) not reached.
        let b = Budget::new(100 * MB, || {}).unwrap();
        b.update(&f);
        b.govern(&mut f);
        assert!(f.order.is_empty(), "{:?}", f.order);
        assert_eq!(b.stats().usage, 71 * MB);
    }

    #[test]
    fn past_the_soft_limit_the_caches_go_before_the_script_heap() {
        let mut f = fake(30 * MB);
        // 91 MB used, a budget of 100 MB: 11 MB over the soft limit, which the caches give (21 MB) without the heap.
        let b = Budget::new(100 * MB, || {}).unwrap();
        assert!(b.update(&f));
        assert!(b.due());
        b.govern(&mut f);
        assert!(!f.order.is_empty());
        assert!(!f.order.contains(&Kind::Js), "the heap asked while the caches had enough: {:?}", f.order);
        // The largest cache first (frog-memory's order among cheap hidden releasers).
        assert_eq!(f.order[0], Kind::Images, "{:?}", f.order);
        assert!(b.stats().usage <= 80 * MB, "{:?}", b.stats());
        assert!(f.pressed.iter().all(|p| !p), "under the budget itself: not pressed (the GPU's stores keep theirs)");
    }

    #[test]
    fn the_script_heap_comes_last_when_the_caches_are_not_enough() {
        let mut f = fake(60 * MB);
        // 121 MB used, a budget of 100 MB: every cache (21 MB) then the heap.
        let b = Budget::new(100 * MB, || {}).unwrap();
        b.update(&f);
        b.govern(&mut f);
        let js = f.order.iter().position(|&k| k == Kind::Js).expect("the heap asked");
        assert!(f.order[..js].len() >= 5, "every cache before the heap: {:?}", f.order);
        assert_eq!(f.order.last(), Some(&Kind::Js));
        // Over the budget it is never a stop: the window keeps going, the crossing counted.
        let s = b.stats();
        assert!(s.hard_overs >= 1 || s.soft_overs >= 1, "{s:?}");
    }

    #[test]
    fn a_budget_of_0_gives_nothing_back() {
        let mut f = fake(500 * MB);
        let b = Budget::new(0, || {}).unwrap();
        assert!(!b.update(&f));
        b.govern(&mut f);
        assert!(f.order.is_empty());
    }

    #[test]
    fn a_budget_below_the_floor_gives_back_all_it_can_and_goes_on() {
        let mut f = fake(10 * MB);
        // 71 MB used, 40 MB of them no releaser gives back: a budget of 30 MB cannot be met.
        let b = Budget::new(30 * MB, || {}).unwrap();
        b.update(&f);
        b.govern(&mut f);
        assert!(f.held.iter().all(|(_, b)| *b == 0), "{:?}", f.held);
        let s = b.stats();
        assert_eq!(s.usage, 40 * MB);
        assert!(s.hard_overs >= 1, "{s:?}");
        assert!(!f.pressed.is_empty() && f.pressed.iter().all(|p| *p), "past the budget: pressed, the GPU's stores give back too");
    }

    #[test]
    fn the_systems_pressure_asks_a_pass_with_a_budget_of_0() {
        let mut f = fake(10 * MB);
        let b = Budget::new(0, || {}).unwrap();
        b.update(&f);
        b.os_pressure(Pressure::Critical).unwrap();
        assert!(b.due());
        b.govern(&mut f);
        assert!(!f.order.is_empty(), "nothing given back on the system's pressure");
        assert_eq!(b.stats().pressure_events, 1);
    }

    #[test]
    fn a_pass_ends_with_the_level_of_the_system_it_answered() {
        let mut f = fake(10 * MB);
        let b = Budget::new(0, || {}).unwrap();
        b.update(&f);
        let mut pass = |levels: &[Pressure]| {
            for &level in levels {
                b.os_pressure(level).unwrap();
            }
            std::thread::sleep(b.next_pass().map_or(std::time::Duration::ZERO, |at| at.saturating_duration_since(std::time::Instant::now())));
            b.govern(&mut f);
            f.finished.last().copied().flatten()
        };
        assert_eq!(pass(&[Pressure::Moderate]), Some(Pressure::Moderate));
        assert_eq!(pass(&[Pressure::Critical, Pressure::Moderate]), Some(Pressure::Critical), "the highest");
        assert_eq!(pass(&[Pressure::Low]), Some(Pressure::Low), "the last pass's level gone");
        // The budget's own limit.
        let mut f = Fake { late: 5, ..fake(300 * MB) };
        let b = Budget::new(200 * MB, || {}).unwrap();
        b.update(&f);
        b.govern(&mut f);
        assert_eq!(f.finished, [None]);
        let (_, _, js) = b.stats().kinds[Kind::ALL.len() - 1];
        assert_eq!(js, f.given(Kind::Js) + 5, "counted with what it gave during the pass");
    }

    #[test]
    fn the_budget_is_read_from_the_flag_then_the_variable_then_the_setting_then_the_device() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(budget_from(&args(&["froglight", "--memory-budget", "150"]), None, 32768), 150 * MB);
        assert_eq!(budget_from(&args(&["froglight", "--memory-budget", "0"]), Some("200"), 32768), 0);
        assert_eq!(budget_from(&args(&["froglight"]), Some("200"), 32768), 200 * MB);
        assert_eq!(budget_from(&args(&["froglight"]), None, 32768), 1024 * MB);
        assert_eq!(budget_from(&args(&["froglight"]), None, 4096), 512 * MB);
        assert_eq!(budget_from(&args(&["froglight"]), None, 0), 0);
        assert_eq!(budget_from(&args(&["froglight", "--memory-budget", "lots"]), None, 32768), 0);
    }

    #[test]
    fn a_releaser_outside_a_pass_gives_nothing() {
        assert_eq!(with_holder(|h| h.release(Kind::Glyphs, 1, true)), None);
    }
}

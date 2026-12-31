//! What a thread has had of a processor: the clock the scripts' budgets are told on. Told on the wall's, a script of a page that
//! was given nothing to run on (a machine at work beside it, asleep, a process stopped) was stopped as one that loops for ever,
//! and whole parts of its page never came.

use std::time::Duration;

/// This thread's, since it began.
pub(crate) fn now() -> Duration {
    imp::now()
}

/// A thread whose time another one asks (a watchdog's of its script's).
#[derive(Clone)]
pub(crate) struct Thread(imp::Thread);

impl Thread {
    /// The one that runs.
    pub(crate) fn current() -> Thread {
        Thread(imp::current())
    }

    /// What it has had since it began; None once it is no more, or where the system does not say.
    pub(crate) fn time(&self) -> Option<Duration> {
        imp::time(&self.0)
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod imp {
    use std::time::Duration;

    /// The thread's port, its process's own: no reference is taken, and one of a thread that ended answers nothing.
    pub(super) type Thread = libc::mach_port_t;

    pub(super) fn now() -> Duration {
        super::of_clock(libc::CLOCK_THREAD_CPUTIME_ID).unwrap_or_default()
    }

    pub(super) fn current() -> Thread {
        // SAFETY: the calling thread's own.
        unsafe { libc::pthread_mach_thread_np(libc::pthread_self()) }
    }

    pub(super) fn time(thread: &Thread) -> Option<Duration> {
        // SAFETY: a plain structure of integers, which the system fills.
        let mut info: libc::thread_basic_info = unsafe { std::mem::zeroed() };
        let mut count = libc::THREAD_BASIC_INFO_COUNT;
        // SAFETY: the structure and its size in words, for this flavour.
        let answer = unsafe { libc::thread_info(*thread, libc::THREAD_BASIC_INFO as libc::thread_flavor_t, (&raw mut info).cast(), &mut count) };
        let of = |t: libc::time_value_t| Duration::from_secs(t.seconds.max(0) as u64) + Duration::from_micros(t.microseconds.max(0) as u64);
        (answer == libc::KERN_SUCCESS).then(|| of(info.user_time) + of(info.system_time))
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod imp {
    use std::time::Duration;

    /// The clock of the thread's processor time (`pthread_getcpuclockid`'s, made as the kernel's headers do from its number:
    /// Android's older C library has not that function).
    pub(super) type Thread = libc::clockid_t;

    pub(super) fn now() -> Duration {
        super::of_clock(libc::CLOCK_THREAD_CPUTIME_ID).unwrap_or_default()
    }

    pub(super) fn current() -> Thread {
        const PER_THREAD: libc::clockid_t = 4;
        const SCHEDULER: libc::clockid_t = 2;
        // SAFETY: no argument.
        let id = unsafe { libc::syscall(libc::SYS_gettid) } as libc::clockid_t;
        (!id << 3) | PER_THREAD | SCHEDULER
    }

    pub(super) fn time(thread: &Thread) -> Option<Duration> {
        super::of_clock(*thread)
    }
}

#[cfg(unix)]
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", target_os = "android"))]
fn of_clock(clock: libc::clockid_t) -> Option<Duration> {
    // SAFETY: a plain structure of integers, which the system fills.
    let mut at: libc::timespec = unsafe { std::mem::zeroed() };
    // SAFETY: the clock's number (one that is no more is refused) and that structure.
    (unsafe { libc::clock_gettime(clock, &mut at) } == 0).then(|| Duration::new(at.tv_sec as u64, at.tv_nsec as u32))
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::time::Duration;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn GetCurrentThreadId() -> u32;
        fn OpenThread(access: u32, inherit: i32, id: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetThreadTimes(thread: *mut c_void, created: *mut u64, ended: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    }

    /// A handle of the thread's, which another may use; null when none was given.
    pub(super) struct Owned(*mut c_void);

    // SAFETY: a handle is its process's, used on any of its threads.
    unsafe impl Send for Owned {}
    // SAFETY: as above; it is only read from.
    unsafe impl Sync for Owned {}

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: opened below, closed once.
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    pub(super) type Thread = Arc<Owned>;

    fn times(thread: *mut c_void) -> Option<Duration> {
        // (In tenths of a microsecond.)
        let (mut created, mut ended, mut kernel, mut user) = (0u64, 0u64, 0u64, 0u64);
        // SAFETY: a thread's handle, and four numbers of 64 bits (FILETIME's two halves, the low one first).
        let said = unsafe { GetThreadTimes(thread, &mut created, &mut ended, &mut kernel, &mut user) };
        (said != 0).then(|| Duration::from_nanos((kernel + user).saturating_mul(100)))
    }

    pub(super) fn now() -> Duration {
        // SAFETY: the calling thread's own, which is not closed.
        times(unsafe { GetCurrentThread() }).unwrap_or_default()
    }

    pub(super) fn current() -> Thread {
        thread_local! {
            static OWN: Thread = {
                const QUERY_LIMITED_INFORMATION: u32 = 0x0800;
                // SAFETY: the calling thread's own number.
                Arc::new(Owned(unsafe { OpenThread(QUERY_LIMITED_INFORMATION, 0, GetCurrentThreadId()) }))
            };
        }
        OWN.with(Arc::clone)
    }

    pub(super) fn time(thread: &Thread) -> Option<Duration> {
        if thread.0.is_null() { None } else { times(thread.0) }
    }
}

/// Where the system does not say: the wall's clock.
#[cfg(not(any(windows, target_os = "macos", target_os = "ios", target_os = "linux", target_os = "android")))]
mod imp {
    use std::time::{Duration, Instant};

    pub(super) type Thread = ();

    pub(super) fn now() -> Duration {
        static BEGUN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        BEGUN.get_or_init(Instant::now).elapsed()
    }

    pub(super) fn current() -> Thread {}

    pub(super) fn time(_: &Thread) -> Option<Duration> {
        Some(now())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Has a processor for that long.
    pub(crate) fn work(time: Duration) {
        let until = now() + time;
        while now() < until {
            std::hint::black_box((0..2000u64).sum::<u64>());
        }
    }

    #[test]
    fn a_thread_that_waits_has_no_time_and_one_that_works_has_its_own() {
        let (send, receive) = std::sync::mpsc::channel();
        let (go_on, wait) = std::sync::mpsc::channel::<()>();
        let other = std::thread::spawn(move || {
            work(Duration::from_millis(60));
            send.send((Thread::current(), now())).unwrap();
            wait.recv().unwrap();
        });
        let (thread, own) = receive.recv().unwrap();
        let before = now();
        std::thread::sleep(Duration::from_millis(120));
        assert!(now() - before < Duration::from_millis(40), "a wait counts: {:?}", now() - before);
        let seen = thread.time().expect("the other's time");
        assert!(own >= Duration::from_millis(60) && seen + Duration::from_millis(20) >= own && seen < own + Duration::from_millis(40), "{seen:?} seen of {own:?}");
        go_on.send(()).unwrap();
        other.join().unwrap();
    }
}

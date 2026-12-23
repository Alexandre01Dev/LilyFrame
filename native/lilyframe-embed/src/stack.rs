//! How much of the calling thread's stack is left (as the engine's own `jsbridge::stack_left`, which is private).

/// None where the system does not say.
pub fn left() -> Option<usize> {
    let here = 0u8;
    let at = std::ptr::addr_of!(here) as usize;
    let (low, high) = limits()?;
    (at > low && at <= high).then(|| at - low)
}

#[cfg(target_os = "macos")]
fn limits() -> Option<(usize, usize)> {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn pthread_self() -> *mut c_void;
        fn pthread_get_stackaddr_np(thread: *mut c_void) -> *mut c_void;
        fn pthread_get_stacksize_np(thread: *mut c_void) -> usize;
    }
    // SAFETY: the calling thread's own handle; both calls only read it.
    let (top, size) = unsafe { (pthread_get_stackaddr_np(pthread_self()) as usize, pthread_get_stacksize_np(pthread_self())) };
    (top > size && size != 0).then(|| (top - size, top))
}

#[cfg(windows)]
fn limits() -> Option<(usize, usize)> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
    }
    let (mut low, mut high) = (0usize, 0usize);
    // SAFETY: two writable words.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    (low != 0).then_some((low, high))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn limits() -> Option<(usize, usize)> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_thread_knows_what_it_has_left() {
        let Some(left) =
            std::thread::Builder::new().stack_size(4 << 20).spawn(super::left).expect("a thread").join().expect("its answer")
        else {
            return;
        };
        assert!((3 << 20..=(4 << 20) + (64 << 10)).contains(&left), "{left}");
    }
}

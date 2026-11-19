// Test-only minimal unloadable module. Marker append proves destruction and counts calls.
#![no_std]
use core::ffi::{c_char, c_int, c_void};

#[cfg_attr(target_os = "macos", link(name = "System"))]
#[cfg_attr(target_os = "linux", link(name = "c"))]
unsafe extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn write(fd: c_int, bytes: *const c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! { loop {} }

static mut SLOT: u64 = 42;
const MARKER: &str = concat!(env!("LILLYFRAME_REUSE_DESTROY_MARKER"), "\0");
#[cfg(target_os = "macos")]
const FLAGS: c_int = 1 | 0x200 | 0x8;
#[cfg(target_os = "linux")]
const FLAGS: c_int = 1 | 0x40 | 0x400;

#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_abi_version() -> u32 { 1 }

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_context_create(reserve: u32, out: *mut *mut c_void) -> u32 {
    if reserve == 9 { return 9; }
    // SAFETY: the test wrapper passes a valid output slot; fixture calls are serialized.
    unsafe { out.write((&raw mut SLOT).cast()) };
    0
}

#[cfg(not(fixture_no_destroy))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_context_destroy(_context: *mut c_void) {
    // SAFETY: marker path is compile-time NUL-terminated; valid descriptor is used synchronously.
    unsafe {
        let fd = open(MARKER.as_ptr().cast(), FLAGS, 0o600);
        if fd >= 0 {
            write(fd, b"destroyed".as_ptr().cast(), 9);
            close(fd);
        }
    }
}

#[cfg(not(fixture_no_batch))]
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_context_layout_batch(
    _context: *mut c_void, _nodes: *const c_void, _count: u32,
    _rects: *mut c_void, _capacity: u32, _out_count: *mut u32,
) -> u32 { 1 }

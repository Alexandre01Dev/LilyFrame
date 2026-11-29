//! Where V8 puts its pages on ARM64 macOS: inside one 4 GB range, as V8 itself does on x64 macOS.
//!
//! The v8 crate's library is built without pointer compression. V8 then maps each chunk of its heaps (256 KB pages,
//! large objects, code ranges) at a random hint address over 46 bits (`OS::GetRandomMmapAddr`,
//! `MemoryAllocator::AllocateUninitializedChunkAt`). On x64 macOS, `Heap::GetRandomMmapAddr` keeps the hint's low 32
//! bits over a base drawn once, because Darwin keeps the page tables of an address range after it is unmapped
//! (crbug.com/700928); on ARM64 it does not. Measured on VsCompiled web after use: 530 regions over 505 different
//! 32 MB spans and 368 different 64 GB spans, each with page tables of its own (about 14 MB), and the page tables
//! growing while V8 maps and unmaps pages at new addresses.
//!
//! The bridge defines `mmap` for its own image, so V8's calls (linked into it statically) come here first. A call V8
//! tags as its own (`fd` = `VM_MAKE_TAG(255)`, what V8 passes on Darwin) with a hint and without `MAP_FIXED` has its
//! hint brought into a 4 GB range: the first such hint's range, its offset in it kept. A hint stays a hint: if the
//! system finds the place taken, it maps at the first free place above it. Left as they are:
//!
//! - hints below 64 GB: V8 asks for those on purpose (its code ranges next to the builtins it carries, in the
//!   executable's first gigabytes, so that calls between them stay short), and a random hint falls there once in a
//!   thousand;
//! - mappings over 256 MB: V8 reserves 16 GB at start-up, aligned on 16 GB (by its size and alignment, cppgc's cage,
//!   which the bridge, with no C++ heap, never writes to); inside the range it would cover every place after it, and
//!   every page after it would go past its end;
//! - every other call, which goes to the system's `mmap` as it is.
//!
//! Other images (the host, the system's libraries) still call the system's `mmap`: each was bound to libSystem's when
//! it was linked (the two-level namespace), and the bridge, opened late, comes after libSystem in a search by name.
//! (The symbol is exported all the same: Rust gives the linker its own list of exports, which cannot be combined with
//! `-unexported_symbol`.) `LFJS_CONFINE_V8_PAGES=0` gives V8 its hints as they are.

use std::os::raw::{c_int, c_void};
use std::sync::atomic::{AtomicPtr, AtomicU8, AtomicUsize, Ordering};

/// `VM_MAKE_TAG(255)`: the `fd` V8 gives `mmap` for its anonymous memory on Darwin (`kMmapFd`), shown as
/// "App-Specific Tag 16" by footprint and vmmap.
pub const V8_TAG: c_int = 255 << 24;
/// The range's size (V8's `kMmapRegionMask` on x64 macOS is 32 bits).
pub const RANGE: usize = 1 << 32;
/// Hints below this are left as they are (see the module's documentation).
pub const LOW: usize = 1 << 36;
/// Mappings larger than this are left where V8 asks (see the module's documentation).
pub const LARGEST: usize = 1 << 28;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Mappings given a hint in the range, and those the system put elsewhere all the same (`counts`).
static CONFINED: AtomicUsize = AtomicUsize::new(0);
static STRAYED: AtomicUsize = AtomicUsize::new(0);
/// 0: not read yet; 1: confined; 2: LFJS_CONFINE_V8_PAGES=0.
static MODE: AtomicU8 = AtomicU8::new(0);
static SYSTEM_MMAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

type MmapFn = unsafe extern "C" fn(*mut c_void, libc::size_t, c_int, c_int, c_int, libc::off_t) -> *mut c_void;

/// The hint for a mapping of `length` bytes, brought into the range of `base` (drawn from this hint when there is none
/// yet), the same offset in it; or left as it is.
pub fn confined(hint: usize, length: usize, base: &AtomicUsize) -> usize {
    if hint < LOW || length > LARGEST {
        return hint;
    }
    let mut b = base.load(Ordering::Relaxed);
    if b == 0 {
        let mine = hint & !(RANGE - 1);
        b = match base.compare_exchange(0, mine, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => mine,
            Err(theirs) => theirs,
        };
    }
    b + (hint & (RANGE - 1))
}

fn confining() -> bool {
    match MODE.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            // (Only ever read for a call V8 tags: malloc's own calls never come through here, so no recursion.)
            let on = std::env::var_os("LFJS_CONFINE_V8_PAGES").is_none_or(|v| v != "0");
            MODE.store(if on { 1 } else { 2 }, Ordering::Relaxed);
            on
        }
    }
}

fn system_mmap() -> MmapFn {
    let mut f = SYSTEM_MMAP.load(Ordering::Acquire);
    if f.is_null() {
        // libSystem's, found through its handle (the image that re-exports libsystem_kernel's): RTLD_NEXT from a
        // library opened late would not search the libraries loaded before it.
        unsafe {
            let system = libc::dlopen(c"/usr/lib/libSystem.B.dylib".as_ptr(), libc::RTLD_LAZY | libc::RTLD_NOLOAD);
            f = libc::dlsym(if system.is_null() { libc::RTLD_DEFAULT } else { system }, c"mmap".as_ptr());
        }
        assert!(!f.is_null(), "the system's mmap was not found");
        SYSTEM_MMAP.store(f, Ordering::Release);
    }
    unsafe { std::mem::transmute::<*mut c_void, MmapFn>(f) }
}

/// The bridge's `mmap` (see the module's documentation).
///
/// # Safety
/// As the system's `mmap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mmap(
    address: *mut c_void,
    length: libc::size_t,
    protection: c_int,
    flags: c_int,
    fd: c_int,
    offset: libc::off_t,
) -> *mut c_void {
    if fd != V8_TAG || address.is_null() || flags & libc::MAP_FIXED != 0 || !confining() {
        return unsafe { system_mmap()(address, length, protection, flags, fd, offset) };
    }
    let hint = confined(address as usize, length, &BASE);
    let mapped = unsafe { system_mmap()(hint as *mut c_void, length, protection, flags, fd, offset) };
    let base = BASE.load(Ordering::Relaxed);
    if base != 0 && (base..base + RANGE).contains(&hint) {
        CONFINED.fetch_add(1, Ordering::Relaxed);
        // (Past the range's end is still together: where a hint whose place was taken lands.)
        if mapped != libc::MAP_FAILED && !(base..base + 2 * RANGE).contains(&(mapped as usize)) {
            STRAYED.fetch_add(1, Ordering::Relaxed);
        }
    }
    mapped
}

/// How many mappings were given a hint in the range, and how many of those the system put more than 4 GB past its
/// end (tests).
pub fn counts() -> (usize, usize) {
    (CONFINED.load(Ordering::Relaxed), STRAYED.load(Ordering::Relaxed))
}

/// The range V8's tagged mappings are given hints in, once one was asked for (tests).
pub fn range() -> Option<usize> {
    match BASE.load(Ordering::Relaxed) {
        0 => None,
        b => Some(b),
    }
}

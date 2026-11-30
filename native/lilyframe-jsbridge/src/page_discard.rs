//! V8's pages given back on macOS: dropped, as V8 asks.
//!
//! A page V8's heap no longer needs goes back to the pointer-compression cage made inaccessible (BoundedPageAllocator's
//! `kMakeInaccessible`, the cage's way of freeing). V8's `OS::SetPermissions` does that in this order:
//! 1. `mprotect(PROT_NONE)`;
//! 2. `madvise(MADV_FREE_REUSABLE)`, for the system to drop the page's contents.
//!
//! macOS refuses step 2 for a page that is no longer writable (EPERM). V8 then falls back to `MADV_DONTNEED`, which on
//! macOS drops nothing. So the page's contents stay in memory, still dirty:
//! - out of the process's footprint while they are resident;
//! - back in it once the system compresses them, which it does to idle pages under load;
//! - for as long as the process lives.
//!
//! VS Code's main process on Electron's Node held 30 MB of such pages at 50 s (Electron's V8 frees its sandbox the same
//! way; docs/electron-compat.md, "Memory"). Chromium's V8 frees through PartitionAlloc's page allocator, which drops a
//! page before it protects it, so its pages are clean and the system drops them instead of compressing them.
//!
//! Making the page writable again and asking once more is not enough. `mprotect(PROT_NONE)` took the page out of the
//! process's page tables, and the system's discard only cleans pages that are in them: the page stays dirty. So each
//! page still held, resident or compressed (`mincore`), is read once to put it back in them, and then dropped.
//!
//! The bridge links V8 in, so V8's calls to `madvise` are this module's. It passes every call on. One is handled further:
//! a call asking for pages to be dropped (`MADV_FREE_REUSABLE`) that is refused (EPERM) for pages that are all V8's (by
//! their tag) and all inaccessible. For it, the pages are made writable for as long as it takes to drop them, then
//! inaccessible again, as V8 left them. Any other refusal is returned as it was, and every refusal with
//! LFJS_PAGE_DISCARD=0.
//!
//! The mapping itself is kept: a page of the code range is mapped for JIT (MAP_JIT), which a new mapping would not be,
//! and nothing tells such a page from another.
//!
//! Nothing else can touch those pages meanwhile: V8 hands a freed region back to the cage's allocator only after this
//! call returns (`BoundedPageAllocator::FreePages`), and it never reads a page it has given back.

use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};

/// VM_MAKE_TAG(255): the tag V8 gives its memory on Darwin (vmmap's "App-Specific Tag 16").
pub(crate) const V8_TAG: u32 = 255;

type Madvise = unsafe extern "C" fn(*mut c_void, usize, c_int) -> c_int;

/// The system's `madvise` (libsystem_kernel's), found once: this module's is the one the bridge's code links to.
fn system_madvise() -> Option<Madvise> {
    static FOUND: AtomicUsize = AtomicUsize::new(0);
    let mut found = FOUND.load(Ordering::Acquire);
    if found == 0 {
        // SAFETY: a library every process has loaded (RTLD_NOLOAD: never loaded here), and a function it exports.
        unsafe {
            let library = libc::dlopen(c"/usr/lib/system/libsystem_kernel.dylib".as_ptr(), libc::RTLD_LAZY | libc::RTLD_NOLOAD);
            if library.is_null() {
                return None;
            }
            found = libc::dlsym(library, c"madvise".as_ptr()) as usize;
        }
        if found == 0 || found == madvise as *const () as usize {
            return None;
        }
        FOUND.store(found, Ordering::Release);
    }
    // SAFETY: the address of the system's madvise, which has this signature.
    Some(unsafe { std::mem::transmute::<usize, Madvise>(found) })
}

/// `madvise` as the system gives it, or as its system call when the system's could not be found.
unsafe fn system(address: *mut c_void, length: usize, advice: c_int) -> c_int {
    match system_madvise() {
        // SAFETY: the caller's arguments, passed on.
        Some(f) => unsafe { f(address, length, advice) },
        // SAFETY: SYS_madvise (75 on Darwin) with madvise's arguments.
        None => unsafe { libc::syscall(75, address, length, advice) },
    }
}

/// The part of `mach_vm_region`'s extended information read here (`vm_region_extended_info`).
#[repr(C)]
#[derive(Default)]
pub(crate) struct RegionInfo {
    pub protection: i32,
    pub user_tag: u32,
    pub pages_resident: u32,
    pub pages_shared_now_private: u32,
    pub pages_swapped_out: u32,
    pub pages_dirtied: u32,
    pub ref_count: u32,
    pub shadow_depth: u16,
    pub external_pager: u8,
    pub share_mode: u8,
    pub pages_reusable: u32,
}

unsafe extern "C" {
    static mach_task_self_: u32;
    fn mach_vm_region(task: u32, address: *mut u64, size: *mut u64, flavor: i32, info: *mut RegionInfo, count: *mut u32, object: *mut u32) -> i32;
}

/// The extended flavor of `mach_vm_region`'s information.
const VM_REGION_EXTENDED_INFO: i32 = 13;

/// `mincore`'s flags: a page in memory, dirty, compressed.
const MINCORE_INCORE: u8 = 0x1;
#[cfg(test)]
const MINCORE_MODIFIED: u8 = 0x4;
const MINCORE_PAGED_OUT: u8 = 0x20;

/// The region at `address` or the first one above it: its start, its size and its information. None past the last.
pub(crate) fn region_from(address: u64) -> Option<(u64, u64, RegionInfo)> {
    let (mut start, mut size, mut info, mut object) = (address, 0u64, RegionInfo::default(), 0u32);
    let mut count = (std::mem::size_of::<RegionInfo>() / 4) as u32;
    // SAFETY: this task, and out-parameters of the sizes the flavor writes.
    let status = unsafe { mach_vm_region(mach_task_self_, &mut start, &mut size, VM_REGION_EXTENDED_INFO, &mut info, &mut count, &mut object) };
    (status == 0).then_some((start, size, info))
}

/// The system's page size.
pub(crate) fn page_size() -> usize {
    // SAFETY: no arguments but the name.
    unsafe { libc::sysconf(libc::_SC_PAGESIZE) as usize }
}

/// `mincore`'s flags for each page of `[address, address + length)`, a mapped range; empty when it fails.
pub(crate) fn page_flags(address: usize, length: usize) -> Vec<u8> {
    let mut flags = vec![0u8; length.div_ceil(page_size())];
    // SAFETY: a mapped range, and a byte for each of its pages.
    let done = unsafe { libc::mincore(address as *mut c_void, length, flags.as_mut_ptr().cast()) };
    if done != 0 {
        flags.clear();
    }
    flags
}

/// The bytes of `[address, address + length)` whose pages the system would keep, compressing them under load: dirty or
/// compressed already. A page given back and dropped is neither.
#[cfg(test)]
pub(crate) fn kept_bytes(address: usize, length: usize) -> usize {
    let kept = page_flags(address, length).iter().filter(|&&f| f & (MINCORE_MODIFIED | MINCORE_PAGED_OUT) != 0).count();
    kept * page_size()
}

/// Whether every byte of `[address, address + length)` is in regions of V8's that are inaccessible now.
fn all_inaccessible_v8(address: u64, length: u64) -> bool {
    let end = address.saturating_add(length);
    let mut at = address;
    while at < end {
        let Some((start, size, info)) = region_from(at) else { return false };
        if start > at || info.user_tag != V8_TAG || info.protection != libc::PROT_NONE {
            return false;
        }
        at = start + size;
    }
    true
}

/// Off with LFJS_PAGE_DISCARD=0: a refusal is returned as it was (for measuring what this module saves).
fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LFJS_PAGE_DISCARD").map_or(true, |v| v != "0"))
}

/// Drops V8's inaccessible pages of `[address, address + length)`, leaving them inaccessible: the system's
/// MADV_FREE_REUSABLE's result, or -1 when the pages could not be made writable.
///
/// # Safety
/// Pages of V8's that it has given back, inaccessible, that nothing else touches meanwhile.
unsafe fn drop_inaccessible(address: *mut c_void, length: usize) -> c_int {
    let flags = page_flags(address as usize, length);
    let held: Vec<usize> = flags.iter().enumerate().filter(|(_, f)| *f & (MINCORE_INCORE | MINCORE_PAGED_OUT) != 0).map(|(i, _)| i).collect();
    if held.is_empty() && !flags.is_empty() {
        // Nothing in memory: nothing to drop.
        return 0;
    }
    // SAFETY: the caller's pages: writable for as long as it takes to drop them, then as V8 left them.
    unsafe {
        if libc::mprotect(address, length, libc::PROT_READ | libc::PROT_WRITE) != 0 {
            return -1;
        }
        // Back in the page tables, for the discard to reach them (read: no copy made).
        let size = page_size();
        for i in held {
            std::ptr::read_volatile((address as *const u8).add(i * size));
        }
        let dropped = system(address, length, libc::MADV_FREE_REUSABLE);
        let error = *libc::__error();
        libc::mprotect(address, length, libc::PROT_NONE);
        *libc::__error() = error;
        dropped
    }
}

/// The bridge's `madvise`, V8's among its callers (see the module's documentation).
///
/// # Safety
/// As the system's `madvise`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn madvise(address: *mut c_void, length: usize, advice: c_int) -> c_int {
    // SAFETY: the caller's arguments, passed on.
    let done = unsafe { system(address, length, advice) };
    if done == 0 || advice != libc::MADV_FREE_REUSABLE || std::io::Error::last_os_error().raw_os_error() != Some(libc::EPERM) {
        return done;
    }
    if length == 0 || !on() || !all_inaccessible_v8(address as u64, length as u64) {
        // SAFETY: errno, this thread's.
        unsafe { *libc::__error() = libc::EPERM };
        return done;
    }
    // SAFETY: pages of V8's it has just given back (above).
    let dropped = unsafe { drop_inaccessible(address, length) };
    if dropped != 0 {
        // SAFETY: errno, this thread's: the refusal, as it was.
        unsafe { *libc::__error() = libc::EPERM };
        return done;
    }
    0
}

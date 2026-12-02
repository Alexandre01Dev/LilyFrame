//! FROG_MEMORY_MAP=1: where this process's private bytes are, as VMMap would split them, printed by FrogLight itself
//! (Windows only). The address space is walked (VirtualQuery) at each phase of the start (`mark`: before the engine,
//! the engine loaded, the window and its device made, the page opened, its scripts or logic started) and at the end
//! (`report`), so that each committed private allocation is said with the phase it appeared in: what the Direct3D 11
//! device and the GPU driver add is what appears when the window is made, whatever module allocated it.
//!
//! The private bytes (the process's commit charge, Task Manager's "Commit size") are split into:
//! - each heap (GetProcessHeaps, walked with HeapWalk: its regions, its busy and free bytes, and its large blocks),
//!   with the phase it was created in; the process heap is the Rust code's (FrogLight, the host, the core) and the
//!   C runtimes';
//! - the threads' stacks (each thread's TEB: its stack's reservation) and the TEBs themselves;
//! - write-combined pages (PAGE_WRITECOMBINE): only a GPU driver asks for those;
//! - every other private allocation (VirtualAlloc), by the phase it appeared in, the largest named;
//! - the copy-on-write pages of images and mapped files that were written (each module's data, relocations).
//!
//! Pagefile-backed sections (shared memory, the GPU driver's shared allocations) are shown apart: they are commit,
//! but not the process's private bytes. Nothing here changes what is measured: the walk allocates its tables only
//! between two walks, and the heaps are walked under their lock with nothing allocated meanwhile.

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct MemoryBasicInformation {
        pub base: usize,
        pub allocation_base: usize,
        pub allocation_protect: u32,
        pub partition: u16,
        pub region_size: usize,
        pub state: u32,
        pub protect: u32,
        pub kind: u32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct HeapEntry {
        pub data: usize,
        pub size: u32,
        pub overhead: u8,
        pub region_index: u8,
        pub flags: u16,
        pub committed: u32,
        pub uncommitted: u32,
        pub first: usize,
        pub last: usize,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct ThreadEntry {
        pub size: u32,
        pub usage: u32,
        pub thread: u32,
        pub owner: u32,
        pub base_priority: i32,
        pub delta_priority: i32,
        pub flags: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct ThreadBasicInformation {
        pub exit_status: i32,
        pub teb: usize,
        pub process: usize,
        pub thread: usize,
        pub affinity: usize,
        pub priority: i32,
        pub base_priority: i32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn VirtualQuery(address: usize, info: *mut MemoryBasicInformation, length: usize) -> usize;
        pub fn GetProcessHeaps(count: u32, heaps: *mut usize) -> u32;
        pub fn GetProcessHeap() -> *mut c_void;
        pub fn HeapLock(heap: usize) -> i32;
        pub fn HeapUnlock(heap: usize) -> i32;
        pub fn HeapWalk(heap: usize, entry: *mut HeapEntry) -> i32;
        pub fn GetCurrentProcess() -> *mut c_void;
        pub fn GetCurrentProcessId() -> u32;
        pub fn K32GetMappedFileNameW(process: *mut c_void, address: usize, name: *mut u16, size: u32) -> u32;
        pub fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        pub fn Thread32First(snapshot: *mut c_void, entry: *mut ThreadEntry) -> i32;
        pub fn Thread32Next(snapshot: *mut c_void, entry: *mut ThreadEntry) -> i32;
        pub fn OpenThread(access: u32, inherit: i32, id: u32) -> *mut c_void;
        pub fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        pub fn NtQueryInformationThread(thread: *mut c_void, class: u32, info: *mut c_void, length: u32, returned: *mut u32) -> i32;
    }

    pub const MEM_COMMIT: u32 = 0x1000;
    pub const MEM_PRIVATE: u32 = 0x20000;
    pub const MEM_MAPPED: u32 = 0x40000;
    pub const MEM_IMAGE: u32 = 0x1000000;
    pub const PAGE_READWRITE: u32 = 0x04;
    pub const PAGE_WRITECOPY: u32 = 0x08;
    pub const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    pub const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;
    pub const PAGE_WRITECOMBINE: u32 = 0x400;
    pub const HEAP_REGION: u16 = 0x1;
    pub const HEAP_UNCOMMITTED: u16 = 0x2;
    pub const HEAP_BUSY: u16 = 0x4;
}

#[cfg(windows)]
mod imp {
    use super::win::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// One committed range of the address space.
    #[derive(Clone, Copy)]
    struct Range {
        base: usize,
        allocation: usize,
        size: usize,
        protect: u32,
        kind: u32,
    }

    /// What a phase saw: the private allocations committed then (their bases), the heaps then, the private bytes then.
    struct Phase {
        name: String,
        private_allocations: Vec<usize>,
        heaps: Vec<usize>,
        private_bytes: usize,
        modules: Vec<String>,
    }

    static PHASES: Mutex<Vec<Phase>> = Mutex::new(Vec::new());

    pub fn on() -> bool {
        std::env::var_os("FROG_MEMORY_MAP").is_some_and(|v| v != "0")
    }

    fn walk() -> Vec<Range> {
        let mut out = Vec::with_capacity(4096);
        let mut address = 0usize;
        loop {
            let mut m = MemoryBasicInformation::default();
            // SAFETY: a MEMORY_BASIC_INFORMATION to fill; any address may be asked about.
            let n = unsafe { VirtualQuery(address, &mut m, size_of::<MemoryBasicInformation>()) };
            if n == 0 || m.region_size == 0 {
                break;
            }
            if m.state == MEM_COMMIT {
                out.push(Range { base: m.base, allocation: m.allocation_base, size: m.region_size, protect: m.protect, kind: m.kind });
            }
            let next = m.base.wrapping_add(m.region_size);
            if next <= address {
                break;
            }
            address = next;
        }
        out
    }

    fn heaps() -> Vec<usize> {
        let mut heaps = vec![0usize; 256];
        // SAFETY: room for 256 handles.
        let n = unsafe { GetProcessHeaps(heaps.len() as u32, heaps.as_mut_ptr()) } as usize;
        heaps.truncate(n.min(256));
        heaps
    }

    fn private_bytes() -> usize {
        crate::sys::memory().1
    }

    /// Records what is committed now, under a phase's name.
    pub fn mark(name: &str) {
        let ranges = walk();
        let mut private_allocations: Vec<usize> = ranges.iter().filter(|r| r.kind == MEM_PRIVATE).map(|r| r.allocation).collect();
        private_allocations.sort_unstable();
        private_allocations.dedup();
        let modules = crate::sys::modules().into_iter().map(|m| m.0).collect();
        let phase = Phase { name: name.to_owned(), private_allocations, heaps: heaps(), private_bytes: private_bytes(), modules };
        if let Ok(mut phases) = PHASES.lock() {
            phases.push(phase);
        }
    }

    #[derive(Default, Clone)]
    struct HeapStats {
        busy: usize,
        blocks: usize,
        free: usize,
        /// Busy blocks of 256 KB or more (the heap's own allocations for large blocks).
        large: usize,
        /// Their sizes (the first 256).
        large_sizes: Vec<usize>,
        /// The address ranges of the heap's regions (segments), then of its large blocks. (Windows 11 puts the
        /// segments of several heaps in one reservation: a heap's memory is told by address, not allocation base.)
        spans: Vec<(usize, usize)>,
        /// The regions (segments) and what HeapWalk says they commit.
        regions: usize,
        region_committed: usize,
    }

    /// Walks a heap under its lock. Nothing is allocated while it is held: the spans go into a vector reserved
    /// beforehand (the process heap is the one the walk's own allocations would come from).
    fn walk_heap(heap: usize) -> HeapStats {
        let mut stats = HeapStats { spans: Vec::with_capacity(16384), large_sizes: Vec::with_capacity(256), ..Default::default() };
        // SAFETY: a heap handle GetProcessHeaps gave; HeapWalk fills the entry it is given, starting from a zeroed one.
        unsafe {
            if HeapLock(heap) == 0 {
                return stats;
            }
            let mut e = HeapEntry::default();
            while HeapWalk(heap, &mut e) != 0 {
                if e.flags & HEAP_REGION != 0 {
                    stats.regions += 1;
                    stats.region_committed += e.committed as usize;
                    if stats.spans.len() < stats.spans.capacity() {
                        stats.spans.push((e.data, e.data + e.committed as usize + e.uncommitted as usize));
                    }
                } else if e.flags & HEAP_UNCOMMITTED != 0 {
                } else if e.flags & HEAP_BUSY != 0 {
                    stats.busy += e.size as usize;
                    stats.blocks += 1;
                    if e.size as usize >= 256 * 1024 {
                        stats.large += e.size as usize;
                        if stats.large_sizes.len() < stats.large_sizes.capacity() {
                            stats.large_sizes.push(e.size as usize);
                        }
                        if stats.spans.len() < stats.spans.capacity() {
                            stats.spans.push((e.data, e.data + e.size as usize));
                        }
                    }
                } else {
                    stats.free += e.size as usize;
                }
            }
            HeapUnlock(heap);
        }
        stats
    }

    fn allocation_of(address: usize) -> usize {
        let mut m = MemoryBasicInformation::default();
        // SAFETY: as in walk.
        if unsafe { VirtualQuery(address, &mut m, size_of::<MemoryBasicInformation>()) } == 0 {
            return 0;
        }
        m.allocation_base
    }

    /// Every thread's stack reservation (its allocation base) and its TEB's allocation base.
    fn threads() -> (Vec<usize>, Vec<usize>) {
        let (mut stacks, mut tebs) = (Vec::new(), Vec::new());
        // SAFETY: a toolhelp snapshot of the threads, walked and closed; each thread opened for its basic information
        // only, and its TEB read in this process's own memory (a thread of this process).
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(0x4, 0);
            if snapshot as isize == -1 {
                return (stacks, tebs);
            }
            let me = GetCurrentProcessId();
            let mut t = ThreadEntry { size: size_of::<ThreadEntry>() as u32, ..Default::default() };
            let mut more = Thread32First(snapshot, &mut t) != 0;
            while more {
                if t.owner == me {
                    let h = OpenThread(0x0040 /* THREAD_QUERY_INFORMATION */, 0, t.thread);
                    if !h.is_null() {
                        let mut info = ThreadBasicInformation::default();
                        let status = NtQueryInformationThread(
                            h,
                            0,
                            (&mut info as *mut ThreadBasicInformation).cast(),
                            size_of::<ThreadBasicInformation>() as u32,
                            std::ptr::null_mut(),
                        );
                        if status >= 0 && info.teb != 0 {
                            // NT_TIB.StackLimit at 0x10 (x64): inside the stack's reservation.
                            #[cfg(target_pointer_width = "64")]
                            let limit = *((info.teb + 0x10) as *const usize);
                            #[cfg(target_pointer_width = "32")]
                            let limit = *((info.teb + 0x8) as *const usize);
                            stacks.push(allocation_of(limit));
                            tebs.push(allocation_of(info.teb));
                        }
                        CloseHandle(h);
                    }
                }
                t.size = size_of::<ThreadEntry>() as u32;
                more = Thread32Next(snapshot, &mut t) != 0;
            }
            CloseHandle(snapshot);
        }
        (stacks, tebs)
    }

    fn mapped_name(address: usize) -> String {
        let mut name = [0u16; 520];
        // SAFETY: a buffer of 520 units.
        let n = unsafe { K32GetMappedFileNameW(GetCurrentProcess(), address, name.as_mut_ptr(), 520) } as usize;
        if n == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&name[..n]);
        full.rsplit('\\').next().unwrap_or(&full).to_owned()
    }

    fn mb(bytes: usize) -> String {
        format!("{:7.2} MB", bytes as f64 / 1048576.0)
    }

    fn writable_copy(protect: u32) -> bool {
        let p = protect & 0xff;
        p == PAGE_READWRITE || p == PAGE_WRITECOPY || p == PAGE_EXECUTE_READWRITE || p == PAGE_EXECUTE_WRITECOPY
    }

    /// Prints the breakdown (standard error), under a label.
    pub fn report(label: &str) {
        let phases = PHASES.lock().map(|p| p.iter().map(|p| (p.name.clone(), p.private_allocations.clone(), p.heaps.clone(), p.private_bytes)).collect::<Vec<_>>()).unwrap_or_default();
        let modules = PHASES.lock().map(|p| p.iter().map(|p| p.modules.clone()).collect::<Vec<_>>()).unwrap_or_default();
        let phase_of_allocation = |base: usize| -> String {
            for (name, allocations, _, _) in &phases {
                if allocations.binary_search(&base).is_ok() {
                    return name.clone();
                }
            }
            "later".to_owned()
        };
        let phase_of_heap = |heap: usize| -> String {
            for (name, _, heaps, _) in &phases {
                if heaps.contains(&heap) {
                    return name.clone();
                }
            }
            "later".to_owned()
        };
        let heap_handles = heaps();
        let process_heap = unsafe { GetProcessHeap() } as usize;
        let heap_stats: Vec<HeapStats> = heap_handles.iter().map(|&h| walk_heap(h)).collect();
        let (stacks, tebs) = threads();
        let ranges = walk();
        let private = private_bytes();

        // The heaps' address ranges (start, end, heap), sorted, without overlaps (a large block inside a region is the
        // region's).
        let mut spans: Vec<(usize, usize, usize)> = Vec::new();
        for (i, s) in heap_stats.iter().enumerate() {
            spans.extend(s.spans.iter().map(|&(a, b)| (a, b, i)));
        }
        spans.sort_unstable();
        let mut heap_spans: Vec<(usize, usize, usize)> = Vec::with_capacity(spans.len());
        for (a, b, i) in spans {
            match heap_spans.last() {
                Some(&(_, end, _)) if a < end => {
                    if b > end {
                        heap_spans.push((end, b, i));
                    }
                }
                _ => heap_spans.push((a, b, i)),
            }
        }
        // The bytes of [start, end) inside the heaps' ranges, given to each; what is left.
        let mut by_heap = vec![0usize; heap_stats.len()];
        let mut give_to_heaps = |start: usize, end: usize| -> usize {
            let mut outside = end - start;
            let first = heap_spans.partition_point(|s| s.1 <= start);
            for &(a, b, i) in &heap_spans[first..] {
                if a >= end {
                    break;
                }
                let overlap = b.min(end) - a.max(start);
                by_heap[i] += overlap;
                outside -= overlap;
            }
            outside
        };
        // Allocation base -> what owns it (beside the heaps).
        let mut owner: HashMap<usize, String> = HashMap::new();
        for &s in &stacks {
            owner.insert(s, "thread stacks".into());
        }
        for &t in &tebs {
            owner.entry(t).or_insert_with(|| "TEBs".into());
        }

        let mut by_owner: HashMap<String, usize> = HashMap::new();
        let mut write_combined = 0usize;
        let mut write_combined_allocations: HashMap<usize, usize> = HashMap::new();
        let mut other_by_phase: HashMap<String, usize> = HashMap::new();
        let mut other_allocations: HashMap<usize, (usize, u32)> = HashMap::new();
        let mut image_written: HashMap<usize, usize> = HashMap::new();
        let mut mapped_written: HashMap<String, usize> = HashMap::new();
        let mut sections: HashMap<String, usize> = HashMap::new();
        let mut private_total = 0usize;
        for r in &ranges {
            match r.kind {
                MEM_PRIVATE => {
                    private_total += r.size;
                    if r.protect & PAGE_WRITECOMBINE != 0 {
                        write_combined += r.size;
                        *write_combined_allocations.entry(r.allocation).or_default() += r.size;
                        continue;
                    }
                    let outside = give_to_heaps(r.base, r.base + r.size);
                    if outside == 0 {
                        continue;
                    }
                    let r = Range { size: outside, ..*r };
                    if let Some(o) = owner.get(&r.allocation) {
                        *by_owner.entry(o.clone()).or_default() += r.size;
                    } else {
                        *other_by_phase.entry(phase_of_allocation(r.allocation)).or_default() += r.size;
                        let e = other_allocations.entry(r.allocation).or_insert((0, r.protect));
                        e.0 += r.size;
                    }
                }
                MEM_IMAGE => {
                    if writable_copy(r.protect) {
                        *image_written.entry(r.allocation).or_default() += r.size;
                    }
                }
                MEM_MAPPED => {
                    let name = mapped_name(r.base);
                    if name.is_empty() {
                        *sections.entry(format!("{:#x}", r.allocation)).or_default() += r.size;
                    } else if r.protect & 0xff == PAGE_WRITECOPY || r.protect & 0xff == PAGE_READWRITE {
                        *mapped_written.entry(name).or_default() += r.size;
                    }
                }
                _ => {}
            }
        }

        eprintln!("memmap: {label}: private bytes {} (the counter); committed private allocations {}", mb(private), mb(private_total));
        let line = |what: &str, bytes: usize, note: &str| eprintln!("memmap:   {what:<44} {} {note}", mb(bytes));
        for (i, (name, _, _, at)) in phases.iter().enumerate() {
            let new: Vec<&String> = match i {
                0 => Vec::new(),
                _ => modules[i].iter().filter(|m| !modules[i - 1].contains(m)).collect(),
            };
            let new = if new.is_empty() { String::new() } else { format!("; loaded {}", new.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) };
            eprintln!("memmap:   private bytes when {name:<32} {}{new}", mb(*at));
        }
        eprintln!("memmap: private, by owner:");
        for (i, &h) in heap_handles.iter().enumerate() {
            let s = &heap_stats[i];
            let committed = by_heap[i];
            if committed == 0 && s.busy == 0 {
                continue;
            }
            let what = if h == process_heap { format!("heap {i} (process heap: Rust, CRT)") } else { format!("heap {i}") };
            line(
                &what,
                committed,
                &format!(
                    "{} regions committing {}; busy {} in {} blocks ({} in blocks of 256 KB+), free {}; created {}",
                    s.regions,
                    mb(s.region_committed).trim(),
                    mb(s.busy).trim(),
                    s.blocks,
                    mb(s.large).trim(),
                    mb(s.free).trim(),
                    phase_of_heap(h)
                ),
            );
            if !s.large_sizes.is_empty() {
                let mut sizes = s.large_sizes.clone();
                sizes.sort_unstable_by(|a, b| b.cmp(a));
                let list: Vec<String> = sizes.iter().take(16).map(|b| format!("{} KB", b / 1024)).collect();
                eprintln!("memmap:     its blocks of 256 KB+: {}", list.join(", "));
            }
        }
        line(&format!("thread stacks ({} threads)", stacks.len()), by_owner.get("thread stacks").copied().unwrap_or(0), "");
        line("TEBs", by_owner.get("TEBs").copied().unwrap_or(0), "");
        line("write-combined (GPU driver)", write_combined, &format!("in {} allocations", write_combined_allocations.len()));
        // (The largest, with the phase each appeared in: a staging buffer grown to an upload, a ring.)
        let mut wc: Vec<(usize, usize)> = write_combined_allocations.into_iter().collect();
        wc.sort_by(|a, b| b.1.cmp(&a.1));
        for (base, bytes) in wc.iter().take(8) {
            line(&format!("  {base:#014x} write-combined"), *bytes, &phase_of_allocation(*base));
        }
        let mut others: Vec<(String, usize)> = other_by_phase.into_iter().collect();
        others.sort_by(|a, b| b.1.cmp(&a.1));
        for (phase, bytes) in &others {
            line(&format!("other VirtualAlloc, appeared {phase}"), *bytes, "");
        }
        let mut largest: Vec<(usize, (usize, u32))> = other_allocations.into_iter().collect();
        largest.sort_by(|a, b| b.1.0.cmp(&a.1.0));
        for (base, (bytes, protect)) in largest.iter().take(12) {
            line(&format!("  {base:#014x} protect {protect:#x}"), *bytes, &phase_of_allocation(*base));
        }
        let mut images: Vec<(String, usize)> = image_written
            .into_iter()
            .map(|(base, bytes)| (crate::sys::module_name(base).unwrap_or_else(|| format!("{base:#x}")), bytes))
            .collect();
        images.sort_by(|a, b| b.1.cmp(&a.1));
        line("images: writable and copy-on-write pages", images.iter().map(|i| i.1).sum(), "");
        for (name, bytes) in images.iter().take(10) {
            line(&format!("  {name}"), *bytes, "");
        }
        let mut mapped: Vec<(String, usize)> = mapped_written.into_iter().collect();
        mapped.sort_by(|a, b| b.1.cmp(&a.1));
        if !mapped.is_empty() {
            line("mapped files: writable pages", mapped.iter().map(|i| i.1).sum(), "");
            for (name, bytes) in mapped.iter().take(5) {
                line(&format!("  {name}"), *bytes, "");
            }
        }
        let sections_total: usize = sections.values().sum();
        line("pagefile-backed sections (shared, not private)", sections_total, &format!("in {} views", sections.len()));
        let rust = crate::heapprof::live();
        if rust > 0 {
            line("of the process heap: Rust's live allocations", rust, &format!("peak {}", mb(crate::heapprof::peak()).trim()));
        }
    }
}

#[cfg(windows)]
pub use imp::{mark, on, report};

#[cfg(not(windows))]
pub fn on() -> bool {
    false
}
#[cfg(not(windows))]
pub fn mark(_: &str) {}
#[cfg(not(windows))]
pub fn report(_: &str) {}

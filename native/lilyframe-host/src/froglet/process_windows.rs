//! What a page's std.system and `froglight --scalpel-proc` read of Windows' processes (moved from FrogLight's
//! `proc_server.rs`, 2026-12-05, unchanged but for `State::exclude_self`): NtQuerySystemInformation for the table, a
//! process's executable (QueryFullProcessImageNameW) and command line (NtQueryInformationProcess,
//! ProcessCommandLineInformation) read once for each pid and creation time, the GPU Process Memory and GPU Engine
//! counters (PDH, raw values), the display adapters on PCI (SetupAPI).
//! Read-only: every process is opened with PROCESS_QUERY_LIMITED_INFORMATION and nothing more (std.system is class A:
//! no right that reads a process's memory). The JS bridge among a process's modules, which needs VM_READ, stays in
//! FrogLight's own `--scalpel-proc` helper (`froglight/src/proc_server.rs`), which std.system never reaches.

use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Write as _;

type Handle = *mut c_void;

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum: u16,
    buffer: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FileTime {
    low: u32,
    high: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PdhRawCounter {
    status: u32,
    time: FileTime,
    first: i64,
    second: i64,
    multi: u32,
}

#[repr(C)]
struct PdhRawItem {
    name: *const u16,
    raw: PdhRawCounter,
}

#[repr(C)]
struct DevInfoData {
    size: u32,
    class: [u8; 16],
    instance: u32,
    reserved: usize,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, buffer: *mut c_void, length: u32, returned: *mut u32) -> i32;
    fn NtQueryInformationProcess(process: Handle, class: u32, buffer: *mut c_void, length: u32, returned: *mut u32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, size: *mut u32) -> i32;
}

#[link(name = "pdh")]
unsafe extern "system" {
    fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> u32;
    fn PdhAddEnglishCounterW(query: isize, path: *const u16, user: usize, counter: *mut isize) -> u32;
    fn PdhCollectQueryData(query: isize) -> u32;
    fn PdhGetRawCounterArrayW(counter: isize, size: *mut u32, count: *mut u32, items: *mut PdhRawItem) -> u32;
    fn PdhCloseQuery(query: isize) -> u32;
}

#[link(name = "setupapi")]
unsafe extern "system" {
    fn SetupDiGetClassDevsW(class: *const [u8; 16], enumerator: *const u16, parent: Handle, flags: u32) -> isize;
    fn SetupDiEnumDeviceInfo(set: isize, index: u32, data: *mut DevInfoData) -> i32;
    fn SetupDiGetDeviceInstanceIdW(set: isize, data: *mut DevInfoData, id: *mut u16, size: u32, needed: *mut u32) -> i32;
    fn SetupDiGetDeviceRegistryPropertyW(
        set: isize,
        data: *mut DevInfoData,
        property: u32,
        kind: *mut u32,
        buffer: *mut u8,
        size: u32,
        needed: *mut u32,
    ) -> i32;
    fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
}

const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PDH_MORE_DATA: u32 = 0x8000_07D2;

/// A string of the system's UTF-16, its tabs and line ends made spaces (they separate the table's fields and lines).
fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(units).replace(['\t', '\r', '\n'], " ")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The words until the first NUL.
fn until_nul(units: &[u16]) -> &[u16] {
    &units[..units.iter().position(|&u| u == 0).unwrap_or(units.len())]
}

struct Open(Handle);
impl Open {
    fn new(access: u32, pid: u32) -> Option<Open> {
        // SAFETY: OpenProcess takes any pid; a null handle is a refusal.
        let h = unsafe { OpenProcess(access, 0, pid) };
        (!h.is_null()).then_some(Open(h))
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: a handle OpenProcess gave, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// A process's executable's path and command line, empty where Windows refuses them (another user's, a protected one).
fn identity(pid: u32) -> (String, String) {
    let Some(process) = Open::new(PROCESS_QUERY_LIMITED_INFORMATION, pid) else {
        return (String::new(), String::new());
    };
    let mut exe = vec![0u16; 1024];
    let mut size = exe.len() as u32;
    // SAFETY: a buffer of `size` words.
    let exe = if unsafe { QueryFullProcessImageNameW(process.0, 0, exe.as_mut_ptr(), &mut size) } != 0 {
        text(&exe[..size as usize])
    } else {
        String::new()
    };
    let mut buffer: Vec<u64> = vec![0; 512];
    let mut command = String::new();
    for _ in 0..4 {
        let mut returned = 0u32;
        let bytes = (buffer.len() * 8) as u32;
        // SAFETY: ProcessCommandLineInformation (60) writes a UNICODE_STRING and its words into the buffer.
        let status = unsafe { NtQueryInformationProcess(process.0, 60, buffer.as_mut_ptr().cast(), bytes, &mut returned) };
        if status == STATUS_INFO_LENGTH_MISMATCH && returned > bytes {
            buffer = vec![0; (returned as usize).div_ceil(8) + 1];
            continue;
        }
        if status >= 0 {
            // SAFETY: the buffer starts with the UNICODE_STRING, its words in the same buffer.
            let s = unsafe { &*(buffer.as_ptr() as *const UnicodeString) };
            if !s.buffer.is_null() && s.length > 0 {
                // SAFETY: `length` bytes at `buffer`, inside what NtQueryInformationProcess wrote.
                let units = unsafe { std::slice::from_raw_parts(s.buffer, s.length as usize / 2) };
                command = text(units);
            }
        }
        break;
    }
    (exe, command)
}

/// One PDH query of one counter path (wildcard instances, the English names whatever the system's language).
struct Counter {
    query: isize,
    counter: isize,
}

impl Drop for Counter {
    fn drop(&mut self) {
        // SAFETY: the query PdhOpenQueryW made, closed once (its counter with it).
        unsafe { PdhCloseQuery(self.query) };
    }
}

impl Counter {
    fn new(path: &str) -> Option<Counter> {
        let mut query = 0isize;
        let mut counter = 0isize;
        // SAFETY: out-parameters PDH fills; the path is NUL-terminated.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
        }
        Some(Counter { query, counter })
    }

    /// Each instance's name and raw value, collected now.
    fn read(&self, each: &mut dyn FnMut(&[u16], i64)) {
        // SAFETY: a query PdhOpenQueryW made; the array is read into a buffer of the size PDH asked for.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return;
            }
            let mut buffer: Vec<u64> = Vec::new();
            for _ in 0..4 {
                let mut size = (buffer.len() * 8) as u32;
                let mut count = 0u32;
                let items = if buffer.is_empty() { std::ptr::null_mut() } else { buffer.as_mut_ptr() as *mut PdhRawItem };
                let status = PdhGetRawCounterArrayW(self.counter, &mut size, &mut count, items);
                if status == PDH_MORE_DATA {
                    buffer = vec![0; (size as usize).div_ceil(8) + 1];
                    continue;
                }
                if status != 0 || items.is_null() {
                    return;
                }
                for i in 0..count as usize {
                    let item = &*items.add(i);
                    if item.name.is_null() {
                        continue;
                    }
                    let mut n = 0;
                    while *item.name.add(n) != 0 {
                        n += 1;
                    }
                    each(std::slice::from_raw_parts(item.name, n), item.raw.first);
                }
                return;
            }
        }
    }
}

/// Pays PDH's first counter on a thread of its own, once a process: called when a page is granted std.system, before
/// its first read. The first `PdhAddEnglishCounterW` of a process loads the system's counter names and their
/// providers (340 ms of Scalpel's first read, on the thread that draws; 530 to 670 ms in a process that loaded nothing
/// yet: this machine, 2026-12-17); every counter after it is made in under 3 ms, the first one's query closed or not.
/// PDH serializes the two: a read that comes before this is done waits for what is left of it, never longer than it
/// waited without it.
pub fn warm() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // (No thread to be had: the first read pays it, as before.)
        let _ = std::thread::Builder::new()
            .name("std.system counters".into())
            .spawn(|| drop(Counter::new(r"\GPU Process Memory(*)\Dedicated Usage")));
    });
}

/// "pid_1234_…" → 1234.
fn instance_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("pid_")?;
    let end = rest.find('_')?;
    rest[..end].parse().ok()
}

pub struct State {
    /// Whether this process and its children are left out (`froglight --scalpel-proc`, as the PowerShell left out its
    /// own); a page's std.system reads them too (Scalpel's own window is one of the trees it lists).
    pub exclude_self: bool,
    /// Executable and command line by pid and creation time (a pid taken again is another process).
    known: HashMap<(u32, i64), (String, String)>,
    dedicated: Option<Option<Counter>>,
    shared: Option<Option<Counter>>,
    committed: Option<Option<Counter>>,
    adapter_dedicated: Option<Option<Counter>>,
    adapter_shared: Option<Option<Counter>>,
    engines: Option<Option<Counter>>,
    /// The size, in 8-byte words, the last table read needed (its buffer is not kept between reads).
    table_words: usize,
}

impl Default for State {
    fn default() -> State {
        State {
            exclude_self: true,
            known: HashMap::new(),
            dedicated: None,
            shared: None,
            committed: None,
            adapter_dedicated: None,
            adapter_shared: None,
            engines: None,
            table_words: 1 << 17,
        }
    }
}

impl State {
    /// A reader that lists this process and its children too (a page's std.system: Scalpel's own window is a tree).
    pub fn including_self() -> State {
        State { exclude_self: false, ..State::default() }
    }

    /// The table now, a line a process, tab-separated: pid, parent, creation FILETIME, CPU time (user and kernel,
    /// 100 ns), working set, private bytes, private working set, threads, name, executable's path, command line.
    pub fn processes(&mut self, out: &mut String) {
        // The buffer lives for this read only (2 to 4 MB on a busy machine, given back between reads); its size is kept.
        let mut table: Vec<u64> = vec![0; self.table_words];
        loop {
            let mut returned = 0u32;
            let bytes = (table.len() * 8) as u32;
            // SAFETY: SystemProcessInformation (5) into a buffer of `bytes`.
            let status = unsafe { NtQuerySystemInformation(5, table.as_mut_ptr().cast(), bytes, &mut returned) };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                let want = (returned.max(bytes) as usize) * 5 / 4;
                self.table_words = want.div_ceil(8);
                table = vec![0; self.table_words];
                continue;
            }
            if status < 0 {
                return;
            }
            break;
        }
        let me = unsafe { GetCurrentProcessId() };
        let base = table.as_ptr() as *const u8;
        let end = table.len() * 8;
        let mut seen: HashMap<(u32, i64), (String, String)> = HashMap::with_capacity(self.known.len() + 16);
        let mut at = 0usize;
        loop {
            if at + 208 > end {
                break;
            }
            // SAFETY: SYSTEM_PROCESS_INFORMATION's fields at their x64 offsets, inside the entry the system wrote.
            let (next, threads, private_ws, created, user, kernel, name, pid, ppid, ws, private) = unsafe {
                let p = base.add(at);
                let rd32 = |o: usize| (p.add(o) as *const u32).read_unaligned();
                let rd64 = |o: usize| (p.add(o) as *const i64).read_unaligned();
                let rdsz = |o: usize| (p.add(o) as *const usize).read_unaligned();
                let name_len = (p.add(56) as *const u16).read_unaligned() as usize / 2;
                let name_ptr = (p.add(64) as *const *const u16).read_unaligned();
                let name = if name_ptr.is_null() || name_len == 0 {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(name_ptr, name_len).to_vec()
                };
                // (WorkingSetPrivateSize at 8, since Windows Vista: the private pages in RAM now.)
                (rd32(0), rd32(4), rd64(8), rd64(32), rd64(40), rd64(48), name, rdsz(80) as u32, rdsz(88) as u32, rdsz(144), rdsz(200))
            };
            if !self.exclude_self || (pid != me && ppid != me) {
                let key = (pid, created);
                let identity = match self.known.remove(&key) {
                    Some(v) => v,
                    None if pid == 0 || pid == 4 => (String::new(), String::new()),
                    None => identity(pid),
                };
                let name = if !name.is_empty() {
                    text(&name)
                } else if pid == 0 {
                    "System Idle Process".to_string()
                } else {
                    "System".to_string()
                };
                let cpu = (user.max(0) as u64) + (kernel.max(0) as u64);
                let _ = writeln!(
                    out,
                    "{pid}\t{ppid}\t{}\t{cpu}\t{ws}\t{private}\t{}\t{threads}\t{name}\t{}\t{}",
                    created.max(0),
                    private_ws.max(-1),
                    identity.0,
                    identity.1
                );
                seen.insert(key, identity);
            }
            if next == 0 {
                break;
            }
            at += next as usize;
        }
        self.known = seen;
    }

    pub fn gpu(&mut self, out: &mut String) {
        let dedicated = self.dedicated.get_or_insert_with(|| Counter::new(r"\GPU Process Memory(*)\Dedicated Usage"));
        let mut by_name: Vec<(String, i64, i64)> = Vec::new();
        if let Some(c) = dedicated {
            c.read(&mut |name, v| by_name.push((String::from_utf16_lossy(name), v, 0)));
        }
        let shared = self.shared.get_or_insert_with(|| Counter::new(r"\GPU Process Memory(*)\Shared Usage"));
        if let Some(c) = shared {
            let index: HashMap<String, usize> = by_name.iter().enumerate().map(|(i, e)| (e.0.clone(), i)).collect();
            c.read(&mut |name, v| {
                let name = String::from_utf16_lossy(name);
                match index.get(&name) {
                    Some(&i) => by_name[i].2 = v,
                    None => by_name.push((name, 0, v)),
                }
            });
        }
        for (name, dedicated, shared) in by_name {
            if let Some(pid) = instance_pid(&name) {
                let _ = writeln!(out, "{pid} {} {}", dedicated.max(0), shared.max(0));
            }
        }
    }

    /// std.system's GPU memory, a line each: `<pid> <dedicated> <shared> <committed>` for a process (summed over its
    /// adapters), then `adapter <dedicated> <shared>` for every adapter together. A process's Dedicated and Shared
    /// Usage count every allocation it references, other processes' shared ones and one opened many times included,
    /// so they can pass the adapter's whole memory; its Total Committed is what it allocated itself.
    pub fn gpu_memory(&mut self, out: &mut String) {
        let mut by_pid: HashMap<u32, [i64; 3]> = HashMap::new();
        let paths = [
            (r"\GPU Process Memory(*)\Dedicated Usage", 0usize),
            (r"\GPU Process Memory(*)\Shared Usage", 1),
            (r"\GPU Process Memory(*)\Total Committed", 2),
        ];
        for (path, column) in paths {
            let slot = match column {
                0 => &mut self.dedicated,
                1 => &mut self.shared,
                _ => &mut self.committed,
            };
            if let Some(c) = slot.get_or_insert_with(|| Counter::new(path)) {
                c.read(&mut |name, v| {
                    if let Some(pid) = instance_pid(&String::from_utf16_lossy(name)) {
                        by_pid.entry(pid).or_default()[column] += v.max(0);
                    }
                });
            }
        }
        let mut pids: Vec<_> = by_pid.into_iter().collect();
        pids.sort_unstable_by_key(|(pid, _)| *pid);
        for (pid, [dedicated, shared, committed]) in pids {
            let _ = writeln!(out, "{pid} {dedicated} {shared} {committed}");
        }
        let mut adapter = [-1i64; 2];
        for (i, slot) in [&mut self.adapter_dedicated, &mut self.adapter_shared].into_iter().enumerate() {
            let path = if i == 0 { r"\GPU Adapter Memory(*)\Dedicated Usage" } else { r"\GPU Adapter Memory(*)\Shared Usage" };
            if let Some(c) = slot.get_or_insert_with(|| Counter::new(path)) {
                c.read(&mut |_, v| adapter[i] = adapter[i].max(0) + v.max(0));
            }
        }
        if adapter[0] >= 0 || adapter[1] >= 0 {
            let _ = writeln!(out, "adapter {} {}", adapter[0].max(0), adapter[1].max(0));
        }
    }

    pub fn engines(&mut self, out: &mut String) {
        let engines = self.engines.get_or_insert_with(|| Counter::new(r"\GPU Engine(*)\Running Time"));
        if let Some(c) = engines {
            c.read(&mut |name, v| {
                let name = String::from_utf16_lossy(name);
                if v > 0 && name.ends_with("_engtype_3D") {
                    if let Some(pid) = instance_pid(&name) {
                        let _ = writeln!(out, "{pid} {v}");
                    }
                }
            });
        }
    }
}

/// Whether a process is running (one Windows refuses to open is said to run: it is there).
pub fn running(pid: u32) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
        fn GetLastError() -> u32;
    }
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: u32 = 5;
    match Open::new(PROCESS_QUERY_LIMITED_INFORMATION, pid) {
        Some(process) => {
            let mut code = 0u32;
            // SAFETY: a handle opened above, an out-parameter.
            let read = unsafe { GetExitCodeProcess(process.0, &mut code) };
            read != 0 && code == STILL_ACTIVE
        }
        None => {
            // SAFETY: the last error of the OpenProcess above, on this thread.
            let error = unsafe { GetLastError() };
            error == ERROR_ACCESS_DENIED
        }
    }
}

/// The display adapters on PCI, by their device description.
pub fn machine(out: &mut String) {
    // GUID_DEVCLASS_DISPLAY {4d36e968-e325-11ce-bfc1-08002be10318}, as its bytes.
    const DISPLAY: [u8; 16] = [0x68, 0xe9, 0x36, 0x4d, 0x25, 0xe3, 0xce, 0x11, 0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18];
    // SAFETY: DIGCF_PRESENT (2); the set is destroyed below.
    let set = unsafe { SetupDiGetClassDevsW(&DISPLAY, std::ptr::null(), std::ptr::null_mut(), 2) };
    if set == -1 {
        return;
    }
    for index in 0.. {
        let mut data = DevInfoData { size: size_of::<DevInfoData>() as u32, class: [0; 16], instance: 0, reserved: 0 };
        // SAFETY: the set above, a structure of its declared size.
        if unsafe { SetupDiEnumDeviceInfo(set, index, &mut data) } == 0 {
            break;
        }
        let mut id = [0u16; 512];
        let mut needed = 0u32;
        // SAFETY: a buffer of 512 words.
        if unsafe { SetupDiGetDeviceInstanceIdW(set, &mut data, id.as_mut_ptr(), 512, &mut needed) } == 0 {
            continue;
        }
        if !String::from_utf16_lossy(until_nul(&id)).to_ascii_uppercase().starts_with("PCI\\") {
            continue;
        }
        let mut desc = [0u16; 512];
        let mut kind = 0u32;
        // SAFETY: SPDRP_DEVICEDESC (0) into a buffer of 1024 bytes.
        if unsafe { SetupDiGetDeviceRegistryPropertyW(set, &mut data, 0, &mut kind, desc.as_mut_ptr().cast(), 1024, &mut needed) } == 0 {
            continue;
        }
        let name = text(until_nul(&desc));
        if !name.trim().is_empty() {
            let _ = writeln!(out, "gpu {}", name.trim());
        }
    }
    // SAFETY: the set made above.
    unsafe { SetupDiDestroyDeviceInfoList(set) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_this_process_parent_and_its_fields() {
        let mut state = State::default();
        let mut out = String::new();
        state.processes(&mut out);
        // This process is left out, as the PowerShell left out its own; the system is there.
        let me = std::process::id().to_string();
        // The eleven fields `processes` names: the private working set (since d1ce8375) between the private bytes and
        // the threads, the name ninth.
        let rows: Vec<Vec<&str>> = out.lines().map(|l| l.split('\t').collect()).collect();
        assert!(rows.len() > 5);
        assert!(rows.iter().all(|r| r.len() == 11), "{:?}", rows.iter().find(|r| r.len() != 11));
        assert!(rows.iter().all(|r| r[6].parse::<i64>().is_ok_and(|v| v >= -1)), "the private working set, or -1");
        assert!(!rows.iter().any(|r| r[0] == me));
        assert!(rows.iter().any(|r| r[0] == "4" && r[8] == "System"));
        // A second read takes the identities it kept: the same lines for the processes that stayed.
        let mut again = String::new();
        state.processes(&mut again);
        assert!(again.lines().count() > 5);
    }

    /// The warm-up is asked for by every page granted std.system: once a process whatever the number of calls, and the
    /// counters made after it (here while it may still run: PDH has the two wait for each other) read as before.
    #[test]
    fn the_counters_read_after_the_warm_up() {
        for _ in 0..3 {
            warm();
        }
        let mut state = State::default();
        let (mut first, mut again) = (String::new(), String::new());
        state.gpu_memory(&mut first);
        state.gpu_memory(&mut again);
        // (A machine without the GPU counters answers nothing, both times.)
        assert_eq!(first.is_empty(), again.is_empty(), "{first:?} then {again:?}");
        assert!(first.lines().all(|l| l.split(' ').count() >= 3), "{first}");
    }

    #[test]
    fn instance_names_give_their_pid() {
        assert_eq!(instance_pid("pid_1234_luid_0x00000000_0x0000D1C2_phys_0"), Some(1234));
        assert_eq!(instance_pid("pid_77_luid_0x0_0x1_phys_0_eng_0_engtype_3D"), Some(77));
        assert_eq!(instance_pid("_Total"), None);
    }
}

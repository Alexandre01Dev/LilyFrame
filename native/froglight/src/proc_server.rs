// froglight --scalpel-proc: what scalpel reads of the machine's processes on Windows, answered by this executable
// instead of a PowerShell kept open (tools/scalpel-proc.cjs). The PowerShell held 100 to 125 MB of private bytes for the
// window's whole life (.NET, CIM, its formatting), more than the window and its page together; this holds 10 to 11 MB,
// about 7.5 of them PDH's once the GPU counters are first asked for.
//
// The same requests and the same answers, so that scalpel-proc's parsers read them unchanged: a request a line,
// "<id> <verb> <argument>", its answer ended by a line "<<end id>>". The verbs:
//   processes  the process table, a line a process, tab-separated: pid, parent, creation FILETIME, CPU time (user and
//              kernel, 100 ns), working set, private bytes, threads, name, executable's path, command line (its tabs and
//              line ends made spaces). This process and its children are left out, as the PowerShell left out its own.
//              NtQuerySystemInformation for the table; a process's executable (QueryFullProcessImageNameW) and command
//              line (NtQueryInformationProcess, ProcessCommandLineInformation) read once for each pid and creation time.
//   gpu        "pid dedicated shared" for each instance of the GPU Process Memory counters (PDH, raw values).
//   engines    "pid running-time" for each 3D engine of the GPU Engine counters that ran (100 ns, raw values).
//   modules    for each pid of the comma-separated list that maps the JS bridge: "p<pid>" then "n<path>".
//   machine    "gpu <name>" for each display adapter on PCI (SetupAPI's device description).
// An unknown verb, or one that fails, answers nothing before its end line. Ends when its input does.

#[cfg(windows)]
pub fn run() -> ! {
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut state = win::State::default();
    let mut line = String::new();
    let mut input = stdin.lock();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let request = line.trim_end_matches(['\r', '\n']).trim_start_matches('\u{feff}');
        let mut parts = request.splitn(3, ' ');
        let id = parts.next().unwrap_or("");
        let verb = parts.next().unwrap_or("");
        let argument = parts.next().unwrap_or("");
        let mut answer = String::new();
        match verb {
            "processes" => state.processes(&mut answer),
            "gpu" => state.gpu(&mut answer),
            "engines" => state.engines(&mut answer),
            "modules" => win::modules(argument, &mut answer),
            "machine" => win::machine(&mut answer),
            _ => {}
        }
        answer.push_str("<<end ");
        answer.push_str(id);
        answer.push_str(">>\n");
        let mut out = stdout.lock();
        if out.write_all(answer.as_bytes()).and_then(|_| out.flush()).is_err() {
            break;
        }
    }
    std::process::exit(0);
}

#[cfg(not(windows))]
pub fn run() -> ! {
    eprintln!("froglight: --scalpel-proc is for Windows (scalpel reads /proc on Linux, ps and footprint on macOS)");
    std::process::exit(64);
}

#[cfg(windows)]
mod win {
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
        fn K32EnumProcessModulesEx(process: Handle, modules: *mut Handle, cb: u32, needed: *mut u32, filter: u32) -> i32;
        fn K32GetModuleBaseNameW(process: Handle, module: Handle, name: *mut u16, size: u32) -> u32;
        fn K32GetModuleFileNameExW(process: Handle, module: Handle, name: *mut u16, size: u32) -> u32;
    }

    #[link(name = "pdh")]
    unsafe extern "system" {
        fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> u32;
        fn PdhAddEnglishCounterW(query: isize, path: *const u16, user: usize, counter: *mut isize) -> u32;
        fn PdhCollectQueryData(query: isize) -> u32;
        fn PdhGetRawCounterArrayW(counter: isize, size: *mut u32, count: *mut u32, items: *mut PdhRawItem) -> u32;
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
    const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    const PROCESS_VM_READ: u32 = 0x0010;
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

    /// "pid_1234_…" → 1234.
    fn instance_pid(name: &str) -> Option<u32> {
        let rest = name.strip_prefix("pid_")?;
        let end = rest.find('_')?;
        rest[..end].parse().ok()
    }

    #[derive(Default)]
    pub struct State {
        /// Executable and command line by pid and creation time (a pid taken again is another process).
        known: HashMap<(u32, i64), (String, String)>,
        dedicated: Option<Option<Counter>>,
        shared: Option<Option<Counter>>,
        engines: Option<Option<Counter>>,
        table: Vec<u64>,
    }

    impl State {
        pub fn processes(&mut self, out: &mut String) {
            if self.table.is_empty() {
                self.table = vec![0; 1 << 17];
            }
            loop {
                let mut returned = 0u32;
                let bytes = (self.table.len() * 8) as u32;
                // SAFETY: SystemProcessInformation (5) into a buffer of `bytes`.
                let status = unsafe { NtQuerySystemInformation(5, self.table.as_mut_ptr().cast(), bytes, &mut returned) };
                if status == STATUS_INFO_LENGTH_MISMATCH {
                    let want = (returned.max(bytes) as usize) * 5 / 4;
                    self.table = vec![0; want.div_ceil(8)];
                    continue;
                }
                if status < 0 {
                    return;
                }
                break;
            }
            let me = unsafe { GetCurrentProcessId() };
            let base = self.table.as_ptr() as *const u8;
            let end = self.table.len() * 8;
            let mut seen: HashMap<(u32, i64), (String, String)> = HashMap::with_capacity(self.known.len() + 16);
            let mut at = 0usize;
            loop {
                if at + 208 > end {
                    break;
                }
                // SAFETY: SYSTEM_PROCESS_INFORMATION's fields at their x64 offsets, inside the entry the system wrote.
                let (next, threads, created, user, kernel, name, pid, ppid, ws, private) = unsafe {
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
                    (rd32(0), rd32(4), rd64(32), rd64(40), rd64(48), name, rdsz(80) as u32, rdsz(88) as u32, rdsz(144), rdsz(200))
                };
                if pid != me && ppid != me {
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
                        "{pid}\t{ppid}\t{}\t{cpu}\t{ws}\t{private}\t{threads}\t{name}\t{}\t{}",
                        created.max(0),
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

    /// The JS bridge in each listed process's modules.
    pub fn modules(list: &str, out: &mut String) {
        for pid in list.split(',').filter_map(|s| s.trim().parse::<u32>().ok()) {
            let Some(process) = Open::new(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, pid) else { continue };
            let mut handles: Vec<Handle> = vec![std::ptr::null_mut(); 1024];
            let mut needed = 0u32;
            for _ in 0..3 {
                let cb = (handles.len() * size_of::<Handle>()) as u32;
                // SAFETY: an array of `cb` bytes; LIST_MODULES_ALL (3) for 32- and 64-bit modules.
                if unsafe { K32EnumProcessModulesEx(process.0, handles.as_mut_ptr(), cb, &mut needed, 3) } == 0 {
                    needed = 0;
                    break;
                }
                if needed <= cb {
                    break;
                }
                handles = vec![std::ptr::null_mut(); needed as usize / size_of::<Handle>() + 16];
            }
            let count = (needed as usize / size_of::<Handle>()).min(handles.len());
            for &m in &handles[..count] {
                let mut name = [0u16; 260];
                // SAFETY: a module of that process, a buffer of 260 words.
                let n = unsafe { K32GetModuleBaseNameW(process.0, m, name.as_mut_ptr(), 260) } as usize;
                let base = String::from_utf16_lossy(&name[..n]).to_ascii_lowercase();
                if !(base.starts_with("lilyframe_jsbridge") || base.starts_with("liblilyframe_jsbridge")) {
                    continue;
                }
                let mut path = vec![0u16; 1024];
                // SAFETY: as above, 1024 words.
                let n = unsafe { K32GetModuleFileNameExW(process.0, m, path.as_mut_ptr(), 1024) } as usize;
                let _ = writeln!(out, "p{pid}");
                let _ = writeln!(out, "n{}", text(&path[..n]));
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
            let rows: Vec<Vec<&str>> = out.lines().map(|l| l.split('\t').collect()).collect();
            assert!(rows.len() > 5);
            assert!(rows.iter().all(|r| r.len() == 10));
            assert!(!rows.iter().any(|r| r[0] == me));
            assert!(rows.iter().any(|r| r[0] == "4" && r[7] == "System"));
            // A second read takes the identities it kept: the same lines for the processes that stayed.
            let mut again = String::new();
            state.processes(&mut again);
            assert!(again.lines().count() > 5);
        }

        #[test]
        fn instance_names_give_their_pid() {
            assert_eq!(instance_pid("pid_1234_luid_0x00000000_0x0000D1C2_phys_0"), Some(1234));
            assert_eq!(instance_pid("pid_77_luid_0x0_0x1_phys_0_eng_0_engtype_3D"), Some(77));
            assert_eq!(instance_pid("_Total"), None);
        }

        #[test]
        fn modules_of_a_process_without_the_bridge_are_nothing() {
            let mut out = String::new();
            modules(&std::process::id().to_string(), &mut out);
            assert_eq!(out, "");
        }
    }
}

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
            "modules" => modules(argument, &mut answer),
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

/// The reader itself is lilyframe-host's (`froglet/process_windows.rs`), which a page's std.system shares.
#[cfg(windows)]
use lilyframe_host::froglet::process_windows as win;

/// The JS bridge in each listed process's modules. Here and not in lilyframe-host's `process_windows.rs`: listing a
/// process's modules needs a handle that may read its memory (PROCESS_VM_READ), which std.system never opens.
#[cfg(windows)]
fn modules(list: &str, out: &mut String) {
    use std::ffi::c_void;
    use std::fmt::Write as _;
    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn K32EnumProcessModulesEx(process: Handle, modules: *mut Handle, cb: u32, needed: *mut u32, filter: u32) -> i32;
        fn K32GetModuleBaseNameW(process: Handle, module: Handle, name: *mut u16, size: u32) -> u32;
        fn K32GetModuleFileNameExW(process: Handle, module: Handle, name: *mut u16, size: u32) -> u32;
    }
    const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    const PROCESS_VM_READ: u32 = 0x0010;
    struct Open(Handle);
    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: a handle OpenProcess gave, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
    for pid in list.split(',').filter_map(|s| s.trim().parse::<u32>().ok()) {
        // SAFETY: OpenProcess takes any pid; a null handle is a refusal.
        let h = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) };
        if h.is_null() {
            continue;
        }
        let process = Open(h);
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
            let base = String::from_utf16_lossy(&name[..n.min(260)]).to_ascii_lowercase();
            if !(base.starts_with("lilyframe_jsbridge") || base.starts_with("liblilyframe_jsbridge")) {
                continue;
            }
            let mut path = vec![0u16; 1024];
            // SAFETY: as above, 1024 words.
            let n = unsafe { K32GetModuleFileNameExW(process.0, m, path.as_mut_ptr(), 1024) } as usize;
            let text = String::from_utf16_lossy(&path[..n.min(1024)]).replace(['\t', '\r', '\n'], " ");
            let _ = writeln!(out, "p{pid}");
            let _ = writeln!(out, "n{text}");
        }
    }
}

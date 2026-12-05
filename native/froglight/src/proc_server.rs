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

/// The reader itself is lilyframe-host's (`froglet/process_windows.rs`), which a page's std.system shares.
#[cfg(windows)]
use lilyframe_host::froglet::process_windows as win;

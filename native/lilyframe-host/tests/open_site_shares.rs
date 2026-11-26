//! S-1 of the check of main after the merge of 26/11: `lfh_view_open_site` asked `is_dir` of its folder before refusing
//! anything, so `\\192.0.2.1\share` contacted the server (SMB, maybe NTLM with the user's credentials) and answered
//! LFH_OPEN_FAILED after 21 s. A share, a device path or a drive mapped to a share is now refused by its text (and the
//! system's table of drives) before the file system is asked: LFH_INVALID_ARGUMENT, at once.
//!
//! Timed in a fresh process (this test run again with `LFH_SHARES_CHILD`): a process that already tried a server may
//! answer from the system's cache.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// Folders that name a share or a device, in every spelling (TEST-NET-1: a dead address, 21 s to give up on).
const SHARES: [&str; 8] = [
    r"\\192.0.2.1\share",
    "//192.0.2.1/share",
    r"\/192.0.2.1\share",
    r"\??\UNC\192.0.2.1\share",
    r"\\?\UNC\192.0.2.1\share",
    r"\\.\UNC\192.0.2.1\share",
    "/??/UNC/192.0.2.1/share",
    r"\\192.0.2.1\c$\site",
];

#[test]
fn a_share_is_refused_by_its_name_before_anything_is_asked_of_it() {
    if !cfg!(windows) {
        return;
    }
    if std::env::var_os("LFH_SHARES_CHILD").is_some() {
        for folder in SHARES {
            let started = std::time::Instant::now();
            let (status, view) = Options::new(folder, "index.html", None, "").open();
            println!("SHARE {folder} {status} {} ms", started.elapsed().as_millis());
            assert!(view.is_null());
        }
        return;
    }
    let started = std::time::Instant::now();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_share_is_refused_by_its_name_before_anything_is_asked_of_it", "--nocapture", "--test-threads=1"])
        .env("LFH_SHARES_CHILD", "1")
        .output()
        .expect("the test run again");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    for folder in SHARES {
        let line = text.lines().find_map(|l| l.split_once(&format!("SHARE {folder} ")).map(|p| p.1.to_string())).unwrap_or_else(|| panic!("{folder}: {text}"));
        let (status, ms) = line.split_once(' ').unwrap();
        assert_eq!(status.parse::<u32>().unwrap(), LFH_INVALID_ARGUMENT, "{folder}");
        assert!(ms.trim_end_matches(" ms").parse::<u128>().unwrap() < 1000, "{folder}: {ms}: the server was contacted");
    }
    // The whole child (its start included) well under a server's time out.
    assert!(started.elapsed().as_secs() < 15, "{:?}", started.elapsed());
    // A folder of this machine that is not there is still a failed open, not a bad argument.
    let missing = std::env::temp_dir().join(format!("lfh-no-such-site-{}", std::process::id()));
    assert_eq!(Options::new(&missing.to_string_lossy(), "index.html", None, "").open().0, LFH_OPEN_FAILED);
}

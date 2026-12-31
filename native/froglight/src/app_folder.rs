//! The folder an application's files are unpacked in while it runs (aot.rs), in the system's temporary folder.
//! Windows removes no library that is loaded: the folder of an application with native code outlives it, and the next one to start takes it away.

#[cfg(windows)]
use lilyframe_host::froglet::process_windows::running;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

const NAME: &str = "froglight-app.";

/// A new folder, this user's own (private_dir.rs). Its name has the time in it: Windows gives a process's number again, and
/// the folder an earlier one left may still be there.
pub fn make() -> Option<PathBuf> {
    (0..8).find_map(|_| {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let dir = std::env::temp_dir().join(crate::private_dir::temporary_name(&format!("{NAME}{time:x}")));
        (dir.symlink_metadata().is_err() && crate::private_dir::claim(&dir)).then_some(dir)
    })
}

/// Takes away, on a thread of its own, what earlier applications left.
#[cfg(windows)]
pub fn clean() {
    let _ = std::thread::Builder::new().name("old folders".into()).spawn(|| clean_in(&std::env::temp_dir()));
}

#[cfg(windows)]
fn clean_in(temp: &Path) {
    let Ok(entries) = std::fs::read_dir(temp) else { return };
    for entry in entries.flatten() {
        // A link is no folder here, and is left. So is a folder whose number a process has now, be it another one: it waits for a later start.
        if entry.file_type().is_ok_and(|t| t.is_dir()) && entry.file_name().to_str().and_then(maker).is_some_and(|process| !running(process)) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// The number of the process that made a folder of ours, from its name: `froglight-app.<time>.<process>-<thread>-<n>.tmp`,
/// or without the time, as before.
#[cfg(windows)]
fn maker(name: &str) -> Option<u32> {
    let made = name.strip_prefix(NAME)?.strip_suffix(".tmp")?;
    let made = made.split_once('.').map_or(made, |(_, rest)| rest);
    made.split_once('-')?.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_folders_of_a_process_have_two_names() {
        let (a, b) = (make().unwrap(), make().unwrap());
        assert!(a != b && a.is_dir() && b.is_dir());
        for dir in [a, b] {
            crate::private_dir::release(&dir);
            std::fs::remove_dir(&dir).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn what_is_left_is_taken_away_and_what_is_used_stays() {
        let mut ended = std::process::Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        ended.wait().unwrap();
        let (gone, here) = (ended.id(), std::process::id());
        let temp = std::env::temp_dir().join(crate::private_dir::temporary_name("clean-test"));
        let left = [format!("froglight-app.{gone}-61d62dd9-0.tmp"), format!("froglight-app.18f3ab.{gone}-61d62dd9-0.tmp")];
        let used = [format!("froglight-app.{here}-61d62dd9-0.tmp"), format!("froglight-app.18f3ab.{here}-61d62dd9-1.tmp")];
        let others = [format!("froglight-application.{gone}-61d62dd9-0.tmp"), format!("froglight-app.{gone}-61d62dd9-0"), "froglight-app.notes.tmp".to_owned()];
        for name in left.iter().chain(&used).chain(&others) {
            std::fs::create_dir_all(temp.join(name).join(".lily/froglet")).unwrap();
            std::fs::write(temp.join(name).join(".lily/froglet/app.dll"), name).unwrap();
        }
        clean_in(&temp);
        assert!(left.iter().all(|name| !temp.join(name).exists()));
        assert!(used.iter().chain(&others).all(|name| std::fs::read_to_string(temp.join(name).join(".lily/froglet/app.dll")).unwrap() == *name));
        std::fs::remove_dir_all(&temp).unwrap();
    }
}

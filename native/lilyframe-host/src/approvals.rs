//! The user's decisions on what an application's manifest asks for (`grants.rs`): an application installed by the user
//! (its project, named on the command line) asks for capabilities in its `froglet.fletproj`; the host asks the user at
//! its first start and keeps the answer here, for that folder and that exact request (a manifest asking for more is asked
//! again). A manifest is never a grant by itself, and a run that cannot ask (a capture, a hidden window) grants nothing.
//!
//! The decisions are in the user's own folder (`%LOCALAPPDATA%\LilyFrame\approvals.txt`, `$XDG_DATA_HOME` or
//! `~/.local/share/lilyframe` elsewhere; `LILYFRAME_APPROVALS` in its place for a test), one line each:
//! `<key> allow|refuse <folder>`, the key a digest of the folder and the request. (`deny` before 28 December 2026: off Windows,
//! where nothing asked then, nobody gave that answer, and the user is asked.)

use std::path::{Path, PathBuf};

/// The decisions' file (its folder is LilyFrame's own: `files::protected_folders`).
pub(crate) fn file() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LILYFRAME_APPROVALS").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(data_folder()?.join("approvals.txt"))
}

/// LilyFrame's folder of what it keeps for the user (the decisions, the folders chosen in the system's dialogs:
/// `remembered.rs`): `%LOCALAPPDATA%\LilyFrame` on Windows, `$XDG_DATA_HOME/lilyframe` or `~/.local/share/lilyframe`
/// elsewhere. No page reaches it (`files::protected_folders`).
pub(crate) fn data_folder() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty()).map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    }?;
    Some(base.join(if cfg!(windows) { "LilyFrame" } else { "lilyframe" }))
}

/// A digest of an application's folder (resolved, its case ignored) and words of its own: the key its lines are kept
/// by in LilyFrame's files (approvals.txt, chosen.txt).
pub(crate) fn app_key(app: &Path, words: &str) -> String {
    let folder = std::fs::canonicalize(app).unwrap_or_else(|_| app.to_path_buf());
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in folder.to_string_lossy().to_lowercase().bytes().chain([0u8]).chain(words.bytes()) {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// What the user decided for this application and this request: Some(true) allowed, Some(false) refused, None not asked.
pub fn decision(app: &Path, request: &str) -> Option<bool> {
    let text = std::fs::read_to_string(file()?).ok()?;
    let k = app_key(app, request);
    text.lines().rev().find_map(|line| {
        let mut words = line.split(' ');
        (words.next() == Some(k.as_str())).then(|| words.next()).flatten().filter(|&word| word != "deny" || DENY_WAS_ANSWERED).map(|word| word == "allow")
    })
}

/// Whether a refusal written `deny` was the user's.
const DENY_WAS_ANSWERED: bool = cfg!(windows);

/// Keeps the user's decision.
pub fn remember(app: &Path, request: &str, allow: bool) -> Result<(), String> {
    let path = file().ok_or("no folder for the user's decisions")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| e.to_string())?;
    writeln!(f, "{} {} {}", app_key(app, request), if allow { "allow" } else { "refuse" }, app.display()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decision_is_kept_for_that_folder_and_that_request_only() {
        let dir = std::env::temp_dir().join(format!("lf-approvals-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("approvals.txt");
        // SAFETY (edition 2024): this test alone reads the variable, set before.
        unsafe { std::env::set_var("LILYFRAME_APPROVALS", &file) };
        assert_eq!(decision(&dir, "fs, pty"), None);
        remember(&dir, "fs, pty", true).unwrap();
        assert_eq!(decision(&dir, "fs, pty"), Some(true));
        assert_eq!(decision(&dir, "fs, pty, clipboard-read"), None, "asking for more is asked again");
        assert_eq!(decision(&dir.join(".."), "fs, pty"), None, "another folder");
        remember(&dir, "fs, pty", false).unwrap();
        assert_eq!(decision(&dir, "fs, pty"), Some(false), "the last decision");
        // A refusal of before that no user gave, where nothing asked.
        std::fs::write(&file, format!("{} deny {}\n", app_key(&dir, "fs"), dir.display())).unwrap();
        assert_eq!(decision(&dir, "fs"), cfg!(windows).then_some(false));
        unsafe { std::env::remove_var("LILYFRAME_APPROVALS") };
        let _ = std::fs::remove_dir_all(&dir);
    }
}

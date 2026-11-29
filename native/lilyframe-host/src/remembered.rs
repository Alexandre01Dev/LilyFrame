//! What the user chose in an application's system dialogs, kept across its runs: the folders and the files a page with
//! `fs` was given there (`desktop::note_chosen`), granted to the application again when it starts again, as a sandboxed
//! macOS app keeps the security-scoped bookmarks of what the user picked in its open panel. A folder opened last week
//! from the dialog is in the app's Open Recent, and in limited access (`--folder-access limited`) the app could not
//! reach it any more without this. Only what the user chose is kept: never what a page asks for.
//!
//! The choices are in `chosen.txt` in LilyFrame's own folder (`approvals::data_folder`, beside the user's decisions,
//! which no page reaches: `files::protected_folders`; `LILYFRAME_CHOSEN` names the file in its place, for a test), one
//! line each: `<key> <path>`, the key a digest of the application's folder, the most recent last, `KEPT` an
//! application at most. Deleting the file forgets them all.
//!
//! A run keeps nothing until the host says whose choices they are (`keep_for`; FrogLight: a window the user sees, or
//! `LILYFRAME_CHOSEN` named).

use std::path::{Path, PathBuf};

/// How many choices an application keeps (the most recent).
pub const KEPT: usize = 32;

/// The application whose choices this run keeps (`keep_for`).
static APP: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// The words an application's key is made with in chosen.txt (`approvals::app_key`).
const WORDS: &str = "chosen in the system's dialogs";

/// The choices' file.
pub(crate) fn file() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LILYFRAME_CHOSEN").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(crate::approvals::data_folder()?.join("chosen.txt"))
}

/// From now on, what the user chooses in this run's dialogs is kept for `app` (its folder: the project's, or the
/// site's).
pub fn keep_for(app: &Path) {
    if let Ok(mut a) = APP.lock() {
        *a = Some(app.to_path_buf());
    }
}

/// The choices kept for `app`, the oldest first: those still there, as the system names them (links resolved), never
/// one of LilyFrame's own folders.
pub fn remembered(app: &Path) -> Vec<PathBuf> {
    let Some(text) = file().and_then(|f| std::fs::read_to_string(f).ok()) else { return Vec::new() };
    let key = crate::approvals::app_key(app, WORDS);
    let mut out = Vec::new();
    for (k, path) in text.lines().filter_map(|line| line.split_once(' ')) {
        if k != key || !Path::new(path).is_absolute() {
            continue;
        }
        let Ok(named) = std::fs::canonicalize(path) else { continue };
        if !crate::files::protected(&named) && !out.contains(&named) {
            out.push(named);
        }
    }
    out
}

/// A choice of the user's kept for the application `keep_for` named (nothing before it was named).
pub(crate) fn remember(path: &Path) {
    let Some(app) = APP.lock().ok().and_then(|a| a.clone()) else { return };
    if let Err(e) = remember_for(&app, path) {
        eprintln!("lilyframe: {}: not kept for the app's next start: {e}", crate::grants::display(path));
    }
}

/// `path` the most recent of `app`'s choices, the oldest beyond `KEPT` forgotten, the other applications' lines kept.
fn remember_for(app: &Path, path: &Path) -> Result<(), String> {
    let file = file().ok_or("no folder for LilyFrame's data")?;
    // (A path the file's lines cannot hold is not kept: one that is not Unicode, or that holds a line's end.)
    let Some(text) = path.to_str().filter(|t| !t.contains(['\n', '\r'])) else { return Ok(()) };
    let old = match std::fs::read_to_string(&file) {
        Ok(old) => old,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let key = crate::approvals::app_key(app, WORDS);
    let mut others: Vec<&str> = Vec::new();
    let mut mine: Vec<&str> = Vec::new();
    for line in old.lines().filter(|l| !l.trim().is_empty()) {
        match line.split_once(' ') {
            Some((k, p)) if k == key => {
                if p != text {
                    mine.push(p);
                }
            }
            _ => others.push(line),
        }
    }
    mine.push(text);
    let mut out = String::new();
    for line in others {
        out.push_str(line);
        out.push('\n');
    }
    for p in &mine[mine.len().saturating_sub(KEPT)..] {
        out.push_str(&format!("{key} {p}\n"));
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Written beside it, then put in its place: another window of the app reading it meanwhile reads it whole.
    let mut beside = file.clone().into_os_string();
    beside.push(format!(".{}", std::process::id()));
    std::fs::write(&beside, out).map_err(|e| e.to_string())?;
    std::fs::rename(&beside, &file).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (One test: it sets the process's LILYFRAME_CHOSEN, which no other test reads.)
    #[test]
    fn the_choices_are_kept_for_their_application_only_the_most_recent_last_and_those_still_there() {
        let root = std::env::temp_dir().join(format!("lf-remembered-{}", std::process::id()));
        let (data, app, other) = (root.join("data"), root.join("app"), root.join("other"));
        let picked: Vec<PathBuf> = (0..KEPT + 2).map(|i| root.join(format!("picked {i}"))).collect();
        for d in [&data, &app, &other].into_iter().chain(&picked) {
            std::fs::create_dir_all(d).unwrap();
        }
        let picked: Vec<PathBuf> = picked.iter().map(|p| std::fs::canonicalize(p).unwrap()).collect();
        // SAFETY (edition 2024): this test alone reads the variable, set before.
        unsafe { std::env::set_var("LILYFRAME_CHOSEN", data.join("chosen.txt")) };

        remember(&picked[0]);
        assert!(remembered(&app).is_empty(), "nothing is kept before the host names the application");

        keep_for(&app);
        remember(&picked[0]);
        remember(&picked[1]);
        remember(&picked[0]);
        assert_eq!(remembered(&app), [picked[1].clone(), picked[0].clone()], "chosen again: the most recent");
        assert!(remembered(&other).is_empty(), "another application's choices are its own");

        keep_for(&other);
        remember(&picked[2]);
        keep_for(&app);
        for p in &picked[3..] {
            remember(p);
        }
        let kept = remembered(&app);
        assert_eq!(kept.len(), KEPT, "at most KEPT");
        assert_eq!(kept.last(), picked.last(), "the most recent last");
        assert!(!kept.contains(&picked[1]), "the oldest forgotten");
        assert_eq!(remembered(&other), [picked[2].clone()], "another application's lines kept");

        std::fs::remove_dir(picked.last().unwrap()).unwrap();
        assert!(!remembered(&app).contains(picked.last().unwrap()), "a folder no longer there is not given");
        std::fs::write(data.join("approvals.txt"), "").unwrap();
        remember(&data.join("approvals.txt"));
        assert!(!remembered(&app).iter().any(|p| p.starts_with(std::fs::canonicalize(&data).unwrap())), "LilyFrame's own folder never");

        unsafe { std::env::remove_var("LILYFRAME_CHOSEN") };
        if let Ok(mut a) = APP.lock() {
            *a = None;
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

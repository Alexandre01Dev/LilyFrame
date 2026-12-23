//! `--keep-compiled`: what the compilation of a page from the web leaves for its next load (which rules each of its
//! elements matched: `lilyframe_compiler::cascade::kept`), in a folder of the browser's own profile. A page whose HTML
//! and style sheets did not change matches nothing again; one of which something changed, only what that may change.
//!
//! One file for each address, named by the main process; nothing of the page's text is in it, only hashes (its first
//! picture, kept when `"pictures"` asks for it, is a file of its own: kept_picture.rs). It holds
//! what it was written by (this FrogLight's own file, its size and date) and a checksum of the rest: one cut, changed,
//! of another build or another page's is left unread, and written again. The folder is the user's own (0700, its files
//! 0600: private_dir.rs), at most `max` bytes of it kept, those not used for the longest time removed first. A file is
//! written under a name of its own by a thread of its own, then put in place.
//!
//! Without the option nothing is read, written or said.

use crate::private_dir::{self, Read};
use lilyframe_host::{electron, json, kept};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const MAGIC: &[u8] = b"LFKEPT\x01\n";
/// The magic, the build, the checksum.
const HEADER: usize = MAGIC.len() + 16;
/// What a page may leave: a page of 100 000 elements and 7 000 rules leaves two megabytes.
const MAX_FILE: u64 = 32 << 20;
const EXTENSION: &str = ".lfk";

/// The page of `--keep-compiled {"folder", "name", "max", "again"}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    folder: PathBuf,
    file: String,
    max: u64,
    /// A reload that takes nothing up (⌘⇧R): what is there is not read, and is replaced.
    again: bool,
    /// Its first picture is kept too (kept_picture.rs).
    pictures: bool,
}

impl Page {
    pub fn parse(option: &str) -> Result<Page, String> {
        const HOW: &str = "--keep-compiled {\"folder\": \"/…\", \"name\": \"<hexadecimal>\", \"max\": bytes, \"again\": true|false, \"pictures\": true|false}";
        let read = || {
            let j = json::parse(option)?;
            let folder = PathBuf::from(j.get("folder")?.str()?);
            let name = j.get("name")?.str()?;
            let named = (8..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            let max = j.get("max").and_then(json::Json::num).filter(|n| *n >= 0.0).map_or(200 << 20, |n| n as u64);
            let set = |key: &str| matches!(j.get(key), Some(json::Json::Bool(true)));
            (folder.is_absolute() && named)
                .then(|| Page { folder, file: format!("{name}{EXTENSION}"), max, again: set("again"), pictures: set("pictures") })
        };
        read().ok_or_else(|| HOW.to_string())
    }

    /// What the load before left, when it is this build's, of this page, and whole.
    fn load(&self, build: u64) -> Option<Vec<u8>> {
        if self.again {
            return None;
        }
        let Read::Data(mut bytes) = private_dir::read(&self.folder, &self.file, MAX_FILE) else { return None };
        let header = bytes.get(..HEADER)?;
        let number = |at: usize| u64::from_le_bytes(header[MAGIC.len() + at..][..8].try_into().unwrap());
        if !header.starts_with(MAGIC) || number(0) != build || number(8) != checksum(build, &self.file, &bytes[HEADER..]) {
            return None;
        }
        bytes.drain(..HEADER);
        Some(bytes)
    }

    fn save(&self, build: u64, data: &[u8]) {
        let mut bytes = Vec::with_capacity(HEADER + data.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&build.to_le_bytes());
        bytes.extend_from_slice(&checksum(build, &self.file, data).to_le_bytes());
        bytes.extend_from_slice(data);
        if bytes.len() as u64 > MAX_FILE.min(self.max) {
            return;
        }
        // (Two windows on one page: the last to write is as good as the first.)
        for _ in 0..2 {
            private_dir::remove(&self.folder, &self.file);
            if private_dir::create(&self.folder, &self.file, &bytes) {
                break;
            }
        }
        prune(&self.folder, self.max);
    }

    /// The file of its first picture, when one is kept: another of its folder.
    pub fn picture(&self) -> Option<Page> {
        let name = self.file.strip_suffix(EXTENSION).filter(|_| self.pictures)?;
        private_dir::claim(&self.folder).then(|| Page { file: format!("{name}f1{EXTENSION}"), ..self.clone() })
    }

    /// `load`, `save`, for this FrogLight.
    pub fn read(&self) -> Option<Vec<u8>> {
        self.load(build()?)
    }

    pub fn there(&self) -> bool {
        !self.again && self.folder.join(&self.file).is_file()
    }

    pub fn write(&self, data: &[u8]) {
        if let Some(build) = build() {
            self.save(build, data);
        }
    }

    /// Used again now: not the next to be removed.
    pub fn touch(&self) {
        // (Windows refuses a file's times to a handle that only reads it: the page used last was the first removed.)
        let mut how = std::fs::File::options();
        how.read(cfg!(not(windows))).write(cfg!(windows));
        let _ = how.open(self.folder.join(&self.file)).and_then(|f| f.set_modified(SystemTime::now()));
    }
}

fn checksum(build: u64, file: &str, data: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write_u64(build);
    hash.write(file.as_bytes());
    hash.write(data);
    hash.finish()
}

/// This FrogLight: its file's size and date. None when it cannot be told: nothing is kept then.
fn build() -> Option<u64> {
    use std::hash::{DefaultHasher, Hasher};
    let file = std::fs::metadata(std::env::current_exe().ok()?).ok()?;
    let written = file.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    let mut hash = DefaultHasher::new();
    hash.write_u64(file.len());
    hash.write_u128(written.as_nanos());
    Some(hash.finish())
}

/// The files not used for the longest time removed until `max` bytes are left, and what a process that ended while it
/// wrote left behind.
fn prune(folder: &Path, max: u64) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let (Ok(name), Ok(m)) = (entry.file_name().into_string(), entry.metadata()) else { continue };
        let Ok(used) = m.modified() else { continue };
        if name.ends_with(EXTENSION) && m.is_file() {
            files.push((used, m.len(), name));
        } else if name.contains(EXTENSION) && name.ends_with(".tmp") && used.elapsed().is_ok_and(|t| t > Duration::from_secs(600)) {
            private_dir::remove(folder, &name);
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    let mut total = 0u64;
    for (_, size, name) in files {
        total = total.saturating_add(size);
        if total > max {
            private_dir::remove(folder, &name);
        }
    }
}

/// What the main process is told of a load, for its `compiled` event.
fn say(from: &str, report: kept::Report, took: Duration) {
    electron::send_event(&format!(
        "{{\"ev\":\"compiled\",\"from\":\"{from}\",\"reused\":{},\"total\":{},\"ms\":{:.1}}}",
        report.reused, report.elements, took.as_secs_f64() * 1000.0,
    ));
}

/// `open` (which opens the window's page) with what the load of `page` before this one left.
pub fn during<T>(page: Option<Page>, open: impl FnOnce() -> T) -> T {
    let Some((page, build)) = page.zip(build()).filter(|(page, _)| private_dir::claim(&page.folder)) else { return open() };
    let started = Instant::now();
    let said = std::rc::Rc::new(std::cell::Cell::new(false));
    let kept = page.load(build);
    let had = kept.is_some();
    let done = {
        let said = said.clone();
        move |report: kept::Report, data: Option<Vec<u8>>| {
            said.set(true);
            let whole = report.same_rules && report.reused == report.elements;
            say(if had && whole { "cache" } else if report.reused > 0 { "partial" } else { "all" }, report, report.took);
            let _ = std::thread::Builder::new().name("kept page".into()).spawn(move || match data {
                Some(data) => page.save(build, &data),
                None => page.touch(),
            });
        }
    };
    let opened = kept::during(Some(kept::Keeper { kept, done: Box::new(done) }), open);
    // (A page with shadow trees of its own HTML keeps nothing.)
    if !said.get() {
        say("all", kept::Report::default(), started.elapsed());
    }
    opened
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(name: &str) -> Page {
        let folder = std::env::temp_dir().join(format!("froglight-kept-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Page { folder, file: format!("0123456789abcdef{EXTENSION}"), max: 1 << 20, again: false, pictures: false }
    }

    fn done(page: &Page) {
        private_dir::release(&page.folder);
        let _ = std::fs::remove_dir_all(&page.folder);
    }

    #[test]
    fn the_option_names_a_folder_and_a_page() {
        // (A full path has a drive on Windows.)
        let rooted = |text: &str| if cfg!(windows) { text.replace("/profile", "C:/profile") } else { text.to_owned() };
        let page = Page::parse(&rooted(r#"{"folder":"/profile/compiled","name":"00ff00ff00ff00ff","max":1000,"again":true}"#)).unwrap();
        assert_eq!(page, Page { folder: rooted("/profile/compiled").into(), file: "00ff00ff00ff00ff.lfk".into(), max: 1000, again: true, pictures: false });
        assert_eq!(page.picture(), None, "none unless asked for");
        for bad in [
            "",
            "{}",
            r#"{"folder":"compiled","name":"00ff00ff00ff00ff"}"#,
            r#"{"folder":"/profile","name":"../../other"}"#,
            r#"{"folder":"/profile","name":"00FF00ff00ff00ff"}"#,
            r#"{"folder":"/profile","name":"00ff"}"#,
        ] {
            assert!(Page::parse(&rooted(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_a_whole_file_of_this_build_and_this_page_is_taken_up() {
        let page = page("whole");
        let data: Vec<u8> = (0..5000u32).flat_map(|n| n.to_le_bytes()).collect();
        assert_eq!(page.load(7), None, "nothing there yet");
        page.save(7, &data);
        assert_eq!(page.load(7), Some(data.clone()));
        page.save(7, &data[1..]);
        assert_eq!(page.load(7), Some(data[1..].to_vec()), "the last one written");
        page.save(7, &data);
        assert_eq!(page.load(8), None, "another build's");
        assert_eq!(Page { again: true, ..page.clone() }.load(7), None, "a forced reload");
        let at = page.folder.join(&page.file);
        let whole = std::fs::read(&at).unwrap();
        let put = |name: &str, bytes: &[u8]| {
            private_dir::remove(&page.folder, name);
            assert!(private_dir::create(&page.folder, name, bytes));
        };
        put("fedcba9876543210.lfk", &whole);
        assert_eq!(Page { file: "fedcba9876543210.lfk".into(), ..page.clone() }.load(7), None, "another page's");
        for cut in [0, 1, MAGIC.len(), HEADER - 1, HEADER, whole.len() - 1] {
            put(&page.file, &whole[..cut]);
            assert_eq!(page.load(7), None, "cut at {cut}");
        }
        for at in [0, MAGIC.len() - 2, MAGIC.len(), HEADER - 1, HEADER, whole.len() - 1] {
            let mut bytes = whole.clone();
            bytes[at] ^= 1;
            put(&page.file, &bytes);
            assert_eq!(page.load(7), None, "changed at {at}");
        }
        put(&page.file, &whole);
        assert!(page.load(7).is_some());
        done(&page);
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_and_its_files_are_the_users_only() {
        use std::os::unix::fs::PermissionsExt;
        let page = page("private");
        page.save(7, b"some");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let file = page.folder.join(&page.file);
        assert_eq!((mode(&page.folder), mode(&file)), (0o700, 0o600));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(page.load(7), None, "one others can read");
        std::fs::remove_file(&file).unwrap();
        let elsewhere = page.folder.with_extension("elsewhere");
        page.save(7, b"some");
        std::fs::rename(&file, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
        assert_eq!(page.load(7), None, "a link");
        std::fs::remove_file(&elsewhere).unwrap();
        done(&page);
    }

    #[test]
    fn the_folder_stays_under_its_size_the_last_used_kept() {
        let mut page = page("size");
        page.max = 3500;
        let named = |i: u64| Page { file: format!("{i:016x}{EXTENSION}"), ..page.clone() };
        for i in 0..3 {
            named(i).save(7, &[i as u8; 1000]);
            let used = SystemTime::now() - Duration::from_secs(100 - i);
            std::fs::File::options().write(true).open(page.folder.join(&named(i).file)).unwrap().set_modified(used).unwrap();
        }
        named(0).touch();
        named(3).save(7, &[3; 1000]);
        let there: Vec<bool> = (0..4).map(|i| named(i).load(7).is_some()).collect();
        assert_eq!(there, [true, false, true, true], "the one not used since the longest time is gone");
        named(4).save(7, &[4; 4000]);
        assert!(named(4).load(7).is_none() && named(3).load(7).is_some(), "one over the size alone is not kept");
        done(&page);
    }
}

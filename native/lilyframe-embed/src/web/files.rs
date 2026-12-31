//! Where an answer of the network is written for the page host, which reads it as its own site's file.
//!
//! A document lies in a folder of its own, under the names of its address, for froglight reads the address back from them: a
//! relative name in it is then the site's. Anything else lies in a folder of its origin's (froglight believes a file of that
//! folder to be that origin's), under `.other`, where froglight goes by the address it asked for.

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::meet::Place;
use super::net::Url;

/// Of one document, all it asked for included.
const MOST: u64 = 256 << 20;
const BLOCK: u64 = 4096;
const LONGEST_NAME: usize = 120;
const LONGEST_PATH: usize = 700;

pub struct Files {
    place: Arc<Place>,
    /// Begins the names that stand for what the disk cannot hold. Not to be guessed: a site's own address is never one.
    mark: String,
    state: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    written: u64,
    files: u64,
    documents: u64,
    /// By origin, the number of its folder.
    origins: HashMap<String, usize>,
    /// What each marked name stands for, as it is in the address.
    marked: Vec<String>,
}

/// A document written.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// The folder that stands for its origin, this document's alone.
    pub root: PathBuf,
    pub file: PathBuf,
    /// The file in `root`, as froglight's `--page` takes it: without the question and the fragment.
    pub name: String,
}

impl Files {
    pub fn new(place: Arc<Place>) -> Files {
        let mut word = RandomState::new().build_hasher();
        word.write_u8(1);
        Files { place, mark: format!("~{:016x}", word.finish()), state: Mutex::default() }
    }

    /// Where the engine puts the fonts it makes, for the document and its iframes.
    pub fn fonts(&self) -> PathBuf {
        self.place.fonts()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The folder of an origin, for all but documents.
    pub fn root(&self, of: &Url) -> PathBuf {
        let mut kept = self.kept();
        let next = kept.origins.len();
        let number = *kept.origins.entry(of.origin()).or_insert(next);
        self.place.given().join(format!("f{number}"))
    }

    pub fn document(&self, at: &Url, bytes: &[u8]) -> Result<Written, String> {
        let name = self.name(at.path.split('?').next().unwrap_or("/"));
        let number = {
            let mut kept = self.kept();
            kept.documents += 1;
            kept.documents
        };
        let root = self.place.given().join(format!("d{number}"));
        let file = root.join(&name);
        // (A name with a drive in it would take the folder's place: Windows' `C:`. None is one, by `fits`.)
        if !file.strip_prefix(&root).is_ok_and(|n| n.components().all(|c| matches!(c, Component::Normal(_)))) {
            return Err("a page whose address has no name on this disk".to_owned());
        }
        self.write(&file, bytes)?;
        Ok(Written { root, file, name })
    }

    /// Anything a document names; `kind`: the extension froglight knows it by, or none.
    pub fn other(&self, of: &Url, kind: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let number = {
            let mut kept = self.kept();
            kept.files += 1;
            kept.files
        };
        let dot = if kind.is_empty() { "" } else { "." };
        let file = self.root(of).join(".other").join(format!("{number}{dot}{kind}"));
        self.write(&file, bytes)?;
        Ok(file)
    }

    fn write(&self, file: &Path, bytes: &[u8]) -> Result<(), String> {
        {
            let mut kept = self.kept();
            // (On the disk one of a single byte takes a block.)
            let bytes = (bytes.len() as u64).max(BLOCK);
            if kept.written + bytes > MOST {
                return Err(format!("the files of this page are over {} MB", MOST >> 20));
            }
            kept.written += bytes;
        }
        const NO_FOLLOW: i32 = 0x100;
        let folder = file.parent().unwrap_or(file);
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)
            .and_then(|()| {
                std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(NO_FOLLOW).open(file)
            })
            .and_then(|mut to| to.write_all(bytes))
            .map_err(|e| format!("an answer could not be written for the page: {e}"))
    }

    /// The file's name for the path of a document's address.
    fn name(&self, path: &str) -> String {
        let path = path.strip_prefix('/').unwrap_or(path);
        let (folders, last) = path.rsplit_once('/').map_or((None, path), |(folders, last)| (Some(folders), last));
        let mut names = Vec::new();
        if let Some(folders) = folders {
            names.extend(folders.split('/').map(|name| self.on_disk(name)));
            if names.iter().map(|n| n.len() + 1).sum::<usize>() > LONGEST_PATH {
                names = vec![self.marked(folders)];
            }
        }
        // (froglight reads `/docs/` for `docs/index.html`.)
        names.push(if last.is_empty() { "index.html".to_owned() } else { self.on_disk(last) });
        names.join("/")
    }

    /// One name of an address as the disk has it: read, when froglight makes the same address of it again; else marked.
    fn on_disk(&self, name: &str) -> String {
        match unescaped(name) {
            Some(read) if !name.is_empty() && fits(&read) && !read.starts_with(&self.mark) => read,
            _ => self.marked(name),
        }
    }

    fn marked(&self, name: &str) -> String {
        let mut kept = self.kept();
        kept.marked.push(name.to_owned());
        format!("{}{}", self.mark, kept.marked.len() - 1)
    }

    /// An address froglight made of a file's name, with what its marked names stand for.
    pub fn real<'a>(&self, address: &'a str) -> Cow<'a, str> {
        if !address.contains(&self.mark) {
            return address.into();
        }
        let kept = self.kept();
        let mut pieces = address.split(&self.mark);
        let mut out = pieces.next().unwrap_or("").to_owned();
        for piece in pieces {
            let digits = piece.bytes().take_while(u8::is_ascii_digit).count();
            match piece[..digits].parse().ok().and_then(|i: usize| kept.marked.get(i)) {
                Some(name) => out.extend([name, &piece[digits..]]),
                None => out.extend([&self.mark, piece]),
            }
        }
        out.into()
    }
}

fn fits(name: &str) -> bool {
    name.len() <= LONGEST_NAME
        && !matches!(name, "." | ".." | ".other")
        && !name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | '%' | '?' | '#'))
        && on_this_disk(name)
}

#[cfg(not(windows))]
fn on_this_disk(_: &str) -> bool {
    true
}
#[cfg(windows)]
use self::fits_windows as on_this_disk;

/// Windows reads more in a name than a name: a drive or a second stream (`:`), a device whatever its extension (`nul.html`),
/// a short name for another (`INDEX~1.HTM`), and it drops the dots and spaces at the end.
#[cfg(any(windows, test))]
fn fits_windows(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    let first = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let port = first.strip_prefix("COM").or(first.strip_prefix("LPT"));
    let numbered = port.is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    !name.contains([':', '*', '"', '<', '>', '|', '~'])
        && !name.ends_with(['.', ' '])
        && !name.starts_with(' ')
        && !DEVICES.contains(&&*first)
        && !numbered
}

fn unescaped(name: &str) -> Option<String> {
    let (mut out, mut at) = (Vec::with_capacity(name.len()), 0);
    let bytes = name.as_bytes();
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = bytes.get(at + 1..at + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit))?;
            out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The extension froglight knows an answer by: its type's, else its address's.
pub fn kind_of<'a>(content_type: &str, at: &'a Url) -> Cow<'a, str> {
    let known = match content_type {
        "text/css" => "css",
        "text/javascript" | "application/javascript" | "application/x-javascript" => "js",
        "application/json" => "json",
        "image/svg+xml" => "svg",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/avif" => "avif",
        "image/x-icon" | "image/vnd.microsoft.icon" => "ico",
        "font/woff2" => "woff2",
        "font/woff" => "woff",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/mpeg" => "mp3",
        _ => "",
    };
    if known.is_empty() { extension(at).into() } else { known.into() }
}

/// An address's extension, in small letters; none that is not a short word.
pub fn extension(at: &Url) -> String {
    let last = at.path.split('?').next().and_then(|p| p.rsplit('/').next()).unwrap_or("");
    let found = last.rsplit_once('.').map_or("", |(_, extension)| extension);
    let word = (1..=5).contains(&found.len()) && found.bytes().all(|b| b.is_ascii_alphanumeric());
    if word { found.to_ascii_lowercase() } else { String::new() }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A folder that goes with its place.
    pub fn place(name: &str) -> Arc<Place> {
        struct Gone(PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("lfb-{}-{next}{name}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        Arc::new(Place::new(&folder, Box::new(Gone(folder.clone()))).unwrap())
    }

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn a_document_lies_under_the_names_of_its_address() {
        let files = Files::new(place(""));
        for (address, name) in [
            ("https://a.test/", "index.html"),
            ("https://a.test/docs/", "docs/index.html"),
            ("https://a.test/docs/Page.html?q=1", "docs/Page.html"),
            ("https://a.test/wiki/Sp%C3%A9cial:A%20b", "wiki/Sp\u{e9}cial:A b"),
        ] {
            let written = files.document(&url(address), b"x").unwrap();
            assert_eq!(written.name, name, "{address}");
            assert_eq!((std::fs::read(&written.file).unwrap(), written.file), (b"x".to_vec(), written.root.join(name)));
        }
    }

    #[test]
    fn no_address_leaves_its_folder_and_each_marked_name_is_read_back() {
        let place = place("");
        let files = Files::new(place.clone());
        let long = "x".repeat(200);
        for path in [
            "/%2e%2e/%2E%2e/etc/passwd",
            "/a%2Fb/page",
            "/..%2f..%2fetc",
            "/a//b.html",
            "//",
            "/%00",
            "/%",
            "/%zz/x",
            "/%FF.html",
            "/a%5Cb",
            "/100%25/x",
            "/a%3Fb%23c",
            "/.other/1.js",
            "/./.",
            &format!("/{long}/a.html"),
            &format!("/{}", "deep/".repeat(300)),
        ] {
            let at = Url { path: path.to_owned(), ..url("https://a.test/") };
            let written = files.document(&at, path.as_bytes()).unwrap();
            let real = written.file.canonicalize().unwrap();
            assert!(real.starts_with(place.given()) && real == written.file, "{path}: {}", real.display());
            // What froglight makes of the name, and of a neighbour's in the same folder.
            let (folder, last) = written.name.rsplit_once('/').map_or(("", written.name.as_str()), |(f, l)| (f, l));
            let folder = if folder.is_empty() { "/".to_owned() } else { format!("/{folder}/") };
            let (asked, own) = path.rsplit_once('/').unwrap();
            assert_eq!(files.real(&format!("https://a.test{folder}img.png")), format!("https://a.test{asked}/img.png"));
            if !own.is_empty() {
                assert_eq!(files.real(&format!("https://a.test{folder}{last}")), format!("https://a.test{path}"));
            }
        }
        assert!(!place.given().join("../../etc").exists());
        let unknown = format!("https://a.test/{}9999/x", files.mark);
        assert_eq!(files.real(&unknown), unknown);
    }

    /// Asked on every system, for one of them reads more in a name.
    #[test]
    fn a_name_windows_reads_otherwise_is_marked_there() {
        for name in ["C:", "c:x", "a.html:b", "nul", "NUL.html", "con .x", "com1", "Lpt9.txt", "COM²", "INDEX~1.HTM", "a.", "a ", " a", "a*", "\"", "<", "|"] {
            assert!(!fits_windows(name), "{name}");
        }
        for name in ["index.html", ".well-known", "a b", "console", "com", "com10", "nully.html", "é", "a.b.c"] {
            assert!(fits_windows(name), "{name}");
        }
    }

    /// Whatever the system: under its own folder, and nothing else in its name.
    #[test]
    fn a_drive_in_an_address_leads_nowhere_else() {
        let place = place("");
        let files = Files::new(place.clone());
        for address in ["https://a.test/C:/Users/x.html", "https://a.test/C%3A/x", "https://a.test/a/D:y", "https://a.test//b.test/x", "https://a.test/%5C%5Cb.test%5Cx"] {
            let written = files.document(&url(address), b"x").unwrap();
            let inside = written.file.strip_prefix(place.given()).unwrap();
            assert!(inside.components().all(|c| matches!(c, Component::Normal(_))), "{address}: {inside:?}");
        }
    }

    #[test]
    fn each_answer_is_a_file_of_its_own_in_its_origins_folder() {
        let files = Files::new(place(""));
        let (a, b) = (url("https://a.test/i.PNG?1"), url("https://b.test/i.PNG?1"));
        let one = files.other(&a, &kind_of("", &a), b"1").unwrap();
        let two = files.other(&a, &kind_of("image/svg+xml", &a), b"2").unwrap();
        let three = files.other(&b, &kind_of("application/octet-stream", &url("https://b.test/get.php/x")), b"3").unwrap();
        assert!(one.starts_with(files.root(&a)) && two.starts_with(files.root(&a)) && three.starts_with(files.root(&b)));
        assert_ne!(files.root(&a), files.root(&b));
        assert_ne!(files.root(&a), files.root(&url("http://a.test/")));
        let names: Vec<_> = [&one, &two, &three].iter().map(|f| f.file_name().unwrap().to_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["1.png", "2.svg", "3"]);
        assert_eq!(std::fs::metadata(&one).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(one.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(extension(&url("https://a.test/a.b/c?x=y.js")), "");
        assert_eq!(extension(&url("https://a.test/a.%2e%2e")), "");
    }

    #[test]
    fn a_file_there_is_never_written_over_and_there_is_an_end() {
        let place = place("");
        let files = Files::new(place.clone());
        let at = url("https://a.test/a.js");
        let own = std::env::temp_dir().join(format!("lfb-own-{}", std::process::id()));
        std::fs::write(&own, "the user's").unwrap();
        let folder = files.root(&at).join(".other");
        std::fs::create_dir_all(&folder).unwrap();
        std::os::unix::fs::symlink(&own, folder.join("1.js")).unwrap();
        assert!(files.other(&at, "js", b"the site's").is_err());
        assert_eq!(std::fs::read(&own).unwrap(), b"the user's");
        std::fs::remove_file(&own).unwrap();
        files.kept().written = MOST - BLOCK - 1;
        assert!(files.other(&at, "js", &[b'1'; BLOCK as usize + 2]).unwrap_err().contains("over 256 MB"));
        assert!(files.other(&at, "js", b"123").is_ok(), "a block, and there is one");
        assert!(files.other(&at, "js", b"123").is_err(), "a block, and there is none");
    }
}

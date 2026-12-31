//! What the compilation of a page leaves for its next load (froglight's kept_pages.rs: which rules each of its elements matched,
//! nothing of its text), for the time its view lasts: in memory, never in a file of ours.
//!
//! The wall is not opened for it. The page host writes it where it may write already, the folder its engine puts its fonts in,
//! which is watched; it is read from there once, as a file of a site's: a plain one, of a bounded size, no link followed. It is
//! given back to the next page host of the same address, and to no other: a site that writes something else there deceives
//! itself, behind its own wall. (Its name is of a number drawn for this run: nobody finds two addresses of one name.)

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;

use lilyframe_host::json::quote;

use super::meet::Place;

/// The most bytes of one page, and of all of a view's.
const MOST_OF_A_PAGE: u64 = 8 << 20;
const MOST: usize = 24 << 20;
const O_NOFOLLOW: i32 = 0x100;
const O_NONBLOCK: i32 = 0x4;

#[derive(Default)]
pub struct Kept {
    names: [RandomState; 2],
    /// By its name; the one used last is the last of `used`.
    pages: HashMap<String, Vec<u8>>,
    used: VecDeque<String>,
    bytes: usize,
    /// The page there, whose compilation is to be taken before its folder goes.
    there: Option<(Arc<Place>, String)>,
}

impl Kept {
    fn name(&self, address: &str) -> String {
        let address = address.split('#').next().unwrap_or("");
        self.names.iter().map(|by| format!("{:016x}", by.hash_one(address))).collect()
    }

    /// Before a page is opened: froglight's `--keep-compiled` for it, with what the load before left put where it reads it.
    pub fn give(&mut self, address: &str, place: &Arc<Place>) -> String {
        let name = self.name(address);
        let folder = place.made_fonts();
        if let Some(page) = self.pages.get(&name) {
            // (Written whole or not at all: cut, froglight leaves it unread.)
            let mut how = std::fs::OpenOptions::new();
            let _ = how.write(true).create_new(true).mode(0o600).open(folder.join(file(&name))).and_then(|mut f| f.write_all(page));
        }
        self.there = Some((place.clone(), name.clone()));
        format!("{{\"folder\":{},\"name\":\"{name}\",\"max\":{MOST_OF_A_PAGE},\"again\":false}}", quote(&folder.to_string_lossy()))
    }

    /// The page there is about to go: what its compilation left is taken.
    pub fn take(&mut self) {
        let Some((place, name)) = self.there.take() else { return };
        let Some(page) = read(&place.made_fonts().join(file(&name))) else { return };
        self.forget(&name);
        self.bytes += page.len();
        self.pages.insert(name.clone(), page);
        self.used.push_back(name);
        while self.bytes > MOST {
            let Some(oldest) = self.used.front().cloned() else { break };
            self.forget(&oldest);
        }
    }

    fn forget(&mut self, name: &str) {
        self.used.retain(|other| other != name);
        self.bytes -= self.pages.remove(name).map_or(0, |page| page.len());
    }
}

fn file(name: &str) -> String {
    format!("{name}.lfk")
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let file = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path).ok()?;
    let there = file.metadata().ok().filter(|m| m.is_file() && (1..=MOST_OF_A_PAGE).contains(&m.len()))?;
    let mut bytes = Vec::with_capacity(there.len() as usize);
    file.take(MOST_OF_A_PAGE + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MOST_OF_A_PAGE).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> Arc<Place> {
        struct Gone(std::path::PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let folder = std::env::temp_dir().join(format!("lilyframe-kept-{name}-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        Arc::new(Place::new(&folder, Box::new(Gone(folder.clone()))).unwrap())
    }

    #[test]
    fn a_page_finds_what_it_left_and_no_other_does() {
        let mut kept = Kept::default();
        let (first, other, again) = (place("a"), place("b"), place("c"));
        let written = |place: &Place| {
            let mut all: Vec<_> = std::fs::read_dir(place.made_fonts()).unwrap().map(|f| f.unwrap().path()).collect();
            all.sort();
            all
        };
        let said = kept.give("https://a.test/#top", &first);
        assert!(written(&first).is_empty() && said.contains("\"again\":false"));
        let name = file(&kept.name("https://a.test/"));
        std::fs::write(first.made_fonts().join(&name), b"what it left").unwrap();
        kept.take();
        kept.give("https://b.test/", &other);
        assert!(written(&other).is_empty());
        // What is no plain file is not read, nor one that is too large.
        let theirs = other.made_fonts().join(file(&kept.name("https://b.test/")));
        std::os::unix::fs::symlink("/etc/hosts", &theirs).unwrap();
        kept.take();
        assert_eq!(kept.pages.len(), 1);
        kept.give("https://b.test/", &other);
        std::fs::remove_file(&theirs).unwrap();
        std::fs::File::create(&theirs).unwrap().set_len(MOST_OF_A_PAGE + 1).unwrap();
        kept.take();
        assert_eq!(kept.pages.len(), 1);
        kept.give("https://a.test/#end", &again);
        assert_eq!(std::fs::read(&written(&again)[0]).unwrap(), b"what it left");
    }

    #[test]
    fn what_is_kept_has_an_end() {
        let (mut kept, place) = (Kept::default(), place("d"));
        for n in 0..8 {
            let address = format!("https://a.test/{n}");
            kept.give(&address, &place);
            let left = place.made_fonts().join(file(&kept.name(&address)));
            std::fs::File::create(&left).unwrap().set_len(MOST_OF_A_PAGE).unwrap();
            kept.take();
            std::fs::remove_file(left).unwrap();
        }
        assert_eq!((kept.pages.len(), kept.bytes, kept.used.len()), (3, MOST, 3));
        assert!(kept.pages.contains_key(&kept.name("https://a.test/7")) && !kept.pages.contains_key(&kept.name("https://a.test/0")));
    }
}

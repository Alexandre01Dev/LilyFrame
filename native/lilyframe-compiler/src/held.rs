//! Files a page reads at paths they no longer have: what may leave nothing on a disk (a private page's files, an answer's
//! that says `no-store`) comes to the page in a file whose name is taken away as soon as the page has it. Its bytes stay
//! here under that path, which is what the page's sheets, scripts and pictures are known by, until the process ends.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

/// Such a file: its bytes, and its date.
#[derive(Clone)]
pub struct Held {
    bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
    modified: SystemTime,
}

impl AsRef<[u8]> for Held {
    fn as_ref(&self) -> &[u8] {
        (*self.bytes).as_ref()
    }
}

static HELD: RwLock<BTreeMap<String, Held>> = RwLock::new(BTreeMap::new());

/// Has `bytes` read at `path` from now on, in place of a file there.
pub fn hold(path: &str, bytes: Arc<dyn AsRef<[u8]> + Send + Sync>, modified: SystemTime) {
    HELD.write().unwrap_or_else(|e| e.into_inner()).insert(crate::site::os_path(path).into_owned(), Held { bytes, modified });
}

/// The file held at `path`.
pub fn held(path: &str) -> Option<Held> {
    let all = HELD.read().unwrap_or_else(|e| e.into_inner());
    if all.is_empty() { None } else { all.get(&*crate::site::os_path(path)).cloned() }
}

/// A file of the page open to be read, held or of the disk.
pub enum Opened {
    Held(Cursor<Held>),
    Disk(File),
}

pub fn open(path: &str) -> io::Result<Opened> {
    let of_held = || held(path).map(|file| Opened::Held(Cursor::new(file)));
    // (Asked again: another thread may have just held it.)
    of_held().map_or_else(|| File::open(&*crate::site::os_path(path)).map(Opened::Disk).or_else(|e| of_held().ok_or(e)), Ok)
}

impl Opened {
    pub fn length(&self) -> io::Result<u64> {
        match self {
            Opened::Held(file) => Ok(file.get_ref().as_ref().len() as u64),
            Opened::Disk(file) => file.metadata().map(|m| m.len()),
        }
    }
}

impl Read for Opened {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        match self {
            Opened::Held(file) => file.read(to),
            Opened::Disk(file) => file.read(to),
        }
    }
}

impl Seek for Opened {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        match self {
            Opened::Held(file) => file.seek(to),
            Opened::Disk(file) => file.seek(to),
        }
    }
}

/// `std::fs::read`.
pub fn read(path: &str) -> io::Result<Vec<u8>> {
    match open(path)? {
        Opened::Held(file) => Ok(file.get_ref().as_ref().to_vec()),
        Opened::Disk(mut file) => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            Ok(bytes)
        }
    }
}

/// A file's length and its date; None for what is no file.
pub fn stamp(path: &str) -> Option<(u64, Option<SystemTime>)> {
    if let Some(file) = held(path) {
        return Some((file.as_ref().len() as u64, Some(file.modified)));
    }
    let file = std::fs::metadata(&*crate::site::os_path(path)).ok().filter(|m| m.is_file())?;
    Some((file.len(), file.modified().ok()))
}

pub fn is_file(path: &str) -> bool {
    stamp(path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_file_is_read_at_the_path_it_had() {
        let folder = std::env::temp_dir().join(format!("lilyframe-held-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let at = |name: &str| folder.join(name).to_string_lossy().into_owned();
        let picture = b"GIF89a\x07\x00\x05\x00\x00\x00\x00";
        std::fs::write(at("disk.gif"), picture).unwrap();
        hold(&at("held.gif"), Arc::new(picture.to_vec()), SystemTime::now());
        for name in ["disk.gif", "held.gif"] {
            let path = at(name);
            assert!(is_file(&path) && stamp(&path).unwrap().0 == 13, "{name}");
            assert_eq!(read(&path).unwrap(), picture, "{name}");
            // (Two at once, each at its own place in it.)
            let (mut one, mut two) = (open(&path).unwrap(), open(&path).unwrap());
            let mut part = [0; 3];
            one.seek(SeekFrom::Start(3)).unwrap();
            one.read_exact(&mut part).unwrap();
            assert_eq!(&part, b"89a", "{name}");
            two.read_exact(&mut part).unwrap();
            assert_eq!((&part, two.length().unwrap()), (b"GIF", 13), "{name}");
            // The page's own readers, by its path as an address too.
            assert_eq!(crate::site::image_size(&crate::site::full_path(&path)), Some((7.0, 5.0)), "{name}");
            assert_eq!(crate::site::read_image(&path).as_deref(), Some(&picture[..]), "{name}");
            assert_eq!(crate::site::read_image_part(&path, 3, 3).as_deref(), Some(&b"89a"[..]), "{name}");
            // An iframe's page is there when its page is compiled again.
            assert!(crate::site::frame_page(&at(""), &at(""), name).0.is_some_and(|f| f.ends_with(name)), "{name}");
        }
        assert!(!is_file(&at("neither.gif")) && open(&at("neither.gif")).is_err() && read(&at("neither.gif")).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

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

enum Kept {
    /// `number`: what `written` says of it; 0 for one that is never written.
    Here { file: Held, number: u32 },
    /// Read from the disk from now on, its length and its date still those it came with: what was made of it holds.
    Written { length: u64, modified: SystemTime },
}

static HELD: RwLock<BTreeMap<String, Kept>> = RwLock::new(BTreeMap::new());

/// Has `bytes` read at `path` from now on, in place of a file there.
pub fn hold(path: &str, bytes: Arc<dyn AsRef<[u8]> + Send + Sync>, modified: SystemTime) {
    hold_until_written(path, bytes, modified, 0);
}

/// `hold`, for a file that is to be on the disk in a while: until `written` says so, of the same `number`.
pub fn hold_until_written(path: &str, bytes: Arc<dyn AsRef<[u8]> + Send + Sync>, modified: SystemTime, number: u32) {
    let file = Held { bytes, modified };
    HELD.write().unwrap_or_else(|e| e.into_inner()).insert(crate::site::os_path(path).into_owned(), Kept::Here { file, number });
}

/// The file held at `path` as `number` is on the disk: its bytes are read from there, and let go here.
pub fn written(path: &str, number: u32) {
    let mut all = HELD.write().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = all.get_mut(&*crate::site::os_path(path))
        && let Kept::Here { file, number: of } = kept
        && *of == number
        && number != 0
    {
        *kept = Kept::Written { length: file.as_ref().len() as u64, modified: file.modified };
    }
}

/// The file held at `path`.
pub fn held(path: &str) -> Option<Held> {
    let all = HELD.read().unwrap_or_else(|e| e.into_inner());
    if all.is_empty() {
        return None;
    }
    match all.get(&*crate::site::os_path(path))? {
        Kept::Here { file, .. } => Some(file.clone()),
        Kept::Written { .. } => None,
    }
}

/// The length and the date of the file at `path` that was held, or is.
fn known(path: &str) -> Option<(u64, SystemTime)> {
    let all = HELD.read().unwrap_or_else(|e| e.into_inner());
    if all.is_empty() {
        return None;
    }
    Some(match all.get(&*crate::site::os_path(path))? {
        Kept::Here { file, .. } => (file.as_ref().len() as u64, file.modified),
        Kept::Written { length, modified } => (*length, *modified),
    })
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
    if let Some((length, modified)) = known(path) {
        return Some((length, Some(modified)));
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
        // One written meanwhile: read from the disk, by the date it came with; not another's that came since at its path.
        let came = SystemTime::now() - std::time::Duration::from_secs(9);
        hold_until_written(&at("late.gif"), Arc::new(picture.to_vec()), came, 7);
        written(&at("late.gif"), 6);
        assert!(held(&at("late.gif")).is_some(), "another's number");
        std::fs::write(at("late.gif"), picture).unwrap();
        written(&at("late.gif"), 7);
        assert!(held(&at("late.gif")).is_none());
        assert_eq!((read(&at("late.gif")).unwrap(), stamp(&at("late.gif"))), (picture.to_vec(), Some((13, Some(came)))));
        written(&at("held.gif"), 0);
        assert!(held(&at("held.gif")).is_some(), "one that is never written");
        assert!(!is_file(&at("neither.gif")) && open(&at("neither.gif")).is_err() && read(&at("neither.gif")).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

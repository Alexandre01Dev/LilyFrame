//! The files std.system reads and writes besides /proc: a stats folder's heap and window files, and the page's own
//! settings in LilyFrame's data folder. Class A: a folder is opened without following a link (its last component; the
//! folders above it are the system's), each file is opened relative to that open folder (`openat`, Windows: through a
//! handle that does not follow a reparse point), without following a link, and read only when it is a plain file of
//! at most the size its caller gives. A setting is written beside, under a name of its own, then renamed in the same
//! open folder: never half written, never through a link.

use std::fs::File;
use std::io::Read as _;
use std::path::Path;

/// An open folder that is no link.
pub struct Folder {
    #[cfg(unix)]
    fd: File,
    #[cfg(not(unix))]
    path: std::path::PathBuf,
}

/// What a read found.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Missing,
    /// A link, a folder, a device, too large: not read.
    Refused,
    Data(Vec<u8>),
}

/// The bytes of `file`, `max` at most, None past that: the size said by the file is not believed, the bytes read are
/// counted.
fn bounded(mut file: File, max: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.by_ref().take(max + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

/// A file of the system's (/proc's), `max` bytes at most: None when it is not there, not readable or larger.
pub fn read_system(path: &Path, max: u64) -> Option<Vec<u8>> {
    bounded(File::open(path).ok()?, max)
}

/// Whether `name` is one file's name in a folder: no separator, not `.` or `..`, no NUL.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

#[cfg(unix)]
impl Folder {
    /// The folder at `path`, opened when it is a folder and not a link.
    pub fn open(path: &Path) -> Option<Folder> {
        use std::os::unix::ffi::OsStrExt as _;
        use std::os::unix::io::FromRawFd as _;
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: a NUL-terminated path; the descriptor is owned by the File.
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
        (fd >= 0).then(|| Folder { fd: unsafe { File::from_raw_fd(fd) } })
    }

    fn raw(&self) -> i32 {
        use std::os::unix::io::AsRawFd as _;
        self.fd.as_raw_fd()
    }

    /// A file of the folder, `max` bytes at most.
    pub fn read(&self, name: &str, max: u64) -> Found {
        use std::os::unix::io::FromRawFd as _;
        let Some(c) = plain_name(name).then(|| std::ffi::CString::new(name).ok()).flatten() else { return Found::Refused };
        // SAFETY: an open folder's descriptor and a NUL-terminated name; the file's descriptor owned by the File.
        let fd = unsafe { libc::openat(self.raw(), c.as_ptr(), libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK) };
        if fd < 0 {
            let e = std::io::Error::last_os_error();
            return if e.kind() == std::io::ErrorKind::NotFound { Found::Missing } else { Found::Refused };
        }
        let file = unsafe { File::from_raw_fd(fd) };
        match file.metadata() {
            Ok(m) if m.is_file() && m.len() <= max => bounded(file, max).map_or(Found::Refused, Found::Data),
            _ => Found::Refused,
        }
    }

    /// The names of the folder's entries (read through the open folder on Linux; by its path elsewhere, every file
    /// then still opened through the open folder).
    pub fn names(&self, path: &Path) -> Vec<String> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let listed = std::fs::read_dir(format!("/proc/self/fd/{}", self.raw()));
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let listed = std::fs::read_dir(path);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let _ = path;
        listed.map(|entries| entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()).unwrap_or_default()
    }

    /// Puts `bytes` in the folder as `name`, whole: written under `partial` (made new, not through a link), then renamed.
    pub fn write(&self, name: &str, partial: &str, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write as _;
        use std::os::unix::io::FromRawFd as _;
        let (Some(n), Some(p)) = (
            plain_name(name).then(|| std::ffi::CString::new(name).ok()).flatten(),
            plain_name(partial).then(|| std::ffi::CString::new(partial).ok()).flatten(),
        ) else {
            return Err("not a file's name".into());
        };
        // (One left by a run that stopped half way: removed, not followed.)
        // SAFETY: an open folder's descriptor and a NUL-terminated name.
        unsafe { libc::unlinkat(self.raw(), p.as_ptr(), 0) };
        // SAFETY: as above; made new (O_EXCL), so never an existing file or a link's target.
        let fd = unsafe {
            libc::openat(self.raw(), p.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC, 0o600 as libc::c_uint)
        };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut file = unsafe { File::from_raw_fd(fd) };
        file.write_all(bytes).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
        drop(file);
        // SAFETY: both names in the same open folder.
        if unsafe { libc::renameat(self.raw(), p.as_ptr(), self.raw(), n.as_ptr()) } != 0 {
            let e = std::io::Error::last_os_error().to_string();
            unsafe { libc::unlinkat(self.raw(), p.as_ptr(), 0) };
            return Err(e);
        }
        Ok(())
    }
}

#[cfg(not(unix))]
impl Folder {
    /// The folder at `path`, when it is a folder and not a reparse point (a link, a junction).
    pub fn open(path: &Path) -> Option<Folder> {
        let m = std::fs::symlink_metadata(path).ok()?;
        (m.is_dir() && !reparse(&m)).then(|| Folder { path: path.to_path_buf() })
    }

    /// A file of the folder, `max` bytes at most, opened without following a reparse point.
    pub fn read(&self, name: &str, max: u64) -> Found {
        if !plain_name(name) {
            return Found::Refused;
        }
        match open_no_follow(&self.path.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Found::Missing,
            Err(_) => Found::Refused,
            Ok(file) => match file.metadata() {
                Ok(m) if m.is_file() && !reparse(&m) && m.len() <= max => bounded(file, max).map_or(Found::Refused, Found::Data),
                _ => Found::Refused,
            },
        }
    }

    pub fn names(&self, _path: &Path) -> Vec<String> {
        std::fs::read_dir(&self.path)
            .map(|entries| entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect())
            .unwrap_or_default()
    }

    /// Puts `bytes` in the folder as `name`, whole: written under `partial` (made new), then renamed over it.
    pub fn write(&self, name: &str, partial: &str, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write as _;
        if !plain_name(name) || !plain_name(partial) {
            return Err("not a file's name".into());
        }
        let target = self.path.join(name);
        if std::fs::symlink_metadata(&target).is_ok_and(|m| reparse(&m) || !m.is_file()) {
            return Err("the setting's file is a link or not a file".into());
        }
        let p = self.path.join(partial);
        let _ = std::fs::remove_file(&p);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&p).map_err(|e| e.to_string())?;
        file.write_all(bytes).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&p, &target).map_err(|e| {
            let _ = std::fs::remove_file(&p);
            e.to_string()
        })
    }
}

#[cfg(windows)]
fn reparse(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    m.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

#[cfg(all(not(unix), not(windows)))]
fn reparse(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

#[cfg(windows)]
fn open_no_follow(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new().read(true).custom_flags(0x0020_0000 /* FILE_FLAG_OPEN_REPARSE_POINT */).open(path)
}

#[cfg(all(not(unix), not(windows)))]
fn open_no_follow(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lfh-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn links_are_not_followed_and_sizes_are_bounded() {
        let dir = scratch("links");
        let outside = scratch("links-outside");
        std::fs::write(outside.join("secret.json"), "{\"secret\":1}").unwrap();
        std::fs::write(dir.join("1-1.json"), "{}").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.json"), dir.join("2-1.json")).unwrap();
        std::fs::write(dir.join("3-1.json"), "x".repeat(100)).unwrap();
        std::fs::create_dir(dir.join("4-1.json")).unwrap();
        let folder = Folder::open(&dir).unwrap();
        assert_eq!(folder.read("1-1.json", 10), Found::Data(b"{}".to_vec()));
        assert_eq!(folder.read("2-1.json", 1000), Found::Refused, "a link is not followed");
        assert_eq!(folder.read("3-1.json", 99), Found::Refused, "past the bound");
        assert_eq!(folder.read("3-1.json", 100), Found::Data(b"x".repeat(100)));
        assert_eq!(folder.read("4-1.json", 100), Found::Refused, "a folder");
        assert_eq!(folder.read("5-1.json", 100), Found::Missing);
        for bad in ["../x", "a/b", ".", "..", "", "a\0b"] {
            assert_eq!(folder.read(bad, 100), Found::Refused, "{bad:?}");
        }
        let mut names = folder.names(&dir);
        names.sort();
        assert_eq!(names, ["1-1.json", "2-1.json", "3-1.json", "4-1.json"]);
        // The folder itself a link: not opened.
        let link = std::env::temp_dir().join(format!("lfh-files-link-{}", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        assert!(Folder::open(&link).is_none());
        assert!(Folder::open(&dir.join("1-1.json")).is_none(), "a file is no folder");
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn a_write_is_whole_and_never_through_a_link() {
        let dir = scratch("write");
        let outside = scratch("write-outside");
        let folder = Folder::open(&dir).unwrap();
        folder.write("theme.json", ".theme.partial", b"dark").unwrap();
        assert_eq!(std::fs::read(dir.join("theme.json")).unwrap(), b"dark");
        assert!(!dir.join(".theme.partial").exists());
        // A partial planted as a link to a file outside: removed, the outside file untouched.
        std::fs::write(outside.join("victim"), "keep").unwrap();
        std::os::unix::fs::symlink(outside.join("victim"), dir.join(".theme.partial")).unwrap();
        folder.write("theme.json", ".theme.partial", b"light").unwrap();
        assert_eq!(std::fs::read(outside.join("victim")).unwrap(), b"keep");
        assert_eq!(std::fs::read(dir.join("theme.json")).unwrap(), b"light");
        // The setting itself a link: renamed over, the link replaced, its target untouched.
        std::fs::remove_file(dir.join("theme.json")).unwrap();
        std::os::unix::fs::symlink(outside.join("victim"), dir.join("theme.json")).unwrap();
        folder.write("theme.json", ".theme.partial", b"auto").unwrap();
        assert_eq!(std::fs::read(outside.join("victim")).unwrap(), b"keep");
        assert!(!std::fs::symlink_metadata(dir.join("theme.json")).unwrap().file_type().is_symlink());
        assert!(folder.write("../x", ".p", b"").is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }
}

//! The files std.system reads and writes besides /proc: a stats folder's heap and window files, and the page's own
//! settings in LilyFrame's data folder. Class A:
//!
//! - Unix: a folder is opened one component at a time from `/`, each relative to the one above (`openat`,
//!   `O_NOFOLLOW`). A link on the way is followed only when the system or this user owns it, in a folder only they can
//!   change (macOS' `/var` and `/tmp`, a home reached through a link of one's own), 40 at most; never in the last
//!   component. Each file is then opened relative to that open folder, without following a link.
//! - Windows: the folder is held open (not a reparse point, and not shared for deletion: it cannot be renamed while
//!   held), each file is opened under the folder's final path without following a reparse point, and read only when
//!   its own final path is directly in the folder's.
//!
//! A file is read only when it is a plain file of at most the size its caller gives. A setting is written beside,
//! under a name of its own, then renamed in the same folder: never half written, never through a link.

use std::fs::File;
use std::io::Read as _;
use std::path::Path;

/// The most entries of a folder looked at (its names kept only when they are wanted).
pub const MAX_ENTRIES: usize = 1 << 16;

/// An open folder that is no link.
pub struct Folder {
    #[cfg(unix)]
    fd: File,
    #[cfg(windows)]
    handle: File,
    /// The folder's final path (Windows: `\\?\C:\…`, reparse points resolved), the files' paths start from.
    #[cfg(windows)]
    real: std::path::PathBuf,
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

/// The names a listing gives, `keep`'s only, [`MAX_ENTRIES`] entries looked at at most.
fn kept(listed: std::io::Result<std::fs::ReadDir>, keep: fn(&str) -> bool) -> Vec<String> {
    let Ok(entries) = listed else { return Vec::new() };
    entries
        .take(MAX_ENTRIES)
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| keep(n))
        .collect()
}

/// The longest path walked to a folder, links' targets included.
#[cfg(unix)]
const MAX_PATH: usize = 4096;
/// The most links followed on the way to a folder.
#[cfg(unix)]
const MAX_LINKS: usize = 40;

/// `path` as its names from `/`: `.` dropped, `..` taking the name before it away (never above `/`). None for a
/// relative path or one too long.
#[cfg(unix)]
fn names_from_root(path: &Path) -> Option<Vec<std::ffi::OsString>> {
    use std::path::Component;
    if !path.is_absolute() || path.as_os_str().len() > MAX_PATH {
        return None;
    }
    let mut out = Vec::new();
    for c in path.components() {
        match c {
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(name) => out.push(name.to_os_string()),
            Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

#[cfg(unix)]
fn c_name(name: &std::ffi::OsStr) -> Option<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt as _;
    std::ffi::CString::new(name.as_bytes()).ok()
}

#[cfg(unix)]
fn stat_at(fd: i32, name: &std::ffi::CStr, flags: i32) -> Option<libc::stat> {
    let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: an open descriptor, a NUL-terminated name, a stat to fill.
    (unsafe { libc::fstatat(fd, name.as_ptr(), st.as_mut_ptr(), flags) } == 0).then(|| unsafe { st.assume_init() })
}

/// The target of the link `name` in the open folder `parent`, when the link can be trusted: the system (root) or this
/// process's user owns it, and the folder it is in is theirs and no one else may change it (or it is sticky: then only
/// the link's owner may). None for any other link, and for what is not a link.
/// Whether a link (`link_mode`, owned by `link_uid`) in a folder (`folder_mode`, `folder_uid`) can be trusted by the
/// user `me`: see [`trusted_link`].
#[cfg(unix)]
fn trusted(link_mode: u32, link_uid: libc::uid_t, folder_mode: u32, folder_uid: libc::uid_t, me: libc::uid_t) -> bool {
    let ours = |uid: libc::uid_t| uid == 0 || uid == me;
    let others_write = folder_mode & 0o022 != 0;
    let sticky = folder_mode & libc::S_ISVTX as u32 != 0;
    link_mode & libc::S_IFMT as u32 == libc::S_IFLNK as u32 && ours(link_uid) && ours(folder_uid) && (!others_write || sticky)
}

#[cfg(unix)]
fn trusted_link(parent: i32, name: &std::ffi::CStr) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt as _;
    // SAFETY: no argument.
    let me = unsafe { libc::geteuid() };
    let link = stat_at(parent, name, libc::AT_SYMLINK_NOFOLLOW)?;
    let folder = stat_at(parent, c".", 0)?;
    if !trusted(link.st_mode as u32, link.st_uid, folder.st_mode as u32, folder.st_uid, me) {
        return None;
    }
    let mut buffer = vec![0u8; MAX_PATH + 1];
    // SAFETY: an open descriptor, a NUL-terminated name, a buffer of its length.
    let n = unsafe { libc::readlinkat(parent, name.as_ptr(), buffer.as_mut_ptr().cast(), buffer.len()) };
    // (-1: an error; a target that fills the buffer may have been cut.)
    let n = usize::try_from(n).ok().filter(|&n| n <= MAX_PATH)?;
    buffer.truncate(n);
    Some(std::path::PathBuf::from(std::ffi::OsString::from_vec(buffer)))
}

/// How a folder on the way is opened: never through a link (the flags are whole here, not put together in a call).
#[cfg(unix)]
const OPEN_FOLDER: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW;
/// How a file of the folder is opened to be read: never through a link, never waiting on a pipe.
#[cfg(unix)]
const OPEN_FILE: i32 = libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOFOLLOW;
/// How a partial file is made: new (so never an existing file or a link's target).
#[cfg(unix)]
const MAKE_FILE: i32 = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;

/// `name` in the open folder `parent`, opened with `flags` (one of [`OPEN_FOLDER`], [`OPEN_FILE`]).
#[cfg(unix)]
fn open_at(parent: i32, name: &std::ffi::CStr, flags: i32) -> Result<File, std::io::Error> {
    use std::os::unix::io::FromRawFd as _;
    // SAFETY: an open descriptor and a NUL-terminated name; the descriptor made is owned by the File.
    let fd = unsafe { libc::openat(parent, name.as_ptr(), flags) };
    if fd == -1 { Err(std::io::Error::last_os_error()) } else { Ok(unsafe { File::from_raw_fd(fd) }) }
}

#[cfg(unix)]
impl Folder {
    /// The folder at `path`, an absolute path, walked from `/` one folder at a time without following a link but a
    /// trusted one ([`trusted_link`]) before the last name. None when it is not a folder, or a link is on the way.
    pub fn open(path: &Path) -> Option<Folder> {
        use std::os::unix::io::AsRawFd as _;
        let mut pending = names_from_root(path)?;
        let mut links = 0;
        'walk: loop {
            let mut fd = open_at(libc::AT_FDCWD, c"/", OPEN_FOLDER).ok()?;
            let mut walked = std::path::PathBuf::from("/");
            for (i, name) in pending.iter().enumerate() {
                let c = c_name(name)?;
                match open_at(fd.as_raw_fd(), &c, OPEN_FOLDER) {
                    Ok(next) => {
                        fd = next;
                        walked.push(name);
                    }
                    Err(_) => {
                        // (The last name is never a link's; one on the way is followed when trusted, from `/` again.)
                        links += 1;
                        if i + 1 == pending.len() || links > MAX_LINKS {
                            return None;
                        }
                        let target = trusted_link(fd.as_raw_fd(), &c)?;
                        let mut next = if target.is_absolute() { target } else { walked.join(target) };
                        for rest in &pending[i + 1..] {
                            next.push(rest);
                        }
                        pending = names_from_root(&next)?;
                        continue 'walk;
                    }
                }
            }
            return Some(Folder { fd });
        }
    }

    fn raw(&self) -> i32 {
        use std::os::unix::io::AsRawFd as _;
        self.fd.as_raw_fd()
    }

    /// A file of the folder, `max` bytes at most.
    pub fn read(&self, name: &str, max: u64) -> Found {
        let Some(c) = plain_name(name).then(|| std::ffi::CString::new(name).ok()).flatten() else { return Found::Refused };
        let file = match open_at(self.raw(), &c, OPEN_FILE) {
            Ok(file) => file,
            Err(e) => return if e.kind() == std::io::ErrorKind::NotFound { Found::Missing } else { Found::Refused },
        };
        match file.metadata() {
            Ok(m) if m.is_file() && m.len() <= max => bounded(file, max).map_or(Found::Refused, Found::Data),
            _ => Found::Refused,
        }
    }

    /// The names of the folder's entries that `keep` keeps ([`MAX_ENTRIES`] looked at at most): read through the open
    /// folder on Linux; by its path elsewhere, every file then still opened through the open folder.
    pub fn names(&self, path: &Path, keep: fn(&str) -> bool) -> Vec<String> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let listed = std::fs::read_dir(format!("/proc/self/fd/{}", self.raw()));
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let listed = std::fs::read_dir(path);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let _ = path;
        kept(listed, keep)
    }

    /// Puts `bytes` in the folder as `name`, whole: written under `partial` (made new, not through a link), then renamed.
    pub fn write(&self, name: &str, partial: &str, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write as _;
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
        let fd = unsafe { libc::openat(self.raw(), p.as_ptr(), MAKE_FILE, 0o600 as libc::c_uint) };
        if fd == -1 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: the descriptor just made, owned by the File.
        let mut file = unsafe { <File as std::os::unix::io::FromRawFd>::from_raw_fd(fd) };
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

#[cfg(windows)]
mod windows {
    use std::os::windows::io::AsRawHandle as _;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(file: *mut std::ffi::c_void, path: *mut u16, length: u32, flags: u32) -> u32;
    }

    pub const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    pub const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    pub const FILE_SHARE_READ: u32 = 1;
    pub const FILE_SHARE_WRITE: u32 = 2;
    pub const FILE_LIST_DIRECTORY: u32 = 1;
    pub const FILE_READ_ATTRIBUTES: u32 = 0x80;
    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    /// A folder is held to list it and read what it is (the flags whole here, not put together in a call).
    pub const FOLDER_ACCESS: u32 = FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
    /// Others may read and write in it, never delete or rename it while it is held.
    pub const SHARE: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
    /// A folder opened as itself, a reparse point (link, junction) as itself and not its target.
    pub const FOLDER_FLAGS: u32 = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;

    /// What `file` is, by its final path (`\\?\C:\…`: links, junctions and mounted folders resolved).
    pub fn final_path(file: &std::fs::File) -> Option<std::path::PathBuf> {
        use std::os::windows::ffi::OsStringExt as _;
        let mut buffer = vec![0u16; 1024];
        loop {
            // SAFETY: an open handle and a buffer of its length (FILE_NAME_NORMALIZED | VOLUME_NAME_DOS).
            let n = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), buffer.as_mut_ptr(), buffer.len() as u32, 0) } as usize;
            if n == 0 || n > 32_768 {
                return None;
            }
            if n < buffer.len() {
                buffer.truncate(n);
                return Some(std::ffi::OsString::from_wide(&buffer).into());
            }
            buffer.resize(n + 1, 0);
        }
    }

    /// Whether two final paths are the same (Windows' names are said in any case).
    pub fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
        a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
    }

    pub fn reparse(m: &std::fs::Metadata) -> bool {
        use std::os::windows::fs::MetadataExt as _;
        m.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    }
}

#[cfg(windows)]
impl Folder {
    /// The folder at `path`, held open when it is a folder and not a reparse point (a link, a junction). Held without
    /// sharing its deletion: it is not renamed, nor swapped for a junction, while held.
    pub fn open(path: &Path) -> Option<Folder> {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows::*;
        let handle = std::fs::OpenOptions::new()
            .access_mode(FOLDER_ACCESS)
            .share_mode(SHARE)
            .custom_flags(FOLDER_FLAGS)
            .open(path)
            .ok()?;
        let m = handle.metadata().ok()?;
        if !m.is_dir() || reparse(&m) {
            return None;
        }
        let real = final_path(&handle)?;
        Some(Folder { handle, real })
    }

    /// Whether the open `file` is directly in this folder, by both their final paths.
    fn holds(&self, file: &File) -> bool {
        let _ = &self.handle;
        windows::final_path(file).is_some_and(|p| p.parent().is_some_and(|parent| windows::same(parent, &self.real)))
    }

    /// A file of the folder, `max` bytes at most, opened without following a reparse point.
    pub fn read(&self, name: &str, max: u64) -> Found {
        use std::os::windows::fs::OpenOptionsExt as _;
        if !plain_name(name) || name.contains(':') {
            return Found::Refused;
        }
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(windows::SHARE)
            .custom_flags(windows::FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.real.join(name));
        match opened {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Found::Missing,
            Err(_) => Found::Refused,
            Ok(file) => match file.metadata() {
                Ok(m) if m.is_file() && !windows::reparse(&m) && m.len() <= max && self.holds(&file) => {
                    bounded(file, max).map_or(Found::Refused, Found::Data)
                }
                _ => Found::Refused,
            },
        }
    }

    /// The names of the folder's entries that `keep` keeps ([`MAX_ENTRIES`] looked at at most).
    pub fn names(&self, _path: &Path, keep: fn(&str) -> bool) -> Vec<String> {
        kept(std::fs::read_dir(&self.real), keep)
    }

    /// Puts `bytes` in the folder as `name`, whole: written under `partial` (made new, not through a reparse point,
    /// checked to be in the folder), then renamed over it.
    pub fn write(&self, name: &str, partial: &str, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write as _;
        use std::os::windows::fs::OpenOptionsExt as _;
        if !plain_name(name) || !plain_name(partial) || name.contains(':') || partial.contains(':') {
            return Err("not a file's name".into());
        }
        let target = self.real.join(name);
        if std::fs::symlink_metadata(&target).is_ok_and(|m| windows::reparse(&m) || !m.is_file()) {
            return Err("the setting's file is a link or not a file".into());
        }
        let p = self.real.join(partial);
        let _ = std::fs::remove_file(&p);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(windows::FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&p)
            .map_err(|e| e.to_string())?;
        if !self.holds(&file) {
            drop(file);
            return Err("the setting's file is not in its folder".into());
        }
        file.write_all(bytes).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&p, &target).map_err(|e| {
            let _ = std::fs::remove_file(&p);
            e.to_string()
        })
    }
}

/// Elsewhere (neither Unix nor Windows): no folder is opened.
#[cfg(not(any(unix, windows)))]
impl Folder {
    pub fn open(_path: &Path) -> Option<Folder> {
        None
    }

    pub fn read(&self, _name: &str, _max: u64) -> Found {
        Found::Refused
    }

    pub fn names(&self, _path: &Path, _keep: fn(&str) -> bool) -> Vec<String> {
        Vec::new()
    }

    pub fn write(&self, _name: &str, _partial: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("no settings on this system".into())
    }
}

/// The Windows reader's tests (run on Windows only: the PC; the VM type-checks them).
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lfh-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A junction (no privilege needed, unlike a symbolic link), made by cmd.exe from its absolute path.
    fn junction(at: &Path, to: &Path) -> bool {
        let cmd = std::env::var_os("SystemRoot").map_or_else(|| "C:\\Windows".into(), std::path::PathBuf::from).join("System32\\cmd.exe");
        std::process::Command::new(cmd).arg("/C").arg("mklink").arg("/J").arg(at).arg(to).output().is_ok_and(|o| o.status.success())
    }

    #[test]
    fn a_folder_is_held_and_its_files_read_within_their_bound() {
        let dir = scratch("w-read");
        std::fs::write(dir.join("a.json"), b"0123456789").unwrap();
        std::fs::write(dir.join("b.txt"), b"x").unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        let folder = Folder::open(&dir).expect("a folder is opened");
        assert_eq!(folder.read("a.json", 10), Found::Data(b"0123456789".to_vec()), "a file at its bound");
        assert_eq!(folder.read("a.json", 9), Found::Refused, "one byte over");
        assert_eq!(folder.read("missing.json", 10), Found::Missing);
        assert_eq!(folder.read("sub", 10), Found::Refused, "a folder is not read");
        assert_eq!(folder.read("..", 10), Found::Refused, "not a plain name");
        assert_eq!(folder.read("a.json:stream", 10), Found::Refused, "no stream after a name");
        let mut names = folder.names(&dir, |n| n.ends_with(".json"));
        names.sort();
        assert_eq!(names, vec!["a.json".to_string()], "listed while held (others may read it)");
        let outside = scratch("w-outside");
        std::fs::write(outside.join("o.json"), b"{}").unwrap();
        assert!(!folder.holds(&File::open(outside.join("o.json")).unwrap()), "a file of another folder");
        assert!(folder.holds(&File::open(dir.join("a.json")).unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn a_file_or_a_junction_is_not_opened_as_a_folder() {
        let dir = scratch("w-open");
        std::fs::write(dir.join("f"), b"x").unwrap();
        assert!(Folder::open(&dir.join("f")).is_none(), "a file");
        assert!(Folder::open(&dir.join("none")).is_none(), "nothing");
        let real = scratch("w-real");
        std::fs::write(real.join("r.json"), b"{}").unwrap();
        if junction(&dir.join("j"), &real) {
            assert!(Folder::open(&dir.join("j")).is_none(), "a junction");
            let folder = Folder::open(&dir).unwrap();
            assert_eq!(folder.read("j", 1 << 20), Found::Refused, "a junction in the folder");
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&real);
    }

    #[test]
    fn a_write_is_whole_and_only_of_a_plain_file() {
        let dir = scratch("w-write");
        std::fs::create_dir(dir.join("d")).unwrap();
        let folder = Folder::open(&dir).unwrap();
        folder.write("theme.json", ".theme.partial", b"dark").unwrap();
        folder.write("theme.json", ".theme.partial", b"light").unwrap();
        assert_eq!(std::fs::read(dir.join("theme.json")).unwrap(), b"light", "written over");
        assert!(!dir.join(".theme.partial").exists());
        for (name, partial) in [("..", "p"), ("x", ".."), ("x:s", "p"), ("x", "p:s")] {
            assert!(folder.write(name, partial, b"no").is_err(), "{name} {partial}");
        }
        let e = folder.write("d", ".d.partial", b"no").unwrap_err();
        assert!(e.contains("not a file"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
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
        let mut names = folder.names(&dir, |_| true);
        names.sort();
        assert_eq!(names, ["1-1.json", "2-1.json", "3-1.json", "4-1.json"]);
        assert_eq!(folder.names(&dir, |n| n.starts_with('3')), ["3-1.json"], "only the names kept");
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
    fn a_link_on_the_way_is_followed_only_when_no_one_else_may_change_it() {
        use std::os::unix::fs::PermissionsExt as _;
        let base = scratch("walk");
        std::fs::create_dir_all(base.join("real/stats")).unwrap();
        std::fs::write(base.join("real/stats/1-1.json"), "{}").unwrap();
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A link of this user's, in a folder only this user writes: followed (relative and absolute targets).
        std::os::unix::fs::symlink("real", base.join("mine")).unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("mine-absolute")).unwrap();
        let through = Folder::open(&base.join("mine/stats")).expect("a trusted link on the way");
        assert_eq!(through.read("1-1.json", 10), Found::Data(b"{}".to_vec()));
        assert!(Folder::open(&base.join("mine-absolute/stats")).is_some());
        assert!(Folder::open(&base.join("mine/../real/stats")).is_some(), "`..` taken lexically");
        // The last name a link: never.
        std::os::unix::fs::symlink("real/stats", base.join("last")).unwrap();
        assert!(Folder::open(&base.join("last")).is_none());
        // The same link in a folder anyone may change (no sticky bit): not followed.
        let open = base.join("open");
        std::fs::create_dir(&open).unwrap();
        std::os::unix::fs::symlink(base.join("real"), open.join("link")).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(Folder::open(&open.join("link/stats")).is_none(), "a link others could swap");
        // Sticky: only the link's owner may change it, so it is followed.
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o1777)).unwrap();
        assert!(Folder::open(&open.join("link/stats")).is_some());
        // A loop of links ends.
        std::os::unix::fs::symlink("loop-b", base.join("loop-a")).unwrap();
        std::os::unix::fs::symlink("loop-a", base.join("loop-b")).unwrap();
        assert!(Folder::open(&base.join("loop-a/x")).is_none());
        // Not absolute, or missing: no folder.
        assert!(Folder::open(Path::new("relative/stats")).is_none());
        assert!(Folder::open(&base.join("missing/stats")).is_none());
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    #[cfg(unix)]
    fn a_link_is_trusted_only_when_no_one_else_may_change_it() {
        let link = libc::S_IFLNK as u32 | 0o777;
        let (me, root, other) = (1000, 0, 1001);
        let folder = libc::S_IFDIR as u32 | 0o755;
        let open_folder = libc::S_IFDIR as u32 | 0o777;
        let sticky = open_folder | libc::S_ISVTX as u32;
        assert!(trusted(link, me, folder, me, me));
        assert!(trusted(link, root, folder, root, me), "the system's");
        assert!(trusted(link, me, sticky, root, me), "/tmp: only the link's owner may change it");
        assert!(!trusted(link, other, folder, me, me), "another user's link");
        assert!(!trusted(link, me, folder, other, me), "in another user's folder");
        assert!(!trusted(link, other, folder, other, me));
        assert!(!trusted(link, me, open_folder, me, me), "in a folder others may write");
        assert!(!trusted(link, me, libc::S_IFDIR as u32 | 0o775, me, me), "the group may write");
        assert!(!trusted(libc::S_IFREG as u32 | 0o644, me, folder, me, me), "not a link");
        assert!(!trusted(libc::S_IFDIR as u32 | 0o755, me, folder, me, me), "a folder is not a link");
        // A real one: `/bin` is the system's link on a merged /usr.
        if std::fs::symlink_metadata("/bin").is_ok_and(|m| m.file_type().is_symlink()) {
            let root_dir = std::fs::File::open("/").unwrap();
            use std::os::fd::AsRawFd as _;
            assert_eq!(trusted_link(root_dir.as_raw_fd(), c"bin"), Some(std::fs::read_link("/bin").unwrap()));
        }
    }

    #[test]
    #[cfg(unix)]
    fn forty_links_on_the_way_are_followed_and_not_one_more() {
        // (Its real path, only this user may change it: the links in it are trusted, and no other is on the way.)
        let dir = scratch("chain").canonicalize().unwrap();
        std::fs::set_permissions(&dir, { use std::os::unix::fs::PermissionsExt as _; std::fs::Permissions::from_mode(0o755) }).unwrap();
        std::fs::create_dir_all(dir.join("real/x")).unwrap();
        let chain = |count: usize| {
            for i in 1..=count {
                let to = if i == count { "real".to_string() } else { format!("c{count}-{}", i + 1) };
                std::os::unix::fs::symlink(to, dir.join(format!("c{count}-{i}"))).unwrap();
            }
            Folder::open(&dir.join(format!("c{count}-1/x")))
        };
        assert!(chain(MAX_LINKS).is_some(), "{MAX_LINKS} links");
        assert!(chain(MAX_LINKS + 1).is_none(), "one more");
        std::os::unix::fs::symlink("loop-b", dir.join("loop-a")).unwrap();
        std::os::unix::fs::symlink("loop-a", dir.join("loop-b")).unwrap();
        assert!(Folder::open(&dir.join("loop-a/x")).is_none(), "a loop ends");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn a_pipe_or_a_folder_in_the_folder_is_not_read() {
        let dir = scratch("pipe");
        let fifo = std::ffi::CString::new(dir.join("p").into_os_string().into_encoded_bytes()).unwrap();
        // SAFETY: a NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        std::fs::create_dir(dir.join("d")).unwrap();
        let folder = Folder::open(&dir).unwrap();
        assert!(matches!(folder.read("p", 1 << 20), Found::Refused), "a pipe, not waited on");
        assert!(matches!(folder.read("d", 1 << 20), Found::Refused), "a folder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_is_read_whole_up_to_its_bound_and_refused_past_it() {
        let dir = scratch("bound");
        let file = dir.join("f");
        std::fs::write(&file, b"0123456789").unwrap();
        assert_eq!(read_system(&file, 10).as_deref(), Some(&b"0123456789"[..]));
        assert_eq!(read_system(&file, 9), None, "one byte over");
        assert_eq!(read_system(&file, 11).as_deref(), Some(&b"0123456789"[..]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_from_root_are_lexical() {
        let names = |p: &str| names_from_root(Path::new(p)).map(|v| v.iter().map(|n| n.to_string_lossy().into_owned()).collect::<Vec<_>>());
        assert_eq!(names("/a/./b/../c"), Some(vec!["a".to_string(), "c".to_string()]));
        assert_eq!(names("/../a"), Some(vec!["a".to_string()]), "never above /");
        assert_eq!(names("a/b"), None);
        assert_eq!(names(&format!("/{}", "a".repeat(MAX_PATH))), None, "too long");
        assert_eq!(names(&format!("/{}", "a".repeat(MAX_PATH - 1))).map(|v| v.len()), Some(1), "MAX_PATH bytes in all");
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

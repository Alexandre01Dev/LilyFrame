//! A folder of this user's own, checked rather than believed: the JS code cache's (code_cache.rs) and FrogLight's
//! start-up snapshots' (froglight/src/snapshot.rs takes this file by its path).
//!
//! A folder found on disk is used only when it is exactly what this module makes:
//! - Windows: not a reparse point (a junction, a link), owned by the user the process runs as (its token's user, also
//!   when elevated), with a protected access list of one entry granting that user full control, inherited by what is
//!   made in it. Its handle is then held for the process's life without delete sharing: the folder cannot be renamed,
//!   removed or replaced while it is used;
//! - elsewhere: opened without following a link, a directory of the effective user's, mode 0700 (nothing for group or
//!   others); the files in it are opened relative to that open folder (openat), without following a link.
//!
//! Anything else (made by another, with rights for others, a link) is moved aside under a name of its own and removed
//! as far as it can be, and a new folder made in its place: what was in it is never read. When it cannot be moved,
//! the folder is not used; nor when it is outside LilyFrame's own cache and holds anything but the files kept in such
//! folders (`only_ours`): it is a folder of somebody's, named to a cache by mistake (`LFJS_CODE_CACHE=~/project`), and
//! stays as it is. A file in it is read only when it is a plain file with one link, of this user's, granting
//! nobody else (`read`).

use std::path::{Path, PathBuf};

/// What `read` found.
#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    /// No such file.
    Missing,
    /// A file not to read: a link, another's, with rights for others, too big.
    Refused,
    /// A file with more than one link: one being put in place by another process (or planted), to try again shortly.
    Busy,
    /// Its bytes.
    Data(Vec<u8>),
}

struct Held {
    dir: PathBuf,
    #[allow(dead_code)]
    file: std::fs::File,
}

static HELD: std::sync::Mutex<Vec<Held>> = std::sync::Mutex::new(Vec::new());

/// Makes sure `dir` is this user's own folder (see the module's comment), made when it is not there: true when it can
/// be used. Once true, it stays so for the process (the folder held), unless `release`d.
pub fn claim(dir: &Path) -> bool {
    let Ok(mut held) = HELD.lock() else { return false };
    if held.iter().any(|h| h.dir == dir) {
        return true;
    }
    if let Some(parent) = dir.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    for _ in 0..3 {
        sys::make(dir);
        match sys::inspect(dir) {
            Inspect::Ours(file) => {
                held.push(Held { dir: dir.to_path_buf(), file });
                return true;
            }
            // (Moved away meanwhile: made again.)
            Inspect::Missing => continue,
            Inspect::NotOurs => {
                if !in_own_cache(dir, |name| std::env::var_os(name)) && !only_ours(dir) {
                    eprintln!("lilyframe: {} holds files that are no cache's: it is left as it is, and nothing is kept in it", dir.display());
                    return false;
                }
                if !move_aside(dir) {
                    return false;
                }
            }
            Inspect::Failed => return false,
        }
    }
    false
}

/// Lets go of a claimed folder (a test removing it).
pub fn release(dir: &Path) {
    if let Ok(mut held) = HELD.lock() {
        held.retain(|h| h.dir != dir);
    }
}

/// Whether a folder is inside LilyFrame's own cache, where no setting puts it (`~/.cache/lilyframe`, `LilyFrame` in Windows'
/// local application data): whatever it holds, folders of native sites or the inspector's page, is a cache's.
fn in_own_cache(dir: &Path, variable: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    let inside = |name: &str, below: &str| {
        variable(name).filter(|root| !root.is_empty()).is_some_and(|root| dir.strip_prefix(Path::new(&root).join(below)).is_ok_and(|rest| rest.components().next().is_some()))
    };
    let plain = dir.components().all(|part| !matches!(part, std::path::Component::ParentDir));
    plain && (inside("LOCALAPPDATA", "LilyFrame") || inside("HOME", ".cache/lilyframe"))
}

/// Whether a folder holds nothing but the files its callers make: the code cache's key and its sources' (`-m.bin`, `-s.bin`),
/// the snapshots', the compiled pages' and parts', one half written. (A link, or a file in the folder's place, holds none: it
/// alone is taken away.) What could not be read is not known to be ours.
fn only_ours(dir: &Path) -> bool {
    if std::fs::symlink_metadata(dir).is_ok_and(|m| !m.is_dir()) {
        return true;
    }
    const ENDS: [&str; 6] = ["-m.bin", "-s.bin", ".lfb", ".lfc", ".lfk", ".tmp"];
    let ours = |name: &str| matches!(name, "key" | ".DS_Store") || ENDS.iter().any(|end| name.ends_with(end));
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.into_iter().all(|e| e.is_ok_and(|e| ours(&e.file_name().to_string_lossy()) && e.file_type().is_ok_and(|t| !t.is_dir())))
}

/// Moves a folder that is not to be trusted out of the way (`<name>.untrusted-<pid>-<time>` beside it), then removes
/// what it can of it (std's removal does not follow links). False when it cannot be moved.
fn move_aside(dir: &Path) -> bool {
    let Some(name) = dir.file_name() else { return false };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let aside = dir.with_file_name(format!("{}.untrusted-{}-{stamp}", name.to_string_lossy(), std::process::id()));
    if !sys::rename_no_replace(dir, &aside) {
        return false;
    }
    if std::fs::symlink_metadata(&aside).is_ok_and(|m| m.is_dir()) {
        let _ = std::fs::remove_dir_all(&aside);
    } else {
        let _ = std::fs::remove_file(&aside).or_else(|_| std::fs::remove_dir(&aside));
    }
    true
}

enum Inspect {
    Ours(std::fs::File),
    Missing,
    NotOurs,
    Failed,
}

/// A file of a claimed folder, read when it is a plain file with one link, of this user's, granting nobody else, of at
/// most `max` bytes.
pub fn read(dir: &Path, name: &str, max: u64) -> Read {
    if !claim(dir) {
        return Read::Refused;
    }
    sys::read(dir, name, max)
}

#[cfg(unix)]
#[derive(Debug, PartialEq, Eq)]
pub enum Comparison {
    Missing,
    Equal,
    /// A mismatch, a read failure or a file we must not trust.
    Refused,
}

/// Check a large cached image against the complete trusted input without
/// keeping a second copy. Only a genuinely missing file can be created.
#[cfg(unix)]
pub fn compare(dir: &Path, name: &str, expected: &[u8]) -> Comparison {
    use std::io::Read as _;
    if !claim(dir) {
        return Comparison::Refused;
    }
    let mut file = match sys::open_checked(dir, name, expected.len() as u64) {
        Ok(file) => file,
        Err(Read::Missing) => return Comparison::Missing,
        Err(_) => return Comparison::Refused,
    };
    let mut buf = [0; 64 * 1024];
    for chunk in expected.chunks(buf.len()) {
        let part = &mut buf[..chunk.len()];
        if file.read_exact(part).is_err() || part != chunk {
            return Comparison::Refused;
        }
    }
    // Check EOF as well, even if the file grew after the metadata check.
    match file.read(&mut buf[..1]) {
        Ok(0) => Comparison::Equal,
        _ => Comparison::Refused,
    }
}

/// Puts a new file in a claimed folder, whole (written under a name of its own, flushed to the disk, then put in place
/// unless one is there already): false when it could not, or one was there.
pub fn create(dir: &Path, name: &str, bytes: &[u8]) -> bool {
    claim(dir) && sys::create(dir, name, bytes)
}

/// Removes a file of a claimed folder.
pub fn remove(dir: &Path, name: &str) {
    if claim(dir) {
        sys::remove(dir, name);
    }
}

/// A temporary name in a folder, unique in the process (its id, its thread's, a counter) for a file opened with
/// create_new.
pub fn temporary_name(name: &str) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let thread = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        std::thread::current().id().hash(&mut h);
        h.finish() as u32
    };
    format!("{name}.{}-{thread:08x}-{n}.tmp", std::process::id())
}

#[cfg(windows)]
mod sys {
    use super::{Inspect, Read};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    type Handle = *mut c_void;

    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        descriptor: *mut c_void,
        inherit: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct FileInformation {
        attributes: u32,
        created: [u32; 2],
        accessed: [u32; 2],
        written: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateDirectoryW(path: *const u16, attributes: *const SecurityAttributes) -> i32;
        fn GetFileInformationByHandle(file: Handle, information: *mut FileInformation) -> i32;
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn GetTokenInformation(token: Handle, class: u32, information: *mut c_void, length: u32, returned: *mut u32) -> i32;
        fn ConvertSidToStringSidW(sid: *mut c_void, text: *mut *mut u16) -> i32;
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl: *const u16, revision: u32, descriptor: *mut *mut c_void, size: *mut u32) -> i32;
        fn ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor: *mut c_void, revision: u32, information: u32, text: *mut *mut u16, length: *mut u32) -> i32;
        fn GetSecurityInfo(handle: Handle, kind: u32, information: u32, owner: *mut *mut c_void, group: *mut *mut c_void, dacl: *mut *mut c_void, sacl: *mut *mut c_void, descriptor: *mut *mut c_void) -> u32;
    }

    const READ_CONTROL: u32 = 0x0002_0000;
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const OWNER_SECURITY_INFORMATION: u32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 4;
    const LABEL_SECURITY_INFORMATION: u32 = 0x10;
    const SE_FILE_OBJECT: u32 = 1;
    const TOKEN_QUERY: u32 = 8;
    const TOKEN_USER: u32 = 1;

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    fn from_wide(p: *const u16) -> String {
        // SAFETY: a NUL-terminated string the system gave.
        unsafe {
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        }
    }

    /// The SID of the user this process runs as (its token's user), as SDDL writes it in a descriptor: its string form,
    /// or the alias SDDL gives it (LA for this machine's own Administrator, whose SID a descriptor names so), read once.
    pub fn user_sid() -> Option<&'static str> {
        static SID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        SID.get_or_init(|| {
            let sid = token_sid()?;
            // The descriptor "O:<sid>" made, then written back: the owner as every descriptor read later spells it.
            let sddl: Vec<u16> = format!("O:{sid}").encode_utf16().chain(Some(0)).collect();
            // SAFETY: a NUL-terminated string; the descriptor and the text freed with LocalFree.
            unsafe {
                let mut descriptor = std::ptr::null_mut();
                if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut descriptor, std::ptr::null_mut()) == 0 {
                    return None;
                }
                let mut text: *mut u16 = std::ptr::null_mut();
                let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, 1, OWNER_SECURITY_INFORMATION, &mut text, std::ptr::null_mut()) != 0;
                LocalFree(descriptor);
                if !ok {
                    return None;
                }
                let s = from_wide(text);
                LocalFree(text.cast());
                s.strip_prefix("O:").map(str::to_string)
            }
        })
        .as_deref()
    }

    /// The token user's SID in its string form.
    fn token_sid() -> Option<String> {
        {
            // SAFETY: the process's own token, queried into a buffer of the size it asks for, then closed.
            unsafe {
                let mut token: Handle = std::ptr::null_mut();
                if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                    return None;
                }
                let mut needed = 0u32;
                GetTokenInformation(token, TOKEN_USER, std::ptr::null_mut(), 0, &mut needed);
                let mut buffer = vec![0u64; (needed as usize).div_ceil(8).max(1)];
                let ok = GetTokenInformation(token, TOKEN_USER, buffer.as_mut_ptr().cast(), needed, &mut needed) != 0;
                CloseHandle(token);
                if !ok {
                    return None;
                }
                // TOKEN_USER: { SID_AND_ATTRIBUTES { PSID Sid; DWORD Attributes; } }
                let sid = *(buffer.as_ptr() as *const *mut c_void);
                let mut text: *mut u16 = std::ptr::null_mut();
                if ConvertSidToStringSidW(sid, &mut text) == 0 {
                    return None;
                }
                let s = from_wide(text);
                LocalFree(text.cast());
                Some(s)
            }
        }
    }

    /// The owner, the access list and the integrity label of an open file or folder, as SDDL
    /// ("O:<sid>D:<flags>(ace)...S:(ML;...;<level>)", the label's part only when it has one).
    fn sddl_of(file: &std::fs::File) -> Option<String> {
        // SAFETY: a handle opened with READ_CONTROL; the descriptor and the text freed with LocalFree.
        unsafe {
            let mut descriptor: *mut c_void = std::ptr::null_mut();
            let (mut owner, mut dacl) = (std::ptr::null_mut(), std::ptr::null_mut());
            let information = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION;
            if GetSecurityInfo(file.as_raw_handle(), SE_FILE_OBJECT, information, &mut owner, std::ptr::null_mut(), &mut dacl, std::ptr::null_mut(), &mut descriptor) != 0 {
                return None;
            }
            let mut text: *mut u16 = std::ptr::null_mut();
            let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, 1, information, &mut text, std::ptr::null_mut()) != 0;
            LocalFree(descriptor);
            if !ok {
                return None;
            }
            let s = from_wide(text);
            LocalFree(text.cast());
            Some(s)
        }
    }

    /// Whether an SDDL's integrity label, if any, is medium or above: none (medium, implied), ME, MP, HI, SI, or a
    /// S-1-16-<level> of 8192 or more. A lower one (LW, untrusted) is what a low-integrity process gives what it makes:
    /// not this user's at its own level.
    pub fn label_at_least_medium(sddl: &str) -> bool {
        let Some(s) = sddl.find("S:") else { return true };
        let mut entries = &sddl[s + 2..];
        // (The label's flags, if any, before its entries.)
        entries = &entries[entries.find('(').unwrap_or(entries.len())..];
        while let Some(body) = entries.strip_prefix('(') {
            let Some(end) = body.find(')') else { return false };
            let ace = &body[..end];
            if ace.starts_with("ML;") {
                let level = ace.rsplit(';').next().unwrap_or("");
                let ok = match level {
                    "ME" | "MP" | "HI" | "SI" => true,
                    l => l.strip_prefix("S-1-16-").and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n >= 0x2000),
                };
                if !ok {
                    return false;
                }
            }
            entries = &body[end + 1..];
        }
        true
    }

    /// An SDDL's owner, its access list's flags and its entries (its label's part, if any, left out).
    pub fn parts(sddl: &str) -> Option<(&str, &str, Vec<&str>)> {
        let rest = sddl.strip_prefix("O:")?;
        let d = rest.find("D:")?;
        let (owner, dacl) = (&rest[..d], &rest[d + 2..]);
        let dacl = &dacl[..dacl.find("S:").unwrap_or(dacl.len())];
        let first = dacl.find('(').unwrap_or(dacl.len());
        let flags = &dacl[..first];
        let mut aces = Vec::new();
        let mut entries = &dacl[first..];
        while let Some(body) = entries.strip_prefix('(') {
            let end = body.find(')')?;
            aces.push(&body[..end]);
            entries = &body[end + 1..];
        }
        entries.is_empty().then_some((owner, flags, aces))
    }

    /// Whether a folder's SDDL is exactly the one `make` gives: owned by `sid`, protected, one entry granting `sid` full
    /// control inherited by files and folders.
    pub fn is_own_folder(sddl: &str, sid: &str) -> bool {
        let Some((owner, flags, aces)) = parts(sddl) else { return false };
        label_at_least_medium(sddl)
            && owner == sid
            && flags.contains('P')
            && flags.chars().all(|c| "PAIR".contains(c))
            && aces.len() == 1
            && aces[0] == format!("A;OICI;FA;;;{sid}")
    }

    /// Whether a file's SDDL is owned by `sid`, at medium integrity or above, and has an access list whose entries grant
    /// `sid` and no one else (a null list, NO_ACCESS_CONTROL, grants everyone everything).
    pub fn is_own_file(sddl: &str, sid: &str) -> bool {
        let Some((owner, flags, aces)) = parts(sddl) else { return false };
        label_at_least_medium(sddl)
            && owner == sid
            && !flags.contains("NO_ACCESS_CONTROL")
            && !aces.is_empty()
            && aces.iter().all(|a| a.rsplit(';').next() == Some(sid) && a.starts_with("A;"))
    }

    pub fn make(dir: &Path) {
        let Some(sid) = user_sid() else { return };
        let sddl: Vec<u16> = format!("O:{sid}D:P(A;OICI;FA;;;{sid})").encode_utf16().chain(Some(0)).collect();
        let path = wide(dir);
        // SAFETY: NUL-terminated strings; the descriptor freed with LocalFree.
        unsafe {
            let mut descriptor = std::ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut descriptor, std::ptr::null_mut()) == 0 {
                return;
            }
            let attributes = SecurityAttributes { length: std::mem::size_of::<SecurityAttributes>() as u32, descriptor, inherit: 0 };
            CreateDirectoryW(path.as_ptr(), &attributes);
            LocalFree(descriptor);
        }
    }

    fn information(file: &std::fs::File) -> Option<FileInformation> {
        let mut info = FileInformation::default();
        // SAFETY: an open handle and a structure of the size the call fills.
        (unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0).then_some(info)
    }

    pub fn inspect(dir: &Path) -> Inspect {
        let Some(sid) = user_sid() else { return Inspect::Failed };
        // The folder itself, not what a reparse point names; no delete sharing: held, it cannot be renamed or removed.
        let opened = std::fs::OpenOptions::new()
            .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(dir);
        let file = match opened {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Inspect::Missing,
            // (Held by another process without the sharing asked: not to be trusted blindly, nor moved.)
            Err(_) => return Inspect::Failed,
        };
        let Some(info) = information(&file) else { return Inspect::Failed };
        if info.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 || info.attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
            drop(file);
            return Inspect::NotOurs;
        }
        match sddl_of(&file) {
            Some(s) if is_own_folder(&s, sid) => Inspect::Ours(file),
            Some(_) => {
                drop(file);
                Inspect::NotOurs
            }
            None => Inspect::Failed,
        }
    }

    pub fn sddl_of_path(path: &Path) -> Option<String> {
        let file = std::fs::OpenOptions::new()
            .access_mode(READ_CONTROL)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | 4)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .ok()?;
        sddl_of(&file)
    }

    pub fn rename_no_replace(from: &Path, to: &Path) -> bool {
        let (a, b) = (wide(from), wide(to));
        // SAFETY: NUL-terminated paths; flags 0: fails when `to` exists.
        unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) != 0 }
    }

    pub fn read(dir: &Path, name: &str, max: u64) -> Read {
        let Some(sid) = user_sid() else { return Read::Refused };
        let opened = std::fs::OpenOptions::new()
            .access_mode(GENERIC_READ | READ_CONTROL)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(dir.join(name));
        let mut file = match opened {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Read::Missing,
            // Open elsewhere without read sharing (another process putting its key in place): to try again.
            Err(e) if e.raw_os_error() == Some(32) => return Read::Busy,
            // Not readable by this user (an entry denying it): refused, removed and made again, not waited for.
            Err(_) => return Read::Refused,
        };
        let Some(info) = information(&file) else { return Read::Refused };
        if info.attributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0 {
            return Read::Refused;
        }
        if info.links != 1 {
            return Read::Busy;
        }
        if ((info.size_high as u64) << 32 | info.size_low as u64) > max || !sddl_of(&file).is_some_and(|s| is_own_file(&s, sid)) {
            return Read::Refused;
        }
        let mut bytes = Vec::new();
        use std::io::Read as _;
        match file.read_to_end(&mut bytes) {
            Ok(_) => Read::Data(bytes),
            Err(_) => Read::Refused,
        }
    }

    pub fn create(dir: &Path, name: &str, bytes: &[u8]) -> bool {
        let temporary = dir.join(super::temporary_name(name));
        let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).and_then(|mut f| {
            use std::io::Write;
            f.write_all(bytes)?;
            f.sync_all()
        });
        let placed = written.is_ok() && rename_no_replace(&temporary, &dir.join(name));
        if !placed {
            let _ = std::fs::remove_file(&temporary);
        }
        placed
    }

    pub fn remove(dir: &Path, name: &str) {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

#[cfg(unix)]
mod sys {
    use super::{Inspect, Read};
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    use std::path::Path;

    pub fn make(dir: &Path) {
        let _ = std::fs::DirBuilder::new().mode(0o700).create(dir);
    }

    pub fn inspect(dir: &Path) -> Inspect {
        let opened = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC).open(dir);
        let file = match opened {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Inspect::Missing,
            // A link (ELOOP) or not a folder (ENOTDIR): not this module's.
            Err(e) if matches!(e.raw_os_error(), Some(libc::ELOOP) | Some(libc::ENOTDIR)) => return Inspect::NotOurs,
            Err(_) => return Inspect::Failed,
        };
        let Ok(m) = file.metadata() else { return Inspect::Failed };
        // SAFETY: no arguments.
        let me = unsafe { libc::geteuid() };
        if m.is_dir() && m.uid() == me && m.mode() & 0o077 == 0 { Inspect::Ours(file) } else { Inspect::NotOurs }
    }

    pub fn rename_no_replace(from: &Path, to: &Path) -> bool {
        // (`to` is a name of its own: rename's replacing does not arise.)
        !to.exists() && std::fs::rename(from, to).is_ok()
    }

    /// The claimed folder's descriptor (held by `claim`), for openat.
    fn folder_fd(dir: &Path) -> Option<i32> {
        let held = super::HELD.lock().ok()?;
        held.iter().find(|h| h.dir == dir).map(|h| h.file.as_raw_fd())
    }

    fn c(name: &str) -> Option<CString> {
        (!name.contains('/')).then(|| CString::new(Path::new(name).as_os_str().as_bytes()).ok()).flatten()
    }

    pub(super) fn open_checked(dir: &Path, name: &str, max: u64) -> Result<std::fs::File, Read> {
        let (Some(fd), Some(n)) = (folder_fd(dir), c(name)) else { return Err(Read::Refused) };
        // Never block on a FIFO before the regular-file check.
        // SAFETY: an open folder's descriptor and a NUL-terminated name; the file's descriptor owned by the File.
        let opened = unsafe { libc::openat(fd, n.as_ptr(), libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK) };
        if opened < 0 {
            let e = std::io::Error::last_os_error();
            return Err(if e.kind() == std::io::ErrorKind::NotFound { Read::Missing } else { Read::Refused });
        }
        let file = unsafe { std::fs::File::from_raw_fd(opened) };
        let Ok(m) = file.metadata() else { return Err(Read::Refused) };
        // SAFETY: no arguments.
        let me = unsafe { libc::geteuid() };
        if !m.is_file() || m.uid() != me || m.mode() & 0o077 != 0 || m.len() > max {
            return Err(Read::Refused);
        }
        if m.nlink() != 1 {
            return Err(Read::Busy);
        }
        Ok(file)
    }

    pub fn read(dir: &Path, name: &str, max: u64) -> Read {
        let mut file = match open_checked(dir, name, max) {
            Ok(file) => file,
            Err(reason) => return reason,
        };
        let mut bytes = Vec::new();
        use std::io::Read as _;
        match file.read_to_end(&mut bytes) {
            Ok(_) => Read::Data(bytes),
            Err(_) => Read::Refused,
        }
    }

    pub fn create(dir: &Path, name: &str, bytes: &[u8]) -> bool {
        let (Some(fd), Some(n), Some(t)) = (folder_fd(dir), c(name), c(&super::temporary_name(name))) else { return false };
        // SAFETY: an open folder's descriptor and NUL-terminated names; the new file's descriptor owned by the File.
        unsafe {
            let made = libc::openat(fd, t.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC, 0o600 as libc::c_uint);
            if made < 0 {
                return false;
            }
            let mut file = std::fs::File::from_raw_fd(made);
            use std::io::Write;
            let written = file.write_all(bytes).and_then(|_| file.sync_all()).is_ok();
            drop(file);
            // Put in place unless there is one already (linkat does not replace), then the temporary name removed.
            let placed = written && libc::linkat(fd, t.as_ptr(), fd, n.as_ptr(), 0) == 0;
            libc::unlinkat(fd, t.as_ptr(), 0);
            placed
        }
    }

    pub fn remove(dir: &Path, name: &str) {
        if let (Some(fd), Some(n)) = (folder_fd(dir), c(name)) {
            // SAFETY: an open folder's descriptor and a NUL-terminated name.
            unsafe { libc::unlinkat(fd, n.as_ptr(), 0) };
        }
    }

}

#[cfg(windows)]
pub use sys::user_sid;

/// The SDDL of a path's owner and access list (Windows; the tests compare it with what is expected).
#[cfg(windows)]
pub fn sddl_of_path(path: &Path) -> Option<String> {
    sys::sddl_of_path(path)
}

/// Whether an SDDL is exactly that of a folder `claim` makes for `sid`.
#[cfg(windows)]
pub fn is_own_folder_sddl(sddl: &str, sid: &str) -> bool {
    sys::is_own_folder(sddl, sid)
}

/// Whether an SDDL is that of a file `read` takes for `sid`'s.
#[cfg(windows)]
pub fn is_own_file_sddl(sddl: &str, sid: &str) -> bool {
    sys::is_own_file(sddl, sid)
}

#[cfg(all(test, unix))]
mod comparison_tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn a_folder_is_the_caches_own_by_its_place_alone() {
        let own = |dir: &str| in_own_cache(Path::new(dir), |name| (name == "HOME").then(|| "/Users/a".into()));
        assert!(own("/Users/a/.cache/lilyframe/inspector") && own("/Users/a/.cache/lilyframe/native-sites-v1/0-1-2/.lily"));
        for other in ["/Users/a/.cache/lilyframe", "/Users/a/.cache/lilyframe-notes", "/Users/a/project", "/Users/a/.cache/lilyframe/../../project", "inspector"] {
            assert!(!own(other), "{other}");
        }
        assert!(!in_own_cache(Path::new(".cache/lilyframe/x"), |_| Some("".into())), "no home");
    }

    /// A folder of the user's own given as a cache's by mistake keeps all it holds, whatever its rights; one that holds a
    /// cache's files alone, or a link, is set aside as before, and what the link names is not touched.
    #[test]
    fn a_folder_that_holds_something_else_is_left_as_it_is() {
        let top = std::env::temp_dir().join(temporary_name("lf-not-a-cache"));
        for (mode, held) in [(0o755, "thesis.txt"), (0o777, "thesis.txt"), (0o755, "photos/one.jpg"), (0o755, "data.bin")] {
            let dir = top.join(format!("{mode:o}-{}", held.replace('/', "-")));
            let file = dir.join(held);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "mine").unwrap();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            assert!(!claim(&dir), "{mode:o} {held}: used");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, mode);
            let link = top.join(format!("link-{mode:o}-{}", held.replace('/', "-")));
            symlink(&dir, &link).unwrap();
            assert!(claim(&link) && !link.is_symlink(), "{held}: a link's place");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
            release(&link);
        }
        let cache = top.join("cache");
        std::fs::create_dir(&cache).unwrap();
        std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o755)).unwrap();
        for name in ["key", "v8-0123-4096-s.bin", "1.lfb"] {
            std::fs::write(cache.join(name), "planted").unwrap();
        }
        assert!(claim(&cache));
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);
        release(&cache);
        std::fs::remove_dir_all(&top).unwrap();
    }

    #[test]
    fn compare_checks_every_chunk_and_the_end_and_refuses_unsafe_files() {
        let dir = std::env::temp_dir().join(temporary_name("lf-file-compare"));
        assert!(claim(&dir));
        let mut bytes = vec![0x5a; 2 * 65536 + 3];
        let check = |data: &[u8]| compare(&dir, "image", data);
        assert_eq!(check(&bytes), Comparison::Missing);
        assert!(create(&dir, "image", &bytes));
        assert_eq!(check(&bytes), Comparison::Equal);
        assert_eq!(check(&bytes[1..]), Comparison::Refused);
        bytes.push(0);
        assert_eq!(check(&bytes), Comparison::Refused);
        bytes.pop();
        for i in [0, 65536, bytes.len() - 1] {
            bytes[i] ^= 1;
            assert_eq!(check(&bytes), Comparison::Refused);
            bytes[i] ^= 1;
        }
        let path = dir.join("image");
        symlink(&path, dir.join("alias")).unwrap();
        assert_eq!(compare(&dir, "alias", &bytes), Comparison::Refused);
        assert_eq!(compare(&dir, "./image", &bytes), Comparison::Refused);
        std::fs::hard_link(&path, dir.join("other")).unwrap();
        assert_eq!(check(&bytes), Comparison::Refused);
        assert_eq!(read(&dir, "image", u64::MAX), Read::Busy);
        remove(&dir, "other");
        assert_eq!(check(&bytes), Comparison::Equal);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(check(&bytes), Comparison::Refused);
        assert_eq!(read(&dir, "image", u64::MAX), Read::Refused);
        release(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

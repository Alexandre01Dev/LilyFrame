//! The system calls behind the node runtime's `fs`, `os`, `process` and `crypto` (src/node/js): each one a function of
//! plain arguments to a plain result, run on the isolate's thread (the `*Sync` calls) or on the pool's (the others).

use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;

/// An argument as the script gave it, copied: what a call takes off the isolate's thread.
#[derive(Debug, Clone)]
pub enum Arg {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    Bytes(Vec<u8>),
}

impl Arg {
    pub fn str(&self) -> &str {
        match self {
            Arg::Str(s) => s,
            _ => "",
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Arg::Num(n) => *n,
            Arg::Bool(b) => *b as i32 as f64,
            _ => 0.0,
        }
    }
    pub fn int(&self) -> i64 {
        self.num() as i64
    }
    pub fn bool(&self) -> bool {
        match self {
            Arg::Bool(b) => *b,
            Arg::Num(n) => *n != 0.0,
            _ => false,
        }
    }
    pub fn is_nil(&self) -> bool {
        matches!(self, Arg::Nil)
    }
}

/// A file's status, as fs.Stats has it.
#[derive(Debug, Default, Clone)]
pub struct Stat {
    pub dev: f64,
    pub mode: f64,
    pub nlink: f64,
    pub uid: f64,
    pub gid: f64,
    pub rdev: f64,
    pub blksize: f64,
    pub ino: f64,
    pub size: f64,
    pub blocks: f64,
    pub atime_ms: f64,
    pub mtime_ms: f64,
    pub ctime_ms: f64,
    pub birthtime_ms: f64,
}

/// What a call gives back.
#[derive(Debug)]
pub enum Payload {
    Undefined,
    Bool(bool),
    Num(f64),
    Str(String),
    /// UTF-8 bytes, made a string by V8 (its replacement of what is not UTF-8 is Node's).
    Utf8(Vec<u8>),
    Bytes(Vec<u8>),
    Stat(Box<Stat>),
    Names(Vec<String>),
    /// Directory entries: a name and its type (1 file, 2 directory, 3 symbolic link, 4 FIFO, 5 socket, 6 character
    /// device, 7 block device, 0 not known).
    Dirents(Vec<(String, u8)>),
    /// Addresses: the text and the family (4 or 6).
    Addrs(Vec<(String, u8)>),
}

/// A call that failed: Node's error (`code`, `errno`, `syscall`, `path`, `dest`).
#[derive(Debug, Clone)]
pub struct Failure {
    pub errno: i32,
    pub syscall: &'static str,
    pub path: Option<String>,
    pub dest: Option<String>,
    /// Instead of the system's text for `errno`.
    pub message: Option<String>,
}

impl Failure {
    pub fn new(errno: i32, syscall: &'static str) -> Failure {
        Failure { errno, syscall, path: None, dest: None, message: None }
    }
    pub fn io(e: &std::io::Error, syscall: &'static str) -> Failure {
        Failure::new(e.raw_os_error().unwrap_or(libc::EIO), syscall)
    }
    pub fn last(syscall: &'static str) -> Failure {
        Failure::io(&std::io::Error::last_os_error(), syscall)
    }
    pub fn path(mut self, p: &str) -> Failure {
        self.path = Some(p.to_string());
        self
    }
    pub fn dest(mut self, p: &str) -> Failure {
        self.dest = Some(p.to_string());
        self
    }
    pub fn text(errno: i32, message: &str) -> Failure {
        Failure { errno, syscall: "", path: None, dest: None, message: Some(message.to_string()) }
    }
    /// Node's code for the error (ENOENT...), "UNKNOWN" for one it has none for.
    pub fn code(&self) -> &'static str {
        errno_name(self.errno)
    }
    /// Node's message: "ENOENT: no such file or directory, open '/x'".
    pub fn message(&self) -> String {
        if let Some(m) = &self.message {
            return m.clone();
        }
        let mut m = format!("{}: {}", self.code(), describe(self.errno));
        if !self.syscall.is_empty() {
            m.push_str(", ");
            m.push_str(self.syscall);
        }
        if let Some(p) = &self.path {
            m.push_str(&format!(" '{p}'"));
        }
        if let Some(d) = &self.dest {
            m.push_str(&format!(" -> '{d}'"));
        }
        m
    }
}

pub type Done = Result<Payload, Failure>;

fn describe(errno: i32) -> String {
    // SAFETY: strerror's text is valid until the next call on this thread; copied at once.
    unsafe { CStr::from_ptr(libc::strerror(errno)).to_string_lossy().to_lowercase() }
}

macro_rules! errnos {
    ($($name:ident),* $(,)?) => {
        /// The errno values Node names, by name.
        pub const ERRNOS: &[(&str, i32)] = &[$((stringify!($name), libc::$name)),*];
    };
}
errnos!(
    E2BIG, EACCES, EADDRINUSE, EADDRNOTAVAIL, EAFNOSUPPORT, EAGAIN, EALREADY, EBADF, EBUSY, ECANCELED, ECHILD,
    ECONNABORTED, ECONNREFUSED, ECONNRESET, EDEADLK, EDESTADDRREQ, EDOM, EDQUOT, EEXIST, EFAULT, EFBIG, EHOSTUNREACH,
    EINTR, EINVAL, EIO, EISCONN, EISDIR, ELOOP, EMFILE, EMLINK, EMSGSIZE, ENAMETOOLONG, ENETDOWN, ENETUNREACH, ENFILE,
    ENOBUFS, ENODEV, ENOENT, ENOEXEC, ENOMEM, ENOSPC, ENOSYS, ENOTCONN, ENOTDIR, ENOTEMPTY, ENOTSOCK, ENOTSUP, ENOTTY,
    ENXIO, EPERM, EPIPE, EPROTO, EPROTONOSUPPORT, EPROTOTYPE, ERANGE, EROFS, ESPIPE, ESRCH, ETIMEDOUT, ETXTBSY, EXDEV,
);

pub fn errno_name(errno: i32) -> &'static str {
    ERRNOS.iter().find(|(_, n)| *n == errno).map_or("UNKNOWN", |(name, _)| name)
}

macro_rules! signals {
    ($($name:ident),* $(,)?) => {
        /// The signals Node names, by name.
        pub const SIGNALS: &[(&str, i32)] = &[$((stringify!($name), libc::$name)),*];
    };
}
signals!(
    SIGHUP, SIGINT, SIGQUIT, SIGILL, SIGTRAP, SIGABRT, SIGBUS, SIGFPE, SIGKILL, SIGUSR1, SIGSEGV, SIGUSR2, SIGPIPE,
    SIGALRM, SIGTERM, SIGCHLD, SIGCONT, SIGSTOP, SIGTSTP, SIGTTIN, SIGTTOU, SIGURG, SIGXCPU, SIGXFSZ, SIGVTALRM,
    SIGPROF, SIGWINCH, SIGIO, SIGSYS,
);

pub fn signal_name(signal: i32) -> &'static str {
    SIGNALS.iter().find(|(_, n)| *n == signal).map_or("SIGTERM", |(name, _)| name)
}

macro_rules! file_constants {
    ($($(#[$attr:meta])* $name:ident),* $(,)?) => {
        /// fs.constants: the platform's own set, as node gives it (O_SYMLINK is macOS's alone).
        pub const FILE_CONSTANTS: &[(&str, i64)] = &[$($(#[$attr])* (stringify!($name), libc::$name as i64)),*];
    };
}
file_constants!(
    O_RDONLY, O_WRONLY, O_RDWR, O_CREAT, O_EXCL, O_NOCTTY, O_TRUNC, O_APPEND, O_DIRECTORY, O_NOFOLLOW, O_SYNC, O_DSYNC,
    #[cfg(target_os = "macos")] O_SYMLINK, O_NONBLOCK, S_IFMT, S_IFREG, S_IFDIR, S_IFCHR, S_IFBLK, S_IFIFO, S_IFLNK,
    S_IFSOCK, S_IRWXU, S_IRUSR, S_IWUSR, S_IXUSR, S_IRWXG, S_IRGRP, S_IWGRP, S_IXGRP, S_IRWXO, S_IROTH, S_IWOTH,
    S_IXOTH, F_OK, R_OK, W_OK, X_OK,
);

fn cstr(path: &str) -> Result<CString, Failure> {
    CString::new(path).map_err(|_| Failure::new(libc::EINVAL, "open").path(path))
}

fn check(r: libc::c_int, syscall: &'static str, path: &str) -> Result<(), Failure> {
    if r < 0 { Err(Failure::last(syscall).path(path)) } else { Ok(()) }
}

fn ms(sec: i64, nsec: i64) -> f64 {
    sec as f64 * 1000.0 + nsec as f64 / 1_000_000.0
}

fn stat_of(s: &libc::stat) -> Stat {
    #[cfg(target_os = "macos")]
    let (a, m, c, b) = (
        ms(s.st_atime, s.st_atime_nsec),
        ms(s.st_mtime, s.st_mtime_nsec),
        ms(s.st_ctime, s.st_ctime_nsec),
        ms(s.st_birthtime, s.st_birthtime_nsec),
    );
    #[cfg(not(target_os = "macos"))]
    let (a, m, c, b) = (
        ms(s.st_atime, s.st_atime_nsec),
        ms(s.st_mtime, s.st_mtime_nsec),
        ms(s.st_ctime, s.st_ctime_nsec),
        ms(s.st_ctime, s.st_ctime_nsec),
    );
    Stat {
        dev: s.st_dev as f64,
        mode: s.st_mode as f64,
        nlink: s.st_nlink as f64,
        uid: s.st_uid as f64,
        gid: s.st_gid as f64,
        rdev: s.st_rdev as f64,
        blksize: s.st_blksize as f64,
        ino: s.st_ino as f64,
        size: s.st_size as f64,
        blocks: s.st_blocks as f64,
        atime_ms: a,
        mtime_ms: m,
        ctime_ms: c,
        birthtime_ms: b,
    }
}

fn stat_call(path: &str, follow: bool) -> Done {
    let c = cstr(path)?;
    let mut s: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: a NUL-terminated path and a stat buffer of the right size.
    let r = unsafe { if follow { libc::stat(c.as_ptr(), &mut s) } else { libc::lstat(c.as_ptr(), &mut s) } };
    check(r, if follow { "stat" } else { "lstat" }, path)?;
    Ok(Payload::Stat(Box::new(stat_of(&s))))
}

fn kind_of(t: std::fs::FileType) -> u8 {
    use std::os::unix::fs::FileTypeExt;
    if t.is_symlink() {
        3
    } else if t.is_file() {
        1
    } else if t.is_dir() {
        2
    } else if t.is_fifo() {
        4
    } else if t.is_socket() {
        5
    } else if t.is_char_device() {
        6
    } else if t.is_block_device() {
        7
    } else {
        0
    }
}

fn read_all(fd: libc::c_int, path: &str) -> Result<Vec<u8>, Failure> {
    let mut s: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: an open descriptor and a stat buffer.
    let size = if unsafe { libc::fstat(fd, &mut s) } == 0 && (s.st_mode & libc::S_IFMT) == libc::S_IFREG { s.st_size as usize } else { 0 };
    if (s.st_mode & libc::S_IFMT) == libc::S_IFDIR {
        return Err(Failure::new(libc::EISDIR, "read"));
    }
    let mut out: Vec<u8> = Vec::with_capacity(size.max(64) + 1);
    loop {
        if out.capacity() - out.len() < 4096 {
            out.reserve(out.capacity().max(16 * 1024));
        }
        let room = out.capacity() - out.len();
        // SAFETY: `room` bytes of the vector's spare capacity, written by read before being counted.
        let n = unsafe { libc::read(fd, out.as_mut_ptr().add(out.len()).cast(), room) };
        if n < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(Failure::io(&e, "read").path(path));
        }
        if n == 0 {
            break;
        }
        // SAFETY: read wrote `n` bytes there.
        unsafe { out.set_len(out.len() + n as usize) };
    }
    Ok(out)
}

fn open_fd(path: &str, flags: i32, mode: u32) -> Result<libc::c_int, Failure> {
    let c = cstr(path)?;
    // SAFETY: a NUL-terminated path.
    let fd = unsafe { libc::open(c.as_ptr(), flags | libc::O_CLOEXEC, mode as libc::c_uint) };
    if fd < 0 { Err(Failure::last("open").path(path)) } else { Ok(fd) }
}

fn write_all(fd: libc::c_int, mut bytes: &[u8], mut position: i64) -> Result<usize, Failure> {
    let total = bytes.len();
    while !bytes.is_empty() {
        // SAFETY: `bytes` is valid for its length.
        let n = unsafe {
            if position >= 0 {
                libc::pwrite(fd, bytes.as_ptr().cast(), bytes.len(), position as libc::off_t)
            } else {
                libc::write(fd, bytes.as_ptr().cast(), bytes.len())
            }
        };
        if n < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(Failure::io(&e, "write"));
        }
        bytes = &bytes[n as usize..];
        if position >= 0 {
            position += n as i64;
        }
    }
    Ok(total)
}

fn mkdir_p(path: &str, mode: u32) -> Done {
    let p = std::path::Path::new(path);
    let mut first: Option<std::path::PathBuf> = None;
    let mut missing = Vec::new();
    let mut at = Some(p);
    while let Some(dir) = at {
        match std::fs::metadata(dir) {
            Ok(m) if m.is_dir() => break,
            Ok(_) => return Err(Failure::new(libc::ENOTDIR, "mkdir").path(&dir.to_string_lossy())),
            Err(_) => missing.push(dir.to_path_buf()),
        }
        at = dir.parent();
    }
    for dir in missing.iter().rev() {
        let c = cstr(&dir.to_string_lossy())?;
        // SAFETY: a NUL-terminated path.
        if unsafe { libc::mkdir(c.as_ptr(), mode as libc::mode_t) } < 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::EEXIST) {
                return Err(Failure::io(&e, "mkdir").path(path));
            }
        } else if first.is_none() {
            first = Some(dir.clone());
        }
    }
    Ok(first.map_or(Payload::Undefined, |f| Payload::Str(f.to_string_lossy().into_owned())))
}

fn rm(path: &str, recursive: bool, force: bool) -> Done {
    let m = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if force && e.kind() == std::io::ErrorKind::NotFound => return Ok(Payload::Undefined),
        Err(e) => return Err(Failure::io(&e, "rm").path(path)),
    };
    let r = if m.is_dir() {
        if !recursive {
            return Err(Failure::text(libc::EISDIR, &format!("Path is a directory: rm returned EISDIR (is a directory) {path}")));
        }
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match r {
        Ok(()) => Ok(Payload::Undefined),
        Err(e) if force && e.kind() == std::io::ErrorKind::NotFound => Ok(Payload::Undefined),
        Err(e) => Err(Failure::io(&e, "rm").path(path)),
    }
}

fn timespec(seconds: f64) -> libc::timeval {
    libc::timeval { tv_sec: seconds.floor() as libc::time_t, tv_usec: ((seconds - seconds.floor()) * 1e6) as libc::suseconds_t }
}

/// fs's call `op` with `a`; what it gives or how it failed.
pub fn fs(op: &str, a: &[Arg]) -> Done {
    let arg = |i: usize| a.get(i).unwrap_or(&Arg::Nil);
    let p = arg(0).str();
    match op {
        "open" => Ok(Payload::Num(open_fd(p, arg(1).int() as i32, arg(2).int() as u32)? as f64)),
        "close" => {
            // SAFETY: a descriptor the script opened (src/node keeps the ones it may close).
            let r = unsafe { libc::close(arg(0).int() as libc::c_int) };
            if r < 0 { Err(Failure::last("close")) } else { Ok(Payload::Undefined) }
        }
        "read" => {
            let (fd, length, position) = (arg(0).int() as libc::c_int, arg(1).int().max(0) as usize, arg(2).int());
            let mut buf = vec![0u8; length];
            loop {
                // SAFETY: `length` bytes of buffer.
                let n = unsafe {
                    if position >= 0 {
                        libc::pread(fd, buf.as_mut_ptr().cast(), length, position as libc::off_t)
                    } else {
                        libc::read(fd, buf.as_mut_ptr().cast(), length)
                    }
                };
                if n < 0 {
                    let e = std::io::Error::last_os_error();
                    if e.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(Failure::io(&e, "read"));
                }
                buf.truncate(n as usize);
                return Ok(Payload::Bytes(buf));
            }
        }
        "write" => {
            let bytes: &[u8] = match arg(1) {
                Arg::Bytes(b) => b,
                Arg::Str(s) => s.as_bytes(),
                _ => &[],
            };
            Ok(Payload::Num(write_all(arg(0).int() as libc::c_int, bytes, if arg(2).is_nil() { -1 } else { arg(2).int() })? as f64))
        }
        "readFile" | "readFileUtf8" => {
            let fd = open_fd(p, libc::O_RDONLY, 0)?;
            let r = read_all(fd, p);
            // SAFETY: the descriptor opened above.
            unsafe { libc::close(fd) };
            let bytes = r.map_err(|f| if f.path.is_none() { f.path(p) } else { f })?;
            Ok(if op == "readFile" { Payload::Bytes(bytes) } else { Payload::Utf8(bytes) })
        }
        "writeFile" => {
            let flags = if arg(2).is_nil() { libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC } else { arg(2).int() as i32 };
            let mode = if arg(3).is_nil() { 0o666 } else { arg(3).int() as u32 };
            let fd = open_fd(p, flags, mode)?;
            let bytes: &[u8] = match arg(1) {
                Arg::Bytes(b) => b,
                Arg::Str(s) => s.as_bytes(),
                _ => &[],
            };
            let r = write_all(fd, bytes, -1);
            // SAFETY: the descriptor opened above.
            unsafe { libc::close(fd) };
            r.map_err(|f| f.path(p))?;
            Ok(Payload::Undefined)
        }
        "stat" => stat_call(p, true),
        "lstat" => stat_call(p, false),
        "fstat" => {
            let mut s: libc::stat = unsafe { std::mem::zeroed() };
            // SAFETY: a stat buffer.
            if unsafe { libc::fstat(arg(0).int() as libc::c_int, &mut s) } < 0 {
                return Err(Failure::last("fstat"));
            }
            Ok(Payload::Stat(Box::new(stat_of(&s))))
        }
        // What the module loaders ask of a path, without an exception when there is nothing: 0 nothing, 1 a file,
        // 2 a directory, 3 something else (links followed).
        "kind" => {
            let Ok(c) = CString::new(p) else { return Ok(Payload::Num(0.0)) };
            let mut s: libc::stat = unsafe { std::mem::zeroed() };
            // SAFETY: a NUL-terminated path and a stat buffer.
            if unsafe { libc::stat(c.as_ptr(), &mut s) } < 0 {
                return Ok(Payload::Num(0.0));
            }
            Ok(Payload::Num(match s.st_mode & libc::S_IFMT {
                libc::S_IFREG => 1.0,
                libc::S_IFDIR => 2.0,
                _ => 3.0,
            }))
        }
        "exists" => {
            let Ok(c) = CString::new(p) else { return Ok(Payload::Bool(false)) };
            // SAFETY: a NUL-terminated path.
            Ok(Payload::Bool(unsafe { libc::access(c.as_ptr(), libc::F_OK) } == 0))
        }
        "access" => {
            let c = cstr(p)?;
            // SAFETY: a NUL-terminated path.
            check(unsafe { libc::access(c.as_ptr(), arg(1).int() as libc::c_int) }, "access", p)?;
            Ok(Payload::Undefined)
        }
        "readdir" | "readdirTypes" => {
            let dir = std::fs::read_dir(p).map_err(|e| Failure::io(&e, "scandir").path(p))?;
            let mut names = Vec::new();
            let mut typed = Vec::new();
            for entry in dir {
                let entry = entry.map_err(|e| Failure::io(&e, "scandir").path(p))?;
                let name = String::from_utf8_lossy(entry.file_name().as_bytes()).into_owned();
                if op == "readdir" {
                    names.push(name);
                } else {
                    typed.push((name, entry.file_type().map(kind_of).unwrap_or(0)));
                }
            }
            Ok(if op == "readdir" { Payload::Names(names) } else { Payload::Dirents(typed) })
        }
        "mkdir" => {
            let mode = if arg(2).is_nil() { 0o777 } else { arg(2).int() as u32 };
            if arg(1).bool() {
                return mkdir_p(p, mode);
            }
            let c = cstr(p)?;
            // SAFETY: a NUL-terminated path.
            check(unsafe { libc::mkdir(c.as_ptr(), mode as libc::mode_t) }, "mkdir", p)?;
            Ok(Payload::Undefined)
        }
        "rmdir" => {
            if arg(1).bool() {
                return rm(p, true, false);
            }
            let c = cstr(p)?;
            // SAFETY: a NUL-terminated path.
            check(unsafe { libc::rmdir(c.as_ptr()) }, "rmdir", p)?;
            Ok(Payload::Undefined)
        }
        "rm" => rm(p, arg(1).bool(), arg(2).bool()),
        "unlink" => {
            let c = cstr(p)?;
            // SAFETY: a NUL-terminated path.
            check(unsafe { libc::unlink(c.as_ptr()) }, "unlink", p)?;
            Ok(Payload::Undefined)
        }
        "rename" | "link" | "symlink" => {
            let (from, to) = (cstr(p)?, cstr(arg(1).str())?);
            // SAFETY: NUL-terminated paths.
            let r = unsafe {
                match op {
                    "rename" => libc::rename(from.as_ptr(), to.as_ptr()),
                    "link" => libc::link(from.as_ptr(), to.as_ptr()),
                    _ => libc::symlink(from.as_ptr(), to.as_ptr()),
                }
            };
            if r < 0 {
                return Err(Failure::last(if op == "rename" { "rename" } else if op == "link" { "link" } else { "symlink" }).path(p).dest(arg(1).str()));
            }
            Ok(Payload::Undefined)
        }
        "copyFile" => {
            let to = arg(1).str();
            // COPYFILE_EXCL
            if arg(2).int() & 1 != 0 && std::fs::symlink_metadata(to).is_ok() {
                return Err(Failure::new(libc::EEXIST, "copyfile").path(p).dest(to));
            }
            std::fs::copy(p, to).map_err(|e| Failure::io(&e, "copyfile").path(p).dest(to))?;
            Ok(Payload::Undefined)
        }
        "readlink" => {
            let t = std::fs::read_link(p).map_err(|e| Failure::io(&e, "readlink").path(p))?;
            Ok(Payload::Str(t.to_string_lossy().into_owned()))
        }
        "realpath" => {
            let t = std::fs::canonicalize(p).map_err(|e| Failure::io(&e, "realpath").path(p))?;
            Ok(Payload::Str(t.to_string_lossy().into_owned()))
        }
        "chmod" | "chown" => {
            let c = cstr(p)?;
            // SAFETY: a NUL-terminated path.
            let r = unsafe {
                if op == "chmod" {
                    libc::chmod(c.as_ptr(), arg(1).int() as libc::mode_t)
                } else {
                    libc::chown(c.as_ptr(), arg(1).int() as libc::uid_t, arg(2).int() as libc::gid_t)
                }
            };
            check(r, if op == "chmod" { "chmod" } else { "chown" }, p)?;
            Ok(Payload::Undefined)
        }
        "fchmod" => {
            // SAFETY: a descriptor.
            if unsafe { libc::fchmod(arg(0).int() as libc::c_int, arg(1).int() as libc::mode_t) } < 0 {
                return Err(Failure::last("fchmod"));
            }
            Ok(Payload::Undefined)
        }
        "utimes" | "futimes" => {
            let times = [timespec(arg(1).num()), timespec(arg(2).num())];
            // SAFETY: two timevals; a NUL-terminated path or a descriptor.
            let r = if op == "utimes" {
                let c = cstr(p)?;
                unsafe { libc::utimes(c.as_ptr(), times.as_ptr()) }
            } else {
                unsafe { libc::futimes(arg(0).int() as libc::c_int, times.as_ptr()) }
            };
            check(r, if op == "utimes" { "utime" } else { "futime" }, p)?;
            Ok(Payload::Undefined)
        }
        "fsync" => {
            // SAFETY: a descriptor.
            if unsafe { libc::fsync(arg(0).int() as libc::c_int) } < 0 {
                return Err(Failure::last("fsync"));
            }
            Ok(Payload::Undefined)
        }
        "ftruncate" => {
            // SAFETY: a descriptor.
            if unsafe { libc::ftruncate(arg(0).int() as libc::c_int, arg(1).int() as libc::off_t) } < 0 {
                return Err(Failure::last("ftruncate"));
            }
            Ok(Payload::Undefined)
        }
        "truncate" => {
            let c = cstr(p)?;
            // SAFETY: a NUL-terminated path.
            check(unsafe { libc::truncate(c.as_ptr(), arg(1).int() as libc::off_t) }, "open", p)?;
            Ok(Payload::Undefined)
        }
        "mkdtemp" => {
            let mut t = format!("{p}XXXXXX").into_bytes();
            t.push(0);
            // SAFETY: a NUL-terminated template mkdtemp writes in place.
            let r = unsafe { libc::mkdtemp(t.as_mut_ptr().cast()) };
            if r.is_null() {
                return Err(Failure::last("mkdtemp").path(p));
            }
            t.pop();
            Ok(Payload::Str(String::from_utf8_lossy(&t).into_owned()))
        }
        _ => Err(Failure::text(libc::ENOSYS, &format!("fs.{op} is not implemented by LilyFrame's node runtime"))),
    }
}

// ---- os and process ----

fn sysctl_bytes(name: &str) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        let c = CString::new(name).ok()?;
        let mut size = 0usize;
        // SAFETY: a size query, then a buffer of that size.
        unsafe {
            if libc::sysctlbyname(c.as_ptr(), std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) != 0 {
                return None;
            }
            let mut buf = vec![0u8; size];
            if libc::sysctlbyname(c.as_ptr(), buf.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) != 0 {
                return None;
            }
            buf.truncate(size);
            Some(buf)
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        None
    }
}

fn sysctl_u64(name: &str) -> Option<u64> {
    let b = sysctl_bytes(name)?;
    match b.len() {
        8 => Some(u64::from_ne_bytes(b.try_into().ok()?)),
        4 => Some(u32::from_ne_bytes(b.try_into().ok()?) as u64),
        _ => None,
    }
}

pub fn sysctl_string(name: &str) -> Option<String> {
    let b = sysctl_bytes(name)?;
    Some(String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or(&[])).into_owned())
}

pub fn total_memory() -> f64 {
    if let Some(m) = sysctl_u64("hw.memsize") {
        return m as f64;
    }
    // SAFETY: sysconf.
    unsafe { libc::sysconf(libc::_SC_PHYS_PAGES) as f64 * libc::sysconf(libc::_SC_PAGESIZE) as f64 }
}

pub fn free_memory() -> f64 {
    // SAFETY: sysconf.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as f64;
    if let Some(free) = sysctl_u64("vm.page_free_count") {
        return free as f64 * page;
    }
    #[cfg(not(target_os = "macos"))]
    // SAFETY: sysconf.
    return unsafe { libc::sysconf(libc::_SC_AVPHYS_PAGES) } as f64 * page;
    #[cfg(target_os = "macos")]
    0.0
}

pub fn uptime() -> f64 {
    if let Some(b) = sysctl_bytes("kern.boottime")
        && b.len() >= std::mem::size_of::<libc::timeval>()
    {
        // SAFETY: kern.boottime is a timeval.
        let t: libc::timeval = unsafe { std::ptr::read_unaligned(b.as_ptr().cast()) };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        return (now - t.tv_sec as f64).max(0.0).floor();
    }
    std::fs::read_to_string("/proc/uptime").ok().and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0).floor()
}

pub fn load_average() -> [f64; 3] {
    let mut l = [0f64; 3];
    // SAFETY: three doubles.
    unsafe { libc::getloadavg(l.as_mut_ptr(), 3) };
    l
}

pub fn hostname() -> String {
    let mut b = [0u8; 256];
    // SAFETY: a buffer of its length.
    unsafe { libc::gethostname(b.as_mut_ptr().cast(), b.len()) };
    String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or(&[])).into_owned()
}

pub struct Uname {
    pub sysname: String,
    pub release: String,
    pub version: String,
    pub machine: String,
}

pub fn uname() -> Uname {
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    // SAFETY: a utsname buffer.
    unsafe { libc::uname(&mut u) };
    let f = |b: &[libc::c_char]| {
        // SAFETY: uname's fields are NUL-terminated.
        unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned()
    };
    Uname { sysname: f(&u.sysname), release: f(&u.release), version: f(&u.version), machine: f(&u.machine) }
}

pub struct User {
    pub uid: u32,
    pub gid: u32,
    pub name: String,
    pub home: String,
    pub shell: String,
}

pub fn user() -> User {
    // SAFETY: getuid/getgid; getpwuid_r with a buffer of its own.
    unsafe {
        let uid = libc::getuid();
        let gid = libc::getgid();
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut out: *mut libc::passwd = std::ptr::null_mut();
        let mut buf = vec![0 as libc::c_char; 4096];
        let mut user = User { uid, gid, name: String::new(), home: String::new(), shell: String::new() };
        if libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) == 0 && !out.is_null() {
            let s = |p: *const libc::c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
            user.name = s(pw.pw_name);
            user.home = s(pw.pw_dir);
            user.shell = s(pw.pw_shell);
        }
        user
    }
}

pub fn cpu_count() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

pub fn cpu_model() -> String {
    sysctl_string("machdep.cpu.brand_string").unwrap_or_else(|| "unknown".into())
}

pub fn cpu_speed() -> f64 {
    sysctl_u64("hw.cpufrequency").map_or(0.0, |f| (f / 1_000_000) as f64)
}

/// The process's resident size, as process.memoryUsage().rss (its footprint on macOS, what Activity Monitor shows).
pub fn resident_size() -> f64 {
    let mut r: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: a rusage buffer.
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut r) };
    if cfg!(target_os = "macos") { r.ru_maxrss as f64 } else { r.ru_maxrss as f64 * 1024.0 }
}

// ---- crypto ----

pub fn random_fill(out: &mut [u8]) {
    #[cfg(target_os = "macos")]
    // SAFETY: a buffer of its length.
    unsafe {
        libc::arc4random_buf(out.as_mut_ptr().cast(), out.len())
    };
    #[cfg(not(target_os = "macos"))]
    {
        let mut at = 0;
        while at < out.len() {
            // SAFETY: the rest of the buffer.
            let n = unsafe { libc::getrandom(out[at..].as_mut_ptr().cast(), out.len() - at, 0) };
            if n <= 0 {
                break;
            }
            at += n as usize;
        }
    }
}

#[cfg(target_os = "macos")]
#[link(name = "System")]
unsafe extern "C" {
    fn CC_MD5(data: *const std::ffi::c_void, len: u32, md: *mut u8) -> *mut u8;
    fn CC_SHA1(data: *const std::ffi::c_void, len: u32, md: *mut u8) -> *mut u8;
    fn CC_SHA256(data: *const std::ffi::c_void, len: u32, md: *mut u8) -> *mut u8;
    fn CC_SHA384(data: *const std::ffi::c_void, len: u32, md: *mut u8) -> *mut u8;
    fn CC_SHA512(data: *const std::ffi::c_void, len: u32, md: *mut u8) -> *mut u8;
    fn CCHmac(algorithm: u32, key: *const std::ffi::c_void, key_length: usize, data: *const std::ffi::c_void, data_length: usize, mac_out: *mut std::ffi::c_void);
}

/// The digest of `data` by `algorithm` (md5, sha1, sha256, sha384, sha512), keyed (HMAC) with `key`; None for an
/// algorithm this runtime has not.
pub fn digest(algorithm: &str, data: &[u8], key: Option<&[u8]>) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        let a = algorithm.to_ascii_lowercase().replace('-', "");
        let (size, hmac, one): (usize, u32, unsafe extern "C" fn(*const std::ffi::c_void, u32, *mut u8) -> *mut u8) = match a.as_str() {
            "md5" => (16, 1, CC_MD5),
            "sha1" => (20, 0, CC_SHA1),
            "sha256" => (32, 2, CC_SHA256),
            "sha384" => (48, 3, CC_SHA384),
            "sha512" => (64, 4, CC_SHA512),
            _ => return None,
        };
        let mut out = vec![0u8; size];
        // SAFETY: inputs valid for their lengths; an output of the digest's size.
        unsafe {
            match key {
                Some(k) => CCHmac(hmac, k.as_ptr().cast(), k.len(), data.as_ptr().cast(), data.len(), out.as_mut_ptr().cast()),
                None => {
                    if data.len() > u32::MAX as usize {
                        return None;
                    }
                    one(data.as_ptr().cast(), data.len() as u32, out.as_mut_ptr());
                }
            }
        }
        Some(out)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (algorithm, data, key);
        None
    }
}

pub fn os_str(p: &std::path::Path) -> String {
    String::from_utf8_lossy(p.as_os_str().as_bytes()).into_owned()
}

//! What the whole library is told once (`lfe_init`), and the JavaScript library its pages run their scripts with.

use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use lilyframe_host::jsbridge::{self, Api};

use crate::error::{Answer, Failure, Status};

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub scripts_library: Option<PathBuf>,
    pub data_folder: Option<PathBuf>,
    /// Froglet's compiler, for development. None: looked for; empty: none.
    pub frog: Option<PathBuf>,
    /// The folder of the program that shows pages of the web. None: `web`, beside this library.
    pub page_host: Option<PathBuf>,
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);
static BRIDGE: OnceLock<Result<&'static Api, String>> = OnceLock::new();

/// Once, before the first view.
pub fn set(settings: Settings) -> Answer {
    let mut set = SETTINGS.lock().unwrap_or_else(PoisonError::into_inner);
    if set.is_some() || BRIDGE.get().is_some() || crate::view::count() > 0 {
        return Err(Failure::new(Status::AlreadySet, "lfe_init is called once, before the first view"));
    }
    *set = Some(settings);
    Ok(())
}

fn settings() -> Settings {
    SETTINGS.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}

const BRIDGE_NAME: &str = if cfg!(windows) {
    "lilyframe_jsbridge.dll"
} else if cfg!(target_os = "macos") {
    "liblilyframe_jsbridge.dylib"
} else {
    "liblilyframe_jsbridge.so"
};

/// The JavaScript library: the one named, else the one beside this library, else `$LILYFRAME_JSBRIDGE`.
pub fn bridge() -> Result<&'static Api, String> {
    BRIDGE.get_or_init(find_bridge).clone()
}

/// Whether pages can run their JavaScript. (Asked before `lfe_init`, it settles nothing.)
pub fn has_bridge() -> bool {
    if settled() { bridge().is_ok() } else { find_bridge().is_ok() }
}

/// Whether `lfe_init` has nothing to say any more.
pub fn settled() -> bool {
    BRIDGE.get().is_some() || SETTINGS.lock().unwrap_or_else(PoisonError::into_inner).is_some() || crate::view::count() > 0
}

fn find_bridge() -> Result<&'static Api, String> {
    let file = bridge_file()?;
    // (Which one a program took: said when it is asked for, LILYFRAME_LOG=1.)
    if std::env::var_os("LILYFRAME_LOG").is_some() { jsbridge::load(&file) } else { jsbridge::load_quietly(&file) }
}

/// Where the JavaScript library is, or should be: nothing is loaded.
pub fn bridge_file() -> Result<PathBuf, String> {
    if let Some(named) = settings().scripts_library {
        return Ok(named);
    }
    let beside = own_file().and_then(|f| f.parent().map(|p| p.join(BRIDGE_NAME))).filter(|p| p.is_file());
    let told = std::env::var_os("LILYFRAME_JSBRIDGE").map(PathBuf::from).filter(|p| p.is_absolute());
    beside
        .or(told)
        .ok_or_else(|| format!("{BRIDGE_NAME} is not beside this library, nor named by lfe_init or $LILYFRAME_JSBRIDGE"))
}

/// The folder of the page host, when `lfe_init` names one.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn page_host() -> Option<PathBuf> {
    settings().page_host
}

pub fn library_name(stem: &str) -> [String; 2] {
    let ext = if cfg!(windows) {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    [format!("lib{stem}.{ext}"), format!("{stem}.{ext}")]
}

/// Froglet's machine, which runs bytecode: beside this library, else as frog is installed with it (`<frog>/../../fletvm`), which
/// is the one of its version, else `$LILYFRAME_FLETVM`. Never the current folder.
pub fn machine() -> Result<PathBuf, String> {
    let names = library_name("fletvm_dom");
    let within = |folder: &Path| names.iter().map(|n| folder.join(n)).find(|p| p.is_file());
    if let Some(found) = own_file().and_then(|f| f.parent().and_then(within)) {
        return Ok(found);
    }
    let installed =
        frog().and_then(|f| std::fs::canonicalize(f).ok()).and_then(|f| within(&f.parent()?.parent()?.join("fletvm")));
    let told = || std::env::var_os("LILYFRAME_FLETVM").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file());
    installed.or_else(told).ok_or_else(|| format!("{} is not beside this library, nor beside frog, nor named by $LILYFRAME_FLETVM: it runs bytecode, which frog makes of a page while it is written. \
             `frog embed <page>.fletx --release` makes the page's program native, which needs nothing more, and `--for <kit>` puts it in a kit", names[0]))
}

/// Froglet's compiler, for development: the one named, else `$LILYFRAME_FROG`, else the `frog` of the PATH.
pub fn frog() -> Option<PathBuf> {
    if let Some(named) = settings().frog {
        return Some(named).filter(|f| !f.as_os_str().is_empty());
    }
    if let Some(told) = std::env::var_os("LILYFRAME_FROG").map(PathBuf::from) {
        return Some(told).filter(|f| f.is_absolute());
    }
    let name = if cfg!(windows) { "frog.exe" } else { "frog" };
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|p| p.is_absolute()).map(|p| p.join(name)).find(|p| p.is_file())
}

/// Where the pages of the site `root` keep their storage when they are granted it: a folder of the site's own in the
/// application's (every page read from files has the same origin, "file://"). None: in memory.
pub fn storage_of(root: &str) -> Option<PathBuf> {
    let folder = settings().data_folder?;
    let name = Path::new(root).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(40).collect();
    // (FNV-1a, 64 bits: two folders of one name apart.)
    let hash = root.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    Some(folder.join(format!("{name}-{hash:016x}")))
}

/// A folder of the library's own, readable by this user alone, gone with this.
#[derive(Debug, PartialEq)]
pub struct Folder(PathBuf);

/// Those there are, each with the view it is for.
static FOLDERS: Mutex<Vec<(u64, PathBuf)>> = Mutex::new(Vec::new());
const FOLDER_NAME: &str = "lilyframe-embed-";

impl Folder {
    /// `view`: whose page's files it keeps, 0 for none's.
    pub fn new(view: u64) -> std::io::Result<Folder> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(remove_left_behind);
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("{FOLDER_NAME}{}-{number}-{time:x}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        // (Not made when something has this name: it is another's.)
        builder.create(&path)?;
        FOLDERS.lock().unwrap_or_else(PoisonError::into_inner).push((view, path.clone()));
        Ok(Folder(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // (Named until it is gone: the program may end meanwhile, on another thread, and `remove_folders` finishes this.)
        let _ = std::fs::remove_dir_all(&self.0);
        FOLDERS.lock().unwrap_or_else(PoisonError::into_inner).retain(|(_, p)| *p != self.0);
    }
}

/// The folders of a view, as the program ends: none is left, but for what a process that is being ended writes for a second more.
#[cfg(target_os = "macos")]
pub fn remove_folders_at_last(view: u64) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let all: Vec<PathBuf> = {
        let folders = FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
        folders.iter().filter(|(v, _)| *v == view).map(|(_, path)| path.clone()).collect()
    };
    for path in all {
        // (Another thread may be at it too: each takes away what the other has not.)
        while std::fs::remove_dir_all(&path).is_err() && path.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// The folders of a view whose page was left as it was, its thread being gone.
pub fn remove_folders(view: u64) {
    let mut folders = FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    folders.retain(|(v, path)| {
        if *v == view {
            let _ = std::fs::remove_dir_all(path);
        }
        *v != view
    });
}

/// The folders of programs that ended without destroying their views.
fn remove_left_behind() {
    for entry in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let owner = name.to_str().and_then(|n| n.strip_prefix(FOLDER_NAME)?.split('-').next()?.parse::<u32>().ok());
        // (A folder, not a link to one.)
        if owner.is_some_and(|pid| !running(pid)) && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(unix)]
fn running(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    let Ok(pid) = i32::try_from(pid) else { return true };
    // SAFETY: signal 0 only asks whether the process is there (ESRCH, 3: it is not).
    pid <= 0 || unsafe { kill(pid, 0) } == 0 || std::io::Error::last_os_error().raw_os_error() != Some(3)
}

#[cfg(windows)]
fn running(pid: u32) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    // SAFETY: the handle, asked to know that the process is there (0x1000, its least right), is closed at once.
    let process = unsafe { OpenProcess(0x1000, 0, pid) };
    if process.is_null() {
        // (87: no such process; anything else: it is there, and another's.)
        return std::io::Error::last_os_error().raw_os_error() != Some(87);
    }
    // SAFETY: as above.
    unsafe { CloseHandle(process) };
    true
}

/// A text of a library's that ends with a NUL, "" for none.
///
/// # Safety
/// `at` is null or such a text.
pub unsafe fn text_at(at: *const c_char) -> String {
    // SAFETY: as the caller says.
    if at.is_null() { String::new() } else { unsafe { CStr::from_ptr(at) }.to_string_lossy().into_owned() }
}

/// Loads a library, for as long as the process is there.
#[cfg(unix)]
pub fn open_library(path: &Path) -> Result<*mut c_void, String> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn dlopen(name: *const c_char, mode: i32) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| format!("{} is no path", path.display()))?;
    // (RTLD_NOW | RTLD_LOCAL: a library that lacks something is refused here, and its names stay its own.)
    let mode = if cfg!(target_os = "macos") { 2 | 4 } else { 2 };
    // SAFETY: a text that ends with a NUL; the error's text is read at once.
    unsafe {
        let module = dlopen(name.as_ptr(), mode);
        if module.is_null() { Err(format!("{} could not be loaded: {}", path.display(), text_at(dlerror()))) } else { Ok(module) }
    }
}

/// `name` ends with a NUL.
#[cfg(unix)]
pub fn symbol(module: *mut c_void, name: &str) -> Option<*mut c_void> {
    unsafe extern "C" {
        fn dlsym(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    debug_assert!(name.ends_with('\0'));
    // SAFETY: a module `open_library` gave, and a text that ends with a NUL.
    let found = unsafe { dlsym(module, name.as_ptr().cast()) };
    (!found.is_null()).then_some(found)
}

#[cfg(windows)]
pub fn open_library(path: &Path) -> Result<*mut c_void, String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a full path that ends with a NUL; its own needs are looked for beside it and in System32 only (0x100 | 0x800).
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0x100 | 0x800) };
    if module.is_null() {
        Err(format!("{} could not be loaded: {}", path.display(), std::io::Error::last_os_error()))
    } else {
        Ok(module)
    }
}

/// `name` ends with a NUL.
#[cfg(windows)]
pub fn symbol(module: *mut c_void, name: &str) -> Option<*mut c_void> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }
    debug_assert!(name.ends_with('\0'));
    // SAFETY: a module `open_library` gave, and a text that ends with a NUL.
    let found = unsafe { GetProcAddress(module, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

/// The file this library was loaded from (the program's own, when it is linked in it).
#[cfg(unix)]
pub fn own_file() -> Option<PathBuf> {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    #[repr(C)]
    struct Found {
        file: *const c_char,
        base: *mut c_void,
        name: *const c_char,
        address: *mut c_void,
    }
    unsafe extern "C" {
        fn dladdr(address: *const c_void, found: *mut Found) -> i32;
    }
    let mut found =
        Found { file: std::ptr::null(), base: std::ptr::null_mut(), name: std::ptr::null(), address: std::ptr::null_mut() };
    // SAFETY: an address of this library's own; what it answers points into the loader's own memory, which stays.
    let file = unsafe {
        if dladdr(own_file as fn() -> Option<PathBuf> as *const c_void, &mut found) == 0 || found.file.is_null() {
            return None;
        }
        CStr::from_ptr(found.file)
    };
    std::fs::canonicalize(OsStr::from_bytes(file.to_bytes())).ok()
}

#[cfg(windows)]
pub fn own_file() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
    }
    let mut module = std::ptr::null_mut();
    let mut name = vec![0u16; 32_768];
    // SAFETY: by address (4), without a count of its own (2); a buffer of the size told.
    let length = unsafe {
        if GetModuleHandleExW(4 | 2, own_file as fn() -> Option<PathBuf> as *const c_void, &mut module) == 0 {
            return None;
        }
        GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32)
    };
    (length > 0 && (length as usize) < name.len()).then(|| PathBuf::from(OsString::from_wide(&name[..length as usize])))
}

#[cfg(test)]
mod tests {
    /// As a program ends: its folders are being taken away on another thread, and one is still written in.
    #[cfg(target_os = "macos")]
    #[test]
    fn no_folder_is_left_at_the_end() {
        const VIEW: u64 = u64::MAX - 7;
        let (one, two) = (super::Folder::new(VIEW).unwrap(), super::Folder::new(VIEW).unwrap());
        let paths = [one.path().to_owned(), two.path().to_owned()];
        for n in 0..400 {
            std::fs::create_dir_all(paths[0].join(format!("{n}/a/b"))).unwrap();
        }
        let gone = std::thread::spawn(move || drop(one));
        let written = paths[1].clone();
        let writes = std::thread::spawn(move || (0..40).for_each(|n| {
            let _ = std::fs::write(written.join(n.to_string()), "x");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }));
        super::remove_folders_at_last(VIEW);
        assert!(paths.iter().all(|path| !path.exists()));
        gone.join().unwrap();
        writes.join().unwrap();
        drop(two);
    }

    #[test]
    fn the_library_finds_its_own_file() {
        let own = super::own_file().expect("a file");
        assert_eq!(own, std::fs::canonicalize(std::env::current_exe().expect("this program")).expect("its file"));
    }
}

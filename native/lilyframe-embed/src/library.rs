//! What the whole library is told once (`lfe_init`), and the JavaScript library its pages run their scripts with.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use lilyframe_host::jsbridge::{self, Api};

use crate::error::{Answer, Failure, Status};

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub scripts_library: Option<PathBuf>,
    pub data_folder: Option<PathBuf>,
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
    BRIDGE
        .get_or_init(|| {
            if let Some(named) = settings().scripts_library {
                return jsbridge::load(&named);
            }
            let beside = own_file().and_then(|f| f.parent().map(|p| p.join(BRIDGE_NAME))).filter(|p| p.is_file());
            let told = std::env::var_os("LILYFRAME_JSBRIDGE").map(PathBuf::from).filter(|p| p.is_absolute());
            match beside.or(told) {
                Some(path) => jsbridge::load(&path),
                None => Err(format!("{BRIDGE_NAME} is not beside this library, nor named by lfe_init or $LILYFRAME_JSBRIDGE")),
            }
        })
        .clone()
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

/// The file this library was loaded from (the program's own, when it is linked in it).
#[cfg(unix)]
fn own_file() -> Option<PathBuf> {
    use std::ffi::{CStr, OsStr, c_char, c_void};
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
    let mut found = Found { file: std::ptr::null(), base: std::ptr::null_mut(), name: std::ptr::null(), address: std::ptr::null_mut() };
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
fn own_file() -> Option<PathBuf> {
    use std::ffi::{OsString, c_void};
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
    #[test]
    fn the_library_finds_its_own_file() {
        let own = super::own_file().expect("a file");
        assert_eq!(own, std::fs::canonicalize(std::env::current_exe().expect("this program")).expect("its file"));
    }
}

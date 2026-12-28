pub use ::std::env::*;

use ::std::ffi::{OsStr, OsString};
use ::std::path::PathBuf;

/// (There are none but the engine's cache folder, where a page's web fonts are unpacked: in memory as the rest.)
pub fn var<K: AsRef<OsStr>>(name: K) -> Result<String, VarError> {
    if name.as_ref() == "LILYFRAME_CACHE" { Ok("/cache".to_owned()) } else { Err(VarError::NotPresent) }
}

pub fn var_os<K: AsRef<OsStr>>(name: K) -> Option<OsString> {
    var(name).ok().map(OsString::from)
}

/// (std's stops the program: there is no file system.)
pub fn temp_dir() -> PathBuf {
    PathBuf::from("/tmp")
}

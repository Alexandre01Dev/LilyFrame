//! What a page of the web leaves on the disk, in the caches FrogLight's pages share (lilyframe-compiler's keep.rs: its
//! fonts decoded, its scripts' compiled code), as unbound-electron says it: each file by its own answer, in its site's
//! entries. The site is its whole host, no list of the public suffixes being here: `a.example.com` and `b.example.com`
//! share nothing.

use std::path::Path;

use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../../lilyframe-jsbridge/src/idb/sha256.rs"]
mod sha256;

/// Whether what an answer of these headers brings may be kept: not one that says `no-store`.
pub fn may_keep<'a>(headers: impl IntoIterator<Item = (&'a str, &'a str)>) -> bool {
    !headers.into_iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("cache-control") && value.split([',', ' ', '\t']).any(|part| part.eq_ignore_ascii_case("no-store"))
    })
}

/// INIT's `disk` for the page of `file`, whose origin `base` the folder `root` stands for: `own` is a folder of its own,
/// for its fonts that may not be kept (it goes with the spool), `kept` whether its document's answer may be.
pub fn of(root: &Path, base: &str, own: &Path, file: &Path, kept: bool) -> Value {
    json!({
        "root": root.to_string_lossy(),
        "folder": own.to_string_lossy(),
        "site": sha256::name_hash(base.as_bytes()),
        "file": kept.then(|| file.to_string_lossy()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_its_hosts_entries_and_keeps_what_its_answers_let() {
        assert!(may_keep([("Cache-Control", "max-age=60"), ("Vary", "no-store")]));
        assert!(!may_keep([("cache-control", "private,No-Store")]));
        let site = |base: &str| of(Path::new("/s"), base, Path::new("/o"), Path::new("/s/a.html"), true)["site"].as_str().unwrap().to_owned();
        assert_eq!(site("https://a.test").len(), 32);
        assert_eq!(site("https://a.test"), site("https://a.test"));
        assert_ne!(site("https://a.test"), site("https://b.test"));
        assert!(of(Path::new("/s"), "https://a.test", Path::new("/o"), Path::new("/s/a.html"), false)["file"].is_null());
    }
}

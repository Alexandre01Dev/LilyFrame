//! The places of the machine an application is packaged on, which its files are not to name: whose machine it is and what else
//! is on it is nobody's business. What FrogLight writes itself names none (`lilyframe_compiler::told_face`, `package`). What it
//! copies as it is may: a Froglet library and the runtime have what their compilers left in them, a script its source map. The
//! packager says which, and does not change them: a library is signed, and the page's own text may say a path on purpose.

use std::path::Path;

pub struct OwnPlaces(Vec<Vec<u8>>);

impl OwnPlaces {
    /// The user's folder, the site's and the fonts' cache, as each is spelled and as it resolves, with either separator.
    pub fn of(site: &str) -> OwnPlaces {
        let mut places: Vec<String> = ["HOME", "USERPROFILE", "LOCALAPPDATA", "LILYFRAME_CACHE"].iter().filter_map(|name| std::env::var(name).ok()).collect();
        places.push(site.to_owned());
        let mut out: Vec<Vec<u8>> = Vec::new();
        for place in places.iter().filter(|p| !p.is_empty()) {
            let whole = std::path::absolute(place).unwrap_or_else(|_| place.into());
            for path in [whole.canonicalize().unwrap_or_else(|_| whole.clone()), whole] {
                let text = path.to_string_lossy();
                let text = text.strip_prefix(r"\\?\").unwrap_or(&text).trim_end_matches(['/', '\\']);
                // (A root, `/root` or `C:\Users` says nothing of anyone.)
                if text.split(['/', '\\']).filter(|part| !part.is_empty()).count() < 2 {
                    continue;
                }
                out.extend([text.replace('\\', "/"), text.replace('/', "\\")].map(String::into_bytes));
            }
        }
        out.sort();
        out.dedup();
        OwnPlaces(out)
    }

    /// The first of them that `bytes` name.
    pub fn named_in(&self, bytes: &[u8]) -> Option<String> {
        let names = |place: &&Vec<u8>| bytes.windows(place.len()).any(|w| w[0] == place[0] && w == place.as_slice());
        self.0.iter().find(names).map(|place| String::from_utf8_lossy(place).into_owned())
    }

    /// Says that `file` of the application names one of them, if it does.
    pub fn warn(&self, file: &str, bytes: &[u8]) {
        if let Some(place) = self.named_in(bytes) {
            eprintln!("froglight: warning: {file} names a folder of this machine, {place}. It is given with the application as it is: build it again without that path first (docs/froglight.md, \"What a package says of its maker\")");
        }
    }
}

/// `OwnPlaces::warn` of a file that is copied to the application.
pub fn warn_of_file(places: &OwnPlaces, file: &Path) {
    if let (Some(name), Ok(bytes)) = (file.file_name(), std::fs::read(file)) {
        places.warn(&name.to_string_lossy(), &bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_found_with_either_separator_and_a_root_is_none() {
        let places = OwnPlaces(vec![b"/Users/maker".to_vec(), b"\\Users\\maker".to_vec()]);
        assert_eq!(places.named_in(b"\0/Users/maker/site/a.c\0").as_deref(), Some("/Users/maker"));
        assert_eq!(places.named_in(b"x\\Users\\maker\\a").as_deref(), Some("\\Users\\maker"));
        assert_eq!(places.named_in(b"/Users/other"), None);
        assert_eq!(places.named_in(b""), None);
        assert!(!OwnPlaces::of("/").0.iter().any(|place| place.len() < 4));
        let site = std::env::temp_dir().join("own places test");
        let of = OwnPlaces::of(&site.to_string_lossy());
        assert!(of.named_in(site.join("index.html").to_string_lossy().as_bytes()).is_some());
    }
}

//! The files of the site found inside it (`within_root`) while a page is compiled: each asked of the system once. A
//! background a rule gives to thousands of elements had its path resolved, link by link, for each of them (an eighth of
//! the time it takes to open a long Wikipedia article).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

thread_local! {
    /// By the site's folder; None: nothing is being compiled, and each path is asked for.
    static INSIDE: RefCell<Option<HashMap<PathBuf, HashSet<PathBuf>>>> = const { RefCell::new(None) };
}

/// Held for the time of a page's compilation, its frames' included, or of one drawing of it.
pub struct Checking(bool);

/// From now until what it gives is dropped, a path of this thread found inside its site is not asked for again.
pub fn checking() -> Checking {
    INSIDE.with_borrow_mut(|inside| {
        let first = inside.is_none();
        inside.get_or_insert_default();
        Checking(first)
    })
}

impl Drop for Checking {
    fn drop(&mut self) {
        if self.0 {
            INSIDE.set(None);
        }
    }
}

/// Whether what is found is remembered now.
pub(super) fn remembers() -> bool {
    INSIDE.with_borrow(Option::is_some)
}

/// What `check` says of `full` inside `root`, or what it said: only of a path that is in it, one that is out is asked for
/// each time. (Most of a web page's are of files still to come, in it by their folder.)
pub(super) fn once(root: &Path, full: &Path, check: impl FnOnce() -> bool) -> bool {
    let known = |inside: &Option<HashMap<PathBuf, HashSet<PathBuf>>>| inside.as_ref().map(|m| m.get(root).is_some_and(|files| files.contains(full)));
    match INSIDE.with_borrow(known) {
        Some(true) => return true,
        None => return check(),
        Some(false) => {}
    }
    let is = check();
    if is {
        INSIDE.with_borrow_mut(|inside| {
            if let Some(m) = inside {
                m.entry(root.to_path_buf()).or_default().insert(full.to_path_buf());
            }
        });
    }
    is
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_inside_is_asked_once_while_a_page_is_compiled() {
        let site = Path::new("/site");
        let (a, b) = (site.join("a"), site.join("b"));
        let asked = std::cell::Cell::new(0);
        let ask = |path: &Path, is: bool| {
            once(site, path, || {
                asked.set(asked.get() + 1);
                is
            })
        };
        assert!(ask(&a, true) && ask(&a, true));
        assert_eq!(asked.get(), 2, "nothing is being compiled");
        {
            let _page = checking();
            assert!(ask(&a, true) && ask(&a, true));
            drop(checking());
            assert!(ask(&a, true), "a frame's end is not the page's");
            assert_eq!(asked.get(), 3);
            assert!(!ask(&b, false) && ask(&b, true) && ask(&b, false), "one found outside is asked for again");
            assert!(!once(Path::new("/other"), &a, || false), "another site");
        }
        assert!(!ask(&a, false), "nothing stays");
    }
}

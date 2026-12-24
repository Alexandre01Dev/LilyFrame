//! The files of the site found inside it (`within_root`) while a page is compiled: each asked of the system once. A
//! background a rule gives to thousands of elements had its path resolved, link by link, for each of them (an eighth of
//! the time it takes to open a long Wikipedia article).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where a path is, for a site's folder.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    Outside,
    Inside,
    /// Inside by the folder that is there, and the first name below that folder, which is not.
    Missing(PathBuf),
}

thread_local! {
    /// By the site's folder, the paths found inside it (never one found outside), whole as they were asked for; None:
    /// nothing is being compiled, and each path is asked for.
    static INSIDE: RefCell<Option<HashMap<PathBuf, HashMap<PathBuf, Place>>>> = const { RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// The paths this thread resolved (`site::resolved_within_now`).
    pub(super) static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Held for the time of a page's compilation, its frames' included, of a change compiled in place, or of one drawing of it.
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

/// Where `check` says `full` is for `root`, or where it said: only of a path that is inside, one that is out is asked for
/// each time. Of one that was not there, the name that was missing is looked at each time (while it is, nothing below it
/// can be a link that leads out): there now, the whole path is asked for again. (Most of a web page's are of files still to
/// come.)
pub(super) fn once(root: &Path, full: &Path, check: impl FnOnce() -> Place) -> Place {
    let known = |inside: &Option<HashMap<PathBuf, HashMap<PathBuf, Place>>>| inside.as_ref().map(|m| m.get(root).and_then(|files| files.get(full)).cloned());
    match INSIDE.with_borrow(known) {
        None => return check(),
        Some(Some(Place::Missing(name))) if !is_missing(&name) => {}
        Some(Some(place)) => return place,
        Some(None) => {}
    }
    let place = check();
    INSIDE.with_borrow_mut(|inside| {
        let Some(m) = inside else { return };
        if place != Place::Outside {
            m.entry(root.to_path_buf()).or_default().insert(full.to_path_buf(), place.clone());
        } else if let Some(files) = m.get_mut(root) {
            files.remove(full);
        }
    });
    place
}

/// Whether nothing at all has this name, not even a link to nothing.
pub(super) fn is_missing(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_inside_is_asked_once_while_a_page_is_compiled() {
        let (site, other) = (Path::new("/site"), Path::new("/other"));
        let (a, b) = (site.join("a"), site.join("b"));
        let asked = std::cell::Cell::new(0);
        let ask = |path: &Path, place: Place| {
            once(site, path, || {
                asked.set(asked.get() + 1);
                place
            }) != Place::Outside
        };
        assert!(ask(&a, Place::Inside) && ask(&a, Place::Inside));
        assert_eq!(asked.get(), 2, "nothing is being compiled");
        {
            let _page = checking();
            assert!(ask(&a, Place::Inside) && ask(&a, Place::Outside));
            drop(checking());
            assert!(ask(&a, Place::Outside), "a frame's end is not the page's");
            assert_eq!(asked.get(), 3);
            assert!(!ask(&b, Place::Outside) && ask(&b, Place::Inside), "one found outside is asked for again");
            assert_eq!(once(other, &a, || Place::Outside), Place::Outside, "another site");
            assert_eq!(asked.get(), 5);
        }
        assert!(!ask(&a, Place::Outside), "nothing stays");
    }

    #[test]
    fn nothing_stays_after_a_panic() {
        let cut = std::panic::catch_unwind(|| {
            let _page = checking();
            assert_eq!(once(Path::new("/site"), Path::new("/site/a"), || Place::Inside), Place::Inside);
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(cut.is_err() && !remembers());
    }
}

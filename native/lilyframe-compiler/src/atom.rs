//! Atoms: the keyword-like strings of an element's computed values (`text-align: start`, `white-space: nowrap`), shared
//! instead of copied. Each element's values were made from its parent's and from the initial values, every one of these
//! a string of its own (allocated, copied, freed) at each element of each restyle. A keyword CSS knows is a static
//! string (`KEYWORDS`, no allocation); anything else is shared (an `Rc`, a count bumped to copy it).

use std::fmt;
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::ptr::NonNull;
use std::rc::Rc;

/// One word (a style has twenty-five: at three words each they were most of it): a keyword's place in `KEYWORDS`, doubled
/// and one more, or an `Rc`'s address, which is even.
#[repr(transparent)]
pub struct Atom(NonNull<Box<str>>);

/// The keywords made static (sorted: looked up by binary search).
static KEYWORDS: &[&str] = &[
    "",
    "0%",
    "0% 0%",
    "absolute",
    "auto",
    "auto auto",
    "block",
    "both-edges",
    "bottom",
    "break-spaces",
    "button",
    "center",
    "checkbox",
    "circle",
    "clip",
    "contain",
    "contents",
    "cover",
    "dashed",
    "decimal",
    "decimal-leading-zero",
    "disc",
    "dotted",
    "double",
    "end",
    "fixed",
    "flex",
    "flow-root",
    "grid",
    "groove",
    "hidden",
    "horizontal-tb",
    "inherit",
    "initial",
    "inline",
    "inline-block",
    "inline-flex",
    "inline-grid",
    "inset",
    "inside",
    "italic",
    "justify",
    "justify-all",
    "left",
    "list-item",
    "lower-alpha",
    "lower-greek",
    "lower-latin",
    "lower-roman",
    "ltr",
    "match-parent",
    "menulist",
    "menulist-button",
    "monospace",
    "no-repeat",
    "none",
    "normal",
    "nowrap",
    "oblique",
    "outset",
    "outside",
    "overlay",
    "pre",
    "pre-line",
    "pre-wrap",
    "radio",
    "relative",
    "repeat",
    "repeat-x",
    "repeat-y",
    "revert",
    "ridge",
    "right",
    "round",
    "rtl",
    "sans-serif",
    "scroll",
    "searchfield",
    "serif",
    "sideways-lr",
    "sideways-rl",
    "solid",
    "space",
    "square",
    "stable",
    "start",
    "static",
    "sticky",
    "system-ui",
    "table",
    "table-cell",
    "table-row",
    "textfield",
    "thin",
    "times new roman",
    "top",
    "unset",
    "upper-alpha",
    "upper-latin",
    "upper-roman",
    "vertical-lr",
    "vertical-rl",
    "visible",
];

const _: () = assert!(std::mem::align_of::<Box<str>>() >= 2 && std::mem::size_of::<Option<Atom>>() == 8);

impl Atom {
    pub fn new(s: &str) -> Atom {
        match KEYWORDS.binary_search(&s) {
            Ok(i) => Atom::keyword(i),
            Err(_) => {
                let shared: Rc<Box<str>> = Rc::new(Box::from(s));
                // SAFETY: an `Rc`'s address is never null.
                Atom(unsafe { NonNull::new_unchecked(Rc::into_raw(shared).cast_mut()) })
            }
        }
    }

    const fn keyword(i: usize) -> Atom {
        // SAFETY: odd, so not null; never read through (`shared`).
        Atom(unsafe { NonNull::new_unchecked(std::ptr::without_provenance_mut(i * 2 + 1)) })
    }

    /// The `Rc` it holds one count of, or its keyword's place.
    fn shared(&self) -> Result<ManuallyDrop<Rc<Box<str>>>, usize> {
        let word = self.0.as_ptr().addr();
        if word & 1 == 1 {
            return Err(word >> 1);
        }
        // SAFETY: an even word is `Rc::into_raw`'s (`new`, `clone`), whose count this atom holds; not dropped here.
        Ok(ManuallyDrop::new(unsafe { Rc::from_raw(self.0.as_ptr()) }))
    }

    pub fn as_str(&self) -> &str {
        match self.shared() {
            Err(i) => KEYWORDS[i],
            // SAFETY: as `shared`; the string lives as long as the count this atom holds.
            Ok(_) => unsafe { self.0.as_ref() },
        }
    }
}

impl Clone for Atom {
    fn clone(&self) -> Atom {
        if let Ok(shared) = self.shared() {
            std::mem::forget(Rc::clone(&shared));
        }
        Atom(self.0)
    }
}

impl Drop for Atom {
    fn drop(&mut self) {
        if let Ok(shared) = self.shared() {
            drop(ManuallyDrop::into_inner(shared));
        }
    }
}

impl Default for Atom {
    fn default() -> Atom {
        Atom::keyword(0)
    }
}

impl Deref for Atom {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for Atom {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl std::borrow::Borrow<str> for Atom {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for Atom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

/// As a string's: what prints the values (diagnostics, the tests' expectations) is unchanged.
impl fmt::Debug for Atom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl PartialEq for Atom {
    fn eq(&self, other: &Atom) -> bool {
        // (Two keywords are equal only as the same one.)
        self.0 == other.0 || (self.0.as_ptr().addr() & other.0.as_ptr().addr() & 1 == 0 && self.as_str() == other.as_str())
    }
}
impl Eq for Atom {}

impl std::hash::Hash for Atom {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.as_str().hash(h)
    }
}

impl PartialOrd for Atom {
    fn partial_cmp(&self, other: &Atom) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Atom {
    fn cmp(&self, other: &Atom) -> std::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl PartialEq<str> for Atom {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}
impl PartialEq<&str> for Atom {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}
impl PartialEq<String> for Atom {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other.as_str()
    }
}
impl PartialEq<Atom> for str {
    fn eq(&self, other: &Atom) -> bool {
        self == other.as_str()
    }
}
impl PartialEq<Atom> for &str {
    fn eq(&self, other: &Atom) -> bool {
        *self == other.as_str()
    }
}
impl PartialEq<Atom> for String {
    fn eq(&self, other: &Atom) -> bool {
        self.as_str() == other.as_str()
    }
}

impl From<&str> for Atom {
    fn from(s: &str) -> Atom {
        Atom::new(s)
    }
}
impl From<&String> for Atom {
    fn from(s: &String) -> Atom {
        Atom::new(s)
    }
}
impl From<String> for Atom {
    fn from(s: String) -> Atom {
        Atom::new(&s)
    }
}
impl From<Atom> for String {
    fn from(a: Atom) -> String {
        a.as_str().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keywords_are_sorted_and_static_and_the_rest_shared() {
        assert!(KEYWORDS.windows(2).all(|w| w[0] < w[1]));
        assert!(Atom::new("nowrap").shared().is_err() && Atom::new("nowrap") == "nowrap");
        assert!(Atom::new("times new roman").shared().is_err());
        let other = Atom::new("my-font, serif");
        assert!(other.shared().is_ok());
        assert_eq!(other, "my-font, serif");
        assert_eq!(format!("{other:?}"), "\"my-font, serif\"");
        assert_eq!(Atom::default(), "");
        for word in KEYWORDS {
            assert_eq!(Atom::new(word).as_str(), *word);
        }
    }

    #[test]
    fn a_shared_word_is_counted_and_compared_by_its_letters() {
        let first = Atom::new("my-font, serif");
        let count = |a: &Atom| Rc::strong_count(&a.shared().unwrap());
        let copies = vec![first.clone(); 3];
        assert_eq!((count(&first), count(&copies[2])), (4, 4));
        drop(copies);
        assert_eq!(count(&first), 1);
        let again = Atom::new("my-font, serif");
        assert!(first == again && first.0 != again.0 && first != Atom::new("nowrap") && Atom::new("nowrap") != first);
        assert!(Atom::new("nowrap") == Atom::new("nowrap") && Atom::new("nowrap") != Atom::new("pre"));
        assert!(Some(first.clone()) != None && std::mem::size_of::<Atom>() == 8);
    }
}

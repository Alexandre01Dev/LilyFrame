//! Atoms: the keyword-like strings of an element's computed values (`text-align: start`, `white-space: nowrap`), shared
//! instead of copied. Each element's values were made from its parent's and from the initial values, every one of these
//! a string of its own (allocated, copied, freed) at each element of each restyle. A keyword CSS knows is a static
//! string (`KEYWORDS`, no allocation); anything else is shared (`Rc<str>`, a count bumped to copy it).

use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

#[derive(Clone)]
pub enum Atom {
    Static(&'static str),
    Shared(Rc<str>),
}

/// The keywords made static (sorted: looked up by binary search).
const KEYWORDS: &[&str] = &[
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

impl Atom {
    pub fn new(s: &str) -> Atom {
        match KEYWORDS.binary_search(&s) {
            Ok(i) => Atom::Static(KEYWORDS[i]),
            Err(_) => Atom::Shared(Rc::from(s)),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Atom::Static(s) => s,
            Atom::Shared(s) => s,
        }
    }
}

impl Default for Atom {
    fn default() -> Atom {
        Atom::Static("")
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
        self.as_str() == other.as_str()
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
        assert!(matches!(Atom::new("nowrap"), Atom::Static("nowrap")));
        assert!(matches!(Atom::new("times new roman"), Atom::Static(_)));
        let other = Atom::new("my-font, serif");
        assert!(matches!(other, Atom::Shared(_)));
        assert_eq!(other, "my-font, serif");
        assert_eq!(format!("{other:?}"), "\"my-font, serif\"");
        assert_eq!(Atom::default(), "");
    }
}

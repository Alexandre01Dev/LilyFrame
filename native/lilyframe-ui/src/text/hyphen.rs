//! CSS `hyphenate-character` (CSS Text 4 §6.3.1): what is drawn where a line breaks at a soft hyphen.

use std::sync::RwLock;

/// How many strings but `-` the process keeps, and how long each may be in bytes: a page writes them.
const MOST: usize = 1024;
const LONGEST: usize = 64;

/// The strings but `-`, by number from 1. They are few and small, and live as long as the process: a style stays a plain
/// value of a few bytes.
static STRINGS: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

/// A text's string: a number in the process' list, 0 for `-`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hyphen(u16);

impl Hyphen {
    pub const DASH: Hyphen = Hyphen(0);

    /// The one that says `text`: `-` past what the process keeps, the start of a longer one.
    pub fn of(text: &str) -> Hyphen {
        if text == "-" {
            return Hyphen(0);
        }
        let mut end = text.len().min(LONGEST);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let text = &text[..end];
        let mut strings = STRINGS.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        let found = strings.iter().position(|string| *string == text).or_else(|| {
            (strings.len() < MOST).then(|| {
                strings.push(Box::leak(Box::from(text)));
                strings.len() - 1
            })
        });
        Hyphen(found.map_or(0, |at| at as u16 + 1))
    }

    /// The one with this number, None when there is none.
    pub fn numbered(number: u64) -> Option<Hyphen> {
        let known = number == 0 || number <= STRINGS.read().unwrap_or_else(std::sync::PoisonError::into_inner).len() as u64;
        known.then_some(Hyphen(number as u16))
    }

    pub fn number(self) -> u16 {
        self.0
    }

    pub fn text(self) -> &'static str {
        match self.0 {
            0 => "-",
            at => STRINGS.read().unwrap_or_else(std::sync::PoisonError::into_inner).get(usize::from(at) - 1).copied().unwrap_or("-"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page writes them: a string has one number however often it is asked for, and one too long is cut at a letter.
    #[test]
    fn a_string_is_kept_once_and_no_longer_than_the_most() {
        let first = Hyphen::of("kept once");
        assert_eq!((first, first.text()), (Hyphen::of("kept once"), "kept once"));
        assert_eq!(Hyphen::numbered(u64::from(first.number())), Some(first));
        assert_eq!((Hyphen::of("-"), Hyphen::DASH.text()), (Hyphen::DASH, "-"));
        assert_eq!(Hyphen::of(&"é".repeat(40)).text(), "é".repeat(32));
        assert_eq!(Hyphen::of(&format!("a{}", "é".repeat(40))).text(), format!("a{}", "é".repeat(31)));
        assert_eq!(Hyphen::numbered(MOST as u64 + 1), None);
        assert_eq!(Hyphen::numbered(1 << 16), None);
    }
}

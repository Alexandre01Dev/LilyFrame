//! What reading a text says, kept for the next time the same text is read: whether a gradient is one, what a calculation
//! comes to. A page writes a few long gradients (a mask eased by twenty stops, each a calculation), and every change to an
//! element that has one read them again, four times over: a third of what animejs.com's changes cost.

use crate::fast::HashMap;
use std::cell::RefCell;
use std::thread::LocalKey;

/// The bytes of texts and answers a generation holds; past them the one before is let go, and what is still asked for
/// comes into the new one. A longer text is not kept.
const MOST: usize = 64 * 1024;

/// What an entry takes beside its texts.
const ENTRY: usize = 48;

/// An answer that holds a text of its own.
pub(crate) trait Weighs {
    fn weight(&self) -> usize {
        0
    }
}

impl Weighs for bool {}

impl Weighs for Option<Option<u32>> {}

impl Weighs for std::rc::Rc<str> {
    fn weight(&self) -> usize {
        self.len()
    }
}

/// The answers for the texts read lately, in two generations.
pub(crate) struct Known<V> {
    now: HashMap<Box<str>, V>,
    before: HashMap<Box<str>, V>,
    held: usize,
}

impl<V> Default for Known<V> {
    fn default() -> Known<V> {
        Known { now: HashMap::default(), before: HashMap::default(), held: 0 }
    }
}

impl<V: Clone + Weighs> Known<V> {
    pub(crate) fn find(&mut self, text: &str) -> Option<V> {
        if let Some(said) = self.now.get(text) {
            return Some(said.clone());
        }
        let said = self.before.remove(text)?;
        self.keep(text, said.clone());
        Some(said)
    }

    pub(crate) fn keep(&mut self, text: &str, said: V) {
        let weight = text.len() + said.weight() + ENTRY;
        if weight > MOST / 4 {
            return;
        }
        if self.held + weight > MOST {
            self.before = std::mem::take(&mut self.now);
            self.held = 0;
        }
        self.held += weight;
        self.now.insert(text.into(), said);
    }
}

/// What `text` says, `read` only when it is not known; what `read` gives None for is not kept. (Nothing is borrowed while
/// it reads: it may ask for another text.)
pub(crate) fn known_or<V: Clone + Weighs>(kept: &'static LocalKey<RefCell<Known<V>>>, text: &str, read: impl FnOnce() -> Option<V>) -> Option<V> {
    if let Some(said) = kept.with_borrow_mut(|k| k.find(text)) {
        return Some(said);
    }
    let said = read()?;
    kept.with_borrow_mut(|k| k.keep(text, said.clone()));
    Some(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static LENGTHS: RefCell<Known<std::rc::Rc<str>>> = RefCell::default();
    }

    #[test]
    fn a_text_is_read_once_and_what_is_kept_is_bounded() {
        let mut read = 0;
        let mut ask = |text: &str| {
            known_or(&LENGTHS, text, || {
                read += 1;
                Some(text.len().to_string().into())
            })
        };
        for _ in 0..3 {
            assert_eq!(ask("calc(1px + 2px)").as_deref(), Some("15"));
        }
        // (One asked for all along stays, whatever goes by.)
        for i in 0..20_000 {
            ask(&format!("a text of its own, {i}"));
            ask("calc(1px + 2px)");
        }
        assert_eq!(read, 20_001);
        LENGTHS.with_borrow(|k| assert!(k.held <= MOST && k.now.len() + k.before.len() <= 2 * MOST / ENTRY, "{} {}", k.held, k.now.len() + k.before.len()));
        // (Nor is a text longer than a quarter of it.)
        let long = "x".repeat(MOST);
        LENGTHS.with_borrow_mut(|k| k.keep(&long, "".into()));
        LENGTHS.with_borrow(|k| assert!(!k.now.contains_key(long.as_str())));
    }

    #[test]
    fn what_cannot_be_read_is_asked_again() {
        assert_eq!(known_or(&LENGTHS, "nothing", || None), None);
        assert_eq!(known_or(&LENGTHS, "nothing", || Some("now".into())).as_deref(), Some("now"));
    }
}

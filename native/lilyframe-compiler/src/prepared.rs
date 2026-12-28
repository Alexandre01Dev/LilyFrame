//! Optional precompiled inputs, scoped to opening one page. No cache lookup on a DOM mutation.
//! The host owns the storage policy and verifies the complete input before yielding bytes.
use std::cell::RefCell;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Html { xml: bool, scripting: bool },
    Styling,
    Selectors,
    Inline,
    Page,
    Linked,
    Metrics,
    Render,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Runtime,
    Build,
    Packed,
}

pub trait Store: Send + Sync {
    fn stage(&self) -> Stage {
        Stage::Runtime
    }
    fn enabled(&self, part: Part) -> bool;
    /// Whether the pages and sheets it names are those of the site in this folder: another one open beside it (the
    /// inspector's) has an `index.html` too.
    fn of_site(&self, _root: &str) -> bool {
        true
    }
    fn allowed(&self, _size: usize) -> bool {
        true
    }
    fn skipped(&self, _part: Part) {}
    fn load(&self, part: Part, input: &[u8]) -> Option<Vec<u8>>;
    fn save(&self, part: Part, input: &[u8], data: &[u8]);
    fn check(&self) -> Result<(), String> {
        Ok(())
    }
    /// Whether the page is to be shown from its picture alone, by a host that compiles nothing (FrogLight Lite): `picture`
    /// is then given it as the page is compiled.
    fn wants_picture(&self) -> bool {
        false
    }
    /// The page's picture, every node in it, and whether nothing of the page can change once it is laid out; or why there is
    /// none to show elsewhere.
    fn picture(&self, _made: Result<(Vec<u8>, bool), String>) {}
}

pub type Cache = Arc<dyn Store>;

thread_local! {
    static OPENING: RefCell<Option<Cache>> = const { RefCell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ReadOnly;
    impl Store for ReadOnly {
        fn stage(&self) -> Stage { Stage::Packed }
        fn enabled(&self, _: Part) -> bool { true }
        fn load(&self, _: Part, _: &[u8]) -> Option<Vec<u8>> { None }
        fn save(&self, _: Part, _: &[u8], _: &[u8]) { panic!("unexpected write") }
    }

    #[test]
    fn a_dynamic_style_miss_in_a_package_never_encodes() {
        during_open(Some(Arc::new(ReadOnly)), || {
            for kind in [Part::Inline, Part::Selectors, Part::Styling] {
                assert_eq!(initial(kind, "live", || 42, |_| None, |_| panic!("unexpected encode")), 42);
            }
        });
    }
}

/// Only the opening thread (which may be the page worker), only until the live page is returned.
/// Nested opens and unwinding restore the previous host.
pub fn during_open<T>(cache: Option<Cache>, open: impl FnOnce() -> T) -> T {
    let _restore = enter(cache);
    open()
}

pub struct Scope(Option<Cache>, std::marker::PhantomData<std::rc::Rc<()>>);
impl Drop for Scope {
    fn drop(&mut self) {
        OPENING.set(self.0.take());
    }
}

pub fn enter(cache: Option<Cache>) -> Scope {
    Scope(OPENING.replace(cache), std::marker::PhantomData)
}

pub fn archive() -> Option<Cache> {
    OPENING.with_borrow(|slot| slot.as_ref().filter(|s| s.stage() != Stage::Runtime).cloned())
}

/// A compiled page reads its tree by name, without needing its HTML source as a cache key.
pub fn page_document(
    root: &str,
    path: &str,
    xml: bool,
    scripting: bool,
    read: impl FnOnce() -> Result<String, String>,
) -> Result<crate::html::Dom, String> {
    let Some(store) = archive().filter(|store| store.of_site(root)) else {
        return Ok(document(&read()?, xml, scripting));
    };
    let part = Part::Html { xml, scripting };
    let key = path.as_bytes();
    if store.stage() == Stage::Packed {
        return store
            .load(part, key)
            .as_deref()
            .and_then(crate::html::stored)
            .ok_or_else(|| format!("missing or invalid compiled DOM for {path}"));
    }
    let dom = crate::html::parse_with(&read()?, xml, scripting);
    store.save(part, key, &crate::html::prepared::encode(&dom));
    Ok(dom)
}

/// What the page `path` of the bundle being opened looks like, when it has `least` nodes or more: known before it is opened,
/// for who would show its top first.
pub fn page_shape(path: &str, least: usize) -> Option<crate::html::Shape> {
    let store = archive().filter(|s| s.stage() == Stage::Packed)?;
    crate::html::prepared::shape(&store.load(Part::Html { xml: false, scripting: true }, path.as_bytes())?, least)
}

/// A linked sheet's name is relative to the importing document. Its URLs were rebased at build time.
pub(crate) fn linked(root: &str, directory: &str, href: &str, read: impl FnOnce() -> Option<String>) -> Option<String> {
    let Some(store) = archive().filter(|store| store.of_site(root)) else { return read() };
    let name = format!("\0lfb:{}:{directory}{href}", directory.len());
    if store.stage() == Stage::Build {
        let text = read()?;
        let sheet = crate::css_parser::parse_source(&text);
        store.save(Part::Linked, name.as_bytes(), &crate::css_parser::prepared::encode(&sheet));
    }
    Some(name)
}

pub(crate) fn selectors<T>(text: &str, parse: impl FnOnce() -> T, decode: fn(&[u8]) -> Option<T>, encode: fn(&T) -> Vec<u8>) -> T {
    initial(Part::Selectors, text, parse, decode, encode)
}

fn initial<T>(part: Part, text: &str, parse: impl FnOnce() -> T, decode: fn(&[u8]) -> Option<T>, encode: fn(&T) -> Vec<u8>) -> T {
    let store = OPENING.with_borrow(|slot| slot.as_ref().filter(|s| s.enabled(part)).cloned());
    let Some(store) = store else { return parse() };
    let input = text.as_bytes();
    if !store.allowed(input.len()) {
        store.skipped(part);
        return parse();
    }
    if let Some(result) = store.load(part, input).as_deref().and_then(decode) {
        return result;
    }
    // A packed store is read-only. Styles introduced by live code are
    // allowed to miss. Don't serialize them to a buffer nobody will use.
    // Keep reporting missing required page inputs through save as usual.
    if store.stage() == Stage::Packed && matches!(part, Part::Inline | Part::Selectors | Part::Styling) {
        return parse();
    }
    let result = parse();
    store.save(part, input, &encode(&result));
    result
}

pub fn document(text: &str, xml: bool, scripting: bool) -> crate::html::Dom {
    use crate::html::{parse_with, prepared};
    initial(
        Part::Html { xml, scripting },
        text,
        || parse_with(text, xml, scripting),
        prepared::decode,
        prepared::encode,
    )
}

pub(crate) fn stylesheet(text: &str, parse: impl FnOnce() -> crate::css_parser::Stylesheet) -> crate::css_parser::Stylesheet {
    use crate::css_parser::prepared;
    if text.starts_with("\0lfb:")
        && let Some(store) = archive()
    {
        if let Some(sheet) = store.load(Part::Linked, text.as_bytes()).as_deref().and_then(prepared::decode) {
            return sheet;
        }
        store.skipped(Part::Linked);
        return Default::default();
    }
    initial(Part::Styling, text, parse, prepared::decode, prepared::encode)
}

pub(crate) fn inline(text: &str, parse: impl FnOnce() -> Vec<crate::css_parser::Declaration>) -> Vec<crate::css_parser::Declaration> {
    use crate::css_parser::{Rule, Stylesheet, prepared};
    initial(
        Part::Inline,
        text,
        parse,
        |data| {
            let mut rules = prepared::decode(data)?.rules;
            match rules.pop()? {
                Rule::Style { declarations, selectors } if rules.is_empty() && selectors.is_empty() => Some(declarations),
                _ => None,
            }
        },
        |decls| {
            prepared::encode(&Stylesheet {
                rules: vec![Rule::Style {
                    selectors: String::new(),
                    declarations: decls.clone(),
                }],
            })
        },
    )
}

//! Properties by their old names: `-webkit-box-shadow`, `page-break-after`, `grid-gap`, `-epub-word-break`. As in Chromium,
//! what a page writes with one is the property's own declaration from the moment it is read (`css_parser.rs`; the
//! scripts' style object, 03-html.js, by the same table): the last of the two names wins, and each is read by the other.
//!
//! `old_names.txt` was measured in Chromium 152 (24 December 2026, `CSS.supports`, `getComputedStyle` and `cssText` of each):
//! the old name, the property's, and what is read otherwise in its value:
//! - `twice`: one length is both (`30px` is `30px 30px`);
//! - `slash`: two radii are one of each axis (`10px 20px` is `10px / 20px`);
//! - `box`: `content` is `content-box`;
//! - `pixels`: a number is a length;
//! - `turned`: `sideways-right` is `sideways`, `vertical-right` is `mixed`;
//! - `page`, `column`: `always` is that, and nothing else is known but `auto`, `avoid` and a page's `left` and `right`;
//! - `avoid`: that or `auto`.
//!
//! Not there: names Chromium has as properties of their own (`-webkit-line-clamp`, `-webkit-box-orient`), and those it does
//! not know (`-webkit-text-decoration`, `-webkit-backdrop-filter`, `-webkit-hyphens`).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The table, for the scripts' side too (lilyframe-jsbridge).
pub const TABLE: &str = include_str!("old_names.txt");

static NAMES: LazyLock<HashMap<&'static str, (&'static str, &'static str)>> = LazyLock::new(|| {
    let row = |line: &'static str| {
        let mut words = line.split(' ');
        Some((words.next()?, (words.next()?, words.next().unwrap_or(""))))
    };
    TABLE.lines().filter_map(row).collect()
});

/// The property an old name (in lower case) is another name of; None for any other name.
pub fn standard(name: &str) -> Option<&'static str> {
    // (Every declaration of a page asks: most names begin otherwise.)
    if !matches!(name.as_bytes().first(), Some(b'-' | b'p' | b'g' | b'w')) {
        return None;
    }
    NAMES.get(name).map(|n| n.0)
}

/// What an old name's value is as its property's (`standard`); None where Chromium refuses it, that it would take of the
/// property itself.
pub fn value<'a>(name: &str, value: &'a str) -> Option<Cow<'a, str>> {
    let rule = NAMES.get(name).map_or("", |n| n.1);
    let is = |word: &str| value.eq_ignore_ascii_case(word);
    // (A keyword of every property, a `var()` whose value is not known yet.)
    if rule.is_empty()
        || ["inherit", "initial", "unset", "revert", "revert-layer", "revert-rule"].iter().any(|w| is(w))
        || crate::compiler::has_substitution(value) && crate::compiler::siblings_counted(&value.to_ascii_lowercase()).is_none()
    {
        return Some(value.into());
    }
    let each = |one: &dyn Fn(&str) -> String| Cow::from(crate::motion::top_level(value, ',').into_iter().map(|part| one(part.trim())).collect::<Vec<_>>().join(", "));
    let parts = |part: &str| crate::motion::top_level(part, ' ').into_iter().filter(|w| !w.trim().is_empty()).count();
    Some(match rule {
        // (Of the last layer alone.)
        "twice" => {
            let last = crate::motion::top_level(value, ',').last().map(|part| part.trim());
            let length = |part: &str| {
                let lower = part.to_ascii_lowercase();
                crate::grammar::takes("padding-top", crate::compiler::siblings_counted(&lower).as_deref().unwrap_or(&lower)) == Some(true)
            };
            let one = |part: &str| parts(part) == 1 && part.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '+' | '-')) || part.ends_with(')') && length(part);
            each(&|part| if last == Some(part) && one(part) { format!("{part} {part}") } else { part.to_string() })
        }
        "slash" if !value.contains('/') && parts(value) == 2 => crate::motion::top_level(value, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" / ").into(),
        "box" => each(&|part| if ["content", "padding", "border"].iter().any(|w| part.eq_ignore_ascii_case(w)) { format!("{part}-box") } else { part.to_string() }),
        "pixels" if crate::number::parse_double(value).is_some() => format!("{value}px").into(),
        "pixels" if value.contains('(') && crate::number::parse_double(&crate::values::plain_math(&value.to_ascii_lowercase())).is_some() => {
            format!("{}px", crate::values::plain_math(&value.to_ascii_lowercase())).into()
        }
        "turned" if is("sideways-right") => "sideways".into(),
        "turned" if is("vertical-right") => "mixed".into(),
        "page" | "column" if is("always") => rule.into(),
        "page" if is("left") || is("right") => value.into(),
        "page" | "column" | "avoid" if !is("auto") && !is("avoid") => return None,
        _ => value.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_names_value_is_read_as_chromium_does() {
        for (name, written, read) in [
            ("-webkit-background-size", "30px", Some("30px 30px")),
            ("-webkit-background-size", "30px 40px, 50%", Some("30px 40px, 50% 50%")),
            ("-webkit-background-size", "cover", Some("cover")),
            ("-webkit-border-radius", "10px 20px", Some("10px / 20px")),
            ("-webkit-border-radius", "10px 20px 30px", Some("10px 20px 30px")),
            ("-webkit-border-radius", "10px / 20px", Some("10px / 20px")),
            ("-webkit-border-radius", "calc(1px + 2px)", Some("calc(1px + 2px)")),
            ("-webkit-border-top-left-radius", "10px 20px", Some("10px 20px")),
            ("-webkit-background-origin", "content", Some("content-box")),
            ("-webkit-perspective", "33", Some("33px")),
            ("-webkit-perspective", "none", Some("none")),
            ("-webkit-text-orientation", "sideways-right", Some("sideways")),
            ("page-break-after", "always", Some("page")),
            ("page-break-after", "left", Some("left")),
            ("page-break-after", "recto", None),
            ("page-break-after", "page", None),
            ("page-break-inside", "avoid-column", None),
            ("-webkit-column-break-after", "always", Some("column")),
            ("-webkit-column-break-after", "column", None),
            ("page-break-before", "inherit", Some("inherit")),
        ] {
            assert_eq!(value(name, written).as_deref(), read, "{name}: {written}");
        }
        assert_eq!(standard("-webkit-logical-width"), Some("inline-size"));
        assert_eq!(standard("-epub-word-break"), Some("word-break"));
        assert_eq!((standard("-webkit-line-clamp"), standard("width"), standard("-webkit-backdrop-filter")), (None, None, None));
        // (No name of the table is itself an old name, nor written twice.)
        assert!(NAMES.values().all(|(property, _)| standard(property).is_none()));
        assert_eq!(NAMES.len(), TABLE.lines().count());
    }
}

//! What is wrong with a field, for the page's scripts (`N.judge`): what 03-html.js says of it, judged as the style sheets have it
//! judged (`lilyframe_html::fields`), whatever the engine.

use lilyframe_html::fields::{in_range, message, placeholder, refused, Field};

/// The bit beside `lilyframe_html::fields`' own that says the field has a range (`:in-range` or `:out-of-range`).
const HAS_RANGE: u16 = 1 << 14;

/// `text`: the field's tag, its type, its marks (a letter each), its value, its `value` attribute, `min`, `max`, `step`, `pattern`,
/// `minlength`, `maxlength`, then the language to say it in, or none; between them U+0001, U+0002 for an attribute it has not.
/// What is wrong with it (the flags as a number), U+0001, and what its user is told in that language.
pub(crate) fn judge(text: &str) -> String {
    let parts: Vec<&str> = text.split('\u{1}').collect();
    let &[tag, kind, marks, value, first, min, max, step, pattern, least, most, language] = &parts[..] else { return String::new() };
    fn has(text: &str) -> Option<&str> {
        Some(text).filter(|text| *text != "\u{2}")
    }
    let is = |mark: char| marks.contains(mark);
    let length = |text: &str| has(text).and_then(|length| length.trim().parse().ok());
    let list = tag == "select";
    // (Of a list: whether one of its options is chosen, `f` its first alone, `w` that one its own child; its value in `value`, the
    // list's size in `min`.)
    let of_none = || is('f') && placeholder(true, is('w'), value, is('m'), min.trim().parse().unwrap_or(0));
    let field = Field {
        tag,
        kind,
        value,
        first: has(first),
        min: has(min).filter(|_| !list),
        max: has(max),
        step: has(step),
        pattern: has(pattern),
        min_length: length(least),
        max_length: length(most),
        required: is('r'),
        multiple: is('m'),
        chosen: is('c') && !(list && of_none()),
        group: [is('n'), is('g'), is('k')],
        disabled: is('d'),
        read_only: is('o'),
        listed: is('l'),
        typed: is('t'),
        bad: is('b'),
        custom: is('u'),
    };
    let flags = refused(&field);
    let told = if language.is_empty() { String::new() } else { message(&field, flags, language) };
    format!("{}\u{1}{told}", flags | if in_range(&field).is_some() { HAS_RANGE } else { 0 })
}

/// `judge` for V8 (its line is in v8world.rs's `install_dom`; the other engines' is in neutral.rs).
#[cfg(feature = "v8")]
pub(crate) fn v8_judge(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let told = judge(&args.get(0).to_rust_string_lossy(scope));
    if let Some(told) = v8::String::new(scope, &told) {
        rv.set(told.into());
    }
}

#[cfg(test)]
mod tests {
    use super::judge;

    #[test]
    fn a_field_is_judged_from_what_scripts_say_of_it() {
        let said = |parts: [&str; 12]| judge(&parts.join("\u{1}"));
        let n = "\u{2}";
        assert_eq!(said(["input", "text", "r", "", n, n, n, n, n, n, n, "en"]), "1\u{1}Please fill out this field.");
        assert_eq!(said(["input", "number", "", "9", "9", "2", "8", n, n, n, n, "fr-FR"]), format!("{}\u{1}La valeur doit être inférieure ou égale à 8.", 64 | super::HAS_RANGE));
        assert_eq!(said(["select", "", "rcfw", "", n, "", n, n, n, n, n, "en"]), "1\u{1}Please select an item in the list.");
        assert_eq!(said(["select", "", "rcf", "", n, "", n, n, n, n, n, ""]), "0\u{1}", "in a group");
        assert_eq!(judge("input"), "");
    }
}

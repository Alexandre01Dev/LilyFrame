//! What quirks mode, a page without a doctype, changes in reading CSS (https://quirks.spec.whatwg.org/): the browser's own
//! rules for it, lengths without a unit, colours without a `#`. Its lines, margins and heights are `compiler/finish.rs`'s.

/// Blink's quirks.css (third_party/blink/renderer/core/html/resources/quirks.css): a table takes from what holds it neither
/// its lines nor its letters, only the font's name, and the body's colour; a text field's size counts its border; a form
/// ends with a margin.
pub const CSS: &str = r#"img[align="left" i] { margin-right: 3px; }
img[align="right" i] { margin-left: 3px; }
table { white-space: normal; line-height: normal; font-weight: normal; font-size: medium; font-variant: normal;
  font-style: normal; color: -internal-quirk-inherit; text-align: start; }
input:not([type=image i]), textarea { box-sizing: border-box; }
form { margin-block-end: 1em; }
"#;

/// The value of `color` in `CSS`: the body's colour.
pub const BODY_COLOR: &str = "-internal-quirk-inherit";

/// The properties whose lengths may lack their unit (§3.3), one length each.
const LENGTHS: &[&str] = &[
    "bottom", "height", "left", "letter-spacing", "margin-top", "margin-right", "margin-bottom", "margin-left", "max-height",
    "max-width", "min-height", "min-width", "padding-top", "padding-right", "padding-bottom", "padding-left", "right",
    "text-indent", "top", "vertical-align", "width", "word-spacing", "font-size", "border-top-width", "border-right-width",
    "border-bottom-width", "border-left-width",
];

/// And several.
const LENGTH_LISTS: &[&str] = &["margin", "padding", "border-width", "border-spacing", "background-position"];

/// The properties whose colour may lack its `#` (§3.1); `border-color` takes several.
const COLORS: &[&str] =
    &["background-color", "color", "border-top-color", "border-right-color", "border-bottom-color", "border-left-color", "border-color"];

/// The value a declaration has in quirks mode, when it is not the one written: lengths given their `px`, colours their `#`.
pub fn value(property: &str, value: &str) -> Option<String> {
    let value = value.trim();
    // (Each quirk needs a word that starts as a number or a hexadecimal digit does.)
    if !value.split_ascii_whitespace().any(|w| w.starts_with(|c: char| c.is_ascii_hexdigit() || matches!(c, '+' | '-' | '.'))) && !value.starts_with(['r', 'R']) {
        return None;
    }
    if LENGTHS.contains(&property) || LENGTH_LISTS.contains(&property) {
        return each_word(value, length);
    }
    if COLORS.contains(&property) {
        return each_word(value, color);
    }
    if property == "clip" {
        let inner = value.get(..5).filter(|f| f.eq_ignore_ascii_case("rect(")).and_then(|_| value[5..].strip_suffix(')'))?;
        let sides: Vec<&str> = inner.split(|c: char| c == ',' || c.is_ascii_whitespace()).filter(|s| !s.is_empty()).collect();
        let quirky = each_word(&sides.join(" "), length)?;
        return Some(format!("rect({})", quirky.split(' ').collect::<Vec<_>>().join(", ")));
    }
    None
}

/// `value` with each word `quirk` knows changed; None when it knows none, or when a function or a string is among them.
fn each_word(value: &str, quirk: impl Fn(&str) -> Option<String>) -> Option<String> {
    if value.contains(['(', '"', '\'', '/', ',']) {
        return None;
    }
    let mut changed = false;
    let words: Vec<String> = value
        .split_ascii_whitespace()
        .map(|word| match quirk(word) {
            Some(quirky) => {
                changed = true;
                quirky
            }
            None => word.to_string(),
        })
        .collect();
    changed.then(|| words.join(" "))
}

/// A number as CSS writes them, but zero (a length already), as a length in px.
fn length(word: &str) -> Option<String> {
    let digits = word.strip_prefix(['+', '-']).unwrap_or(word);
    if !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') || digits.ends_with('.') || digits.contains(|c: char| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E')) {
        return None;
    }
    let number: f64 = word.parse().ok()?;
    (number != 0.0 && number.is_finite()).then(|| format!("{}px", crate::values::format(number)))
}

/// A hashless colour (§3.1): an identifier of 3 or 6 hexadecimal digits, or a whole number, with or without letters after
/// it, whose digits are filled up to 6 with zeros before them.
fn color(word: &str) -> Option<String> {
    if word.is_empty() || !word.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return matches!(word.len(), 3 | 6).then(|| format!("#{word}"));
    }
    // (`1e3` is a number, but no integer.)
    let rest = &word[digits..];
    if rest.len() > 1 && rest.starts_with(['e', 'E']) && rest[1..].bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        return None;
    }
    let whole = word[..digits].trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let written = whole.len() + rest.len();
    (written <= 6).then(|| format!("#{}{whole}{rest}", "0".repeat(6 - written)))
}

#[cfg(test)]
mod tests {
    use super::value;

    // Each answer is Chromium 152's (getComputedStyle, a page without a doctype).
    #[test]
    fn lengths_without_a_unit_are_pixels() {
        for (property, written, read) in [
            ("width", "100", Some("100px")),
            ("padding", "5 6", Some("5px 6px")),
            ("margin", "1 auto 3em", Some("1px auto 3em")),
            ("margin-left", "-5", Some("-5px")),
            ("margin-top", "+6.5", Some("6.5px")),
            ("min-height", "1e1", Some("10px")),
            ("clip", "rect(1,2,3 , auto)", Some("rect(1px, 2px, 3px, auto)")),
            ("width", "0", None),
            ("width", "10px", None),
            ("height", "calc(5)", None),
            ("line-height", "30", None),
            ("flex-basis", "5", None),
            ("border", "1 solid", None),
        ] {
            assert_eq!(value(property, written).as_deref(), read, "{property}: {written}");
        }
    }

    #[test]
    fn colours_without_a_hash_are_filled_with_zeros() {
        for (property, written, read) in [
            ("background-color", "ff0000", Some("#ff0000")),
            ("color", "123", Some("#000123")),
            ("color", "FF00ff", Some("#FF00ff")),
            ("border-color", "0f0 00f abcdef red", Some("#0000f0 #00000f #abcdef red")),
            ("border-color", "12ab34", Some("#12ab34")),
            ("background-color", "0011223", Some("#011223")),
            ("color", "1e3", None),
            ("color", "abcd", None),
            ("color", "red", None),
            ("color", "#abc", None),
            ("background", "00ff00", None),
            ("outline-color", "ff0000", None),
        ] {
            assert_eq!(value(property, written).as_deref(), read, "{property}: {written}");
        }
    }
}

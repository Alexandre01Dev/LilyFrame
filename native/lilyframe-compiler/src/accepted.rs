//! Whether a browser throws away a value a script sets (`e.style.left = 'NaNpx'`): the element then keeps what it had, so
//! that the answer decides where it stands. Asked by the bridge (`css.refused`) for `style`, `cssText` and what a script
//! reads of a style attribute. `supported` answers another question (what this engine does something with), and is no
//! guide here: a value Chromium keeps and this engine draws nothing of is still what the script reads back.
//!
//! `accepted.txt` is measured in Chromium 152: each of its 712 properties asked each kind of token (`supported::kind`) and
//! each of 11,302 words, alone, then beside values it takes. A line for the properties alike,
//! `names|many|alone|beside|words|words beside`: `many` is `+` when a value may have several parts, `alone` and `beside` the
//! kinds, `n` among them a colour's name (the first line's), `w` any name. Only what no value of the property holds is
//! refused: a value of parts that are each right, wrongly put together, is kept.

use crate::supported::{COLOUR_FUNCTIONS, MATH_FUNCTIONS, kind, parts};
use crate::validity;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Past this many bytes a value is kept as it is (a picture written in the page).
const LONGEST: usize = 1024;

struct Row {
    many: bool,
    alone: &'static str,
    beside: &'static str,
    words: Vec<&'static str>,
    words_beside: Vec<&'static str>,
}

struct Table {
    colours: HashSet<&'static str>,
    rows: Vec<Row>,
    names: HashMap<&'static str, usize>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Table { colours: HashSet::new(), rows: Vec::new(), names: HashMap::new() };
        for line in include_str!("accepted.txt").lines() {
            let mut cells = line.split('|');
            let mut cell = || cells.next().unwrap_or("");
            let named = cell();
            if named == "colours" {
                table.colours = cell().split(' ').collect();
                continue;
            }
            table.names.extend(named.split(' ').map(|name| (name, table.rows.len())));
            table.rows.push(Row {
                many: cell() == "+",
                alone: cell(),
                beside: cell(),
                words: cell().split_whitespace().collect(),
                words_beside: cell().split_whitespace().collect(),
            });
        }
        table
    })
}

/// Whether a word is a colour's name in Chromium, the system's with them.
pub(crate) fn is_color_name(word: &str) -> bool {
    table().colours.contains(word)
}

/// Whether Chromium drops `property: value`, both in lower case; false for a property it does not know, and for a value
/// only what it stands for can judge (`var()`, `attr()`, a function of the page's own).
pub fn refused(property: &str, value: &str) -> bool {
    let value = value.trim();
    let table = table();
    let Some(row) = table.names.get(property).map(|&at| &table.rows[at]) else { return false };
    if value.len() > LONGEST || validity::WIDE_KEYWORDS.contains(&value) || value == "revert-rule" || substituted(value) {
        return false;
    }
    let Some(value) = ended(value) else { return true };
    let Some(parts) = parts(&value) else { return false };
    let many = parts.len() > 1;
    if parts.is_empty() || many && !row.many {
        return true;
    }
    // (A separator stands between two parts.)
    let (mut separated, mut slashed) = (true, false);
    for part in &parts {
        if matches!(*part, "," | "/") {
            // (`1 / / 1px`: the widths of a border's picture left out.)
            if separated && (*part == "," || !slashed) {
                return true;
            }
            (separated, slashed) = (true, *part == "/");
            continue;
        }
        separated = false;
        if !row.takes(part, many, &table.colours) || property == "transform" && *part != "none" && !TRANSFORMS.contains(&&part[..part.find('(').unwrap_or(0)]) {
            return true;
        }
    }
    separated
}

/// A value with the brackets and the string its end leaves open closed, as the end of a text closes them (CSS Syntax 3
/// §5.4); none for a bracket that closes nothing.
fn ended(value: &str) -> Option<Cow<'_, str>> {
    let (mut open, mut quote, mut escaped, mut address) = (Vec::new(), None, false, false);
    for (at, c) in value.char_indices() {
        match c {
            _ if escaped => escaped = false,
            // (An address without quotes ends with its bracket, whatever it holds.)
            _ if address && c != ')' && c != '\\' => {}
            '\\' => escaped = true,
            _ if quote.is_some() => quote = quote.filter(|&q| q != c),
            '"' | '\'' => quote = Some(c),
            '(' => {
                address = value[..at].ends_with("url") && !value[at + 1..].trim_start().starts_with(['"', '\'']);
                open.push(')');
            }
            '[' => open.push(']'),
            ')' | ']' => {
                address = false;
                if open.pop() != Some(c) {
                    return None;
                }
            }
            _ => {}
        }
    }
    if open.is_empty() && quote.is_none() {
        return Some(Cow::Borrowed(value));
    }
    Some(Cow::Owned(value.chars().chain(quote).chain(open.into_iter().rev()).collect()))
}

/// The functions of `transform`, the first of `ARGUMENTS`.
const TRANSFORMS: &[&str] = &[
    "translate", "translatex", "translatey", "translatez", "translate3d", "scale", "scalex", "scaley", "scalez", "scale3d", "rotate", "rotatex",
    "rotatey", "rotatez", "rotate3d", "skew", "skewx", "skewy", "matrix", "matrix3d", "perspective",
];

/// The arguments of functions scripts write, between commas (Chromium 152, each asked 31 kinds of them): the fewest and the
/// most there are, and the kinds each may be (`supported::kind`), the last for those after it. Zero goes for any.
const ARGUMENTS: &[(&[&str], usize, usize, &[&str])] = &[
    (&["translatex", "translatey"], 1, 1, &["pPcC"]),
    (&["translate"], 1, 2, &["pPcC"]),
    (&["translatez"], 1, 1, &["pP"]),
    (&["translate3d"], 3, 3, &["pPcC", "pPcC", "pP"]),
    (&["scale"], 1, 2, &["iIhucC"]),
    (&["scalex", "scaley", "scalez"], 1, 1, &["iIhucC"]),
    (&["scale3d"], 3, 3, &["iIhucC"]),
    (&["rotate", "rotatex", "rotatey", "rotatez", "skewx", "skewy"], 1, 1, &["d"]),
    (&["rotate3d"], 4, 4, &["iIhu", "iIhu", "iIhu", "d"]),
    (&["skew"], 1, 2, &["d"]),
    (&["matrix"], 6, 6, &["iIhu"]),
    (&["matrix3d"], 16, 16, &["iIhu"]),
    // (A number too in `-webkit-transform`.)
    (&["perspective"], 1, 1, &["pihu"]),
    (&["blur"], 0, 1, &["p"]),
    (&["brightness", "contrast", "grayscale", "invert", "opacity", "saturate", "sepia"], 0, 1, &["ihuc"]),
    (&["hue-rotate"], 0, 1, &["d"]),
    (&["rgb", "rgba"], 3, 4, &["iIhucC"]),
    (&["hsl", "hsla"], 3, 4, &["iIhud", "cC", "cC", "iIhucC"]),
];

/// Whether a function may have the arguments it has; true for one that is not in `ARGUMENTS`.
pub(crate) fn arguments(part: &str, name: &str) -> bool {
    let Some(&(_, least, most, kinds)) = ARGUMENTS.iter().find(|(names, ..)| names.contains(&name)) else { return true };
    let Some(inside) = parts(&part[name.len() + 1..part.len() - 1]) else { return true };
    let takes = |part: &str, kinds: &str| match kind(part) {
        b'(' => {
            let inner = &part[..part.find('(').unwrap_or(0)];
            !MATH_FUNCTIONS.contains(&inner) || sums(part, inner)
        }
        b'z' => true,
        0 => false,
        b'a' => name == "perspective" && part == "none",
        kind => kinds.contains(kind as char),
    };
    if COLOUR_FUNCTIONS.contains(&name) && !inside.contains(&",") {
        // `1 2 3 / 50%`: each may be `none`. (`from red r g b` is as it is.)
        let (channels, alpha) = inside.split_at(inside.iter().position(|&part| part == "/").unwrap_or(inside.len()));
        let one = |part: &&str| *part == "none" || takes(part, "iIhucCd");
        return inside.first() == Some(&"from") || channels.len() == 3 && channels.iter().all(one) && (alpha.is_empty() || alpha.len() == 2 && one(&alpha[1]));
    }
    let count = inside.len().div_ceil(2);
    (least..=most).contains(&count)
        && inside.len() == (2 * count).saturating_sub(1)
        && inside.iter().enumerate().all(|(at, part)| if at % 2 == 1 { *part == "," } else { *part != "," && *part != "/" && takes(part, kinds[(at / 2).min(kinds.len() - 1)]) })
}

/// Whether a value holds a function that something else gives its value.
fn substituted(value: &str) -> bool {
    value.match_indices('(').any(|(at, _)| {
        let from = value[..at].rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii())).map_or(0, |i| i + 1);
        let name = &value[from..at];
        name.starts_with("--") || matches!(name, "var" | "env" | "attr" | "if" | "inherit")
    })
}

impl Row {
    fn takes(&self, part: &str, many: bool, colours: &HashSet<&str>) -> bool {
        let of_kind = |k: char| self.alone.contains(k) || many && self.beside.contains(k);
        match kind(part) {
            b'(' => {
                let name = &part[..part.find('(').unwrap_or(0)];
                // (Which functions a property takes is not measured, but for `transform`'s.)
                if MATH_FUNCTIONS.contains(&name) { sums(part, name) } else { arguments(part, name) && (!COLOUR_FUNCTIONS.contains(&name) || part.len() > name.len() + 2) }
            }
            b'a' => {
                of_kind('w')
                    || self.words.contains(&part)
                    || many && self.words_beside.contains(&part)
                    || of_kind('n') && colours.contains(part)
            }
            b'v' => of_kind('v') || of_kind('w'),
            b'k' => of_kind('k') && matches!(part.len(), 4 | 5 | 7 | 9) && part[1..].bytes().all(|b| b.is_ascii_hexdigit()),
            // Zero is any number, and a length.
            b'z' => "zpciu".chars().any(of_kind),
            0 => false,
            other => of_kind(other as char),
        }
    }
}

/// Whether a math function's arguments are sums: operands with an operator between two, white space around `+` and `-`; a
/// word among them is one of the constants there are, a number has a unit there is.
pub(crate) fn sums(part: &str, name: &str) -> bool {
    fn at(b: &[u8], mut i: usize, commas: bool) -> Option<usize> {
        let (mut operand, mut spaced) = (true, true);
        while let Some(&c) = b.get(i) {
            match c {
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' => {
                    spaced = true;
                    i += 1;
                    continue;
                }
                b')' => return (!operand).then_some(i + 1),
                b',' if commas && !operand => operand = true,
                b'*' | b'/' if !operand => operand = true,
                b'+' | b'-' if !operand => {
                    if !spaced || !b.get(i + 1).is_some_and(u8::is_ascii_whitespace) {
                        return None;
                    }
                    operand = true;
                }
                _ if !operand => return None,
                b'(' => {
                    i = at(b, i + 1, false)?;
                    (operand, spaced) = (false, false);
                    continue;
                }
                _ => {
                    let end = match validity::scan_number(b, i, true) {
                        Some(end) => b[end..].iter().position(|c| !(c.is_ascii_alphabetic() || *c == b'%')).map_or(b.len(), |n| end + n),
                        None => b[i..].iter().position(|c| !(c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))).map_or(b.len(), |n| i + n),
                    };
                    let operand_is = std::str::from_utf8(&b[i..end]).ok()?;
                    let known = b.get(end) == Some(&b'(')
                        || matches!(operand_is, "e" | "pi" | "infinity" | "-infinity" | "nan" | "none")
                        || !matches!(operand_is, "" | "-") && !matches!(kind(operand_is), 0 | b'a' | b'v');
                    if !known {
                        return None;
                    }
                    // (A function's own arguments are its own but a math function's: `anchor(--a left)`.)
                    i = if b.get(end) == Some(&b'(') {
                        if MATH_FUNCTIONS.contains(&operand_is) && operand_is != "round" { at(b, end + 1, true)? } else { closed(b, end)? }
                    } else {
                        end
                    };
                    (operand, spaced) = (false, false);
                    continue;
                }
            }
            i += 1;
            spaced = false;
        }
        None
    }
    fn closed(b: &[u8], mut i: usize) -> Option<usize> {
        let mut open = 0;
        loop {
            match b.get(i)? {
                b'(' => open += 1,
                b')' if open == 1 => return Some(i + 1),
                b')' => open -= 1,
                _ => {}
            }
            i += 1;
        }
    }
    name == "round" || at(part.as_bytes(), name.len() + 1, name != "calc" && name != "-webkit-calc") == Some(part.len())
}

#[cfg(test)]
mod tests {
    use crate::cascade::refused_declaration as refused;

    #[test]
    fn a_value_no_browser_keeps_is_refused() {
        for (property, value) in [
            ("bottom", "-"),
            ("bottom", "calc(100% + )"),
            ("left", "NaNpx"),
            ("left", "undefined"),
            ("left", "12"),
            ("width", "-5px"),
            ("width", "auto auto"),
            ("height", ""),
            ("color", "notacolour"),
            ("color", "#12"),
            ("display", "blocky"),
            ("opacity", "nope"),
            ("transform", "10px"),
            ("transform", "translate(1px),"),
            ("z-index", "1.5"),
            ("font-size", "big"),
            ("POSITION", "Nowhere"),
            ("transform", "translate(NaNpx, 0)"),
            ("transform", "translate3d(undefinedpx, 0, 0)"),
            ("transform", "translate(12, 4)"),
            ("transform", "rotate(NaNdeg)"),
            ("transform", "rotate("),
            ("transform", "scale(undefined)"),
            ("transform", "shake(1px)"),
            ("transform", "translate(1px,)"),
            ("transform", "translate(1px))"),
            ("left", "calc(50% - undefinedpx)"),
            ("left", "calc(NaNpx + 1px)"),
            ("color", "rgb(1, 2)"),
            ("color", "rgba(1, 2, 3, undefined)"),
            ("color", "rgb(NaN NaN NaN)"),
            ("filter", "blur(-1px)"),
            ("filter", "blur(4)"),
        ] {
            assert!(refused(property, value), "{property}: {value}");
        }
    }

    #[test]
    fn a_value_a_browser_keeps_or_that_is_not_known_yet_is_not() {
        for (property, value) in [
            ("bottom", "calc(100% + 4px)"),
            ("left", "-1.5e3px"),
            ("left", "0"),
            ("top", "anchor(--a bottom, 3px)"),
            ("width", "-webkit-fit-content"),
            ("width", "calc(100% - (2 * 4px))"),
            ("width", "min(100%, 40rem)"),
            ("color", "CanvasText"),
            ("color", "#12345678"),
            ("color", "color-mix(in srgb, red 20%, blue)"),
            ("transform", "translate3d(0, -12.5px, 0) rotateX(20deg)"),
            ("font", "500 16px/1.5 \"My Font\", sans-serif"),
            ("font-family", "SF Pro Text, Helvetica Neue, Arial"),
            ("background", "url(a.png) no-repeat center/contain transparent"),
            ("grid-template-areas", "\"a a\"\"b c\""),
            ("border-image", "url(a.png) 1 / / 1px"),
            ("transition", "opacity .2s steps(2, start), --x 1s"),
            ("cursor", "-webkit-grab"),
            ("margin", "var(--a) 10px"),
            ("left", "env(safe-area-inset-left)"),
            ("left", "inherit"),
            ("--anything", "NaNpx ]"),
            ("transform", "none"),
            ("transform", "translate(-50%, calc(-50% - 1px)) scale(1.5)"),
            ("transform", "translate(min(1px, 2%)) rotate(0) perspective(none)"),
            ("transform", "matrix(1, 0, 0, 1, -12.5, 0)"),
            ("transform", "translate(1px"),
            ("transform", "translate(var(--x), 0)"),
            ("left", "calc(1px * infinity)"),
            ("left", "calc(100% - 3rem"),
            ("color", "rgb(1 2 none / 50%)"),
            ("color", "rgb(from red r g calc(b + 20))"),
            ("color", "hsla(120deg, 20%, 30%, .5)"),
            ("filter", "blur() brightness(50%) hue-rotate(20deg) drop-shadow(0 0 2px red)"),
            ("background-image", "url(\"a.png"),
            // Of the browser's own, or known to neither.
            ("filter", "-unbound-layer(12)"),
            ("nothing-known", "NaNpx"),
        ] {
            assert!(!refused(property, value), "{property}: {value}");
        }
    }
}

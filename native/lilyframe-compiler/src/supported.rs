//! What `@supports` and `CSS.supports` answer of a declaration: whether Chromium keeps it and this engine does something
//! with it. `validity` judges the declarations the cascade applies itself (the layout's) and knew no other property, so
//! that `@supports (border-radius: 1px)`, `(transition: ...)`, `(mask: ...)` and `(user-select: none)` were all false:
//! of the 4,076 declarations of fourteen sites, 1,215 that Chromium takes were refused, and a page's
//! `@supports not (backdrop-filter: blur(1px))` put its fallback over what it had (gitlab.com's bar, nearly opaque).
//!
//! `supported.txt` says what each property takes, measured in Chromium with WPT's own valid and invalid values: a line
//! for the properties alike, `names|most|alone|beside|words|words beside|functions`:
//! - `most`: how many parts a value has at most (between two commas), then `,` and `/` when it may have those;
//! - `alone`, `beside`: the kinds (`kind`) of a value's only part, and those it takes among others only;
//! - `words`, `words beside`: its keywords, the same way; `functions`: those at its top level.
//!
//! The properties Chromium has and this engine draws nothing of (groups of a view transition in one another, gap decorations...) are left out of it: a page that asks is told no, and keeps what it has for a browser without them.

//! What the table lacks of a property it has is asked of Chromium's own grammar (`grammar::takes`): a value it keeps is one
//! this engine does something with, unless `NOT_DONE` names it. (WPT's values are not all there are: `opacity: 3%`, `content:
//! open-quote`, two radii for one corner, any `env()` or `attr()` were told no, 3,050 of the 53,215 values of the control page.)

use crate::validity;
use std::collections::HashMap;
use std::sync::OnceLock;

struct Row {
    most: usize,
    commas: bool,
    slashes: bool,
    alone: &'static str,
    beside: &'static str,
    words: Vec<&'static str>,
    words_beside: Vec<&'static str>,
    functions: Vec<&'static str>,
}

/// What this engine keeps, gives back to a script, and does nothing with: properties, and the words or the functions
/// (`name(`) of theirs that are so; none named: whatever `supported.txt` has not of them.
const NOT_DONE: &[(&str, &[&str])] = &[
    // The placements tried are the ones that flip as a whole, and the page's own (`anchor.rs`).
    ("position-try position-try-fallbacks position-visibility", &[]),
    // Containers of a scroll's state contain nothing.
    ("container-type", &[]),
    ("container", &["scroll-state", "anchored"]),
    // Lists of rules, one a gap.
    ("rule column-rule column-rule-width column-rule-style column-rule-color -webkit-column-rule -webkit-column-rule-width -webkit-column-rule-style -webkit-column-rule-color", &[]),
    // The core sizes no flex basis so; a line of flex boxes has no first baseline.
    ("flex-basis -webkit-flex-basis flex -webkit-flex", &["calc-size("]),
    ("align-content -webkit-align-content place-content", &["first"]),
    // Drawn as if they were not there: an svg's order of painting and strokes that keep their width, hints to the renderer.
    ("paint-order vector-effect buffered-rendering color-rendering shape-rendering text-rendering dynamic-range-limit", &[]),
    ("pointer-events touch-action speak text-indent scroll-snap-type font-palette font-variant-alternates", &[]),
    ("list-style-type list-style", &["symbols("]),
    // (An edge alone, or one that does not go with another: `text_box_of` judges, the grammar takes them.)
    ("text-box text-box-trim text-box-edge", &[]),
    ("-webkit-rtl-ordering -webkit-text-decorations-in-effect -webkit-user-drag -webkit-user-modify", &[]),
];

/// Values the table or the grammar has, and that Chromium says no of all the same: its own style sheet's, or older names it
/// reads as another word. (Asked of Edge 159: 87 of the 653,510 questions of `edge-written.js`.)
const REFUSED: &[(&str, &[&str])] = &[
    ("border-shape", &["border-box", "content-box", "fill-box", "margin-box", "padding-box", "stroke-box", "view-box"]),
    ("offset offset-path", &["margin-box"]),
    ("flex-basis -webkit-flex-basis flex -webkit-flex", &["-webkit-fill-available", "-webkit-fit-content", "-webkit-max-content", "-webkit-min-content"]),
    ("-webkit-background-clip", &["border", "content", "padding"]),
    ("text-box text-box-edge", &["cap", "ex"]),
    ("scroll-marker-group", &["links", "tabs"]),
    ("background-position-x -webkit-mask-position-x", &["x-start", "x-end"]),
    ("background-position-y -webkit-mask-position-y", &["y-start", "y-end"]),
    ("user-select -webkit-user-select", &["contain"]),
    ("timeline-scope", &["all"]),
    ("image-rendering", &["smooth"]),
    ("-webkit-text-orientation", &["mixed"]),
    ("-webkit-box-reflect", &["none"]),
];

/// What `NOT_DONE` says of a value: None when it names nothing of it; whether it names it (else its property as a whole).
fn not_done(property: &str, value: &str) -> Option<bool> {
    let (_, what) = NOT_DONE.iter().find(|(names, _)| names.split(' ').any(|name| name == property))?;
    if what.is_empty() {
        return Some(false);
    }
    let named = parts(value).is_none_or(|parts| parts.iter().any(|part| what.iter().any(|w| if w.ends_with('(') { part.starts_with(w) } else { part == w })));
    named.then_some(true)
}

/// The table's rows, and each property's.
fn table() -> &'static (Vec<Row>, HashMap<&'static str, usize>) {
    static TABLE: OnceLock<(Vec<Row>, HashMap<&'static str, usize>)> = OnceLock::new();
    TABLE.get_or_init(|| {
        let (mut rows, mut names) = (Vec::new(), HashMap::new());
        for line in include_str!("supported.txt").lines() {
            let mut cells = line.split('|');
            let mut cell = || cells.next().unwrap_or("");
            let (named, most) = (cell(), cell());
            names.extend(named.split(' ').map(|name| (name, rows.len())));
            rows.push(Row {
                most: most.trim_end_matches([',', '/']).parse().unwrap_or(1),
                commas: most.contains(','),
                slashes: most.contains('/'),
                alone: cell(),
                beside: cell(),
                words: cell().split_whitespace().collect(),
                words_beside: cell().split_whitespace().collect(),
                functions: cell().split_whitespace().collect(),
            });
        }
        (rows, names)
    })
}

/// Whether this engine does something with a property, its name in lower case.
pub(crate) fn known(property: &str) -> bool {
    table().1.contains_key(property)
}

/// Whether `property: value` is a declaration this engine supports, both in lower case.
pub fn declaration(property: &str, value: &str) -> bool {
    let value = value.trim();
    if property.starts_with("--") {
        return true;
    }
    let (rows, names) = table();
    let Some(row) = names.get(property).map(|&at| &rows[at]) else { return false };
    if value.is_empty() {
        return false;
    }
    if let Some(counted) = crate::compiler::siblings_counted(value) {
        return declaration(property, &counted);
    }
    // (Kept until it is computed, whatever it holds.)
    if validity::WIDE_KEYWORDS.contains(&value) || crate::compiler::has_substitution(value) {
        return true;
    }
    let takes = crate::grammar::takes(property, value);
    if takes == Some(false) {
        return false;
    }
    if REFUSED.iter().any(|(names, values)| values.contains(&value) && names.split(' ').any(|name| name == property)) {
        return false;
    }
    // (A gradient's own arguments: the table and the grammar know its name only.)
    if value.contains("gradient(") && crate::gradient_grammar::refused(value) {
        return false;
    }
    match not_done(property, value) {
        Some(true) => false,
        Some(false) => row_takes(row, property, value),
        // (This engine's own functions, and an anchor's, which only some lengths may be, are the table's side to judge.)
        None => row_takes(row, property, value) || takes == Some(true) && parts(value).is_some() && !["-unbound-", "anchor(", "anchor-size("].iter().any(|f| value.contains(f)),
    }
}

/// Whether the table has it, and the engine's own readers take it.
fn row_takes(row: &Row, property: &str, value: &str) -> bool {
    // (This engine's own functions, which Chromium's table has not: as the filter's reader takes them, any length for one.)
    if property == "filter" && value.contains("-unbound-") {
        let length = &mut |token: &str| matches!(kind(token), b'p' | b'P' | b'z').then_some(1.0);
        return crate::filter::Filter::parse_with(value, length, &mut |token| colour(token).then_some(None)).is_some();
    }
    // What the layout judges itself is as it judges it, but for colours (`colour`).
    let judged = crate::values::logical_to_physical(property);
    if validity::judges(judged) && property != "contain" && !validity::is_valid(judged, value) {
        return false;
    }
    // (An edge named alone but `text`, which the row cannot tell from a pair.)
    if matches!(property, "text-box" | "text-box-trim" | "text-box-edge")
        && crate::compiler::paint::text_box_of(value, property != "text-box-edge", property != "text-box-trim").is_none()
    {
        return false;
    }
    row.takes(value)
}

impl Row {
    fn takes(&self, value: &str) -> bool {
        let Some(parts) = parts(value) else { return false };
        let many = parts.len() > 1;
        let of_kind = |kinds: &[u8]| self.alone.bytes().chain(self.beside.bytes().filter(|_| many)).any(|k| kinds.contains(&k));
        let mut count = 0;
        // (A comma stands between two parts, never first, last or beside another separator.)
        let mut separated = true;
        for part in &parts {
            if matches!(*part, "," | "/") {
                if separated || !(if *part == "," { self.commas } else { self.slashes }) {
                    return false;
                }
                separated = true;
                if *part == "," {
                    count = 0;
                }
                continue;
            }
            separated = false;
            count += 1;
            if count > self.most {
                return false;
            }
            let taken = match kind(part) {
                b'(' => {
                    let name = &part[..part.find('(').unwrap_or(0)];
                    if COLOUR_FUNCTIONS.contains(&name) {
                        of_kind(b"k") && colour(part) && crate::accepted::arguments(part, name)
                    } else {
                        self.functions.contains(&name) && crate::accepted::arguments(part, name)
                            || MATH_FUNCTIONS.contains(&name) && of_kind(b"pPciuhtdf") && crate::accepted::sums(part, name)
                    }
                }
                b'a' => {
                    self.words.contains(part)
                        || many && self.words_beside.contains(part)
                        || of_kind(b"w") && !validity::WIDE_KEYWORDS.contains(part)
                        || of_kind(b"k") && colour(part)
                }
                b'k' => of_kind(b"k") && colour(part),
                // Zero is any number, and a length.
                b'z' => of_kind(b"zpciu"),
                b'h' => of_kind(b"hu"),
                0 => false,
                other => of_kind(&[other]),
            };
            if !taken {
                return false;
            }
        }
        !separated
    }
}

pub(crate) const COLOUR_FUNCTIONS: &[&str] = &["rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color", "color-mix", "light-dark", "contrast-color"];
pub(crate) const MATH_FUNCTIONS: &[&str] = &[
    "calc", "-webkit-calc", "min", "max", "clamp", "round", "mod", "rem", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "pow", "sqrt",
    "hypot", "log", "exp", "abs", "sign", "progress", "env",
];

/// Whether a colour is one the paint path draws, `currentcolor` and light-dark()'s two in it.
pub(crate) fn colour(value: &str) -> bool {
    if let Some(inside) = value.strip_prefix("light-dark(").and_then(|v| v.strip_suffix(')')) {
        return parts(inside).is_some_and(|p| p.len() == 3 && p[1] == "," && colour(p[0]) && colour(p[2]));
    }
    let drawn = |v: &str| crate::compiler::paint::try_color(v).is_some();
    drawn(value) || value.contains("currentcolor") && drawn(&value.replace("currentcolor", "red"))
}

/// A value's parts at its top level: its words, numbers, strings and functions, and each `,` and `/` between them. None
/// for a bracket or a string left open.
pub(crate) fn parts(value: &str) -> Option<Vec<&str>> {
    let b = value.as_bytes();
    let mut found = Vec::new();
    let (mut i, mut start, mut open) = (0, 0, Vec::new());
    while i < b.len() {
        match b[i] {
            quote @ (b'"' | b'\'') => {
                if open.is_empty() && start < i {
                    found.push(&value[start..i]);
                    start = i;
                }
                i += 1;
                while *b.get(i)? != quote {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                if open.is_empty() {
                    found.push(&value[start..i + 1]);
                    start = i + 1;
                }
            }
            b'\\' => i += 1,
            c @ (b'(' | b'[') => open.push(if c == b'(' { b')' } else { b']' }),
            c @ (b')' | b']') => {
                if open.pop()? != c {
                    return None;
                }
                if open.is_empty() {
                    found.push(&value[start..i + 1]);
                    start = i + 1;
                }
            }
            c if open.is_empty() && (c.is_ascii_whitespace() || c == b',' || c == b'/') => {
                if start < i {
                    found.push(&value[start..i]);
                }
                if !c.is_ascii_whitespace() {
                    found.push(&value[i..i + 1]);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < b.len() {
        found.push(value.get(start..)?);
    }
    open.is_empty().then_some(found)
}

/// What a value's part is, a letter of the table: a length `p`, a percentage `c`, a time `t` (`P`, `C`, `T` when it is
/// negative), an integer `i` (`I`), a number up to one `h` and past it `u`, zero `z`, an angle `d`, a fraction `f`, a
/// resolution `x`, a colour by its digits `k`, a string `s`, a name of the page's own (`--name`) `v`, a grid's lines `b`;
/// `(` for a function and `a` for a word, by their names. Zero for what is none.
pub(crate) fn kind(part: &str) -> u8 {
    let b = part.as_bytes();
    match b[0] {
        b'"' | b'\'' => return b's',
        b'#' => return b'k',
        b'[' => return b'b',
        _ => {}
    }
    if let Some(end) = validity::scan_number(b, 0, true) {
        let Some(number) = crate::number::parse_double(&part[..end]) else { return 0 };
        let signed = |letter: u8| if number < 0.0 { letter.to_ascii_uppercase() } else { letter };
        return match &part[end..] {
            "" if number == 0.0 => b'z',
            "" if number < 0.0 => b'I',
            "" if !part.contains('.') => b'i',
            "" if number <= 1.0 => b'h',
            "" => b'u',
            "%" => signed(b'c'),
            "s" | "ms" => signed(b't'),
            "deg" | "rad" | "grad" | "turn" => b'd',
            "fr" => b'f',
            "dppx" | "x" | "dpi" | "dpcm" => b'x',
            unit if validity::LENGTH_UNITS.contains(&unit) => signed(b'p'),
            _ => 0,
        };
    }
    if part.ends_with(')') {
        return b'(';
    }
    if part.starts_with("--") {
        return b'v';
    }
    let first = b[usize::from(b[0] == b'-').min(b.len() - 1)];
    if first.is_ascii_alphabetic() || first == b'_' || first == b'\\' || first >= 0x80 { b'a' } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::declaration;

    #[test]
    fn what_chromium_keeps_and_this_engine_draws_is_supported() {
        let mut wrong = Vec::new();
        for (property, value) in [
            ("view-transition-name", "a"),
            ("view-transition-name", "match-element"),
            ("view-transition-class", "a b"),
            ("filter", "-unbound-depth(1px 1px)"),
            ("filter", "blur(1px) -unbound-depth(-0.3em 0 0.5 1) drop-shadow(0 1px 2px red)"),
            ("filter", "-unbound-layer(12)"),
            ("border-radius", "50%"),
            ("border-radius", "10px 20%/5px"),
            ("backdrop-filter", "blur(1px)"),
            ("backdrop-filter", "blur(5px) saturate(180%)"),
            ("-webkit-filter", "grayscale(1)"),
            ("transition", "opacity .2s ease-in-out, width 1s"),
            ("mask", "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)"),
            ("-webkit-mask-composite", "xor"),
            ("mask-composite", "exclude"),
            ("user-select", "none"),
            ("will-change", "transform, opacity"),
            ("box-shadow", "inset 0 0 50px rgba(0, 0, 0, 0.03), 0 1px #000"),
            ("text-decoration", "underline dotted red"),
            ("background", "#8cf linear-gradient(red, blue) 50% 50%/20px 20px no-repeat"),
            ("background-image", "linear-gradient(in lab, red, red)"),
            ("background-clip", "text"),
            ("color", "light-dark(red, red)"),
            ("color", "color-mix(in oklab, currentcolor 50%, transparent)"),
            ("object-fit", "cover"),
            ("cursor", "url(a.png) 2 2, pointer"),
            ("font", "300 44px/50px sv, serif"),
            ("font-feature-settings", "\"ss01\""),
            ("contain", "layout paint"),
            ("inset-block-start", "anchor(top)"),
            ("grid-template-columns", "[a] 1fr minmax(0, 2fr) [b]"),
            ("overscroll-behavior", "contain"),
            ("appearance", "none"),
            ("inset-inline", "0 auto"),
            ("opacity", "var(--x)"),
            ("appearance", "base-select"),
            ("corner-shape", "squircle"),
            ("corner-top-shape", "superellipse(3) bevel"),
            ("interpolate-size", "allow-keywords"),
            ("animation-timeline", "scroll()"),
            ("animation-timeline", "--name, view(inline 10px)"),
            ("animation-range", "entry 25% cover 50%"),
            // (What the table lacks, and the grammar has.)
            ("opacity", "3%"),
            ("width", "env(safe-area-inset-top, 20px)"),
            ("width", "attr(data-w type(<length>), 3px)"),
            ("color", "env(none, red)"),
            ("content", "open-quote"),
            ("border-top-right-radius", "3px 4px"),
            ("font", "caption"),
            ("writing-mode", "sideways-rl"),
            ("border", "light-dark(red, blue)"),
            ("container-name", "hidden auto"),
            ("container", "hidden auto / inline-size"),
            ("appearance", "checkbox"),
            ("text-overflow", "\"…\""),
        ] {
            if !declaration(property, value) {
                wrong.push(format!("{property}: {value}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn what_chromium_drops_or_this_engine_draws_nothing_of_is_not() {
        let mut wrong = Vec::new();
        for (property, value) in [
            ("filter", "-unbound-depth(1px)"),
            ("filter", "-unbound-other(1px 1px)"),
            ("backdrop-filter", "-unbound-depth(1px 1px)"),
            ("filter", "-unbound-layer(0)"),
            ("border-radius", "solid"),
            ("border-radius", "-1px"),
            ("mask-composite", "xor"),
            ("user-select", "contain"),
            ("transition", "1px"),
            ("background-clip", "margin-box"),
            ("box-shadow", "0"),
            ("vertical-align", "center"),
            ("object-fit", "cover cover"),
            ("opacity", "red"),
            ("color", "light-dark(red)"),
            ("backdrop-filter", "blur(1px"),
            ("background", "red,"),
            ("background-image", "linear-gradient(nonsense 1px, red)"),
            ("background", "red linear-gradient(left, red, blue)"),
            ("font", "99%"),
            ("animation-timeline", "scroll(any)"),
            ("view-transition-name", "auto"),
            ("view-transition-name", "a b"),
            ("view-transition-class", "a none"),
            ("view-transition-group", "nearest"),
            ("text-box", "trim-both cap"),
            ("text-box-edge", "ideographic"),
            ("interpolate-size", "always"),
            ("hanging-punctuation", "first"),
            ("bottom", "calc(100% + )"),
            ("bottom", "calc(100% +4px)"),
            ("margin-trim", "inline"),
            // (Kept, and nothing done with it: `NOT_DONE`.)
            ("position-try-fallbacks", "flip-x"),
            ("position-try-fallbacks", "top"),
            ("margin-top", "anchor(top)"),
            ("container-type", "scroll-state"),
            ("container", "a / scroll-state"),
            ("vector-effect", "non-scaling-stroke"),
            ("paint-order", "markers"),
            ("user-select", "contain"),
            ("border-shape", "border-box"),
            ("flex-basis", "calc-size(auto, size)"),
            ("nothing-known", "env(a, 1px)"),
            ("nothing-known", "inherit"),
            // Chromium knows these two by no prefix, whatever they hold.
            ("-webkit-backdrop-filter", "blur(5px)"),
            ("-webkit-overflow-scrolling", "var(--x)"),
        ] {
            if declaration(property, value) {
                wrong.push(format!("{property}: {value}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
